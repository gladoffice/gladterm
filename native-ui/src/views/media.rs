//! Static previews rendered from the file opened by the project browser.
use super::{
    facts,
    image::{self, Picture, from_bytes},
};
use crate::{
    i18n::{msg, tr},
    platform::{preview, video::programs},
    video::{self, Video},
};
use ::image::RgbaImage;
use std::{
    fs::File,
    io::ErrorKind,
    path::{Path, PathBuf},
};

const INPUT: &str = preview::STDIN;
const MAX_PNG: usize = 16 * 1024 * 1024;
/// Three bytes for each pixel of the largest frame, and a header.
const MAX_FRAME: usize = 3 * SIDE as usize * SIDE as usize + 4096;
const FFMPEG: &str = "FFmpeg";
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
        "mp4" | "m4v" | "mov" | "mkv" | "webm" | "avi" | "wmv" | "mpg" | "mpeg" | "vob" | "flv"
        | "m2ts" => Kind::Video,
        "mp3" | "flac" | "ogg" | "oga" | "opus" | "m4a" | "m4b" | "aac" | "wav" | "aif"
        | "aiff" => Kind::Audio,
        _ => return None,
    })
}

enum Format {
    Pdf,
    Font,
    /// The name for people, and FFmpeg's demuxers.
    Video(&'static str, &'static str),
}

fn format(mime: &str) -> Option<Format> {
    Some(match mime {
        "application/pdf" => Format::Pdf,
        "application/font-sfnt" | "application/font-woff" => Format::Font,
        "video/mp4" | "video/x-m4v" => Format::Video("MP4", "mov"),
        "video/quicktime" => Format::Video("MOV", "mov"),
        "video/webm" => Format::Video("WebM", "matroska"),
        "video/x-matroska" => Format::Video("MKV", "matroska"),
        "video/x-msvideo" => Format::Video("AVI", "avi"),
        "video/x-ms-wmv" => Format::Video("WMV", "asf"),
        "video/mpeg" => Format::Video("MPEG", "mpeg,mpegvideo"),
        "video/mp2t" => Format::Video("MPEG-TS", "mpegts"),
        "video/x-flv" => Format::Video("FLV", "flv"),
        _ => return None,
    })
}

pub(super) fn supports(mime: &str) -> bool {
    format(mime).is_some()
}

/// The name for people of a sound file, and FFmpeg's demuxers.
fn audio(mime: &str) -> Option<(&'static str, &'static str)> {
    Some(match mime {
        "audio/mpeg" => ("MP3", "mp3"),
        "audio/m4a" => ("M4A", "mov"),
        "audio/opus" | "audio/ogg" => ("Ogg", "ogg"),
        "audio/x-flac" => ("FLAC", "flac"),
        "audio/x-wav" => ("WAV", "wav"),
        "audio/aac" => ("AAC", "aac"),
        "audio/x-aiff" => ("AIFF", "aiff"),
        _ => return None,
    })
}

