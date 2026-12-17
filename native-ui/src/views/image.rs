//! Decode selected project images on the file loader's background task.
//! Keep pixels with the page so closing it also releases every animation frame.
use crate::i18n::{msg, tr};
use gpui::{AnyElement, ObjectFit, RenderImage, div, img, prelude::*, px};
use image::{
    AnimationDecoder, DynamicImage, Frame, ImageDecoder, ImageError, ImageFormat, ImageReader,
    Limits, Rgba, RgbaImage,
    codecs::{gif::GifDecoder, webp::WebPDecoder},
};
use resvg::{tiny_skia, usvg};
use std::{
    fs::File,
    io::{Cursor, Read},
    sync::{Arc, LazyLock},
};

const MAX_FILE: u64 = 32 * 1024 * 1024;
const MAX_DECODED: u64 = 128 * 1024 * 1024;

#[derive(Debug)]
pub(crate) struct Picture(Result<(Arc<RenderImage>, String), Failure>);

#[derive(Debug)]
enum Failure {
    TooLarge,
    Invalid,
}

impl From<ImageError> for Failure {
    fn from(error: ImageError) -> Self {
        match error {
            ImageError::Limits(_) => Self::TooLarge,
            _ => Self::Invalid,
        }
    }
}

impl Picture {
    pub(super) fn render(&self) -> AnyElement {
        let (image, label) = match &self.0 {
            Ok(data) => data,
            Err(error) => {
                let message = match error {
                    Failure::TooLarge => {
                        tr("Image too large. Open a smaller image or inspect the source.")
                    }
                    Failure::Invalid => {
                        tr("Cannot decode this image. Check the source or open another file.")
                    }
                };
                return div()
                    .p_3()
                    .whitespace_normal()
                    .child(message)
                    .into_any_element();
            }
        };
        // GPUI uses the element ID to retain playback time between layouts.
        let preview = img(image.clone())
            .id(("editor-image", image.id.0))
            .object_fit(ObjectFit::Contain)
            .size_full();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .p_3()
            .gap_2()
            .child(div().flex_1().min_h_0().overflow_hidden().child(preview))
            .child(
                div()
                    .text_size(px(11.))
                    .text_center()
                    .truncate()
                    .child(label.clone()),
            )
            .into_any_element()
    }
}

fn raster_format(bytes: &[u8]) -> Option<ImageFormat> {
    use ImageFormat::*;
    match image::guess_format(bytes).ok()? {
        format @ (Png | Jpeg | WebP | Gif | Tiff | Ico) => Some(format),
        // The two-letter BMP magic alone also matches ordinary text.
        Bmp if bytes.get(6..10) == Some(&[0; 4]) => Some(Bmp),
        _ => None,
    }
}

pub(super) fn is_raster(bytes: &[u8]) -> bool {
    raster_format(bytes).is_some()
}

pub(super) fn is_svg(text: &str) -> bool {
    let mut prefix = text.trim_start_matches('\u{feff}').trim_start();
    loop {
        let end = if prefix.starts_with("<?") {
            "?>"
        } else if prefix.starts_with("<!--") {
            "-->"
        } else if prefix.starts_with("<!DOCTYPE") {
            ">"
        } else {
            return prefix.strip_prefix("<svg").is_some_and(|tail| {
                tail.starts_with(char::is_whitespace) || tail.starts_with(['>', '/'])
            });
        };
        let Some((_, rest)) = prefix.split_once(end) else {
            return false;
        };
        prefix = rest.trim_start();
    }
}

pub(super) fn load(file: File) -> Picture {
    let mut bytes = Vec::new();
    if file.take(MAX_FILE + 1).read_to_end(&mut bytes).is_err() {
        return Picture(Err(Failure::Invalid));
    }
    from_bytes(&bytes)
}

pub(super) fn from_bytes(bytes: &[u8]) -> Picture {
    Picture(decode(bytes))
}

fn decode(bytes: &[u8]) -> Result<(Arc<RenderImage>, String), Failure> {
    if bytes.len() as u64 > MAX_FILE {
        return Err(Failure::TooLarge);
    }

    let (mut frames, mut label) = if let Some(format) = raster_format(bytes) {
        let frames = raster(bytes, format)?;
        let (width, height) = frames
            .first()
            .ok_or(Failure::Invalid)?
            .buffer()
            .dimensions();
        (
            frames,
            format!(
                "{}  ·  {width} × {height}",
                format.extensions_str()[0].to_uppercase()
            ),
        )
    } else {
        let (frame, label) = svg(bytes)?;
        (vec![frame], label)
    };
    if frames.len() > 1 {
        label.push_str("  ·  ");
        label.push_str(&msg("{} frames", &[&frames.len()]));
    }
    // RenderImage expects straight-alpha BGRA, including SVG output.
    for frame in &mut frames {
        for pixel in frame.buffer_mut().pixels_mut() {
            pixel.0.swap(0, 2);
        }
    }
    Ok((Arc::new(RenderImage::new(frames)), label))
}

fn raster(bytes: &[u8], format: ImageFormat) -> Result<Vec<Frame>, Failure> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(MAX_DECODED);

    let input = Cursor::new(bytes);
    match format {
        ImageFormat::Gif => {
            let mut decoder = GifDecoder::new(input)?;
            decoder.set_limits(limits)?;
            animation(decoder)
        }
        ImageFormat::WebP => {
            let mut decoder = WebPDecoder::new(input)?;
            decoder.set_limits(limits)?;
            if decoder.has_animation() {
                decoder.set_background_color(Rgba([0; 4]))?;
                animation(decoder)
            } else {
                still(decoder)
            }
        }
        _ => {
            let mut reader = ImageReader::with_format(input, format);
            reader.limits(limits);
            still(reader.into_decoder()?)
        }
    }
}

