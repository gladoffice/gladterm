//! Turn drawn objects into pixels. The editor shows text with the same glyphs
//! that a saved picture gets.
use super::{
    Failure, MAX_FILE,
    drawing::{Area, Change, Object, SVG, Shape, Spot, corners, pixels, svg, turned},
    glyphs::{Character, LEADING, Row, characters, drawn},
    raster_format, swap_channels,
};
use crate::{i18n::tr, theme::Color};
use gpui::{RenderImage, SharedString, Size, point};
use image::{
    DynamicImage, Frame, ImageDecoder, ImageEncoder, ImageError, ImageFormat, ImageReader,
    ImageResult, Rgba, RgbaImage,
    codecs::{
        bmp::BmpEncoder,
        jpeg::JpegEncoder,
        png::{CompressionType, FilterType, PngEncoder},
        webp::WebPEncoder,
    },
};
use resvg::{
    tiny_skia::{Pixmap, PremultipliedColorU8, Transform},
    usvg::{
        self,
        fontdb::{Database, Family, Query, Source, Style},
    },
};
use skrifa::{
    FontRef, MetadataProvider,
    instance::{LocationRef, Size as FontSize},
    outline::{DrawSettings, pen::SvgPen},
};
use std::{
    cell::OnceCell, collections::HashSet, fmt::Write, io::Cursor, ops::Range, path::Path, rc::Rc,
    sync::Arc,
};
use unicode_bidi::{BidiInfo, Level};
use unicode_segmentation::UnicodeSegmentation;

/// The typefaces of the interface first, then every other one as a fallback.
/// The editors of a picture share them and free them when the last one closes.
pub(in crate::views) struct Typefaces {
    db: Arc<Database>,
    /// The font of the interface.
    pub(super) family: SharedString,
    /// Every family, sorted by name.
    pub(super) names: Vec<String>,
}

impl Typefaces {
    /// This reads the installed fonts, so call it off the UI thread.
    pub(in crate::views) fn load(families: &[String]) -> Self {
        let mut all = Database::new();
        for font in crate::fonts::BUNDLED {
            all.load_font_source(Source::Binary(Arc::new(*font)));
        }
        all.load_system_fonts();
        let faces: Vec<_> = (all.faces())
            // Some fonts of macOS have outlines that only CoreText can read.
            // They would leave gaps, also in place of missing characters.
            .filter(|face| {
                cfg!(not(target_os = "macos"))
                    || all.with_face_data(face.id, drawable).unwrap_or(false)
            })
            .collect();
        // A missing character takes the first face that has it.
        let mut db = Database::new();
        db.set_serif_family(crate::fonts::SANS[0]);
        for family in families {
            let mut named: Vec<_> = faces
                .iter()
                .filter(|face| {
                    (face.families.iter()).any(|(name, _)| name.eq_ignore_ascii_case(family))
                })
                .collect();
            named.sort_by_key(|face| (face.style != Style::Normal, face.weight.0.abs_diff(400)));
            for face in named {
                db.push_face_info((**face).clone());
            }
        }
        let mut names = Vec::new();
        for face in faces {
            db.push_face_info(face.clone());
            names.extend(face.families.first().map(|(name, _)| name.clone()));
        }
        // Names that start with a dot are private to macOS. A name in an SVG
        // cannot have quotes.
        names.retain(|name| !name.starts_with('.') && !name.contains(['"', '\\']));
        names.sort_unstable();
        names.dedup();
        let family = (families.first())
            .and_then(|family| names.iter().find(|name| name.eq_ignore_ascii_case(family)))
            .map_or(crate::fonts::SANS[0], String::as_str);
        Self {
            db: Arc::new(db),
            family: SharedString::from(family.to_owned()),
            names,
        }
    }

    fn tree(&self, svg: &str) -> Option<usvg::Tree> {
        let options = usvg::Options {
            fontdb: self.db.clone(),
            font_family: self.family.to_string(),
            ..Default::default()
        };
        usvg::Tree::from_str(svg, &options).ok()
    }

    /// The characters that a family has no glyph for.
    fn missing(&self, family: &str, text: &str) -> HashSet<char> {
        let mut missing: HashSet<char> = text.chars().collect();
        let query = Query {
            families: &[Family::Name(family)],
            ..Default::default()
        };
        if let Some(face) = self.db.query(&query) {
            self.db.with_face_data(face, |data, index| {
                if let Ok(font) = FontRef::from_index(data, index) {
                    let glyphs = font.charmap();
                    missing.retain(|ch| glyphs.map(*ch).is_none());
                }
            });
        }
        missing
    }

    /// Split a line where the family has to be replaced. The layout would use
    /// one replacement for the whole line instead.
    fn runs(&self, family: &str, line: &str) -> Vec<(Range<usize>, bool)> {
        let missing = self.missing(family, line);
        // Parts are placed from left to right.
        if missing.is_empty() || BidiInfo::new(line, Some(Level::ltr())).has_rtl() {
            return vec![(0..line.len(), true)];
        }
        let mut runs: Vec<(Range<usize>, bool)> = vec![];
        for (start, character) in line.grapheme_indices(true) {
            let end = start + character.len();
            let known = !character.chars().any(|ch| missing.contains(&ch));
            match runs.last_mut() {
                // Spaces and punctuation look like the word before them.
                Some((run, same))
                    if *same == known || known && !character.contains(char::is_alphanumeric) =>
                {
                    run.end = end
                }
                _ => runs.push((start..end, known)),
            }
        }
        runs
    }