/// The name for people and FFmpeg's demuxers of a sound or a video.
pub(super) fn container(mime: &str) -> Option<(&'static str, &'static str)> {
    match format(mime) {
        Some(Format::Video(name, demuxers)) => Some((name, demuxers)),
        _ => audio(mime),
    }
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

fn stopped(kind: ErrorKind, package: &'static str) -> Error {
    match kind {
        ErrorKind::NotFound => Error::Missing(package),
        ErrorKind::InvalidData | ErrorKind::FileTooLarge => Error::Failed,
        _ => Error::Stopped,
    }
}

fn run(file: &File, program: &str, args: &[&str], limit: usize) -> Result<Vec<u8>, Error> {
    let output = preview::run(file, program, args, limit).map_err(|error| {
        let package = match program {
            "magick" => "ImageMagick",
            _ => "Poppler",
        };
        stopped(error.kind(), package)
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
                let pages = String::from_utf8_lossy(&document(file, &[])?)
                    .lines()
                    .rev()
                    .find_map(|line| line.strip_prefix("Pages:")?.trim().parse().ok())
                    .filter(|pages| (1..=*pages).contains(&page))
                    .ok_or(Error::Failed)?;
                (pdf(file, page, SIDE)?, pages)
            }
            Format::Font => (font(file, SAMPLE)?, 1),
            Format::Video(..) => return Err(Error::Failed),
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
        Format::Video(_, demuxers) => first_frame(file, demuxers, side)?.1,
    };
    image::small(&png, side).map_err(|_| Error::Failed)
}

/// The properties of a PDF file, one on each line.
pub(super) fn document(file: &File, options: &[&str]) -> Result<Vec<u8>, Error> {
    run(file, "pdfinfo", &[options, &[INPUT]].concat(), 256 * 1024)
}

/// Try each FFmpeg until one can read the file.
fn ffmpeg<T>(attempt: impl Fn(&Path) -> Result<T, Error>) -> Result<(PathBuf, T), Error> {
    let mut last = Error::Missing(FFMPEG);
    for program in programs() {
        match attempt(&program) {
            Ok(result) => return Ok((program, result)),
            Err(Error::Stopped) => return Err(Error::Stopped),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// What FFmpeg tells about a sound or a video before it asks what to do with it.
pub(super) fn probe(file: &File, mime: &str) -> Result<String, Error> {
    let (_, demuxers) = container(mime).ok_or(Error::Failed)?;
    let mut args = vec!["-nostdin", "-hide_banner", "-threads", "1"];
    args.extend(video::input(demuxers));
    let (_, report) = ffmpeg(|program| {
        let report = preview::report(file, program, &args, 1024 * 1024);
        let report = report.map_err(|error| stopped(error.kind(), FFMPEG))?;
        let report = String::from_utf8_lossy(&report).into_owned();
        report
            .contains("Input #0")
            .then_some(report)
            .ok_or(Error::Failed)
    })?;
    Ok(report)
}

/// A video with its first picture, or nothing for other files.
pub(super) fn video(file: &File, mime: &str) -> Option<Result<(Video, Picture), String>> {
    let Format::Video(format, demuxers) = format(mime)? else {
        return None;
    };
    let open = || {
        let (program, frame) = first_frame(file, demuxers, SIDE)?;
        let picture = from_bytes(&frame);
        let first = picture.size().ok_or(Error::Failed)?;
        let first = (first.width as u32, first.height as u32);
        let facts = facts::sound_or_video(&probe(file, mime)?).unwrap_or_default();
        let video = Video {
            file: file.try_clone().map_err(|_| Error::Stopped)?,
            program,
            demuxers,
            format,
            size: facts.shown_size().unwrap_or(first),
            rate: facts.frame_rate,
            length: facts.duration,
            sound: facts.sound,
        };
        Ok((video, picture))
    };
    Some(open().map_err(|error: Error| error.message()))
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

/// With the FFmpeg that could read it.
fn first_frame(file: &File, demuxers: &str, side: u32) -> Result<(PathBuf, Vec<u8>), Error> {
    // The pixels of some videos are not square.
    let fit = format!(r"min(1\,min({side}/(iw*sar)\,{side}/ih))");
    let scale =
        format!(r"scale=max(1\,trunc(iw*sar*{fit})):max(1\,trunc(ih*{fit})):flags=bilinear");
    let mut args = vec!["-nostdin", "-loglevel", "error", "-threads", "1"];
    args.extend(["-filter_threads", "1"]);
    args.extend(video::input(demuxers));
    args.extend(["-map", "0:V:0", "-frames:v", "1", "-vf", &scale]);
    args.extend(["-c:v", "bmp", "-f", "rawvideo", "pipe:1"]);
    ffmpeg(|program| {
        let frame = preview::run(file, program, &args, MAX_FRAME);
        let frame = frame.map_err(|error| stopped(error.kind(), FFMPEG))?;
        if frame.is_empty() {
            return Err(Error::Failed);
        }
        Ok(frame)
    })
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
        let Some(Format::Video(_, demuxers)) = format(mime) else {
            panic!("Unexpected video type {mime}");
        };
        let (_, frame) = first_frame(&File::open(&path).unwrap(), demuxers, SIDE).unwrap();
        let pixels = ::image::load_from_memory(&frame).unwrap().to_rgb8();
        assert_eq!(pixels.dimensions(), (32, 24));
        assert!(
            pixels
                .pixels()
                .all(|p| p[0] > 245 && p[1] < 10 && p[2] < 10)
        );
        // Even a playlist disguised as the selected movie cannot load it.
        let list = dir.path().join("list.mp4");
        fs::write(&list, "ffconcat version 1.0\nfile movie.mp4\n").unwrap();
        assert!(video(&File::open(list).unwrap(), mime).unwrap().is_err());
    }
}
