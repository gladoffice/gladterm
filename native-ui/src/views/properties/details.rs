//! What only the dialog tells about the contents of a file. The columns of a
//! list never ask for it. Every file can be damaged or hostile, so sizes have
//! limits and a value that makes no sense is left out.
mod office;
mod program;

use super::{GENERAL, Row};
use crate::{
    i18n::{msg, tr},
    platform::{
        archive::{self, Kind},
        files,
    },
    specimen,
    views::{
        columns::{self, exact_size, fact_text, show_time},
        data::{Encoding, git::status},
        facts::{self, Facts, Group, line},
        image, inspection,
        look::Column,
        media,
    },
};
use std::{fs::File, io::Seek, path::Path};

const MAX_LIST: usize = 16 * 1024 * 1024;

pub(super) struct Rows {
    section: &'static str,
    pub(super) rows: Vec<Row>,
}

impl Rows {
    pub(super) fn new() -> Self {
        Self {
            section: GENERAL,
            rows: Vec::new(),
        }
    }

    pub(super) fn add(&mut self, title: &'static str, text: Option<String>) {
        self.rows.extend(text.map(|text| Row {
            section: self.section,
            title,
            text,
            path: None,
        }));
    }

    fn facts(&mut self, facts: &Facts, columns: &[Column]) {
        for column in columns {
            self.add(column.title(), fact_text(*column, facts));
        }
    }
}

/// Everything that takes longer than the state of the file. The rest of the
/// general rows comes first.
pub(in crate::views) fn read(path: &Path) -> Vec<Row> {
    let mut rows = Rows::new();
    if let Some(facts) = facts::read(path, Group::Attributes) {
        rows.facts(&facts, &[Column::Tags, Column::DownloadedFrom]);
    }
    // This does not touch the file, which could wait for a network.
    if !files::slow(path) {
        contents(path, &mut rows);
    }
    rows.rows
}

fn contents(path: &Path, rows: &mut Rows) -> Option<()> {
    let file = files::open_no_follow(path).ok()?;
    let length = file.metadata().ok().filter(|info| info.is_file())?.len();
    let marks = status::of(path);
    rows.add(Column::Git.title(), marks.as_ref().map(columns::git_text));
    let start = facts::start(&file)?;
    let mime = inspection::mime(&start);
    rows.add("MIME type", mime.map(str::to_owned));
    if let Some(header) = image::header(&file, true) {
        picture(&file, &header, rows);
        return Some(());
    }
    if mime.is_some_and(|mime| office::possible(path, mime)) && office::read(&file, rows).is_some()
        || program::read(&file, &start, rows).is_some()
    {
        return Some(());
    }
    match mime {
        Some("application/pdf") => document(&file, rows),
        Some("application/font-sfnt" | "application/font-woff") => font(&file, rows),
        Some(mime) if media::container(mime).is_some() => sound_or_video(&file, mime, rows),
        Some(mime) if Kind::supports(mime) => list(&file, mime, length, rows),
        _ if length > 0 => text(&file, length, rows),
        _ => None,
    }
}

fn picture(file: &File, header: &image::Header, rows: &mut Rows) {
    rows.section = "Image";
    let exif = header.exif.as_deref();
    let facts = Facts {
        width: Some(header.width),
        height: Some(header.height),
        photographed: exif.and_then(image::photographed),
        ..Facts::default()
    };
    rows.facts(&facts, &[Column::Dimensions, Column::Orientation]);
    let pixels = f64::from(header.width) * f64::from(header.height) / 1e6;
    let pixels = (pixels >= 0.1).then(|| format!("{pixels:.1} MP"));
    rows.add("Resolution", pixels);
    if let Some(colors) = image::colors(file) {
        rows.add("Color type", Some(tr(colors.name).into()));
        let depth = msg("{} bits per channel", &[&colors.bits]);
        rows.add("Color depth", Some(depth));
        rows.add("Alpha channel", colors.alpha.then(|| tr("Yes").into()));
    }
    let profile = header.profile.as_deref().and_then(image::profile_name);
    rows.add("Color profile", profile);
    rows.facts(&facts, &[Column::DatePhotographed]);
    for (title, text) in exif.map(image::photo).unwrap_or_default() {
        rows.add(title, Some(text));
    }
}

