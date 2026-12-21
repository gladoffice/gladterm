//! Local project files. The caller runs these operations off the UI thread.
mod encoding;
pub(super) mod git;
mod paged;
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
use crop::{Rope, RopeBuilder};
pub use encoding::Encoding;
pub use paged::{Page, Segment, load_segment, segment_location};
use std::{
    fmt::Write,
    fs,
    io::{self, Read, Seek, Write as _},
    ops::Range,
    os::unix::fs::{DirEntryExt, MetadataExt},
    path::{Component, Path, PathBuf},
    sync::Arc,
};

// Limit binary editing and Git output independently of file text.
pub(crate) const BYTES: usize = 256 * 1024;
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
    History,
    Diff(Option<String>),
}

#[derive(Clone, Debug)]
pub struct Source {
    pub page: Option<Page>,
    pub bytes: Vec<u8>,
    pub text: Option<Rope>,
    pub encoding: Encoding,
    metadata: fs::Metadata,
}

#[derive(Debug, Default)]
pub struct Document {
    pub(super) history: Option<Box<git::History>>,
    pub(super) patch: Option<Box<git::Patch>>,
    pub source: Option<Source>,
    pub inspection: Option<Inspection>,
    pub rows: Vec<Row>,
    pub truncated: bool,
    pub binary: bool,
}

#[derive(Debug, Default)]
pub struct Row {
    pub text: String,
    pub spans: Vec<(Range<usize>, crate::theme::syntax::Ink)>,
    pub commit: Option<String>,
    pub metadata: String,
    pub(super) tabbed: Option<Box<str>>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) struct Details {
    pub(super) mode: u32,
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
    pub(super) fn changed_on_disk(&self, root: &Path, path: &Path) -> bool {
        let Ok(relative) = relative_file(root, path) else {
            return true;
        };
        let metadata = files::with_project_file(root, relative, Path::symlink_metadata);
        let old = &self.metadata;
        metadata.ok().is_none_or(|now| {
            now.dev() != old.dev()
                || now.ino() != old.ino()
                || now.len() != old.len()
                || now.modified().ok() != old.modified().ok()
        })
    }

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

impl Entry {
    pub(super) fn fetch_details(&self) -> Option<Details> {
        let meta = self.path.symlink_metadata().ok()?;
        (self.inode == meta.ino()
            && if self.is_dir {
                meta.is_dir()
            } else {
                meta.is_file()
            })
        .then(|| Details::new(&meta))
    }
}

#[cfg(test)]
fn load_dir(path: &Path) -> Result<Vec<Arc<Entry>>, String> {
    list_directory(path, |_| {})
}

/// Show a small sorted prefix while a slow listing runs. Only the complete
/// directory is committed to the tree on refresh, preserving existing rows.
pub(super) fn list_directory(
    path: &Path,
    mut preview: impl FnMut(&[Arc<Entry>]),
) -> Result<Vec<Arc<Entry>>, String> {
    let error = |e: io::Error| msg("Cannot list {}. {}", &[&path.display(), &e]);
    let mut entries = Vec::new();
    let sort = |items: &mut Vec<Arc<Entry>>| {
        items.sort_unstable_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.path.cmp(&b.path)));
    };
    for entry in fs::read_dir(path).map_err(error)? {
        if crate::platform::process::load_canceled() {
            return Err(error(io::ErrorKind::Interrupted.into()));
        }
        let entry = entry.map_err(error)?;
        if entry.file_name() == ".git" {
            continue;
        }
        let ty = match entry.file_type() {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            result => result.map_err(error)?,
        };
        // Never expand symlink cycles or try to preview a pipe or device.
        if ty.is_file() || ty.is_dir() {
            // At a directory mount point readdir reports the covered inode.
            // Regular files need no stat until selected.
            let meta = ty.is_dir().then(|| entry.metadata().ok()).flatten();
            entries.push(Arc::new(Entry {
                details: meta.as_ref().map(Details::new),
                inode: meta.map_or_else(|| entry.ino(), |meta| meta.ino()),
                path: entry.path(),
                is_dir: ty.is_dir(),
            }));
            if entries.len() == 512 {
                sort(&mut entries);
                preview(&entries);
            }
        }
    }
    sort(&mut entries);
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
        View::Code | View::Encoded(_) | View::Pdf(_) => {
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
    let mut bytes = Vec::new();
    (&mut f).take(BYTES as u64 + 1).read_to_end(&mut bytes)?;
    let raster = image::is_raster(&bytes);
    let mime = inspection::mime(&bytes);
    let media = raster || mime.is_some_and(|m| media::supports(m) || archive::supports(m));
    let truncated = bytes.len() > BYTES;
    let page = if let View::Pdf(page) = kind { page } else { 1 };
    let decoded = if let View::Encoded(encoding) = kind {
        let encoding = Encoding::signature(&bytes)
            .filter(|e| e.without_bom() == encoding)
            .unwrap_or(encoding);
        let text = encoding
            .decode(&bytes, truncated)
            .ok_or_else(|| decode_error(encoding))?;
        Some((encoding, text))
    } else if media {
        None
    } else {
        Encoding::detect(&bytes, truncated)
    };
    if let Some((encoding, prefix)) = decoded {
        if metadata.len() > paged::THRESHOLD {
            return Ok(Document {
                source: Some(paged::first(&f, metadata, encoding)?),
                ..Default::default()
            });
        }
        let text = if encoding.without_bom() == Encoding::UTF8 {
            let text = if truncated {
                // A partial decode may leave the first bytes of a scalar unread.
                let used = prefix.len() + encoding.signature_bytes().len();
                read_utf8(&mut f, prefix, &bytes[used..], &metadata)?
            } else {
                Rope::from(prefix)
            };
            // The rope itself is the exact disk snapshot for UTF-8.
            bytes = Vec::new();
            text
        } else if truncated {
            f.take(metadata.len().saturating_sub(bytes.len() as u64) + 1)
                .read_to_end(&mut bytes)?;
            Rope::from(
                encoding
                    .decode(&bytes, false)
                    .ok_or_else(|| decode_error(encoding))?,
            )
        } else {
            Rope::from(prefix)
        };
        let source = Source {
            page: None,
            bytes,
            metadata,
            encoding,
            text: Some(text),
        };
        return Ok(Document {
            inspection: inspection(&source),
            source: Some(source),
            ..Default::default()
        });
    }
    let inspection = if raster {
        f.rewind()?;
        Inspection::Image(image::load(f))
    } else {
        Inspection::binary(&f, mime, page)
    };
    let mut doc = if truncated {
        hex_dump(&bytes)
    } else {
        Document {
            source: Some(Source {
                page: None,
                bytes,
                metadata,
                encoding: Encoding::UTF8,
                text: None,
            }),
            binary: true,
            ..Default::default()
        }
    };
    doc.inspection = Some(inspection);
    Ok(doc)
}