fn still(mut decoder: impl ImageDecoder) -> Result<Vec<Frame>, Failure> {
    let (width, height) = decoder.dimensions();
    if decoder
        .total_bytes()
        .max(u64::from(width) * u64::from(height) * 4)
        > MAX_DECODED
    {
        return Err(Failure::TooLarge);
    }
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(vec![Frame::new(image.into_rgba8())])
}

fn animation<'a>(decoder: impl AnimationDecoder<'a> + ImageDecoder) -> Result<Vec<Frame>, Failure> {
    // Composited frames each occupy the entire canvas, even for small GIF deltas.
    let (width, height) = decoder.dimensions();
    let size = u64::from(width) * u64::from(height) * 4;
    if size > MAX_DECODED {
        return Err(Failure::TooLarge);
    }
    let mut frames = Vec::new();
    for frame in decoder.into_frames() {
        if frames.len() == 2048 || (frames.len() as u64 + 1) * size > MAX_DECODED {
            return Err(Failure::TooLarge);
        }
        frames.push(frame?);
    }
    Ok(frames)
}

fn svg(bytes: &[u8]) -> Result<(Frame, String), Failure> {
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(Failure::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| Failure::Invalid)?;
    static FONTS: LazyLock<Arc<usvg::fontdb::Database>> = LazyLock::new(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    });
    let mut options = usvg::Options {
        // Never resolve paths supplied by a project or run a second, unbounded
        // decoder for images embedded in a data URI.
        image_href_resolver: usvg::ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            resolve_data: Box::new(|_, _, _| None),
        },
        ..Default::default()
    };
    if text.contains("<text") {
        options.fontdb = FONTS.clone();
    }
    let tree = usvg::Tree::from_str(text, &options).map_err(|_| Failure::Invalid)?;
    let size = tree.size();
    let scale = 1536. / size.width().max(size.height());
    let output = size.scale_by(scale).ok_or(Failure::Invalid)?.to_int_size();
    let (w, h) = (output.width(), output.height());
    let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or(Failure::TooLarge)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let pixels = RgbaImage::from_raw(w, h, pixmap.take_demultiplied()).ok_or(Failure::Invalid)?;
    let label = format!("SVG  ·  {} × {}", size.width(), size.height());
    Ok((Frame::new(pixels), label))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::data::{View, load_view};
    use std::{fs, path::Path};

    fn open(path: &Path) -> Picture {
        let doc = load_view(path.parent().unwrap(), Some(path), View::Code).unwrap();
        let Some(super::super::inspection::Inspection::Image(pic)) = doc.inspection else {
            panic!("missing image")
        };
        pic
    }

    #[test]
    fn opening_images_by_content_preserves_color_and_dimensions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo");
        for format in [
            ImageFormat::Png,
            ImageFormat::WebP,
            ImageFormat::Jpeg,
            ImageFormat::Bmp,
            ImageFormat::Tiff,
            ImageFormat::Ico,
        ] {
            DynamicImage::from(RgbaImage::from_pixel(8, 4, Rgba([240, 40, 100, 255])))
                .save_with_format(&path, format)
                .unwrap();
            let (image, label) = open(&path).0.unwrap();
            assert!(label.ends_with("8 × 4"));
            let bgra = image.as_bytes(0).unwrap();
            assert!(
                bgra[0].abs_diff(100) < 4 && bgra[2].abs_diff(240) < 4,
                "{format:?}"
            );
        }
        assert!(!is_raster(b"BMP format"));
    }

    #[test]
    fn opening_svg_preserves_transparency_and_ignores_linked_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drawing.svg");
        let linked = dir.path().join("linked.png");
        RgbaImage::from_pixel(2, 2, Rgba([0, 0, 255, 255]))
            .save(&linked)
            .unwrap();
        fs::write(
            &path,
            format!(
                r#"<?xml version="1.0"?>
            <!-- vector -->
            <svg width="2" height="2" xmlns="http://www.w3.org/2000/svg">
              <rect width="1" height="2" fill="red" opacity=".5"/>
              <image width="2" height="2" href="{}"/>
            </svg>"#,
                linked.display()
            ),
        )
        .unwrap();
        let (image, label) = open(&path).0.unwrap();
        assert_eq!(label, "SVG  ·  2 × 2");
        let pixels = image.as_bytes(0).unwrap();
        assert_eq!(&pixels[..3], &[0, 0, 255]);
        assert!(matches!(pixels[3], 127 | 128));
        assert_eq!(pixels.last(), Some(&0));
        assert!(!is_svg("<html><svg></svg></html>"));
    }

    #[test]
    fn corrupt_or_oversized_images_remain_available_as_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sample.gif");
        for header in [b"GIF89a".as_slice(), b"GIF89a\xff\xff\xff\xff\0\0\0"] {
            fs::write(&path, header).unwrap();
            let doc = load_view(dir.path(), Some(&path), View::Code).unwrap();
            assert!(matches!(
                doc.inspection,
                Some(super::super::inspection::Inspection::Image(Picture(Err(_))))
            ));
            assert_eq!(doc.source.unwrap().bytes, header);
        }
    }
}