fn sound_or_video(file: &File, mime: &str, rows: &mut Rows) -> Option<()> {
    rows.section = "Audio and video";
    let (container, _) = media::container(mime)?;
    // Without FFmpeg the start of the file still tells the format.
    let report = media::probe(file, mime).unwrap_or_default();
    let facts = facts::sound_or_video(&report).unwrap_or_default();
    rows.facts(
        &facts,
        &[
            Column::Title,
            Column::Artist,
            Column::Album,
            Column::Genre,
            Column::Track,
            Column::ReleaseYear,
            Column::Duration,
            Column::Dimensions,
            Column::AspectRatio,
            Column::FrameRate,
            Column::Bitrate,
        ],
    );
    rows.add("Container", Some(container.into()));
    streams(&report, rows)
}

/// The first video and the first sound in what FFmpeg says, as described at
/// `facts::sound_or_video`.
fn streams(report: &str, rows: &mut Rows) -> Option<()> {
    let (_, report) = report.split_once("Input #0, ")?;
    // The text of a tag has a larger indent. FFmpeg asks for an output without one.
    let streams = report
        .lines()
        .skip(1)
        .take_while(|text| text.starts_with(' '))
        .filter(|text| text.starts_with("  Stream #"));
    let first = |kind| {
        let mut found = streams.clone().filter_map(|text| text.split_once(kind));
        found.find(|(_, about)| !about.contains("(attached pic)"))
    };
    if let Some((_, video)) = first(": Video: ") {
        rows.add("Video codec", codec(video));
    }
    if let Some((_, sound)) = first(": Audio: ") {
        rows.add("Audio codec", codec(sound));
        let mut fields = sound.split(", ");
        let rate = fields.find_map(|field| field.strip_suffix(" Hz")?.parse::<u32>().ok());
        let rate = rate.filter(|rate| *rate > 0);
        let rate = rate.map(|rate| format!("{} kHz", f64::from(rate) / 1000.));
        // The channels come next. `find_map` stopped at the rate.
        let channels = fields.next().filter(|_| rate.is_some());
        rows.add("Sample rate", rate);
        let channels = channels.and_then(|channels| match channels.trim() {
            "mono" => Some(tr("Mono").to_owned()),
            "stereo" => Some(tr("Stereo").to_owned()),
            other => match other.strip_suffix(" channels") {
                Some(number) => Some(msg("{} channels", &[&number])),
                None => line(other),
            },
        });
        rows.add("Channels", channels);
    }
    rows.add("Subtitles", subtitles(streams));
    Some(())
}

/// The languages, or only the number of the tracks.
fn subtitles<'a>(streams: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut count = 0;
    let mut languages = Vec::new();
    for (stream, _) in streams.filter_map(|text| text.split_once(": Subtitle: ")) {
        count += 1;
        // "  Stream #0:3[0x4](eng)"
        let language = stream
            .rsplit_once('(')
            .and_then(|(_, end)| end.strip_suffix(')'));
        if let Some(language) = language
            && language != "und"
            && !languages.contains(&language)
        {
            languages.push(language);
        }
    }
    if languages.is_empty() {
        return (count > 0).then(|| count.to_string());
    }
    line(&languages.join(", "))
}

/// "h264 (High) (avc1 / 0x31637661), yuv420p" is H264 (High).
fn codec(about: &str) -> Option<String> {
    let mut parts = about.split(", ").next()?.split(" (");
    let name = parts.next()?;
    let mut text = name.to_uppercase();
    // Not the tag in the file or the decoder, which can come before the profile
    // and has a plain name such as "libdav1d".
    let plain = |part: &str| {
        let part = part.trim_end_matches(')');
        part.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
    };
    for part in parts.filter(|part| !part.contains(" / 0x") && !plain(part)) {
        text.push_str(" (");
        text.push_str(part);
    }
    line(&text)
}

fn document(file: &File, rows: &mut Rows) -> Option<()> {
    let info = media::document(file, &["-isodates"]).ok()?;
    rows.section = "Document";
    pdf(&info, rows);
    Some(())
}