fn decode_error(encoding: Encoding) -> io::Error {
    io::Error::other(msg(
        "Cannot decode as {}. Refresh to restore automatic detection.",
        &[&encoding.label()],
    ))
}

/// Read a search candidate without invoking media previews or guessing a
/// legacy encoding. Keep exactly the snapshot checked by `save_text`.
pub(crate) fn search_text(mut file: fs::File, budget: usize) -> io::Result<Source> {
    let metadata = file.metadata()?;
    if metadata.len() > budget as u64 {
        return Err(io::Error::other(tr(
            "Too many changes. Narrow your search.",
        )));
    }
    if !metadata.is_file() || metadata.nlink() != 1 || metadata.mode() & 0o7200 != 0o200 {
        return Err(io::Error::other(tr(
            "Choose a writable UTF-8 text file without hard links.",
        )));
    }
    let mut prefix = [0; 3];
    let encoding = if metadata.len() >= 3 {
        file.read_exact(&mut prefix)?;
        Encoding::signature(&prefix).unwrap_or(Encoding::UTF8)
    } else {
        Encoding::UTF8
    };
    if encoding.without_bom() != Encoding::UTF8 {
        return Err(decode_error(Encoding::UTF8));
    }
    file.seek(io::SeekFrom::Start(encoding.signature_bytes().len() as u64))?;
    let text = read_utf8(&mut file, String::new(), &[], &metadata)?;
    Ok(Source {
        page: None,
        bytes: Vec::new(),
        text: Some(text),
        encoding,
        metadata,
    })
}

fn read_utf8(
    file: &mut fs::File,
    prefix: String,
    tail: &[u8],
    meta: &fs::Metadata,
) -> io::Result<Rope> {
    let mut tree = RopeBuilder::new();
    tree.append(&prefix);
    let mut buf = vec![0; 64 * 1024];
    buf[..tail.len()].copy_from_slice(tail);
    let mut carry = tail.len();
    let mut remaining = meta.len().saturating_sub(file.stream_position()?);
    while remaining > 0 {
        if crate::platform::process::load_canceled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let count = remaining.min((buf.len() - carry) as u64) as usize;
        let size = count + carry;
        file.read_exact(&mut buf[carry..size])?;
        remaining -= count as u64;
        let part = match std::str::from_utf8(&buf[..size]) {
            Ok(part) => part,
            Err(e) if e.error_len().is_none() && remaining > 0 => {
                std::str::from_utf8(&buf[..e.valid_up_to()]).unwrap()
            }
            Err(_) => return Err(decode_error(Encoding::UTF8)),
        };
        if part
            .chars()
            .any(|c| c.is_control() && !c.is_ascii_whitespace())
        {
            return Err(decode_error(Encoding::UTF8));
        }
        tree.append(part);
        let used = part.len();
        carry = size - used;
        buf.copy_within(used..size, 0);
    }
    let now = file.metadata()?;
    if carry != 0 || meta.len() != now.len() || meta.modified()? != now.modified()? {
        return Err(io::Error::other(tr(
            "The file changed. Refresh to reopen it.",
        )));
    }
    Ok(tree.build())
}