    /// Lay out one line. Its first baseline is one text size below the origin.
    fn line(&self, line: &str, style: &Look) -> Option<usvg::Tree> {
        let line = drawn(line);
        let (size, color) = (style.size, String::from(style.color));
        let mut out = format!(
            r#"{SVG}<text xml:space="preserve" font-size="{size}" fill="{color}" y="{size}">"#
        );
        for (run, known) in self.runs(&style.font, &line) {
            // A position starts a new part, which follows the one before it.
            write!(out, r#"<tspan y="{size}""#).unwrap();
            if known {
                write!(out, r#" font-family="&quot;{}&quot;""#, escape(&style.font)).unwrap();
            }
            write!(out, ">{}</tspan>", escape(&line[run])).unwrap();
        }
        out.push_str("</text></svg>");
        self.tree(&out)
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn bounds(rect: usvg::Rect) -> Area {
    Area::from_corners(
        point(rect.left(), rect.top()),
        point(rect.right(), rect.bottom()),
    )
}

/// The look of every line of a text.
#[derive(Clone, PartialEq)]
struct Look {
    font: SharedString,
    size: f32,
    color: Color,
}

/// One line that starts at the origin.
struct Line {
    text: String,
    /// Nothing for a blank line.
    tree: Option<(usvg::Tree, Area)>,
    characters: OnceCell<Rc<[Character]>>,
}

fn text_node(tree: &usvg::Tree) -> Option<&usvg::Text> {
    tree.root().children().iter().find_map(|node| match node {
        usvg::Node::Text(text) => Some(&**text),
        _ => None,
    })
}

impl Line {
    fn new(text: &str, style: &Look, typefaces: &Typefaces) -> Self {
        let tree = typefaces
            .line(text, style)
            .filter(|tree| text_node(tree).is_some());
        Self {
            text: text.to_owned(),
            tree: tree.map(|tree| {
                let ink = bounds(tree.root().abs_stroke_bounding_box());
                let area = ink.union(&bounds(tree.root().abs_bounding_box()));
                (tree, area)
            }),
            characters: OnceCell::new(),
        }
    }

    /// Where the characters are. Only open text needs this.
    fn characters(&self, style: &Look, typefaces: &Typefaces) -> Rc<[Character]> {
        (self.characters)
            .get_or_init(|| {
                // Spaces alone have no layout. A visible character gives them one.
                let other = (self.tree.is_none() && !self.text.is_empty())
                    .then(|| typefaces.line(&format!("{}.", self.text), style))
                    .flatten();
                let tree = self.tree.as_ref().map(|(tree, _)| tree).or(other.as_ref());
                characters(&self.text, tree.and_then(text_node)).into()
            })
            .clone()
    }
}

/// How to move a line of a text at `at` from the origin to its place.
fn transform(at: Spot, turns: u8, line: usize, size: f32) -> Transform {
    let (x, y) = (turned(point(1., 0.), turns), turned(point(0., 1.), turns));
    Transform::from_row(x.x, x.y, y.x, y.y, at.x, at.y)
        .pre_translate(0., LEADING * size * line as f32)
}

fn moved(area: Area, by: Transform) -> Area {
    let to = |p: Spot| {
        let mut p = [resvg::tiny_skia::Point::from_xy(p.x, p.y)];
        by.map_points(&mut p);
        point(p[0].x, p[0].y)
    };
    corners(to(area.origin), to(area.bottom_right()))
}

/// Whether the renderer can draw a font: one of its first characters has an
/// outline, a color glyph or a bitmap.
fn drawable(data: &[u8], index: u32) -> bool {
    let Ok(font) = FontRef::from_index(data, index) else {
        return false;
    };
    let (outlines, colors, bitmaps) = (
        font.outline_glyphs(),
        font.color_glyphs(),
        font.bitmap_strikes(),
    );
    (font.charmap().mappings())
        .filter(|(ch, _)| {
            char::from_u32(*ch).is_some_and(|ch| !ch.is_control() && !ch.is_whitespace())
        })
        .take(100)
        .any(|(_, glyph)| {
            let mut path = SvgPen::new();
            let settings = DrawSettings::unhinted(FontSize::unscaled(), LocationRef::default());
            let outline = outlines.get(glyph);
            outline.is_some_and(|outline| outline.draw(settings, &mut path).is_ok())
                && !path.as_ref().is_empty()
                || colors.get(glyph).is_some()
                || bitmaps.glyph_for_size(FontSize::new(16.), glyph).is_some()
        })
}

/// Extra pixels around a text. A scaled picture is blended with whatever lies
/// next to it in the texture, so its outermost pixels are not shown.
const MARGIN: f32 = 2.;

/// Text up to this many pixels, and this long, is drawn once as a whole.
const TILE: f32 = 1024. * 1024.;
const SIDE: f32 = 4096.;

/// A laid out text, relative to the corner where it starts.
struct Tile {
    /// The text at the origin.
    text: Object,
    look: Look,
    lines: Vec<Rc<Line>>,
    area: Option<Area>,
    drawn: Option<Drawn>,
}

/// The pixels for a part of a text, with a margin.
struct Drawn {
    part: Area,
    scale: f32,
    image: Arc<RenderImage>,
}

/// Text to paint: `image` belongs at `whole`, but only `shown` is clean.
pub(super) struct Ink {
    pub(super) shown: Area,
    pub(super) whole: Area,
    pub(super) image: Arc<RenderImage>,
}

fn at_origin(object: &Object) -> Option<(Object, Spot)> {
    let mut text = object.clone();
    let Shape::Text { at, .. } = &mut text.shape else {
        return None;
    };
    let at = std::mem::take(at);
    Some((text, at))
}

/// Whole pixels that cover an area.
fn outward(area: Area) -> Area {
    corners(
        area.origin.map(f32::floor),
        area.bottom_right().map(f32::ceil),
    )
}

impl Tile {
    /// Lines of another text can be used again.
    fn new(text: Object, others: &[Tile], typefaces: &Typefaces) -> Self {
        let (content, turns, look) = parts(&text).expect("only text has tiles");
        let old: Vec<_> = (others.iter())
            .filter(|tile| tile.look == look)
            .flat_map(|tile| &tile.lines)
            .collect();
        let lines: Vec<_> = (content.split('\n').enumerate())
            .map(|(i, line)| {
                let same = |old: &&&Rc<Line>| old.text == line;
                // Most lines did not move.
                (old.get(i).filter(same))
                    .or_else(|| old.iter().find(same))
                    .map_or_else(
                        || Rc::new(Line::new(line, &look, typefaces)),
                        |old| (*old).clone(),
                    )
            })
            .collect();
        let area = (lines.iter().enumerate())
            .filter_map(|(i, line)| {
                let place = transform(Spot::default(), turns, i, look.size);
                Some(moved(line.tree.as_ref()?.1, place))
            })
            .reduce(|a, b| a.union(&b))
            .map(outward)
            .filter(|area| !area.is_empty());
        Self {
            look,
            lines,
            area,
            drawn: None,
            text,
        }
    }

    fn draw(&self, part: Area, scale: f32) -> Option<Drawn> {
        let (_, turns, look) = parts(&self.text)?;
        let whole = part.dilate(MARGIN / scale);
        let size = whole.size.map(|side| (side * scale).ceil());
        let mut map = Pixmap::new(size.width as u32, size.height as u32)?;
        let (x, y) = (
            size.width / whole.size.width,
            size.height / whole.size.height,
        );
        let place = Transform::from_translate(-whole.origin.x, -whole.origin.y).post_scale(x, y);
        for (i, line) in self.lines.iter().enumerate() {
            let line_place = transform(Spot::default(), turns, i, look.size);
            if let Some((tree, area)) = &line.tree
                && moved(*area, line_place).intersects(&whole)
            {
                resvg::render(tree, place.pre_concat(line_place), &mut map.as_mut());
            }
        }
        let image = RgbaImage::from_raw(map.width(), map.height(), map.take_demultiplied())?;
        let mut frames = vec![Frame::new(image)];
        swap_channels(&mut frames);
        let image = Arc::new(RenderImage::new(frames));
        Some(Drawn { part, scale, image })
    }
}

fn parts(object: &Object) -> Option<(&SharedString, u8, Look)> {
    let Shape::Text {
        text, font, turns, ..
    } = &object.shape
    else {
        return None;
    };
    let look = Look {
        font: font.clone(),
        size: object.size,
        color: object.color,
    };
    Some((text, *turns, look))
}

/// The text of a picture.
#[derive(Default)]
pub(super) struct Tiles(Vec<Tile>);

impl Tiles {
    /// Lay out new text and forget text that is gone.
    pub(super) fn show<'a>(
        &mut self,
        objects: impl Iterator<Item = &'a Object>,
        typefaces: &Typefaces,
    ) {
        let mut old = std::mem::take(&mut self.0);
        for (text, _) in objects.filter_map(at_origin) {
            if self.0.iter().any(|tile| tile.text == text) {
                continue;
            }
            let tile = match old.iter().position(|tile| tile.text == text) {
                Some(i) => old.swap_remove(i),
                None => Tile::new(text, &old, typefaces),
            };
            self.0.push(tile);
        }
    }

    /// The pixels of a text object. Of a large text this draws only the `visible`
    /// area of the picture, at most in the resolution of the window. `scale` is
    /// the number of window pixels for each picture pixel.
    pub(super) fn draw(&mut self, object: &Object, visible: Area, scale: f32) -> Option<Ink> {
        let (text, at) = at_origin(object)?;
        let tile = self.0.iter_mut().find(|tile| tile.text == text)?;
        let area = tile.area?;
        let Size { width, height } = area.size;
        let (part, scale) = if width * height > TILE || width.max(height) > SIDE {
            (area.intersect(&(visible - at)), scale.min(1.))
        } else {
            (area, 1.)
        };
        if part.is_empty() {
            return None;
        }
        let part = outward(part);
        if (tile.drawn.as_ref()).is_none_or(|drawn| drawn.part != part || drawn.scale != scale) {
            tile.drawn = tile.draw(part, scale);
        }
        let image = tile.drawn.as_ref()?.image.clone();
        Some(Ink {
            shown: part.dilate(MARGIN / 2. / scale) + at,
            whole: part.dilate(MARGIN / scale) + at,
            image,
        })
    }

    pub(super) fn area(&self, object: &Object) -> Option<Area> {
        object.area().or_else(|| {
            let (text, at) = at_origin(object)?;
            let tile = self.0.iter().find(|tile| tile.text == text)?;
            Some(tile.area? + at)
        })
    }

    /// Where the characters of a shown text are.
    pub(super) fn rows(&self, object: &Object, typefaces: &Typefaces) -> Option<Vec<Row>> {
        let (text, _) = at_origin(object)?;
        let tile = self.0.iter().find(|tile| tile.text == text)?;
        let mut start = 0;
        let rows = (tile.lines.iter()).map(|line| {
            let characters = line.characters(&tile.look, typefaces);
            let row = Row { start, characters };
            start += line.text.len() + 1;
            row
        });
        Some(rows.collect())
    }
}

/// Everything needed to write a picture while its editor stays open.
pub(in crate::views) struct Snapshot {
    pub(super) image: Arc<RenderImage>,
    pub(super) changes: Vec<Change>,
    pub(super) objects: Arc<[Object]>,
    pub(super) typefaces: Arc<Typefaces>,
}

/// The formats that can be edited.
pub(super) fn writable(format: ImageFormat) -> bool {
    use ImageFormat::*;
    matches!(format, Png | Jpeg | WebP | Bmp)
}

impl Snapshot {
    /// Encode in the format of `source`, or of the file name to save as.
    pub(in crate::views) fn encode(
        &self,
        source: &[u8],
        name: Option<&Path>,
    ) -> Result<Vec<u8>, String> {
        let original = raster_format(source).filter(|format| writable(*format));
        let target = match name {
            Some(name) => ImageFormat::from_path(name)
                .ok()
                .filter(|format| writable(*format))
                .ok_or_else(|| tr("Choose a name that ends in .png, .jpg, .webp or .bmp."))?,
            None => original.ok_or_else(|| Failure::Invalid.message())?,
        };
        let profile = original.and_then(|format| color_profile(source, format));
        let bytes = self
            .write(target, profile)
            .map_err(|error| error.message())?;
        if bytes.len() as u64 > MAX_FILE {
            return Err(tr(
                "The file would be too large to open again. Make the picture smaller or save it as JPEG.",
            )
            .into());
        }
        Ok(bytes)
    }

    fn write(&self, format: ImageFormat, profile: Option<Vec<u8>>) -> Result<Vec<u8>, Failure> {
        let mut image = pixels(&self.image, &self.changes);
        for pixel in image.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        draw(&mut image, &self.objects, &self.typefaces)?;
        let mut opaque = image.pixels().all(|pixel| pixel[3] == 255);
        if format == ImageFormat::Jpeg && !opaque {
            // JPEG has no transparency.
            for pixel in image.pixels_mut() {
                let mut paper = Rgba([255; 4]);
                image::Pixel::blend(&mut paper, pixel);
                *pixel = paper;
            }
            opaque = true;
        }
        let mut image = DynamicImage::from(image);
        if opaque {
            image = image.into_rgb8().into();
        }
        let mut out = Cursor::new(Vec::new());
        match format {
            ImageFormat::Jpeg => {
                encode(&image, JpegEncoder::new_with_quality(&mut out, 92), profile)
            }
            // The image crate has no lossy WebP encoder.
            ImageFormat::WebP => encode(&image, WebPEncoder::new_lossless(&mut out), profile),
            ImageFormat::Bmp => encode(&image, BmpEncoder::new(&mut out), None),
            _ => {
                let (level, filter) = (CompressionType::Default, FilterType::Adaptive);
                let encoder = PngEncoder::new_with_quality(&mut out, level, filter);
                encode(&image, encoder, profile)
            }
        }?;
        Ok(out.into_inner())
    }
}

fn encode(
    image: &DynamicImage,
    mut encoder: impl ImageEncoder,
    profile: Option<Vec<u8>>,
) -> ImageResult<()> {
    if let Some(profile) = profile {
        encoder
            .set_icc_profile(profile)
            .map_err(ImageError::Unsupported)?;
    }
    image.write_with_encoder(encoder)
}

/// Pixel values keep following the color profile of their file. Its other
/// metadata, such as the orientation, thumbnail and location, is left out.
fn color_profile(source: &[u8], format: ImageFormat) -> Option<Vec<u8>> {
    let reader = ImageReader::with_format(Cursor::new(source), format);
    let profile = reader.into_decoder().ok()?.icc_profile().ok()??;
    // The picture is written as RGB, whatever its file used.
    (profile.get(16..20) == Some(b"RGB ")).then_some(profile)
}

/// Draw the objects onto straight RGBA pixels. Untouched pixels stay exact.
fn draw(image: &mut RgbaImage, objects: &[Object], fonts: &Typefaces) -> Result<(), Failure> {
    // Bands keep a second copy of a large picture out of memory.
    const BAND: usize = 256;
    let mut layers: Vec<(usvg::Tree, Transform, Area)> = vec![];
    for object in objects {
        if let Shape::Text { at, .. } = object.shape {
            let (text, turns, look) = parts(object).expect("this is text");
            for (i, line) in text.split('\n').enumerate() {
                let place = transform(at, turns, i, look.size);
                let line = Line::new(line, &look, fonts).tree;
                layers.extend(line.map(|(tree, area)| (tree, place, moved(area, place))));
            }
        } else {
            let tree = fonts.tree(&svg(object)).ok_or(Failure::Invalid)?;
            let area = bounds(tree.root().abs_stroke_bounding_box());
            layers.push((tree, Transform::identity(), area));
        }
    }
    let Some(area) = (layers.iter().map(|(_, _, area)| *area)).reduce(|a, b| a.union(&b)) else {
        return Ok(());
    };
    let limit = |v: f32, max: u32| v.clamp(0., max as f32) as u32;
    let (width, height) = image.dimensions();
    let left = limit(area.left().floor(), width);
    let right = limit(area.right().ceil(), width);
    let bottom = limit(area.bottom().ceil(), height);
    if left == right {
        return Ok(());
    }
    for top in (limit(area.top().floor(), height)..bottom).step_by(BAND) {
        let rows = (bottom - top).min(BAND as u32);
        let mut band = Pixmap::new(right - left, rows).ok_or(Failure::TooLarge)?;
        let onto = Transform::from_translate(-(left as f32), -(top as f32));
        let edges = top as f32 - 1.0..(top + rows) as f32 + 1.;
        for (tree, place, area) in &layers {
            if area.top() < edges.end && area.bottom() > edges.start {
                resvg::render(tree, onto.pre_concat(*place), &mut band.as_mut());
            }
        }
        for (row, inks) in (top..).zip(band.pixels().chunks((right - left) as usize)) {
            for (x, ink) in (left..).zip(inks) {
                if ink.alpha() > 0 {
                    blend(image.get_pixel_mut(x, row), *ink);
                }
            }
        }
    }
    Ok(())
}

fn blend(under: &mut Rgba<u8>, ink: PremultipliedColorU8) {
    let part = |v: u8| f32::from(v) / 255.;
    let below = part(under[3]) * (1. - part(ink.alpha()));
    let alpha = part(ink.alpha()) + below;
    let byte = |v: f32| (v * 255.).round() as u8;
    for (under, ink) in under.0.iter_mut().zip([ink.red(), ink.green(), ink.blue()]) {
        *under = byte((part(ink) + part(*under) * below) / alpha);
    }
    under[3] = byte(alpha);
}

#[cfg(test)]
mod tests {
    use super::super::{editor::Placement, from_bytes, glyphs::Written};
    use super::*;
    use crate::{chat_view::Stage, fonts::SANS};
    use gpui::{Bounds, Pixels, px, size};
    use std::{cell::Cell, sync::LazyLock};

    static TYPEFACES: LazyLock<Arc<Typefaces>> = LazyLock::new(|| {
        Arc::new(Typefaces::load(&[
            "Inter".into(),
            "Source Han Sans SC".into(),
        ]))
    });

    const PICTURE: Area = Area {
        origin: point(0., 0.),
        size: size(200., 200.),
    };

    fn snapshot(image: RgbaImage, changes: Vec<Change>, objects: Vec<Object>) -> Snapshot {
        let mut frames = vec![Frame::new(image)];
        swap_channels(&mut frames);
        Snapshot {
            image: Arc::new(RenderImage::new(frames)),
            changes,
            objects: objects.into(),
            typefaces: TYPEFACES.clone(),
        }
    }

    fn file(image: &RgbaImage, format: ImageFormat) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        DynamicImage::from(image.clone())
            .write_to(&mut out, format)
            .unwrap();
        out.into_inner()
    }

    fn saved(snapshot: &Snapshot, source: &[u8], name: Option<&str>) -> (ImageFormat, RgbaImage) {
        let bytes = snapshot.encode(source, name.map(Path::new)).unwrap();
        assert!(from_bytes(&bytes).editable().is_ok());
        let image = image::load_from_memory(&bytes).unwrap();
        (raster_format(&bytes).unwrap(), image.into_rgba8())
    }

    fn rectangle() -> Object {
        Object {
            shape: Shape::Rectangle(corners(point(10., 10.), point(30., 20.))),
            color: Color(0xff0000),
            size: 4.,
        }
    }

    fn text(text: &str, turns: u8) -> Object {
        Object {
            shape: Shape::Text {
                text: text.to_owned().into(),
                font: "Inter".into(),
                at: point(60., 50.),
                turns,
            },
            color: Color(0x0000ff),
            size: 24.,
        }
    }

    #[test]
    fn a_picture_shows_chinese_in_the_chosen_region_and_color_emoji() {
        let preferences = crate::theme::Preferences {
            cjk: crate::fonts::Cjk::Tw,
            ..Default::default()
        };
        let draw = |families: &[String], words| {
            let typefaces = Typefaces::load(families);
            let tile = Tile::new(at_origin(&text(words, 0)).unwrap().0, &[], &typefaces);
            tile.draw(tile.area.unwrap(), 1.).unwrap().image
        };
        let families = preferences.picture_families();
        let bytes = |image: &RenderImage| image.as_bytes(0).unwrap().to_vec();
        let shown = bytes(&draw(&families, "骨"));
        assert!(shown.chunks(4).filter(|p| p[3] > 200).count() > 60);
        // This character has another shape on the mainland.
        let han = |family: &str| bytes(&draw(&[SANS[0].into(), family.into()], "骨"));
        assert!(shown == han("Source Han Sans TC"));
        assert!(shown != han("Source Han Sans SC"));
        // The text is blue. The bytes are in the order of the screen.
        let emoji = bytes(&draw(&families, "🎉"));
        assert!(emoji.chunks(4).any(|p| p[3] > 200 && p[2] > 150));
    }

    #[test]
    fn the_font_menu_only_has_fonts_that_can_be_drawn() {
        for font in crate::fonts::BUNDLED {
            assert!(drawable(font, 0));
        }
        // PingFang has outlines in a table of its own in new versions of macOS.
        let mut font = include_bytes!("../../../../assets/fonts/Inter-Regular.ttf").to_vec();
        let table = font.windows(4).position(|tag| tag == b"glyf").unwrap();
        font[table..table + 4].copy_from_slice(b"hvgl");
        assert!(!drawable(&font, 0));
        assert!(
            TYPEFACES
                .names
                .iter()
                .any(|name| name == "Source Han Sans SC")
        );
        #[cfg(target_os = "macos")]
        for name in &TYPEFACES.names {
            let query = Query {
                families: &[Family::Name(name)],
                ..Default::default()
            };
            let face = TYPEFACES.db.query(&query).expect(name);
            assert_eq!(
                TYPEFACES.db.with_face_data(face, drawable),
                Some(true),
                "{name}"
            );
        }
    }

    #[test]
    fn each_format_keeps_its_pixels_and_transparency() {
        let mut picture = RgbaImage::from_pixel(40, 30, Rgba([10, 200, 30, 255]));
        picture.put_pixel(0, 0, Rgba([90, 80, 70, 40]));
        let edits = snapshot(picture.clone(), vec![], vec![rectangle()]);
        for format in [ImageFormat::Png, ImageFormat::WebP, ImageFormat::Bmp] {
            let (kept, result) = saved(&edits, &file(&picture, format), None);
            assert_eq!(kept, format);
            assert_eq!(
                result.get_pixel(0, 0),
                &Rgba([90, 80, 70, 40]),
                "{format:?}"
            );
            assert_eq!(result.get_pixel(20, 15), &Rgba([10, 200, 30, 255]));
            // A line of 4 pixels covers two on each side.
            for x in [8, 9, 10, 11] {
                assert_eq!(result.get_pixel(x, 15), &Rgba([255, 0, 0, 255]), "{x}");
            }
            assert_eq!(result.get_pixel(12, 15), &Rgba([10, 200, 30, 255]));
        }
        let source = file(&picture, ImageFormat::Png);
        // JPEG shows transparent pixels on white.
        let clear = snapshot(RgbaImage::new(40, 30), vec![], vec![rectangle()]);
        let (format, result) = saved(&clear, &source, Some("photo.JPG"));
        assert_eq!(format, ImageFormat::Jpeg);
        assert!(result.get_pixel(38, 28).0.iter().all(|v| *v > 250));
        assert!(result.get_pixel(20, 10)[1] < 90);
        for name in ["photo.gif", "photo"] {
            assert!(edits.encode(&source, Some(Path::new(name))).is_err());
        }
    }

    fn with_font(mut object: Object, name: &'static str) -> Object {
        if let Shape::Text { font, .. } = &mut object.shape {
            *font = name.into();
        }
        object
    }

    /// The text at a scale of 2 in a window, scrolled a little.
    fn written(object: &Object) -> Written {
        let mut tiles = Tiles::default();
        tiles.show(std::iter::once(object), &TYPEFACES);
        let Shape::Text { at, turns, .. } = object.shape else {
            panic!("only text is written")
        };
        let window = Bounds::new(point(px(-30.), px(12.)), size(px(400.), px(400.)));
        Written {
            rows: tiles.rows(object, &TYPEFACES).unwrap(),
            size: object.size,
            at,
            turns,
            place: Rc::new(Cell::new(Placement::new(window, size(200, 200)))),
        }
    }

    const TEXTS: [&str; 9] = [
        "",
        "Hello office",
        "中文，Hi 注释\n第二行",
        "e\u{301}👩‍💻🙂1️⃣ x",
        "end  \n   \n\nlast",
        "\ttab\u{1}\r\nnext\u{2029}!",
        "日本語\n",
        "سلام",
        "🙂\u{200b}",
    ];

    #[test]
    fn the_caret_stands_between_the_glyphs() {
        for content in TEXTS {
            for (font, turns) in [
                ("Inter", 0),
                ("JetBrains Mono", 1),
                ("Inter", 2),
                ("Geist", 3),
            ] {
                let object = with_font(text(content, turns), font);
                let written = written(&object);
                let mut start = 0;
                for line in content.split('\n') {
                    // Up and down the page the caret advances by whole lines.
                    let row = content[..start].matches('\n').count() as f32;
                    let first = written.caret(start);
                    let away = |caret: Bounds<Pixels>| {
                        let d = turned(
                            (caret.origin - written.caret(0).origin).map(f32::from),
                            4 - turns,
                        );
                        (d.x, d.y)
                    };
                    assert!(
                        (away(first).1 - row * 24. * 1.3 * 2.).abs() < 0.1,
                        "{content:?}"
                    );
                    let ends = line.grapheme_indices(true).map(|(i, g)| i + g.len());
                    for end in ends {
                        let caret = written.caret(start + end);
                        // A press on the caret finds its place again. The line
                        // that it draws there is 2 pixels wide.
                        let mut press = caret.center();
                        if turns % 2 == 0 {
                            press.x = caret.left();
                        } else {
                            press.y = caret.top();
                        }
                        let hit = written.caret(written.hit(press));
                        let far = (hit.origin - caret.origin).map(f32::from);
                        assert!(
                            far.x.hypot(far.y) < 0.1,
                            "{content:?} {turns} {end}: {hit:?} instead of {caret:?}",
                        );
                    }
                    start += line.len() + 1;
                }
            }
        }
    }

    #[test]
    fn the_end_of_a_line_is_the_end_of_its_layout() {
        for (line, font, parts) in [
            ("Hello office", "Inter", 12),
            ("中文，Hi 注释  ", "Geist", 10),
            ("👩‍💻e\u{301}🙂", "Inter", 3),
        ] {
            let object = with_font(text(line, 0), font);
            let (_, _, look) = parts_of(&object);
            let tree = TYPEFACES.line(line, &look).unwrap();
            let width = text_node(&tree).unwrap().bounding_box().right();
            let written = written(&object);
            let caret = |index| f32::from(written.caret(index).left());
            assert!(
                (caret(line.len()) - caret(0) - 2. * width).abs() < 0.1,
                "{line}"
            );
            // Each character has its own part of the width.
            let ends: Vec<_> = (line.grapheme_indices(true))
                .map(|(i, g)| caret(i + g.len()) - caret(i))
                .collect();
            assert_eq!(ends.len(), parts, "{line}");
            assert!(ends.iter().all(|width| *width > 5.), "{line}: {ends:?}");
        }
    }

    fn parts_of(object: &Object) -> (SharedString, u8, Look) {
        let (text, turns, look) = parts(object).unwrap();
        (text.clone(), turns, look)
    }

    #[test]
    fn up_and_down_keep_the_column_and_selections_cover_their_lines() {
        let written = written(&text("abcd\n\n中文字\nab", 0));
        let step = |index, up| written.step(index, up, None).0;
        assert_eq!(step(4, false), 5);
        assert_eq!(step(5, false), 6);
        assert_eq!(step(4, true), 0);
        let last = "abcd\n\n中文字\n".len();
        assert_eq!(step(last, false), last + 2);
        assert!(step(last + 2, true) > 6);
        // An empty line in between does not change the column.
        let (empty, wanted) = written.step(4, false, None);
        let (below, wanted) = written.step(empty, false, Some(wanted));
        assert_eq!((empty, below), (5, 12));
        let (empty, wanted) = written.step(below, true, Some(wanted));
        assert_eq!(written.step(empty, true, Some(wanted)).0, 4);
        let areas = written.areas(2..last + 1);
        assert_eq!(areas.len(), 3);
        assert_eq!(areas[0].left(), written.caret(2).left());
        assert_eq!(areas[1].right(), written.caret(last - 1).left());
        assert!(areas[2].top() > areas[1].bottom() - px(1.));
        assert!(written.areas(3..3).is_empty());
    }

    #[test]
    fn a_font_keeps_its_letters_next_to_replaced_characters() {
        let ink = |line: &str, font| {
            let object = with_font(text(line, 0), font);
            let mut image = RgbaImage::new(300, 120);
            draw(&mut image, &[object], &TYPEFACES).unwrap();
            image
        };
        let same = |a: &RgbaImage, b: &RgbaImage, width: u32| {
            (0..120).all(|y| (0..width).all(|x| a.get_pixel(x, y) == b.get_pixel(x, y)))
        };
        // Two letters of this font are 28 pixels wide.
        let mono = ink("Hi", "JetBrains Mono");
        assert!(same(&ink("Hi中文", "JetBrains Mono"), &mono, 88));
        assert!(!same(&ink("Hi", "Inter"), &mono, 88));
        // Characters without a glyph come from the fonts of the interface.
        assert_eq!(ink("中文", "JetBrains Mono"), ink("中文", "Inter"));
        assert_eq!(ink("Hi", "No such font & more"), ink("Hi", "Inter"));
        assert_eq!(TYPEFACES.family, "Inter");
        for name in crate::fonts::SANS.iter().chain(&crate::fonts::MONO) {
            assert!(TYPEFACES.names.iter().any(|other| other == name));
        }
    }

    #[test]
    fn text_from_right_to_left_has_its_caret_on_the_other_side() {
        let line = "ab שלום cd";
        let written = written(&text(line, 0));
        let left = |index| f32::from(written.caret(index).left());
        let hebrew: Vec<_> = (3..=9).step_by(2).map(left).collect();
        assert!(
            hebrew.windows(2).all(|pair| pair[0] > pair[1]),
            "{hebrew:?}"
        );
        assert!(left(line.len()) > hebrew[0] && left(1) < hebrew[3]);
        assert_eq!(written.areas(3..11).len(), 1);
        assert_eq!(written.areas(1..5).len(), 2);
    }

    #[test]
    fn typing_lays_out_only_the_changed_line() {
        let mut tiles = Tiles::default();
        let trees = |tiles: &Tiles| tiles.0[0].lines.clone();
        tiles.show(std::iter::once(&text("one\ntwo\nthree", 0)), &TYPEFACES);
        let before = trees(&tiles);
        tiles.show(std::iter::once(&text("one\n\ntwo!\nthree", 0)), &TYPEFACES);
        let after = trees(&tiles);
        assert!(Rc::ptr_eq(&before[0], &after[0]) && Rc::ptr_eq(&before[2], &after[3]));
        // The result does not depend on the way to it.
        let object = text("one\n\ntwo!\nthree", 0);
        let reused = tiles.draw(&object, PICTURE, 1.).unwrap();
        let mut fresh = Tiles::default();
        fresh.show(std::iter::once(&object), &TYPEFACES);
        let fresh = fresh.draw(&object, PICTURE, 1.).unwrap();
        assert_eq!(reused.image.as_bytes(0), fresh.image.as_bytes(0));
    }

    #[test]
    fn saved_text_matches_the_text_on_screen() {
        for content in [
            "Hello",
            "中文注释\n第二行",
            "日本語",
            "<a & b>",
            "🙂",
            "Ω → é",
            "a[b[0]]>1\u{1}\u{7f}\u{fffe}\u{1fffe}",
        ] {
            for turns in 0..4 {
                // Every direction has room here, because a cut letter can differ slightly.
                let text = text(content, turns).map(|p| p + point(90., 100.), 1., 0);
                let mut tiles = Tiles::default();
                tiles.show(std::iter::once(&text), &TYPEFACES);
                let ink = tiles.draw(&text, PICTURE, 1.).expect(content);
                let mut image = RgbaImage::new(300, 300);
                draw(&mut image, std::slice::from_ref(&text), &TYPEFACES).unwrap();
                let tile = pixels(&ink.image, &[]);
                let mut inked = 0;
                for (x, y, pixel) in tile.enumerate_pixels() {
                    let at = ink.whole.origin + point(x as f32, y as f32);
                    let saved = image.get_pixel(at.x as u32, at.y as u32);
                    assert!(
                        saved[3].abs_diff(pixel[3]) <= 2,
                        "{content} {turns}: {at:?}"
                    );
                    inked += u32::from(saved[3] > 200);
                }
                assert!(inked > 20, "{content} {turns}: {inked}");
            }
        }
    }

    #[test]
    fn only_the_visible_part_of_a_large_text_is_drawn() {
        for turns in 0..4 {
            let mut long = text(&"Long 中文 ".repeat(400), turns);
            long.size = 60.;
            let mut tiles = Tiles::default();
            tiles.show(std::iter::once(&long), &TYPEFACES);
            let length = tiles.area(&long).unwrap().size;
            assert!(length.width.max(length.height) > 8192.);
            let mut image = RgbaImage::new(200, 200);
            draw(&mut image, std::slice::from_ref(&long), &TYPEFACES).unwrap();
            let ink = tiles.draw(&long, PICTURE, 3.).unwrap();
            let tile = pixels(&ink.image, &[]);
            assert!(tile.width() <= 204 && tile.height() <= 204);
            let mut inked = 0;
            for (x, y, saved) in image.enumerate_pixels() {
                let at = point(x as f32, y as f32) - ink.whole.origin;
                let pixel = if ink.whole.contains(&point(x as f32, y as f32)) {
                    tile.get_pixel(at.x as u32, at.y as u32)[3]
                } else {
                    0
                };
                // A cut letter can differ by one of the four samples of a pixel.
                assert!(saved[3].abs_diff(pixel) <= 64, "{turns}: {x} {y}");
                inked += u32::from(saved[3] > 200);
            }
            assert!(inked > 100, "{turns}: {inked}");
            // A zoomed out picture needs no more pixels than the window has.
            let small = tiles.draw(&long, PICTURE, 0.25).unwrap();
            assert_eq!(small.whole, ink.whole.dilate(6.));
            let size = small.image.size(0);
            assert!(size.width.0 <= 54 && size.height.0 <= 54, "{size:?}");
            let away = Area::new(point(-900., -900.), PICTURE.size);
            assert!(tiles.draw(&long, away, 1.).is_none());
        }
    }

    #[test]
    fn lines_of_text_go_down_and_turn_with_the_picture() {
        let area = |object: &Object| {
            let mut tiles = Tiles::default();
            tiles.show(std::iter::once(object), &TYPEFACES);
            tiles.area(object).unwrap()
        };
        let one = area(&text("中文", 0));
        let two = area(&text("中文\n中文", 0));
        assert!((two.size.height - one.size.height - 24. * 1.3).abs() < 2.);
        let turned = area(&text("中文\n中文", 1));
        // The second line is to the left of the first one now.
        assert!(turned.left() < 40. && turned.right() < 68., "{turned:?}");
        assert!((turned.size.height - two.size.width).abs() <= 1.);
        // Blank text has no area.
        let mut tiles = Tiles::default();
        let blank = text(" ", 0);
        tiles.show(std::iter::once(&blank), &TYPEFACES);
        assert!(
            tiles
                .draw(&blank, PICTURE, 1.)
                .is_none_or(|ink| { ink.image.as_bytes(0).unwrap().iter().all(|byte| *byte == 0) })
        );
    }

    #[test]
    fn objects_far_apart_are_drawn_in_every_band() {
        let mut low = rectangle();
        low.shape = Shape::Rectangle(corners(point(10., 250.), point(30., 700.)));
        let mut image = RgbaImage::new(40, 720);
        draw(&mut image, &[rectangle(), low], &TYPEFACES).unwrap();
        for (x, y) in [
            (20, 10),
            (10, 255),
            (10, 256),
            (30, 511),
            (30, 512),
            (20, 700),
        ] {
            assert_eq!(image.get_pixel(x, y), &Rgba([255, 0, 0, 255]), "{x} {y}");
        }
        assert_eq!(image.get_pixel(20, 100), &Rgba([0; 4]));
        // Nothing of this is on the picture.
        let mut out = rectangle();
        out.shape = Shape::Rectangle(corners(point(-90., -90.), point(-50., -50.)));
        let before = image.clone();
        draw(&mut image, &[out], &TYPEFACES).unwrap();
        assert_eq!(image, before);
    }

    #[test]
    fn crops_and_turns_are_saved_in_order() {
        let picture = RgbaImage::from_fn(40, 20, |x, y| Rgba([x as u8, y as u8, 0, 255]));
        let crop = Change::Crop(Bounds::new(point(4, 2), size(10, 5)));
        let edits = snapshot(picture.clone(), vec![crop, Change::TurnRight], vec![]);
        let (_, result) = saved(&edits, &file(&picture, ImageFormat::Png), None);
        assert_eq!(result.dimensions(), (5, 10));
        assert_eq!(result.get_pixel(4, 0), &Rgba([4, 2, 0, 255]));
        assert_eq!(result.get_pixel(0, 9), &Rgba([13, 6, 0, 255]));
    }

    /// A JPEG that says to turn it right before showing it.
    fn turned_photo() -> Vec<u8> {
        let picture = RgbaImage::from_fn(32, 16, |x, _| {
            Rgba(if x < 16 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 255, 255]
            })
        });
        let jpeg = {
            let mut out = Vec::new();
            JpegEncoder::new(&mut out)
                .encode_image(&DynamicImage::from(picture).into_rgb8())
                .unwrap();
            out
        };
        let mut exif = b"Exif\0\0MM\0\x2a\0\0\0\x08\0\x01".to_vec();
        exif.extend(b"\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0");
        let length = (exif.len() as u16 + 2).to_be_bytes();
        [
            &jpeg[..2],
            &[0xff, 0xe1],
            &length[..],
            &exif[..],
            &jpeg[2..],
        ]
        .concat()
    }