fn pdf(info: &[u8], rows: &mut Rows) {
    let facts = facts::document(info);
    let info = String::from_utf8_lossy(info);
    // A title with several lines can imitate another field. Then nobody knows
    // which one is true.
    let text = |name| {
        let mut found = info.lines().filter_map(|line| line.strip_prefix(name));
        found
            .next()
            .filter(|_| found.next().is_none())
            .and_then(line)
    };
    // These come after the title, so the last one is true.
    let last = |name| info.lines().rev().find_map(|line| line.strip_prefix(name));
    let time = |name| {
        let time: jiff::Timestamp = last(name)?.trim().parse().ok()?;
        Some(show_time(time.into()))
    };
    rows.add(Column::Title.title(), text("Title:"));
    rows.add(Column::Author.title(), text("Author:"));
    rows.add("Subject", text("Subject:"));
    rows.add("Keywords", text("Keywords:"));
    rows.add("Created with", text("Creator:"));
    rows.add("PDF producer", text("Producer:"));
    rows.add("Document created", time("CreationDate:"));
    rows.add("Document modified", time("ModDate:"));
    rows.facts(&facts, &[Column::PageCount]);
    let turned = last("Page rot:").is_some_and(|angle| matches!(angle.trim(), "90" | "270"));
    let size = last("Page size:").and_then(|size| page_size(size, turned));
    rows.add("Page size", size);
    rows.add("PDF version", last("PDF version:").and_then(line));
    let encrypted = last("Encrypted:").is_some_and(|text| text.trim().starts_with("yes"));
    rows.add("Encrypted", encrypted.then(|| tr("Yes").into()));
}

/// "595.276 x 841.89 pts (A4) (rotated 0 degrees)" is 210 × 297 mm (A4).
/// The angle stands in another line and `turned` says that it swaps the sides.
fn page_size(text: &str, turned: bool) -> Option<String> {
    let (size, name) = text.split_once(" pts")?;
    let (mut width, mut height) = size.trim().split_once(" x ")?;
    if turned {
        (width, height) = (height, width);
    }
    let side = |points: &str| {
        let side = points.trim().parse::<f64>().ok()? * 25.4 / 72.;
        (0.5..1e6).contains(&side).then(|| format!("{side:.0}"))
    };
    let mut text = format!("{} × {} mm", side(width)?, side(height)?);
    let name = name
        .trim()
        .strip_prefix('(')
        .and_then(|name| name.split(')').next());
    if let Some(name) = name
        .filter(|name| !name.starts_with("rotated"))
        .and_then(line)
    {
        let mut letters = name.chars();
        let first = letters.next()?.to_uppercase();
        text.push_str(&format!(" ({first}{})", letters.as_str()));
    }
    Some(text)
}

fn text(mut file: &File, length: u64, rows: &mut Rows) -> Option<()> {
    if length > facts::MAX_TEXT {
        file.rewind().ok()?;
        let (encoding, _) = Encoding::detect(&facts::start(file)?, true)?;
        rows.section = "Text";
        rows.add("Encoding", Some(encoding.label().into()));
        return Some(());
    }
    let (encoding, text) = facts::text(file)?;
    if image::is_svg(&text)
        && let Some((width, height)) = image::svg_size(text.as_bytes())
    {
        rows.section = "Image";
        let facts = Facts {
            width: Some(width),
            height: Some(height),
            ..Facts::default()
        };
        rows.facts(&facts, &[Column::Dimensions, Column::Orientation]);
    }
    rows.section = "Text";
    rows.add("Encoding", Some(encoding.label().into()));
    rows.add("Line endings", line_endings(&text).map(str::to_owned));
    let facts = facts::counted(&text);
    rows.facts(&facts, &[Column::LineCount, Column::WordCount]);
    let characters = text.chars().count();
    rows.add("Character count", Some(characters.to_string()));
    Some(())
}

fn line_endings(text: &str) -> Option<&'static str> {
    let count = |end: &str| text.matches(end).count();
    let both = count("\r\n");
    match (both > 0, count("\n") > both, count("\r") > both) {
        (false, false, false) => None,
        (true, false, false) => Some("CRLF"),
        (false, true, false) => Some("LF"),
        (false, false, true) => Some("CR"),
        _ => Some(tr("Mixed")),
    }
}

