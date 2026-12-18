//! Local project files. The caller runs these operations off the UI thread.
mod encoding;
mod git;
pub(crate) mod syntax;

use super::{
    archive, image,
    inspection::{self, Inspection},
    media,
};
use crate::{
    i18n::{msg, tr},
    platform::files,
};
pub use encoding::Encoding;
use std::{
    fmt::Write,
    fs,
    io::{self, Read, Seek, Write as _},
    ops::Range,
    os::unix::fs::{DirEntryExt, MetadataExt},
    path::{Component, Path, PathBuf},
};
use unicode_segmentation::UnicodeSegmentation;

pub(super) const MAX_ENTRIES: usize = 2048;
pub(crate) const BYTES: usize = 256 * 1024;
const PART: u64 = 32 * 1024;
const ROWS: usize = 4096;
const WIDTH: usize = 4096;
pub(super) const HEX_WIDTH: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub inode: u64,
    pub(super) details: Option<Details>,
    pub path: PathBuf,
    pub is_dir: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Code,
    Encoded(Encoding),
    Pdf(usize),
    TextPart(u64, TextPart),
    History,
    Diff(Option<String>),
}

#[derive(Clone, Debug)]
pub struct Source {
    pub bytes: Vec<u8>,
    pub text: Option<String>,
    pub encoding: Encoding,
    metadata: fs::Metadata,
}

#[derive(Debug, Default)]
pub struct Document {
    pub source: Option<Source>,
    pub inspection: Option<Inspection>,
    pub rows: Vec<Row>,
    pub truncated: bool,
    pub text_part: Option<TextPart>,
    pub page_text: Option<String>,
    pub binary: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TextPart {
    pub index: u64,
    pub count: u64,
    line: u64,
    version: (u64, u64, i64, i64),
}

#[derive(Debug, Default)]
pub struct Row {
    pub line: u64,
    pub text: String,
    pub spans: Vec<(Range<usize>, crate::theme::syntax::Ink)>,
    pub commit: Option<String>,
    pub metadata: String,
    tabbed: Option<Box<str>>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) struct Details {
    mode: u32,
    pub bytes: Option<u64>,
}

impl Details {
    fn new(meta: &fs::Metadata) -> Self {
        Self {
            mode: meta.mode() & 0o7777,
            bytes: meta.is_file().then_some(meta.len()),
        }
    }

    pub fn permissions(self) -> String {
        let mut text = String::from(if self.bytes.is_some() { "-" } else { "d" });
        for (shift, flag, special) in [(6, 0o4000, 's'), (3, 0o2000, 's'), (0, 0o1000, 't')] {
            let bits = self.mode >> shift;
            text.push(if bits & 4 != 0 { 'r' } else { '-' });
            text.push(if bits & 2 != 0 { 'w' } else { '-' });
            text.push(match (bits & 1 != 0, self.mode & flag != 0) {
                (true, true) => special,
                (false, true) => special.to_ascii_uppercase(),
                (true, false) => 'x',
                _ => '-',
            });
        }
        format!("{text}  {:04o}", self.mode)
    }

    pub fn size(self) -> Option<String> {
        let bytes = self.bytes?;
        let mut value = bytes as f64;
        for unit in ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
            if value < 1024. {
                break;
            }
            value /= 1024.;
            if value < 1024. {
                return Some(format!("{value:.1} {unit}"));
            }
        }
        Some(format!("{bytes} B"))
    }
}

impl Source {
    pub(super) fn details(&self) -> Details {
        Details::new(&self.metadata)
    }

    pub(super) fn inode(&self) -> u64 {
        self.metadata.ino()
    }
}

impl Row {
    pub(super) fn copy_text(&self) -> String {
        self.tabbed.as_deref().unwrap_or(&self.text).to_owned()
    }
}

pub fn load_dir(path: &Path) -> Result<Vec<Entry>, String> {
    let error = |e: io::Error| msg("Cannot list {}. {}", &[&path.display(), &e]);
    let mut entries = Vec::new();
    for entry in fs::read_dir(path).map_err(error)? {
        let entry = entry.map_err(error)?;
        if entry.file_name() == ".git" {
            continue;
        }
        let ty = entry.file_type().map_err(error)?;
        // Never expand symlink cycles or try to preview a pipe or device.
        if ty.is_file() || ty.is_dir() {
            let meta = entry.metadata();
            entries.push(Entry {
                details: meta.as_ref().ok().map(Details::new),
                // Transfers compare the inode of the opened entry. At a mount
                // point the directory records a different one.
                inode: meta.map_or_else(|_| entry.ino(), |meta| meta.ino()),
                path: entry.path(),
                is_dir: ty.is_dir(),
            });
            if entries.len() == MAX_ENTRIES {
                break;
            }
        }
    }
    entries.sort_unstable_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.path.cmp(&b.path)));
    Ok(entries)
}

