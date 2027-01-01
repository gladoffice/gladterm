//! Static previews rendered from the file opened by the project browser.
use super::{
    facts,
    image::{
        self, Picture, from_bytes,
        heif::{self, Photo},
    },
    inspection::Inspection,
};
use crate::{
    i18n::{msg, tr},
    platform::{files, preview, video::programs},
    sound::{self, player::Sound},
    specimen,
    video::{self, Video},
};
use ::image::RgbaImage;
use std::{
    fs::File,
    io::{ErrorKind, Write as _},
    path::{Path, PathBuf},
    time::Duration,
};

const INPUT: &str = preview::STDIN;
const MAX_PNG: usize = 16 * 1024 * 1024;
/// Three bytes for each pixel of the largest frame, and a header.
const MAX_FRAME: usize = 3 * SIDE as usize * SIDE as usize + 4096;
const FFMPEG: &str = "FFmpeg";
/// The longest side of a page or frame in the Editor.
const SIDE: u32 = 1536;
/// A Live Photo has about three seconds.
const LIVE: Duration = Duration::from_secs(10);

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
        | "ico" | "tif" | "tiff" | "heic" | "heif" | "heics" | "heifs" | "hif" | "avif" => {
            Kind::Picture
        }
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
    /// HEIC, HEIF or AVIF.
    Photo,
    /// The name for people, and FFmpeg's demuxers.
    Video(&'static str, &'static str),
}