fn list(file: &File, mime: &str, length: u64, rows: &mut Rows) -> Option<()> {
    rows.section = "Archive";
    let name = match mime {
        "application/x-tar" => "TAR",
        "application/gzip" => "gzip",
        "application/x-bzip2" => "bzip2",
        "application/x-xz" => "xz",
        "application/zstd" => "Zstandard",
        "application/zip" => "ZIP",
        "application/x-7z-compressed" => "7z",
        _ => "RAR",
    };
    let kind = Kind::of(file, mime).ok().flatten();
    let kind = kind.filter(|kind| *kind != Kind::Single);
    let names = kind.and_then(|kind| Some((kind, archive::list(file, kind, MAX_LIST).ok()?)));
    // A compressed file only counts as a tar once its names were read.
    let tar = matches!(names, Some((Kind::Tar, _))) && name != "TAR";
    let format = if tar {
        format!("TAR, {name}")
    } else {
        name.into()
    };
    rows.add("Format", Some(format));
    let (kind, names) = names?;
    let names = String::from_utf8_lossy(&names);
    let sum = if kind.needs_tar() {
        Sum::of(names.lines().map(tar_entry))
    } else {
        Sum::of(names.split_terminator("\n\n").map(member))
    }?;
    rows.add("Files", Some(sum.files.to_string()));
    rows.add(
        "Folders",
        (sum.folders > 0).then(|| sum.folders.to_string()),
    );
    rows.add("Unpacked size", sum.bytes.map(exact_size));
    let part = sum.bytes.filter(|bytes| *bytes > 0);
    let part = part.map(|bytes| format!("{:.0} %", length as f64 * 100. / bytes as f64));
    rows.add("Packed to", part);
    rows.add("Encrypted", sum.encrypted.then(|| tr("Yes").into()));
    Some(())
}

struct Member {
    folder: bool,
    /// Some formats do not know it.
    bytes: Option<u64>,
    encrypted: bool,
}

#[derive(Debug, PartialEq)]
struct Sum {
    files: u64,
    folders: u64,
    /// None if one size is unknown.
    bytes: Option<u64>,
    encrypted: bool,
}

impl Sum {
    /// None if one of the members is unclear, because then the sum is wrong.
    fn of(members: impl Iterator<Item = Option<Member>>) -> Option<Self> {
        let mut sum = Self {
            files: 0,
            folders: 0,
            bytes: Some(0),
            encrypted: false,
        };
        for member in members {
            let member = member?;
            if member.folder {
                sum.folders += 1;
            } else {
                sum.files += 1;
                let both = sum.bytes.zip(member.bytes);
                sum.bytes = both.map(|(all, one)| all.saturating_add(one));
            }
            sum.encrypted |= member.encrypted;
        }
        Some(sum)
    }
}

fn tar_entry(row: &str) -> Option<Member> {
    let member = archive::tar_row(row)?;
    Some(Member {
        folder: member.is_dir,
        bytes: Some(member.size),
        encrypted: false,
    })
}

/// What 7-Zip says about one member, in lines such as `Size = 12`.
fn member(record: &str) -> Option<Member> {
    // The name comes first and can look like anything.
    let about = || record.lines().skip(1);
    let bytes = about().find_map(|line| line.strip_prefix("Size = "))?;
    let folder = |line: &str| line == "Folder = +" || line.starts_with("Attributes = D");
    Some(Member {
        folder: about().any(folder),
        bytes: bytes.parse().ok(),
        encrypted: about().any(|line| line == "Encrypted = +"),
    })
}