fn relative_file<'a>(root: &Path, path: &'a Path) -> Result<&'a Path, &'static str> {
    path.strip_prefix(root)
        .ok()
        .filter(|p| {
            !p.as_os_str().is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)))
        })
        .ok_or_else(|| tr("Choose a file inside this folder."))
}

pub fn load_view(root: &Path, file: Option<&Path>, kind: View) -> Result<Document, String> {
    let relative = file.map(|path| relative_file(root, path)).transpose()?;
    match kind {
        View::Code | View::Encoded(_) | View::Pdf(_) | View::TextPart(..) => {
            let path = relative.ok_or_else(|| tr("Choose a file to preview."))?;
            files::with_project_file(root, path, |p| preview(p, kind))
                .map_err(|e| msg("Cannot preview {}. {}", &[&path.display(), &e]))
        }
        View::History => git::history(root, relative),
        View::Diff(id) => git::diff(root, relative, id.as_deref()),
    }
}

fn preview(path: &Path, kind: View) -> io::Result<Document> {
    let mut f = files::open_no_follow(path)?;
    let metadata = f.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::other(tr("Choose a regular file.")));
    }
    let filename = path.file_name().unwrap().to_string_lossy();
    if let View::TextPart(index, from) = kind {
        return text_part(f, &filename, index, &metadata, Some(from));
    }
    let mut bytes = Vec::new();
    (&mut f).take(BYTES as u64 + 1).read_to_end(&mut bytes)?;
    let truncated = bytes.len() > BYTES;
    bytes.truncate(BYTES);
    let raster = image::is_raster(&bytes);
    let mime = inspection::mime(&bytes);
    let page = if let View::Pdf(page) = kind { page } else { 1 };
    let decoded = if let View::Encoded(encoding) = kind {
        let encoding = Encoding::signature(&bytes)
            .filter(|e| e.without_bom() == encoding)
            .unwrap_or(encoding);
        let text = encoding.decode(&bytes, truncated).ok_or_else(|| {
            io::Error::other(msg(
                "Cannot decode as {}. Refresh to restore automatic detection.",
                &[&encoding.label()],
            ))
        })?;
        Some((encoding, text))
    } else if raster || mime.is_some_and(|m| media::supports(m) || archive::supports(m)) {
        None
    } else {
        Encoding::detect(&bytes, truncated)
    };
    if !truncated {
        let (encoding, text) = decoded.map_or((Encoding::UTF8, None), |(e, t)| (e, Some(t)));
        let source = Source {
            bytes,
            metadata,
            encoding,
            text,
        };
        return Ok(Document {
            binary: source.text.is_none(),
            inspection: inspection(&source).or_else(|| {
                source
                    .text
                    .is_none()
                    .then(|| Inspection::binary(&f, mime, page))
            }),
            source: Some(source),
            ..Default::default()
        });
    }
    let mut doc = if let Some((encoding, text)) = &decoded {
        if encoding.without_bom() == Encoding::UTF8 && !image::is_svg(text) {
            return text_part(f, &filename, 0, &metadata, None);
        }
        let mut doc = lines(text, true);
        syntax::preview(&filename, &mut doc.rows);
        doc
    } else {
        hex_dump(&bytes)
    };
    if raster || decoded.is_some_and(|(_, text)| image::is_svg(&text)) {
        f.rewind()?;
        doc.inspection = Some(Inspection::Image(image::load(f)));
    } else if doc.binary {
        doc.inspection = Some(Inspection::binary(&f, mime, page));
    }
    Ok(doc)
}