fn format(mime: &str) -> Option<Format> {
    Some(match mime {
        "application/pdf" => Format::Pdf,
        "application/font-sfnt" | "application/font-woff" => Format::Font,
        "image/heif" | "image/avif" => Format::Photo,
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

/// GladTerm itself reads fonts, so no package is missing.
fn unreadable(error: std::io::Error) -> Error {
    match error.kind() {
        ErrorKind::Interrupted | ErrorKind::TimedOut | ErrorKind::OutOfMemory => Error::Stopped,
        _ => Error::Failed,
    }
}

fn run(file: &File, program: &str, args: &[&str], limit: usize) -> Result<Vec<u8>, Error> {
    let output = preview::run(file, program, args, limit)
        .map_err(|error| stopped(error.kind(), "Poppler"))?;
    if output.is_empty() {
        return Err(Error::Failed);
    }
    Ok(output)
}

/// A page or a sample of a font, the number of all, and what Properties says
/// about them in its shortest form.
pub(super) fn render(
    file: &File,
    mime: &str,
    page: usize,
) -> Result<(Picture, usize, Vec<String>), String> {
    let render = || match format(mime).ok_or(Error::Failed)? {
        Format::Pdf => {
            let info = document(file, &[])?;
            let pages = facts::document(&info).pages.map(|pages| pages as usize);
            let pages = pages
                .filter(|pages| (1..=*pages).contains(&page))
                .ok_or(Error::Failed)?;
            let picture = from_bytes(&pdf(file, page, SIDE)?);
            let size = facts::page_size(&String::from_utf8_lossy(&info));
            let size = size.map(|(size, name)| name.unwrap_or(size));
            Ok((picture, pages, size.into_iter().collect()))
        }
        Format::Font => {
            let (font, pixels) = specimen::sheet(file, page).map_err(unreadable)?;
            let glyphs = msg("{} glyphs", &[&font.glyphs]);
            let facts = [facts::line(&font.family), facts::line(&font.style)];
            let facts = facts.into_iter().flatten().chain([glyphs]).collect();
            Ok((Picture::text(pixels), font.faces, facts))
        }
        Format::Photo | Format::Video(..) => Err(Error::Failed),
    };
    render().map_err(|error: Error| error.message())
}

/// The first page or frame, or a sample of a font, to fit a square.
pub(super) fn thumbnail(file: &File, mime: &str, side: u32) -> Result<RgbaImage, Error> {
    let png = match format(mime).ok_or(Error::Failed)? {
        Format::Pdf => pdf(file, 1, side)?,
        Format::Font => return specimen::thumbnail(file, side).map_err(unreadable),
        Format::Photo => return Ok(photo(file, Some(side))?.0),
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

/// A photo in a format that FFmpeg reads, or nothing for other files.
pub(super) fn still(file: &File, mime: &str) -> Option<Result<Picture, String>> {
    let Format::Photo = format(mime)? else {
        return None;
    };
    let photo = photo(file, None);
    let photo = photo.map(|(image, format, size)| Picture::decoded(image, format.into(), size));
    Some(photo.map_err(|error| error.message()))
}

/// The pixels and their format, for people. Nobody knows the size of a sequence.
type Pixels = (RgbaImage, &'static str, Option<(u32, u32)>);

fn photo(file: &File, side: Option<u32>) -> Result<Pixels, Error> {
    let Some(photo) = Photo::read(file, side) else {
        if !heif::is_sequence(file) {
            return Err(Error::Failed);
        }
        let side = side.unwrap_or(SIDE);
        let (_, first) = first_frame(file, "mov", side)?;
        let first = image::small(&first, side).map_err(|_| Error::Failed)?;
        return Ok((first, "HEIF", None));
    };
    let mut stream = tempfile::NamedTempFile::new().map_err(|_| Error::Stopped)?;
    (stream.write_all(&photo.stream)).map_err(|_| Error::Stopped)?;
    let mut args = vec!["-nostdin", "-loglevel", "error", "-threads", "4"];
    args.extend(["-filter_threads", "1", "-f", photo.demuxer]);
    args.extend(video::input(photo.demuxer));
    args.extend(["-frames:v", "1", "-vf", &photo.filters]);
    args.extend(["-f", "rawvideo", "pipe:1"]);
    let limit = photo.width as usize * photo.height as usize * 4;
    let (_, pixels) = frame(stream.as_file(), &args, limit)?;
    let (format, original) = (photo.format, photo.original);
    let pixels = photo.finish(pixels).ok_or(Error::Failed)?;
    Ok((pixels, format, Some(original)))
}

/// A video with its first picture, or a sound that only FFmpeg can decode.
/// Nothing for other files.
pub(super) fn player(file: &File, mime: &str) -> Option<Result<Inspection, String>> {
    let (format, demuxers) = match (mime, format(mime)) {
        ("audio/opus", _) => ("Opus", "ogg"),
        ("audio/m4a", _) => ("M4A", "mov"),
        ("audio/aac", _) => ("AAC", "aac"),
        (_, Some(Format::Video(format, demuxers))) => (format, demuxers),
        _ => return None,
    };
    let open = || {
        let report = probe(file, mime)?;
        let facts = facts::sound_or_video(&report).unwrap_or_default();
        if let Some((rate, channels)) = only_sound(&report) {
            let length = match mime {
                "audio/aac" => sound::player::aac_length(file),
                _ => facts.duration,
            };
            let facts = sound::player::Facts {
                rate,
                channels,
                length,
                title: facts.title,
                artist: facts.artist,
            };
            let sound = Sound::with_ffmpeg(file, format, demuxers, facts);
            return sound.map(Inspection::Sound).ok_or(Error::Failed);
        }
        let (program, frame) = first_frame(file, demuxers, SIDE)?;
        let picture = from_bytes(&frame);
        let first = picture.size().ok_or(Error::Failed)?;
        let first = (first.width as u32, first.height as u32);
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
        Ok(Inspection::Video(video, picture))
    };
    Some(open().map_err(|error: Error| error.message()))
}

/// The names that an iPhone gives the video of a Live Photo.
const MOVING: [&str; 2] = ["MOV", "mov"];

/// Whether another place of this file or folder can give a photo another video.
pub(super) fn pairs(photo: &Path, moved: &Path) -> bool {
    photo.starts_with(moved)
        || (MOVING.iter()).any(|extension| photo.with_extension(extension) == moved)
}

/// The moving part of a Live Photo. An iPhone exports it next to the photo, with
/// the same name. Any long video with this name is something else.
pub(super) fn live(photo: &Path) -> Option<Video> {
    let file = MOVING.iter().find_map(|extension| {
        let file = files::open_no_follow(&photo.with_extension(extension)).ok()?;
        file.metadata().ok()?.is_file().then_some(file)
    })?;
    match player(&file, "video/quicktime")? {
        Ok(Inspection::Video(video, _)) if video.length? <= LIVE => Some(video),
        _ => None,
    }
}

/// The rate and channels of the first sound in what FFmpeg says, unless there is
/// a video. A cover is none.
fn only_sound(report: &str) -> Option<(u32, usize)> {
    let streams = report.lines().filter(|line| line.starts_with("  Stream #"));
    let mut sound = None;
    for stream in streams {
        if stream.contains(": Video: ") && !stream.contains("(attached pic)") {
            return None;
        }
        if let Some((_, about)) = stream.split_once(": Audio: ") {
            sound = sound.or(Some(about));
        }
    }
    let mut fields = sound?.split(", ");
    let rate = fields.find_map(|field| field.strip_suffix(" Hz")?.parse().ok())?;
    let channels = match fields.next()? {
        "mono" => 1,
        "stereo" | "downmix" => 2,
        "quad" => 4,
        // "5.1(side)" or "6 channels".
        many => {
            let many = many.split(['(', ' ']).next()?.split('.');
            many.map(|part| part.parse::<usize>().ok())
                .sum::<Option<_>>()?
        }
    };
    Some((rate, channels))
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
    // With transparency, BMP would take a fourth byte for each pixel.
    args.extend(["-pix_fmt", "bgr24", "-c:v", "bmp"]);
    args.extend(["-f", "rawvideo", "pipe:1"]);
    frame(file, &args, MAX_FRAME)
}

/// The output of the first FFmpeg that has one.
fn frame(file: &File, args: &[&str], limit: usize) -> Result<(PathBuf, Vec<u8>), Error> {
    ffmpeg(|program| {
        let frame = preview::run(file, program, args, limit);
        let frame = frame.map_err(|error| stopped(error.kind(), FFMPEG))?;
        if frame.is_empty() {
            return Err(Error::Failed);
        }
        Ok(frame)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    #[test]
    fn a_photo_depends_on_its_own_name_and_the_one_of_its_video() {
        let photo = Path::new("/a/b/IMG_1.JPG");
        for moved in ["/a", "/a/b/IMG_1.JPG", "/a/b/IMG_1.MOV", "/a/b/IMG_1.mov"] {
            assert!(pairs(photo, Path::new(moved)), "{moved}");
        }
        for moved in ["/a/b/IMG_2.MOV", "/a/IMG_1.MOV", "/a/b/IMG_1.mp4"] {
            assert!(!pairs(photo, Path::new(moved)), "{moved}");
        }
    }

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
        // A sequence of pictures from a camera is the same kind of file.
        let sequence = dir.path().join("sequence.heics");
        let mut bytes = fs::read(&path).unwrap();
        bytes[8..12].copy_from_slice(b"hevc");
        fs::write(&sequence, &bytes).unwrap();
        let mime = super::super::inspection::mime(&bytes).unwrap();
        assert_eq!(mime, "image/heif");
        let shown = still(&File::open(&sequence).unwrap(), mime).unwrap();
        let size = shown.unwrap().size().unwrap();
        assert_eq!((size.width, size.height), (32., 24.));
        // Even a playlist disguised as the selected movie cannot load it.
        let list = dir.path().join("list.mp4");
        fs::write(&list, "ffconcat version 1.0\nfile movie.mp4\n").unwrap();
        let list = File::open(list).unwrap();
        assert!(player(&list, "video/mp4").unwrap().is_err());
    }

    #[test]
    fn a_square_video_with_transparency_fits_the_limit_of_a_frame() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("square.mov");
        let source = format!("color=red@0.5:s={SIDE}x{SIDE}:r=1:d=1,format=argb");
        let status = Command::new("ffmpeg")
            .args(["-loglevel", "error", "-f", "lavfi", "-i", &source])
            .args(["-c:v", "qtrle"])
            .arg(&path)
            .status();
        if matches!(&status, Err(e) if e.kind() == ErrorKind::NotFound) {
            return;
        }
        assert!(status.unwrap().success());
        let (_, frame) = first_frame(&File::open(&path).unwrap(), "mov", SIDE).unwrap();
        let frame = ::image::load_from_memory(&frame).unwrap();
        assert_eq!((frame.width(), frame.height()), (SIDE, SIDE));
    }

    #[test]
    fn a_short_video_with_the_name_of_a_photo_belongs_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let photo = dir.path().join("IMG_1.HEIC");
        let movie = dir.path().join("IMG_1.MOV");
        assert!(live(&photo).is_none());
        for (length, found) in [("3", true), ("12", false)] {
            let made = Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-f", "lavfi"])
                .args(["-i", "color=red:s=32x24:r=5", "-t", length])
                .args(["-c:v", "mpeg4"])
                .arg(&movie)
                .status();
            if !made.is_ok_and(|made| made.success()) {
                return;
            }
            assert_eq!(live(&photo).is_some(), found, "{length} s");
        }
        fs::write(&movie, "text").unwrap();
        assert!(live(&photo).is_none());
    }

    #[test]
    fn a_file_with_only_a_sound_is_no_video() {
        let dir = tempfile::tempdir().unwrap();
        let make = |name: &str, more: &str| {
            let path = dir.path().join(name);
            let made = Command::new("ffmpeg")
                .args(["-loglevel", "error", "-f", "lavfi", "-i", "sine=d=3"])
                .args(["-f", "lavfi", "-i", "color=red:s=32x24:r=1:d=3"])
                .args(["-metadata", "title=Night", "-metadata", "artist=Ada"])
                .args(more.split(' ').map(|arg| arg.replace('~', " ")))
                .arg(&path)
                .status();
            made.is_ok_and(|made| made.success()).then_some(path)
        };
        let open = |path: &Path| {
            let mime = super::super::inspection::mime(&fs::read(path).unwrap()).unwrap();
            player(&File::open(path).unwrap(), mime).unwrap().unwrap()
        };
        if make("a.wav", "-map 0").is_none() {
            return;
        }
        let cover = "-map 0 -map 1 -ac 2 -c:a aac -c:v png -disposition:v attached_pic";
        for (name, format, channels, more) in [
            ("cover.m4a", "M4A", 2, cover),
            ("book.m4b", "M4A", 1, "-map 0 -c:a aac -f ipod -brand M4B~"),
            ("sound.mp4", "MP4", 1, "-map 0 -c:a aac"),
            ("raw.aac", "AAC", 1, "-map 0 -c:a aac"),
            ("a.opus", "Opus", 6, "-map 0 -ac 6 -c:a libopus"),
        ] {
            let Some(path) = make(name, more) else {
                // Some builds of FFmpeg lack this encoder.
                assert_eq!(name, "a.opus");
                continue;
            };
            let Inspection::Sound(sound) = open(&path) else {
                panic!("{name} is no sound");
            };
            let facts = sound.facts;
            assert_eq!((sound.format, facts.channels), (format, channels), "{name}");
            let rate = if name == "a.opus" { 48_000 } else { 44_100 };
            assert_eq!(facts.rate, rate, "{name}");
            let length = facts.length.unwrap().as_secs_f64();
            assert!((2.9..3.2).contains(&length), "{name}: {length}");
            // Raw AAC has no tags.
            let tags = (name != "raw.aac").then_some(("Night", "Ada"));
            assert_eq!(facts.title.as_deref().zip(facts.artist.as_deref()), tags);
        }
        let movie = make("movie.mp4", "-map 0 -map 1 -c:a aac -c:v mpeg4").unwrap();
        assert!(matches!(open(&movie), Inspection::Video(..)));
        for mime in ["audio/m4a", "audio/opus", "audio/aac"] {
            let text = File::open("Cargo.toml").unwrap();
            assert!(player(&text, mime).unwrap().is_err(), "{mime}");
        }
    }

    #[test]
    fn ffmpeg_tells_the_rate_and_channels_of_a_sound() {
        let sound = |about: &str| only_sound(&format!("  Stream #0:0[0x1](und): {about}\n"));
        for (layout, channels) in [
            ("mono", 1),
            ("stereo", 2),
            ("5.1(side)", 6),
            ("7.1", 8),
            ("3 channels", 3),
        ] {
            let about = format!("Audio: aac (LC) (mp4a / 0x61), 48000 Hz, {layout}, fltp, 9 kb/s");
            assert_eq!(sound(&about), Some((48_000, channels)));
        }
        assert_eq!(sound("Audio: aac, 0 channels"), None);
        assert_eq!(sound("Video: png, none, 90k tbn (attached pic)"), None);
        // The small FFmpeg does not know the size of this one.
        let video = "Audio: mp2, 48000 Hz, mono\n  Stream #0:1: Video: mpeg2video, none, 90k tbn";
        assert_eq!(sound(video), None);
    }
}