fn font(file: &File, rows: &mut Rows) -> Option<()> {
    let facts = specimen::facts(file).ok()?;
    rows.section = "Font";
    let yes = |is: bool| is.then(|| tr("Yes").to_owned());
    rows.add("Font family", line(&facts.family));
    rows.add("Font style", line(&facts.style));
    rows.add("Version", line(&facts.version));
    rows.add("Designer", line(&facts.designer));
    rows.add("Copyright", line(&facts.copyright));
    rows.add("License", line(&facts.license));
    rows.add("Weight", Some(facts.weight.to_string()));
    rows.add("Monospace", yes(facts.monospace));
    let axes = facts.axes.iter().map(|axis| {
        let name = if axis.name.is_empty() {
            &axis.tag
        } else {
            &axis.name
        };
        format!("{name} {}–{}", axis.least, axis.most)
    });
    rows.add("Variable axes", line(&axes.collect::<Vec<_>>().join(", ")));
    rows.add("Color font", yes(facts.color));
    let faces = (facts.faces > 1).then(|| facts.faces.to_string());
    rows.add("Fonts in this file", faces);
    let systems: Vec<_> = facts.systems.iter().map(|name| tr(name)).collect();
    let systems = (!systems.is_empty()).then(|| systems.join(", "));
    rows.add("Writing systems", systems);
    rows.add("Character count", Some(facts.characters.to_string()));
    rows.add("Glyph count", Some(facts.glyphs.to_string()));
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::image::{ImageEncoder, RgbImage, codecs::jpeg::JpegEncoder};
    use std::fs;

    fn plain(rows: &[Row], section: &str) -> Vec<(&'static str, String)> {
        let rows = rows.iter().filter(|row| row.section == section);
        rows.map(|row| (row.title, row.text.clone())).collect()
    }

    fn known<const N: usize>(rows: [(&'static str, &str); N]) -> Vec<(&'static str, String)> {
        rows.map(|(title, text)| (title, text.to_owned())).into()
    }

    #[test]
    fn a_photo_has_its_header_and_the_words_of_the_camera() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.jpg");
        let mut bytes = Vec::new();
        let mut encoder = JpegEncoder::new(&mut bytes);
        encoder.set_exif_metadata(image::sample_exif(true)).unwrap();
        encoder.encode_image(&RgbImage::new(640, 320)).unwrap();
        fs::write(&path, &bytes).unwrap();
        let rows = read(&path);
        let general = plain(&rows, GENERAL);
        assert!(general.contains(&("MIME type", "image/jpeg".into())));
        let photo = plain(&rows, "Image");
        let start = known([
            ("Dimensions", "640 × 320"),
            ("Orientation", "Landscape"),
            ("Resolution", "0.2 MP"),
            ("Color type", "RGB"),
            ("Color depth", "8 bits per channel"),
            ("Date photographed", "2025-07-09 18:30"),
            ("Camera maker", "Glad"),
        ]);
        assert_eq!(photo[..start.len()], start);
        assert_eq!(photo.last().unwrap().0, "Altitude");
        assert!(
            rows.iter()
                .all(|row| [GENERAL, "Image"].contains(&row.section))
        );
    }

    #[test]
    fn a_heic_photo_has_its_size_and_exif() {
        let rows = plain(&read(Path::new("tests/data/photo.heic")), "Image");
        assert!(
            rows.contains(&("Dimensions", "100 × 120".into())),
            "{rows:?}"
        );
        let photographed = Column::DatePhotographed.title();
        assert!(rows.iter().any(|row| row.0 == photographed), "{rows:?}");
    }

    #[test]
    fn a_text_has_an_encoding_and_counts_and_binary_files_have_neither() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes");
        let text = |bytes: &[u8]| {
            fs::write(&path, bytes).unwrap();
            plain(&read(&path), "Text")
        };
        assert_eq!(
            text("\u{feff}one two\r\n中文\r\n".as_bytes()),
            known([
                ("Encoding", "UTF-8 BOM"),
                ("Line endings", "CRLF"),
                ("Line count", "2"),
                ("Word count", "4"),
                ("Character count", "13"),
            ])
        );
        assert_eq!(text(&[b'a'; facts::MAX_TEXT as usize + 1]).len(), 1);
        assert_eq!(text(b"").len(), 0);
        assert_eq!(text(b"\0\x01\x02\xff\xfe\0\0").len(), 0);
        for (text, ends) in [("a", None), ("a\nb", Some("LF")), ("a\rb", Some("CR"))] {
            assert_eq!(line_endings(text), ends);
        }
        assert_eq!(line_endings("a\r\nb\n"), Some("Mixed"));

        fs::write(
            &path,
            r#"<svg width="30" height="20" xmlns="http://www.w3.org/2000/svg"/>"#,
        )
        .unwrap();
        let rows = read(&path);
        assert_eq!(plain(&rows, "Image")[0], ("Dimensions", "30 × 20".into()));
        assert_eq!(plain(&rows, "Text").len(), 4);
    }

    #[test]
    fn a_font_names_its_family_and_glyphs() {
        let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/fonts");
        let rows = plain(&read(&fonts.join("Inter-SemiBold.ttf")), "Font");
        assert!(rows.contains(&("Font family", "Inter".into())), "{rows:?}");
        assert!(rows.contains(&("Weight", "600".into())), "{rows:?}");
        assert_eq!(rows.last().unwrap().0, "Glyph count");
        let has = |name: &str, row: &str| {
            let rows = plain(&read(&fonts.join(name)), "Font");
            rows.iter().any(|(title, _)| *title == row)
        };
        assert!(has("JetBrainsMono-Regular.ttf", "Monospace"));
        assert!(!has("Inter-Regular.ttf", "Monospace"));
        assert!(has("NotoColorEmoji.ttf", "Color font"));
        assert!(has("SourceHanSans-Regular.ttc", "Fonts in this file"));
        let systems = ("Writing systems", "Latin, Vietnamese, Cyrillic".to_owned());
        let geist = plain(&read(&fonts.join("Geist-Regular.ttf")), "Font");
        assert!(geist.contains(&systems), "{geist:?}");

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cut.ttf");
        let bytes = fs::read(fonts.join("Inter-SemiBold.ttf")).unwrap();
        // The same font as a WOFF file, which can store its tables unpacked.
        let count = usize::from(bytes[5]);
        let (head, tables) = bytes.split_at(12 + 16 * count);
        let moved = 32 + 4 * count as u32;
        let size = (bytes.len() as u32).to_be_bytes();
        let mut woff = [
            b"wOFF",
            &bytes[..4],
            &(bytes.len() as u32 + moved).to_be_bytes(),
        ]
        .concat();
        woff.extend([0, bytes[5], 0, 0]);
        woff.extend(size);
        woff.extend([0; 24]);
        for entry in head[12..].chunks(16) {
            let place = u32::from_be_bytes(entry[8..12].try_into().unwrap()) + moved;
            woff.extend(&entry[..4]);
            woff.extend(place.to_be_bytes());
            woff.extend([&entry[12..], &entry[12..], &entry[4..8]].concat());
        }
        woff.extend(tables);
        fs::write(&path, woff).unwrap();
        assert_eq!(plain(&read(&path), "Font"), rows);

        for length in [16, 100, 300, 5000, bytes.len() / 2] {
            fs::write(&path, &bytes[..length]).unwrap();
            read(&path);
        }
    }

    #[test]
    fn streams_have_codecs_a_rate_and_channels() {
        let about = |report: &str| {
            let mut rows = Rows::new();
            streams(report, &mut rows);
            plain(&rows.rows, GENERAL)
        };
        assert_eq!(
            about(
                "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'fd:':
  Metadata:
    title           : x
                    : Stream #0:9: Audio: fake, 1 Hz, mono
  Duration: 00:00:02.00, start: 0.000000, bitrate: 9 kb/s
  Stream #0:0[0x3]: Video: mjpeg, yuvj420p, 9x9 (attached pic)
  Stream #0:1[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709), 1920x1080
  Stream #0:2[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 44100 Hz, 5.1(side), fltp, 2 kb/s
  Stream #0:3[0x2](und): Audio: mp3 (mp3float), 48000 Hz, stereo
  Stream #0:4[0x4](eng): Subtitle: mov_text (tx3g / 0x67337874), 0 kb/s (default)
  Stream #0:5[0x5](ger): Subtitle: mov_text (tx3g / 0x67337874), 0 kb/s
  Stream #0:6[0x6](und): Subtitle: mov_text (tx3g / 0x67337874), 0 kb/s
At least one output file must be specified
  Stream #0:4: Video: late
"
            ),
            known([
                ("Video codec", "H264 (High)"),
                ("Audio codec", "AAC (LC)"),
                ("Sample rate", "44.1 kHz"),
                ("Channels", "5.1(side)"),
                ("Subtitles", "eng, ger"),
            ])
        );
        for (about, name) in [
            ("mp3 (mp3float), 48000 Hz", "MP3"),
            (
                "av1 (libdav1d) (Main) (av01 / 0x31307661), yuv420p",
                "AV1 (Main)",
            ),
            ("dts (dca) (DTS-HD MA), 48000 Hz", "DTS (DTS-HD MA)"),
            ("vp9 (libvpx-vp9) (Profile 0), yuv420p", "VP9 (Profile 0)"),
            ("av1 (libaom-av1), yuv420p", "AV1"),
        ] {
            assert_eq!(codec(about).as_deref(), Some(name));
        }
        assert!(about("fd:: Invalid data found").is_empty());
        let plain = about("Input #0, matroska\n  Stream #0:0: Subtitle: subrip\n");
        assert_eq!(plain, known([("Subtitles", "1")]));
        let strange = about("Input #0, x\n  Stream #0:0: Audio: none, 0 Hz\n");
        assert_eq!(strange, known([("Audio codec", "NONE")]));
    }

    #[test]
    fn a_document_has_the_properties_that_pdfinfo_prints() {
        let mut rows = Rows::new();
        pdf(
            b"Title:           A plan
Encrypted:       yes, says the title
Subject:         Sea\x07side
Keywords:        a, b
Author:          Ada
Creator:         Writer
Producer:        Library 1.2
CreationDate:    2025-07-09T18:30:05+02
ModDate:         not a date
Custom Metadata: no
Pages:           3
Encrypted:       no
Page size:       595.276 x 841.89 pts (A4)
Page rot:        0
PDF version:     1.7
",
            &mut rows,
        );
        let created: jiff::Timestamp = "2025-07-09T16:30:05Z".parse().unwrap();
        assert_eq!(
            plain(&rows.rows, GENERAL),
            known([
                ("Title", "A plan"),
                ("Author", "Ada"),
                ("Subject", "Sea side"),
                ("Keywords", "a, b"),
                ("Created with", "Writer"),
                ("PDF producer", "Library 1.2"),
                ("Document created", &show_time(created.into())),
                ("Page count", "3"),
                ("Page size", "210 × 297 mm (A4)"),
                ("PDF version", "1.7"),
            ])
        );
        for (text, size) in [
            ("612 x 792 pts (letter)", Some("216 × 279 mm (Letter)")),
            ("100 x 200 pts (rotated 90 degrees)", Some("35 × 71 mm")),
            ("0 x 200 pts", None),
            ("1e300 x inf pts", None),
            ("NaN", None),
        ] {
            assert_eq!(page_size(text, false).as_deref(), size);
        }
        let turned = page_size("612 x 792 pts (letter)", true);
        assert_eq!(turned.as_deref(), Some("279 × 216 mm (Letter)"));
        let mut rows = Rows::new();
        pdf(
            b"Title:  A\nAuthor: Eve\nAuthor: Ada\nPages: 1\n",
            &mut rows,
        );
        assert_eq!(
            plain(&rows.rows, GENERAL),
            known([("Title", "A"), ("Page count", "1")])
        );
    }

    #[test]
    fn the_members_of_an_archive_add_up() {
        let list = "Path = Encrypted = +
Folder = +
Size = 0

Path = a
Folder = -
Size = 18446744073709551615
Encrypted = -

Path = b
Size = 12
Attributes = A

Path = c
Size = ?
Encrypted = +
";
        assert_eq!(
            Sum::of(list.split_terminator("\n\n").map(member)),
            Some(Sum {
                files: 3,
                folders: 1,
                bytes: None,
                encrypted: true,
            })
        );
        let known = list.split_terminator("\n\n").take(3).map(member);
        assert_eq!(Sum::of(known).unwrap().bytes, Some(u64::MAX));
        assert_eq!(Sum::of(["Path = a"].into_iter().map(member)), None);
    }
}
