//! Static previews rendered from the file opened by the project browser.
use super::image::{self, Picture, from_bytes};
use crate::{
    i18n::{msg, tr},
    platform::preview,
};
use ::image::RgbaImage;
use std::{fs::File, io::ErrorKind, path::Path};

const INPUT: &str = "/proc/self/fd/0";
const MAX_PNG: usize = 16 * 1024 * 1024;
/// The longest side of a page or frame in the Editor.
const SIDE: u32 = 1536;
const SAMPLE: &[&str] = &[
    "-pointsize",
    "140",
    "label:Aa Bb Cc 0123",
    "-pointsize",
    "46",
    "-interline-spacing",
    "15",
    "label:ABCDEFGHIJKLMNOPQRSTUVWXYZ\nabcdefghijklmnopqrstuvwxyz\n0123456789  !? @# $ & * ( )",
];

/// What a file name promises. The content decides how a file is opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Picture,
    Drawing,
    Pdf,
    Font,
    Video,
    Audio,
    /// A name without an extension.
    Unknown,
}

pub(super) fn kind(path: &Path) -> Option<Kind> {
    let Some(extension) = path.extension() else {
        return Some(Kind::Unknown);
    };
    Some(match extension.to_str()?.to_ascii_lowercase().as_str() {
        "png" | "apng" | "jpg" | "jpeg" | "jpe" | "jfif" | "gif" | "webp" | "bmp" | "dib"
        | "ico" | "tif" | "tiff" => Kind::Picture,
        "svg" => Kind::Drawing,
        "pdf" => Kind::Pdf,
        "ttf" | "ttc" | "otf" | "woff" | "woff2" => Kind::Font,
        "mp4" | "m4v" | "mov" | "mkv" | "webm" | "avi" | "wmv" | "mpg" | "mpeg" | "vob" | "flv" => {
            Kind::Video
        }
        "mp3" | "flac" | "ogg" | "oga" | "opus" | "m4a" | "m4b" | "aac" | "wav" | "aif"
        | "aiff" => Kind::Audio,
        _ => return None,
    })
}

enum Format {
    Pdf,
    Font,
    Video(&'static str),
}

fn format(mime: &str) -> Option<Format> {
    Some(match mime {
        "application/pdf" => Format::Pdf,
        "application/font-sfnt" | "application/font-woff" => Format::Font,
        "video/mp4" | "video/x-m4v" | "video/quicktime" => Format::Video("mov"),
        "video/webm" | "video/x-matroska" => Format::Video("matroska"),
        "video/x-msvideo" => Format::Video("avi"),
        "video/x-ms-wmv" => Format::Video("asf"),
        "video/mpeg" => Format::Video("mpeg,mpegvideo"),
        "video/x-flv" => Format::Video("flv"),
        _ => return None,
    })
}

pub(super) fn supports(mime: &str) -> bool {
    format(mime).is_some()
}

/// FFmpeg's demuxers for a sound file.
fn audio(mime: &str) -> Option<&'static str> {
    Some(match mime {
        "audio/mpeg" => "mp3",
        "audio/m4a" => "mov",
        "audio/opus" | "audio/ogg" => "ogg",
        "audio/x-flac" => "flac",
        "audio/x-wav" => "wav",
        "audio/aac" => "aac",
        "audio/x-aiff" => "aiff",
        _ => return None,
    })
}