// Read one page and only enough overlap to assign a split UTF-8 scalar to
// the following page. Long lines become copyable rows, never ellipses.
fn text_part(
    mut f: fs::File,
    filename: &str,
    index: u64,
    meta: &fs::Metadata,
    from: Option<TextPart>,
) -> io::Result<Document> {
    let len = meta.len();
    let version = (meta.ino(), len, meta.mtime(), meta.mtime_nsec());
    let count = len.div_ceil(PART);
    let changed = || io::Error::other(tr("The file changed. Refresh to reopen it."));
    if index >= count || from.is_some_and(|p| p.version != version) {
        return Err(changed());
    }
    let start = index * PART;
    // Number source lines, not wrapped rows. Only count the distance from
    // the nearest known line, so ordinary scrolling never rereads the prefix.
    let mut line = 1;
    if index > 0
        && let Some(previous) = from
    {
        let origin = previous.index * PART;
        let (base, known) = if start.abs_diff(origin) < start {
            (origin, previous.line)
        } else {
            (0, 1)
        };
        f.seek(io::SeekFrom::Start(start.min(base)))?;
        let mut range = (&mut f).take(start.abs_diff(base));
        let mut buf = [0; 65536];
        let mut breaks = 0;
        loop {
            let n = range.read(&mut buf)?;
            if n == 0 {
                break;
            }
            breaks += buf[..n].iter().filter(|&&b| b == b'\n').count() as u64;
        }
        line = if base <= start {
            known + breaks
        } else {
            known.checked_sub(breaks).ok_or_else(changed)?
        };
    }
    let offset = start.saturating_sub(3);
    f.seek(io::SeekFrom::Start(offset))?;
    let mut bytes = vec![0; ((start - offset) + PART.min(len - start)) as usize];
    f.read_exact(&mut bytes)?;
    let mut first = (start - offset) as usize;
    while first > 0 && (0x80..=0xbf).contains(&bytes[first]) {
        first -= 1;
    }
    let data = &bytes[first..];
    let encoding = if index == 0 {
        Encoding::signature(data)
    } else {
        None
    }
    .unwrap_or(Encoding::UTF8);
    let text = encoding.decode(data, index + 1 < count).ok_or_else(|| {
        io::Error::other(msg(
            "Cannot decode as {}. Refresh to restore automatic detection.",
            &[&"UTF-8"],
        ))
    })?;
    let mut rows = Vec::new();
    for (number, mut piece_line) in text.lines().enumerate() {
        loop {
            let end = piece_line
                .grapheme_indices(true)
                .nth(112)
                .map_or(piece_line.len(), |(i, _)| i);
            let (piece, rest) = piece_line.split_at(end);
            let tabbed = piece.contains('\t').then(|| piece.into());
            rows.push(Row {
                line: line + number as u64,
                text: piece.replace('\t', "    ").replace(char::is_control, "�"),
                tabbed,
                ..Default::default()
            });
            if rest.is_empty() {
                break;
            }
            piece_line = rest;
        }
    }
    syntax::preview(filename, &mut rows);
    Ok(Document {
        rows,
        text_part: Some(TextPart {
            index,
            count,
            line,
            version,
        }),
        page_text: Some(text),
        ..Default::default()
    })
}

pub fn inspection(source: &Source) -> Option<Inspection> {
    match &source.text {
        Some(text) if image::is_svg(text) => Some(image::from_bytes(text.as_bytes())),
        None if image::is_raster(&source.bytes) => Some(image::from_bytes(&source.bytes)),
        _ => None,
    }
    .map(Inspection::Image)
}

pub fn save_text(
    root: &Path,
    path: &Path,
    original: &Source,
    text: &str,
    encoding: Encoding,
) -> Result<Source, String> {
    let bytes = encoding.encode(text).ok_or_else(|| {
        msg(
            "Cannot save as {} without losing text. Choose UTF-8.",
            &[&encoding.label()],
        )
    })?;
    let mut saved = save(root, path, original, &bytes)?;
    saved.encoding = encoding;
    saved.text = Some(text.into());
    Ok(saved)
}

pub(super) const WAIT: &str = "Wait for Files to finish updating, then save again.";

/// Saving cannot recreate a file that a move or Trash took away.
pub(super) fn gone() -> &'static str {
    tr("This file was moved or deleted. Copy your edits before discarding them.")
}