pub fn inspection(source: &Source) -> Option<Inspection> {
    if source.page.is_some() {
        return None;
    }
    match &source.text {
        Some(text) if image::is_svg(&text.chunks().take(4).collect::<String>()) => {
            Some(image::from_svg(text))
        }
        None if image::is_raster(&source.bytes) => Some(image::from_bytes(&source.bytes)),
        _ => None,
    }
    .map(Inspection::Image)
}

impl Source {
    // Preserve legacy byte sequences verbatim for the conflict check.
    fn chunks(&self) -> impl Iterator<Item = &[u8]> {
        let utf8 = self
            .text
            .as_ref()
            .filter(|_| self.encoding.without_bom() == Encoding::UTF8);
        let first = if utf8.is_some() && self.page.is_none_or(|p| p.start == 0) {
            self.encoding.signature_bytes()
        } else {
            &self.bytes
        };
        std::iter::once(first).chain(utf8.into_iter().flat_map(|t| t.chunks().map(str::as_bytes)))
    }

    fn unchanged(&self, file: &mut fs::File) -> io::Result<bool> {
        if let Some(page) = self.page {
            file.seek(io::SeekFrom::Start(page.start))?;
        }
        let mut reader = io::BufReader::with_capacity(64 * 1024, file);
        let mut buf = [0; 8192];
        for chunk in self.chunks() {
            for part in chunk.chunks(buf.len()) {
                let read = &mut buf[..part.len()];
                if let Err(e) = reader.read_exact(read) {
                    if e.kind() == io::ErrorKind::UnexpectedEof {
                        return Ok(false);
                    }
                    return Err(e);
                }
                if read != part {
                    return Ok(false);
                }
            }
        }
        Ok(self.page.is_some() || reader.read(&mut buf[..1])? == 0)
    }
}

pub fn save_text(
    root: &Path,
    path: &Path,
    original: &Source,
    text: Rope,
    encoding: Encoding,
) -> Result<Source, String> {
    if original.page.is_some() && encoding != original.encoding {
        return Err(paged::utf8_required().into());
    }
    let bytes = if encoding.without_bom() == Encoding::UTF8 {
        Vec::new()
    } else {
        encoding.encode(&text.to_string()).ok_or_else(|| {
            msg(
                "Cannot save as {} without losing text. Choose UTF-8.",
                &[&encoding.label()],
            )
        })?
    };
    persist(
        root,
        path,
        original,
        Source {
            page: original
                .page
                .map(|p| p.resized(text.byte_len() as u64, encoding)),
            bytes,
            text: Some(text),
            encoding,
            metadata: original.metadata.clone(),
        },
    )
}

pub(super) const WAIT: &str = "Wait for Files to finish updating, then save again.";

/// Saving cannot recreate a file that a move or Trash took away.
pub(super) fn gone() -> &'static str {
    tr("This file was moved or deleted. Copy your edits before discarding them.")
}

pub fn save(root: &Path, path: &Path, original: &Source, bytes: &[u8]) -> Result<Source, String> {
    if original.page.is_some() {
        return Err(paged::utf8_required().into());
    }
    persist(
        root,
        path,
        original,
        Source {
            page: None,
            bytes: bytes.to_vec(),
            text: None,
            encoding: Encoding::UTF8,
            metadata: original.metadata.clone(),
        },
    )
}

fn persist(
    root: &Path,
    path: &Path,
    original: &Source,
    mut next: Source,
) -> Result<Source, String> {
    let relative = relative_file(root, path)?;
    files::with_project_file(root, relative, |target| {
        let mut current = files::open_no_follow(target)?;
        let metadata = current.metadata()?;
        let old = &original.metadata;
        let changed = || {
            io::Error::other(tr(
                "File changed on disk. Copy your edits before reloading.",
            ))
        };
        if !metadata.is_file()
            || metadata.dev() != old.dev()
            || metadata.ino() != old.ino()
            || original.page.is_some() && !paged::same_version(old, &metadata)
        {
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
        if let Some(page) = original.page {
            paged::copy(&mut current, temp.as_file_mut(), 0..page.start)?;
        }
        {
            let mut out = io::BufWriter::with_capacity(64 * 1024, &mut temp);
            for chunk in next.chunks() {
                out.write_all(chunk)?;
            }
            out.flush()?;
        }
        if let Some(page) = original.page {
            paged::copy(&mut current, temp.as_file_mut(), page.end..page.total)?;
        }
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
        let unchanged = original.unchanged(&mut current)?;
        let latest = target.symlink_metadata()?;
        if !unchanged
            || latest.dev() != metadata.dev()
            || latest.ino() != metadata.ino()
            || latest.mode() != metadata.mode()
            || latest.nlink() != 1
            || original.page.is_some() && !paged::same_version(old, &latest)
        {
            return Err(changed());
        }
        if !files::same_extended_attributes(&current, temp.as_file())? {
            return Err(io::Error::other(tr(
                "This file has extended attributes. Use an editor that preserves them.",
            )));
        }
        // Renaming the staged file may update ctime, used by segmented saves.
        let saved = temp.persist(target)?;
        next.metadata = saved.metadata().unwrap_or(replacement);
        Ok(next)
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
