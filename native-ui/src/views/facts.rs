//! Facts from the contents of files, for the optional columns of a file list.
use super::{
    data::Encoding,
    image, inspection,
    loader::{self, Key, State},
    media::{self, Kind},
};
use crate::platform::files;
use gpui::{App, Context, Task};
use jiff::civil::DateTime;
use std::{
    fs::File,
    io::{Read, Seek},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};
use unicode_segmentation::UnicodeSegmentation;

/// Count the lines and words of files up to this size.
pub(super) const MAX_TEXT: u64 = 4 * 1024 * 1024;

/// Facts that are read together. A column asks only for its own group.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Group {
    /// The size of a picture and when a photo was taken.
    Picture,
    /// The properties of a sound or a video, from FFmpeg.
    Media,
    /// The properties of a PDF file, from pdfinfo.
    Document,
    /// Lines and words.
    Text,
    /// Tags and the address of a download. They change without the contents,
    /// so pass the change time of the file instead of its modification time.
    Attributes,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Facts {
    pub(super) width: Option<u32>,
    pub(super) height: Option<u32>,
    /// On the clock of the camera.
    pub(super) photographed: Option<DateTime>,
    pub(super) duration: Option<Duration>,
    /// Bits per second.
    pub(super) bitrate: Option<u64>,
    pub(super) frame_rate: Option<f64>,
    pub(super) aspect_ratio: Option<(u32, u32)>,
    /// A video with a sound track, or a sound.
    pub(super) sound: bool,
    pub(super) title: Option<String>,
    pub(super) artist: Option<String>,
    pub(super) album: Option<String>,
    pub(super) genre: Option<String>,
    pub(super) track: Option<u32>,
    pub(super) year: Option<u16>,
    pub(super) author: Option<String>,
    pub(super) pages: Option<u32>,
    pub(super) lines: Option<usize>,
    pub(super) words: Option<usize>,
    pub(super) tags: Vec<String>,
    pub(super) downloaded_from: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Orientation {
    Landscape,
    Portrait,
    Square,
}

impl Facts {
    /// The size of a video on a screen with square pixels.
    pub(super) fn shown_size(&self) -> Option<(u32, u32)> {
        let (width, height) = (self.width?, self.height?);
        let (a, b) = self.aspect_ratio.or_else(|| reduced(width, height))?;
        let wide = (f64::from(height) * f64::from(a) / f64::from(b)).round();
        Some((wide.clamp(1., 32_768.) as u32, height))
    }

    /// One group of facts for a visible file. The view is drawn again when they
    /// are ready.
    pub(super) fn get<V: 'static>(
        path: &Path,
        modified: SystemTime,
        group: Group,
        cx: &mut Context<V>,
    ) -> State<Self> {
        loader::get(Request::new(path.to_owned(), modified, group), cx)
    }

    /// One group of facts for all files of a folder, in the same order. Visible
    /// files come first. Dropping the task cancels it.
    pub(super) fn all(
        files: Vec<(PathBuf, SystemTime)>,
        group: Group,
        cx: &mut App,
    ) -> Task<Vec<Option<Arc<Self>>>> {
        let requests = files
            .into_iter()
            .map(|(path, modified)| Request::new(path, modified, group))
            .collect();
        loader::all(requests, cx)
    }

    /// Call this when a view stops showing these columns but stays open.
    pub(super) fn close<V: 'static>(cx: &mut Context<V>) {
        loader::close::<Request>(cx.entity_id(), cx);
    }

    pub(super) fn orientation(&self) -> Option<Orientation> {
        Some(match self.width?.cmp(&self.height?) {
            std::cmp::Ordering::Greater => Orientation::Landscape,
            std::cmp::Ordering::Less => Orientation::Portrait,
            std::cmp::Ordering::Equal => Orientation::Square,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Request {
    path: PathBuf,
    modified: SystemTime,
    group: Group,
}

impl Request {
    fn new(path: PathBuf, modified: SystemTime, group: Group) -> Self {
        Self {
            path,
            modified,
            group,
        }
    }
}

impl Key for Request {
    type Item = Facts;
    /// About 10,000 files.
    const LIMIT: usize = 8 * 1024 * 1024;

    fn possible(&self) -> bool {
        use Kind::{Audio, Drawing, Pdf, Picture, Unknown, Video};
        let kind = media::kind(&self.path);
        match self.group {
            Group::Picture => matches!(kind, Some(Picture | Drawing | Unknown)),
            Group::Media => matches!(kind, Some(Audio | Video | Unknown)),
            Group::Document => matches!(kind, Some(Pdf | Unknown)),
            Group::Text => matches!(kind, None | Some(Drawing | Unknown)),
            Group::Attributes => true,
        }
    }

    fn changed(&self) -> Option<SystemTime> {
        (self.group != Group::Attributes).then_some(self.modified)
    }

    fn load(&self) -> Option<Facts> {
        let facts = read(&self.path, self.group)?;
        (facts != Facts::default()).then_some(facts)
    }

    fn bytes(facts: &Facts) -> usize {
        let texts = [
            &facts.title,
            &facts.artist,
            &facts.album,
            &facts.genre,
            &facts.author,
            &facts.downloaded_from,
        ];
        let tags = facts.tags.iter().map(|tag| tag.len() + 24).sum::<usize>();
        size_of::<Facts>() + tags + texts.into_iter().flatten().map(String::len).sum::<usize>()
    }
}

pub(super) fn read(path: &Path, group: Group) -> Option<Facts> {
    if group == Group::Attributes {
        return Some(attributes(path));
    }
    if files::slow(path) {
        return None;
    }
    let file = files::open_no_follow(path).ok()?;
    let info = file.metadata().ok().filter(|info| info.is_file())?;
    match group {
        Group::Picture => picture(&file),
        Group::Media => {
            let mime = inspection::mime(&start(&file)?)?;
            sound_or_video(&media::probe(&file, mime).ok()?)
        }
        Group::Document => {
            (inspection::mime(&start(&file)?)? == "application/pdf").then_some(())?;
            Some(document(&media::document(&file, &[]).ok()?))
        }
        Group::Text => (info.len() <= MAX_TEXT).then(|| Some(counted(&text(&file)?.1)))?,
        Group::Attributes => None,
    }
}

pub(super) fn start(file: &File) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    file.take(8192).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn picture(mut file: &File) -> Option<Facts> {
    if let Some(header) = image::header(file, false) {
        return Some(Facts {
            width: Some(header.width),
            height: Some(header.height),
            photographed: header.exif.as_deref().and_then(image::photographed),
            ..Facts::default()
        });
    }
    file.rewind().ok()?;
    let mut bytes = Vec::new();
    file.take(image::SVG_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    let (width, height) = image::svg_size(&bytes)?;
    Some(Facts {
        width: Some(width),
        height: Some(height),
        ..Facts::default()
    })
}

/// Keep a text from an unknown file on one line of a reasonable length.
pub(super) fn line(text: &str) -> Option<String> {
    // Marks for the direction of writing could make it look like another text.
    let hidden =
        |c: char| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let text: String = text
        .trim()
        .chars()
        .map(|c| if hidden(c) { ' ' } else { c })
        .take(512)
        .collect();
    (!text.is_empty()).then_some(text)
}

fn ratio(text: &str, separator: char) -> Option<(u32, u32)> {
    let (a, b) = text.split_once(separator)?;
    let (a, b) = (a.parse().ok()?, b.parse().ok()?);
    (a > 0 && b > 0).then_some((a, b))
}

fn reduced(width: u32, height: u32) -> Option<(u32, u32)> {
    let (mut a, mut b) = (width, height);
    while b > 0 {
        (a, b) = (b, a % b);
    }
    (width > 0 && height > 0).then(|| (width / a, height / a))
}

/// The parts of what FFmpeg says about its input that have tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    File,
    // Ogg keeps the tags in the stream.
    Sound,
    Video,
    /// A cover, a chapter or subtitles.
    Other,
}

/// `  Stream #0:0[0x1](und): Video: h264 (High), yuv420p, 320x180 [SAR 1:1 DAR
/// 16:9], 25 fps`. Everything about a stream has a larger indent.
pub(super) fn sound_or_video(report: &str) -> Option<Facts> {
    let (_, report) = report.split_once("Input #0, ")?;
    let mut facts = Facts::default();
    let mut part = Part::File;
    let mut tags: Vec<(Part, String, String)> = Vec::new();
    let mut turned = false;
    for text in report.lines().skip(1) {
        let content = text.trim_start();
        let indent = text.len() - content.len();
        if indent == 2 {
            if let Some(times) = content.strip_prefix("Duration: ") {
                let mut fields = times.split(", ");
                facts.duration = fields.next().and_then(clock_time);
                facts.bitrate = fields
                    .find_map(|field| field.strip_prefix("bitrate: ")?.strip_suffix(" kb/s"))
                    .and_then(|rate| rate.parse::<u64>().ok()?.checked_mul(1000))
                    .filter(|rate| *rate > 0);
            } else if content.starts_with("Stream #") {
                part = Part::Other;
                if content.contains(": Audio: ") {
                    facts.sound = true;
                    part = Part::Sound;
                } else if let Some((_, about)) = content.split_once(": Video: ")
                    && !about.contains("(attached pic)")
                    && facts.width.is_none()
                {
                    part = Part::Video;
                    picture_facts(about, &mut facts);
                }
            } else if content != "Metadata:" {
                part = Part::Other;
            }
        } else if indent == 0 {
            // FFmpeg asks for an output.
            break;
        } else if let Some(angle) = content.strip_prefix("displaymatrix: rotation of ") {
            let angle = angle.split(' ').next().and_then(|angle| angle.parse().ok());
            let angle: f64 = angle.unwrap_or(0.);
            turned |= part == Part::Video && (angle.abs() % 180. - 90.).abs() < 1.;
        } else if let Some((name, value)) = content.split_once(": ") {
            let name = name.trim_end();
            if !name.is_empty() {
                tags.push((part, name.to_ascii_lowercase(), value.into()));
            } else if let Some((.., last)) = tags.last_mut() {
                last.push(' ');
                last.push_str(value);
            }
        }
    }
    if turned {
        (facts.width, facts.height) = (facts.height, facts.width);
        facts.aspect_ratio = facts.aspect_ratio.map(|(a, b)| (b, a));
    }
    tags.retain(|(part, ..)| *part != Part::Other);
    tags.sort_by_key(|(part, ..)| *part);
    let tag = |names: &[&str]| {
        let mut tags = tags.iter();
        tags.find(|(_, name, _)| names.contains(&name.as_str()))
            .and_then(|(.., value)| line(value))
    };
    facts.title = tag(&["title"]);
    facts.artist = tag(&["artist"]);
    facts.album = tag(&["album"]);
    facts.genre = tag(&["genre"]);
    // Often "3/12".
    facts.track = tag(&["track", "tracknumber"])
        .and_then(|track| track.split('/').next()?.trim().parse().ok());
    facts.year = tag(&["date", "year"]).and_then(|date| date.get(..4)?.parse().ok());
    Some(facts)
}

/// `00:01:02.50`, or `N/A` if the file does not say it.
fn clock_time(text: &str) -> Option<Duration> {
    let mut parts = text.split(':');
    let mut seconds = parts.next()?.parse::<u32>().map(f64::from).ok()? * 3600.;
    seconds += f64::from(parts.next()?.parse::<u32>().ok()?) * 60.;
    seconds += parts.next()?.parse::<f64>().ok()?;
    let duration = Duration::try_from_secs_f64(seconds).ok()?;
    (!duration.is_zero()).then_some(duration)
}

fn picture_facts(about: &str, facts: &mut Facts) {
    for field in about.split(", ") {
        let size = field.split(' ').next().unwrap_or_default();
        if facts.width.is_none()
            && let Some((width, height)) = ratio(size, 'x')
        {
            (facts.width, facts.height) = (Some(width), Some(height));
            facts.aspect_ratio = reduced(width, height);
        }
        if let Some(rate) = field.strip_suffix(" fps") {
            facts.frame_rate = rate.parse().ok().filter(|rate| *rate > 0.);
        }
        // The file can correct what the stream says, and comes last.
        if let Some((_, shape)) = field.split_once("DAR ")
            && let Some(shape) = ratio(shape.trim_end_matches(']'), ':')
        {
            facts.aspect_ratio = Some(shape);
        }
    }
}

pub(super) fn document(info: &[u8]) -> Facts {
    let info = String::from_utf8_lossy(info);
    let field = |name| info.lines().find_map(|line| line.strip_prefix(name));
    Facts {
        title: field("Title:").and_then(line),
        author: field("Author:").and_then(line),
        // A title with several lines cannot pass for the number that follows.
        pages: info
            .lines()
            .rev()
            .find_map(|line| line.strip_prefix("Pages:"))
            .and_then(|pages| pages.trim().parse().ok()),
        ..Facts::default()
    }
}

/// The size and the name of the first page in what pdfinfo says. "595.276 x
/// 841.89 pts (A4) (rotated 0 degrees)" is 210 × 297 mm and A4. The angle stands
/// in another line, and a quarter turn swaps the sides.
pub(super) fn page_size(info: &str) -> Option<(String, Option<String>)> {
    // These come after the title, which can have several lines.
    let last = |name| info.lines().rev().find_map(|line| line.strip_prefix(name));
    let (size, name) = last("Page size:")?.split_once(" pts")?;
    let (mut width, mut height) = size.trim().split_once(" x ")?;
    if last("Page rot:").is_some_and(|angle| matches!(angle.trim(), "90" | "270")) {
        (width, height) = (height, width);
    }
    let side = |points: &str| {
        let side = points.trim().parse::<f64>().ok()? * 25.4 / 72.;
        (0.5..1e6).contains(&side).then(|| format!("{side:.0}"))
    };
    let size = format!("{} × {} mm", side(width)?, side(height)?);
    let name = name
        .trim()
        .strip_prefix('(')
        .and_then(|name| name.split(')').next())
        .filter(|name| !name.starts_with("rotated"))
        .and_then(line)
        .map(|name| {
            let mut letters = name.chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            first.chain(letters).collect()
        });
    Some((size, name))
}

/// The text of a file from its start, up to the size limit.
pub(super) fn text(mut file: &File) -> Option<(Encoding, String)> {
    file.rewind().ok()?;
    // Decide by the start whether to read the rest of a binary file.
    let mut bytes = start(file)?;
    Encoding::detect(&bytes, bytes.len() == 8192)?;
    file.take(MAX_TEXT).read_to_end(&mut bytes).ok()?;
    Encoding::detect(&bytes, false)
}

pub(super) fn counted(text: &str) -> Facts {
    Facts {
        lines: Some(text.lines().count()),
        // Every Chinese or Japanese character without a kana word counts.
        words: Some(text.unicode_words().count()),
        ..Facts::default()
    }
}

fn attributes(path: &Path) -> Facts {
    let (tags, address) = files::labels(path);
    Facts {
        tags: tags.iter().filter_map(|tag| line(tag)).collect(),
        downloaded_from: address.as_deref().and_then(line),
        ..Facts::default()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use ::image::{ImageEncoder, RgbImage, codecs::jpeg::JpegEncoder};
    use std::{fs, process::Command};

    /// One page that is twice as wide as high. Poppler repairs the missing index.
    pub(in crate::views) const PDF: &str = "%PDF-1.4
1 0 obj <</Type/Catalog/Pages 2 0 R>> endobj
2 0 obj <</Type/Pages/Kids[3 0 R]/Count 1>> endobj
3 0 obj <</Type/Page/Parent 2 0 R/MediaBox[0 0 400 200]>> endobj
4 0 obj <</Title(A plan)/Author(Ada)>> endobj
trailer <</Root 1 0 R/Info 4 0 R/Size 5>>
";

    fn installed(tool: &str) -> bool {
        Command::new(tool).arg("-version").output().is_ok()
    }

    #[test]
    fn a_photo_has_the_size_and_time_of_its_header() {
        // Held upright. The second directory has the time.
        let mut exif = b"MM\0\x2a\0\0\0\x08\0\x02".to_vec();
        exif.extend(b"\x01\x12\0\x03\0\0\0\x01\0\x08\0\0");
        exif.extend(b"\x87\x69\0\x04\0\0\0\x01\0\0\0\x26\0\0\0\0");
        exif.extend(b"\0\x01\x90\x03\0\x02\0\0\0\x14\0\0\0\x38\0\0\0\0");
        exif.extend(b"2025:07:09 18:30:05\0");
        let mut bytes = Vec::new();
        let mut encoder = JpegEncoder::new(&mut bytes);
        encoder.set_exif_metadata(exif.clone()).unwrap();
        encoder.encode_image(&RgbImage::new(64, 32)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.jpg");
        // The rest of the photo is not needed.
        let header = bytes.windows(2).position(|b| b == b"\xff\xda").unwrap();
        fs::write(&path, &bytes[..header + 16]).unwrap();
        let facts = read(&path, Group::Picture).unwrap();
        assert_eq!((facts.width, facts.height), (Some(32), Some(64)));
        assert_eq!(facts.orientation(), Some(Orientation::Portrait));
        let taken = jiff::civil::date(2025, 7, 9).at(18, 30, 5, 0);
        assert_eq!(facts.photographed, Some(taken));
        for length in 0..exif.len() {
            assert_eq!(
                image::photographed(&exif[..length]).is_some(),
                length + 1 == exif.len()
            );
        }

        let path = dir.path().join("drawing.svg");
        fs::write(
            &path,
            r#"<svg width="30" height="30" xmlns="http://www.w3.org/2000/svg"/>"#,
        )
        .unwrap();
        let facts = read(&path, Group::Picture).unwrap();
        assert_eq!(facts.orientation(), Some(Orientation::Square));
        fs::write(&path, "<svg").unwrap();
        assert_eq!(read(&path, Group::Picture), None);
    }

    #[test]
    fn a_song_and_a_video_have_their_tags_and_streams() {
        if !installed("ffmpeg") {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let make = |name: &str, args: &[&str]| {
            let path = dir.path().join(name);
            let status = Command::new("ffmpeg")
                .args(["-loglevel", "error", "-f", "lavfi", "-i"])
                .args(args)
                .arg(&path)
                .status()
                .unwrap();
            assert!(status.success());
            path
        };
        let tags = [
            "title=Night",
            "artist=Ada",
            "album=Sky",
            "genre=Jazz",
            "track=3/12",
            "date=2019-05-01",
        ];
        let mut args = vec!["sine=d=2"];
        for tag in &tags {
            args.extend(["-metadata", tag]);
        }
        for name in ["song.flac", "song.ogg", "song.wav"] {
            // FFmpeg may lack the Vorbis encoder, but FLAC fits in Ogg as well.
            let mut args = args.clone();
            if name.ends_with("ogg") {
                args.extend(["-c:a", "flac"]);
            }
            let facts = read(&make(name, &args), Group::Media).unwrap();
            assert_eq!(facts.title.as_deref(), Some("Night"), "{name}");
            assert_eq!(facts.artist.as_deref(), Some("Ada"));
            assert_eq!(facts.album.as_deref(), Some("Sky"));
            assert_eq!(facts.genre.as_deref(), Some("Jazz"));
            assert_eq!((facts.track, facts.year), (Some(3), Some(2019)));
            assert_eq!(facts.duration.unwrap().as_secs(), 2);
            assert!(facts.bitrate.is_some() && facts.width.is_none());
        }

        let movie = make(
            "movie.mp4",
            &["color=red:s=320x180:r=25:d=2", "-c:v", "mpeg4"],
        );
        let facts = read(&movie, Group::Media).unwrap();
        assert_eq!((facts.width, facts.height), (Some(320), Some(180)));
        assert_eq!(facts.aspect_ratio, Some((16, 9)));
        assert_eq!(facts.frame_rate, Some(25.));
        assert_eq!(facts.duration, Some(Duration::from_secs(2)));

        // A playlist cannot pass on facts of another file.
        let list = dir.path().join("list.mp4");
        fs::write(&list, "ffconcat version 1.0\nfile movie.mp4\n").unwrap();
        assert_eq!(read(&list, Group::Media), None);
        assert!(media::probe(&File::open(&list).unwrap(), "video/mp4").is_err());
    }

    #[test]
    fn a_turned_video_with_a_cover_reports_the_visible_size() {
        let facts = sound_or_video(
            "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'fd:':
  Metadata:
    title           : two
                    : lines
  Duration: N/A, start: 0.000000, bitrate: N/A
  Chapters:
    Chapter #0:0: start 0.000000, end 1.000000
      Metadata:
        artist          : Nobody
  Stream #0:0[0x3]: Video: mjpeg, yuvj420p, 9x9, 90k tbr, 90k tbn (attached pic)
    Metadata:
      genre           : Cover
  Stream #0:1[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709), 1920x1080 [SAR 1:1 DAR 16:9], 9 kb/s, 29.97 fps, 30 tbr, 15360 tbn (default)
    Side data:
      displaymatrix: rotation of -90.00 degrees
  Stream #0:2[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, stereo, fltp, 2 kb/s
    Metadata:
      ALBUM           : Sky: blue
At least one output file must be specified
",
        )
        .unwrap();
        assert_eq!((facts.width, facts.height), (Some(1080), Some(1920)));
        assert_eq!(facts.aspect_ratio, Some((9, 16)));
        assert_eq!(facts.shown_size(), Some((1080, 1920)));
        assert_eq!(facts.frame_rate, Some(29.97));
        assert_eq!((facts.duration, facts.bitrate), (None, None));
        assert_eq!(facts.title.as_deref(), Some("two lines"));
        assert_eq!(facts.album.as_deref(), Some("Sky: blue"));
        assert_eq!((facts.artist, facts.genre), (None, None));
        assert!(facts.sound);
        assert_eq!(sound_or_video("fd:: Invalid data found"), None);
    }

    #[test]
    fn strange_numbers_of_a_video_are_unknown_or_limited() {
        let video = |stream: &str, times: &str| {
            let report = format!(
                "Input #0, avi, from 'fd:':\n  Duration: {times}\n  Stream #0:0: Video: {stream}\n"
            );
            sound_or_video(&report).unwrap()
        };
        let facts = video(
            "mpeg4, yuv420p, 720x576 [SAR 16:15 DAR 4:3], SAR 64:45 DAR 16:9, 25 fps",
            "100:00:02.50, start: 0.000000, bitrate: 10 kb/s",
        );
        assert_eq!(facts.shown_size(), Some((1024, 576)));
        assert_eq!(facts.duration, Some(Duration::from_millis(360_002_500)));
        assert_eq!(facts.bitrate, Some(10_000));
        assert!(!facts.sound);
        let facts = video("mpeg4, none, 0x0, 1k fps", "00:00:00.00, bitrate: 0 kb/s");
        assert_eq!(facts, Facts::default());
        let facts = video("h264, 64x4096 [SAR 9999:1 DAR 9999:64]", "-9:00:00.00");
        assert_eq!(facts.shown_size(), Some((32_768, 4096)));
        assert_eq!(facts.duration, None);
    }

    #[test]
    fn a_document_has_a_title_an_author_and_pages() {
        if !installed("pdfinfo") {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plan.pdf");
        fs::write(&path, PDF).unwrap();
        let facts = read(&path, Group::Document).unwrap();
        assert_eq!(facts.title.as_deref(), Some("A plan"));
        assert_eq!(facts.author.as_deref(), Some("Ada"));
        assert_eq!(facts.pages, Some(1));
    }

    #[test]
    fn texts_have_lines_and_words_but_binary_and_large_files_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.txt");
        let count = |bytes: &[u8]| {
            fs::write(&path, bytes).unwrap();
            let facts = read(&path, Group::Text)?;
            Some((facts.lines?, facts.words?))
        };
        assert_eq!(count("one two\nthree 中文\n".as_bytes()), Some((2, 5)));
        assert_eq!(count(b""), Some((0, 0)));
        assert_eq!(count(&b"word \n".repeat(5000)), Some((5000, 5000)));
        assert_eq!(count(b"\x7fELF\0\0\x01\x02\0\0\0"), None);
        assert_eq!(count(&vec![b'a'; MAX_TEXT as usize + 1]), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn tags_and_the_download_address_come_from_attributes() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.zip");
        fs::write(&path, "").unwrap();
        let set = |name, value: &str| {
            rustix::fs::setxattr(
                path.as_os_str().as_bytes(),
                name,
                value.as_bytes(),
                rustix::fs::XattrFlags::empty(),
            )
        };
        let result = set(c"user.xdg.tags", "work, blue sky,,");
        // Not every folder for temporary files supports them.
        if result.is_err_and(|e| e == rustix::io::Errno::OPNOTSUPP) {
            return;
        }
        result.unwrap();
        set(c"user.xdg.origin.url", "https://example.com/file.zip").unwrap();
        let facts = read(&path, Group::Attributes).unwrap();
        assert_eq!(facts.tags, ["work", "blue sky"]);
        assert_eq!(
            facts.downloaded_from.as_deref(),
            Some("https://example.com/file.zip")
        );
    }

    #[test]
    fn a_column_never_starts_the_tool_of_another_one() {
        let possible =
            |name: &str, group| Request::new(name.into(), SystemTime::now(), group).possible();
        for (name, groups) in [
            ("a.mp4", vec![Group::Media, Group::Attributes]),
            ("a.jpg", vec![Group::Picture, Group::Attributes]),
            ("a.pdf", vec![Group::Document, Group::Attributes]),
            ("a.rs", vec![Group::Text, Group::Attributes]),
        ] {
            for group in [
                Group::Picture,
                Group::Media,
                Group::Document,
                Group::Text,
                Group::Attributes,
            ] {
                assert_eq!(
                    possible(name, group),
                    groups.contains(&group),
                    "{name} {group:?}"
                );
            }
        }
    }

    #[test]
    fn a_page_has_a_size_and_often_a_name() {
        for (text, size) in [
            (
                "612 x 792 pts (letter)",
                Some(("216 × 279 mm", Some("Letter"))),
            ),
            (
                "100 x 200 pts (rotated 90 degrees)",
                Some(("35 × 71 mm", None)),
            ),
            (
                "612 x 792 pts (letter)\nPage rot: 90",
                Some(("279 × 216 mm", Some("Letter"))),
            ),
            ("0 x 200 pts", None),
            ("1e300 x inf pts", None),
            ("NaN", None),
        ] {
            let found = page_size(&format!("Page size:  {text}\n"));
            let found = found
                .as_ref()
                .map(|(size, name)| (&**size, name.as_deref()));
            assert_eq!(found, size);
        }
    }
}