pub fn save(root: &Path, path: &Path, original: &Source, bytes: &[u8]) -> Result<Source, String> {
    let relative = relative_file(root, path)?;
    if bytes.len() > BYTES {
        return Err(tr("File exceeds the editor limit. Save a smaller file.").into());
    }
    files::with_project_file(root, relative, |target| {
        let mut current = files::open_no_follow(target)?;
        let metadata = current.metadata()?;
        let old = &original.metadata;
        let changed = || {
            io::Error::other(tr(
                "File changed on disk. Copy your edits before reloading.",
            ))
        };
        if !metadata.is_file() || metadata.dev() != old.dev() || metadata.ino() != old.ino() {
            return Err(changed());
        }
        let mut temp = tempfile::NamedTempFile::new_in(target.parent().unwrap())?;
        let replacement = temp.as_file().metadata()?;
        if metadata.nlink() != 1
            || metadata.mode() & 0o7200 != 0o200
            || metadata.uid() != replacement.uid()
            || metadata.gid() != replacement.gid()
        {
            return Err(io::Error::other(tr(
                "Save a writable file you own without hard links or special permissions.",
            )));
        }
        temp.write_all(bytes)?;
        temp.as_file().set_permissions(metadata.permissions())?;
        temp.as_file().sync_all()?;
        let replacement = temp.as_file().metadata()?;

        // Compare again after staging. An uncooperative writer may still race rename.
        // The lock keeps two GladTerm windows from saving at the same time. NFS
        // refuses an exclusive one on a file opened for reading.
        match current.try_lock() {
            Err(fs::TryLockError::Error(error)) if error.raw_os_error() == Some(libc::EBADF) => {
                current.try_lock_shared()
            }
            result => result,
        }
        .map_err(|error| match error {
            fs::TryLockError::WouldBlock => changed(),
            fs::TryLockError::Error(error) => error,
        })?;
        let mut disk = Vec::new();
        (&mut current)
            .take(original.bytes.len() as u64 + 1)
            .read_to_end(&mut disk)?;
        let latest = target.symlink_metadata()?;
        if disk != original.bytes
            || latest.dev() != metadata.dev()
            || latest.ino() != metadata.ino()
            || latest.mode() != metadata.mode()
            || latest.nlink() != 1
        {
            return Err(changed());
        }
        if !files::same_extended_attributes(&current, temp.as_file())? {
            return Err(io::Error::other(tr(
                "This file has extended attributes. Use an editor that preserves them.",
            )));
        }
        temp.persist(target)?;
        Ok(Source {
            bytes: bytes.to_vec(),
            text: None,
            encoding: Encoding::UTF8,
            metadata: replacement,
        })
    })
    .map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            return gone().into();
        }
        msg("Cannot save {}. {}", &[&path.display(), &error])
    })
}

fn lines(text: &str, truncated: bool) -> Document {
    let mut doc = Document {
        truncated,
        ..Default::default()
    };
    for line in text.lines() {
        if doc.rows.len() == ROWS {
            doc.truncated = true;
            break;
        }
        let mut clipped = false;
        let text = display(line, &mut clipped);
        doc.truncated |= clipped;
        // Keep indentation intact when copying e.g. a Makefile recipe.
        let tabbed =
            (!clipped && line.contains('\t') && !line.chars().any(|c| c.is_control() && c != '\t'))
                .then(|| line.into());
        doc.rows.push(Row {
            text,
            tabbed,
            ..Default::default()
        });
    }
    doc
}

fn display(line: &str, truncated: &mut bool) -> String {
    let mut text = line.replace('\t', "    ").replace(char::is_control, "�");
    if text.len() > WIDTH {
        *truncated = true;
        text.truncate(text.floor_char_boundary(WIDTH));
        text.push('…');
    }
    text
}

fn hex_dump(bytes: &[u8]) -> Document {
    let rows = bytes
        .chunks(HEX_WIDTH)
        .take(ROWS)
        .enumerate()
        .map(|(i, part)| {
            let mut text = format!("{:08x}  ", i * HEX_WIDTH);
            for b in part {
                write!(text, "{b:02x} ").unwrap();
            }
            text.push_str(&"   ".repeat(HEX_WIDTH - part.len()));
            text.push(' ');
            let ascii = text.len();
            text.extend(part.iter().map(|&b| {
                if (32..127).contains(&b) {
                    b as char
                } else {
                    '.'
                }
            }));
            use crate::theme::syntax::Ink::Fixed;
            let spans = vec![
                (0..8, Fixed(0x91a3ba)),
                (ascii..text.len(), Fixed(0xb9df91)),
            ];
            Row {
                text,
                spans,
                ..Default::default()
            }
        })
        .collect();
    Document {
        rows,
        truncated: true,
        binary: true,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests;