#[derive(Debug)]
pub(super) enum Error {
    /// The package of a missing tool.
    Missing(&'static str),
    /// The tool did not finish, which says nothing about the file.
    Stopped,
    /// The tool could not read the file.
    Failed,
}

impl Error {
    fn message(&self) -> String {
        match self {
            Self::Missing(package) => msg("Install {} to preview this file.", &[package]),
            _ => tr("Cannot render this preview. Check the file or open it in another app.").into(),
        }
    }
}

fn run(file: &File, program: &str, args: &[&str], limit: usize) -> Result<Vec<u8>, Error> {
    let output = preview::run(file, program, args, limit).map_err(|error| match error.kind() {
        ErrorKind::NotFound => Error::Missing(match program {
            "magick" => "ImageMagick",
            "pdfinfo" | "pdftoppm" => "Poppler",
            _ => "FFmpeg",
        }),
        ErrorKind::InvalidData | ErrorKind::FileTooLarge => Error::Failed,
        _ => Error::Stopped,
    })?;
    if output.is_empty() {
        return Err(Error::Failed);
    }
    Ok(output)
}

pub(super) fn render(file: &File, mime: &str, page: usize) -> Result<(Picture, usize), String> {
    let render = || {
        Ok(match format(mime).ok_or(Error::Failed)? {
            Format::Pdf => {
                let pages = String::from_utf8_lossy(&document(file)?)
                    .lines()
                    .rev()
                    .find_map(|line| line.strip_prefix("Pages:")?.trim().parse().ok())
                    .filter(|pages| (1..=*pages).contains(&page))
                    .ok_or(Error::Failed)?;
                (pdf(file, page, SIDE)?, pages)
            }
            Format::Font => (font(file, SAMPLE)?, 1),
            Format::Video(demuxers) => (first_frame(file, demuxers, SIDE)?, 1),
        })
    };
    let (png, pages) = render().map_err(|error: Error| error.message())?;
    Ok((from_bytes(&png), pages))
}

/// The first page or frame, or a sample of a font, to fit a square.
pub(super) fn thumbnail(file: &File, mime: &str, side: u32) -> Result<RgbaImage, Error> {
    let png = match format(mime).ok_or(Error::Failed)? {
        Format::Pdf => pdf(file, 1, side)?,
        Format::Font => font(file, &["-pointsize", "200", "label:Aa"])?,
        Format::Video(demuxers) => first_frame(file, demuxers, side)?,
    };
    image::small(&png, side).map_err(|_| Error::Failed)
}

/// The properties of a PDF file, one on each line.
pub(super) fn document(file: &File) -> Result<Vec<u8>, Error> {
    run(file, "pdfinfo", &[INPUT], 256 * 1024)
}

/// The properties of a sound or a video as JSON.
pub(super) fn probe(file: &File, mime: &str) -> Result<Vec<u8>, Error> {
    let demuxers = match format(mime) {
        Some(Format::Video(demuxers)) => demuxers,
        _ => audio(mime).ok_or(Error::Failed)?,
    };
    // The restrictions of first_frame apply here as well.
    run(
        file,
        "ffprobe",
        &[
            "-loglevel",
            "error",
            "-threads",
            "1",
            "-protocol_whitelist",
            "fd",
            "-format_whitelist",
            demuxers,
            "-show_entries",
            "format=duration,bit_rate:format_tags:\
             stream=codec_type,width,height,avg_frame_rate,display_aspect_ratio:\
             stream_tags:stream_disposition=attached_pic:stream_side_data=rotation",
            "-of",
            "json",
            "-i",
            "fd:",
        ],
        1024 * 1024,
    )
}

fn pdf(file: &File, page: usize, side: u32) -> Result<Vec<u8>, Error> {
    run(
        file,
        "pdftoppm",
        &[
            "-scale-to",
            &side.to_string(),
            "-f",
            &page.to_string(),
            "-singlefile",
            "-png",
            INPUT,
        ],
        MAX_PNG,
    )
}

fn first_frame(file: &File, demuxers: &str, side: u32) -> Result<Vec<u8>, Error> {
    let scale =
        format!(r"scale=min({side}\,iw):min({side}\,ih):force_original_aspect_ratio=decrease");
    // Restrict both the container and the input protocol. A playlist must
    // never open another file or a network URL.
    run(
        file,
        "ffmpeg",
        &[
            "-nostdin",
            "-loglevel",
            "error",
            "-threads",
            "1",
            "-filter_threads",
            "1",
            "-protocol_whitelist",
            "fd",
            "-format_whitelist",
            demuxers,
            "-i",
            "fd:",
            "-map",
            "0:V:0",
            "-frames:v",
            "1",
            "-vf",
            &scale,
            "-threads",
            "1",
            "-c:v",
            "png",
            "-f",
            "image2pipe",
            "pipe:1",
        ],
        MAX_PNG,
    )
}

fn font(file: &File, sample: &[&str]) -> Result<Vec<u8>, Error> {
    let start = [
        "-limit",
        "thread",
        "1",
        "-limit",
        "disk",
        "0",
        "-font",
        INPUT,
        "-background",
        "#f6f7fb",
        "-fill",
        "#1d293b",
    ];
    let end = [
        "-append",
        "-bordercolor",
        "#f6f7fb",
        "-border",
        "55",
        "png24:-",
    ];
    run(file, "magick", &[&start, sample, &end].concat(), MAX_PNG)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    #[test]
    fn previewing_a_two_color_movie_shows_its_first_frame() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("movie.mp4");
        let status = Command::new("ffmpeg")
            .args([
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                r"color=red:s=32x24:r=1:d=2,drawbox=color=blue:t=fill:enable=gte(n\,1)",
                "-threads",
                "1",
                "-c:v",
                "mpeg4",
            ])
            .arg(&path)
            .status();
        if matches!(&status, Err(e) if e.kind() == ErrorKind::NotFound) {
            return;
        }
        assert!(status.unwrap().success());
        let mime = infer::get(&fs::read(&path).unwrap()).unwrap().mime_type();
        let Some(Format::Video(demuxers)) = format(mime) else {
            panic!("Unexpected video type {mime}");
        };
        let png = first_frame(&File::open(&path).unwrap(), demuxers, SIDE).unwrap();
        let pixels = ::image::load_from_memory(&png).unwrap().to_rgb8();
        assert_eq!(pixels.dimensions(), (32, 24));
        assert!(
            pixels
                .pixels()
                .all(|p| p[0] > 245 && p[1] < 10 && p[2] < 10)
        );
        // Even a playlist disguised as the selected movie cannot load it.
        let list = dir.path().join("list.mp4");
        fs::write(&list, "ffconcat version 1.0\nfile movie.mp4\n").unwrap();
        assert!(render(&File::open(list).unwrap(), mime, 1).is_err());
    }
}