    #[test]
    fn a_turned_photo_is_saved_upright_without_its_old_orientation() {
        let source = turned_photo();
        let image = from_bytes(&source).editable().unwrap();
        assert_eq!(image.size(0), size(16.into(), 32.into()));
        let edits = Snapshot {
            image,
            changes: vec![],
            objects: Arc::new([]),
            typefaces: TYPEFACES.clone(),
        };
        let bytes = edits.encode(&source, None).unwrap();
        assert!(!bytes.windows(4).any(|part| part == b"Exif"));
        let again = from_bytes(&bytes).editable().unwrap();
        assert_eq!(again.size(0), size(16.into(), 32.into()));
        // The left half of the file is the upper half of the picture.
        let result = image::load_from_memory(&bytes).unwrap().into_rgb8();
        assert!(result.get_pixel(8, 4)[0] > 200 && result.get_pixel(8, 28)[2] > 200);
    }

    #[test]
    fn only_a_color_profile_that_fits_the_pixels_is_kept() {
        let picture = RgbaImage::from_pixel(4, 4, Rgba([1, 2, 3, 255]));
        let edits = snapshot(picture.clone(), vec![], vec![]);
        for (space, kept) in [(b"RGB ", true), (b"GRAY", false)] {
            let mut profile = vec![7; 128];
            profile[16..20].copy_from_slice(space);
            let mut source = Vec::new();
            encode(
                &DynamicImage::from(picture.clone()),
                PngEncoder::new(&mut source),
                Some(profile.clone()),
            )
            .unwrap();
            for name in ["a.png", "a.jpg", "a.webp"] {
                let bytes = edits.encode(&source, Some(Path::new(name))).unwrap();
                let found = color_profile(&bytes, raster_format(&bytes).unwrap());
                assert_eq!(found, kept.then(|| profile.clone()), "{name}");
            }
        }
    }
}
