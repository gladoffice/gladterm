//! Local project files. The caller runs these operations off the UI thread.
mod encoding;
pub(super) mod git;
mod paged;
pub(crate) mod syntax;

use super::{
    image,
    inspection::{self, Inspection},
    media,
};
pub(crate) use crate::chat_view::Column;
use crate::{
    i18n::{msg, tr},
    platform::{
        archive::Kind,
        files::{self, Inspect, Metadata, MetadataExt},
        office,
    },
    video::Video,
};
use crop::{Rope, RopeBuilder};
pub use encoding::Encoding;
pub(super) use paged::same_version;
pub use paged::{Page, Segment, load_segment, segment_location};
use std::{
    fmt::Write,
    fs,
    io::{self, Read, Seek, Write as _},
    ops::Range,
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
    /// A symbolic link is a leaf, even if it points at a folder.
    pub link: bool,
}

impl Entry {
    pub(super) fn read(path: &Path) -> io::Result<Self> {
        let meta = files::link_info(path)?;
        Ok(Self {
            inode: meta.ino(),
            details: Some(Details::new(&meta)),
            path: path.to_owned(),
            is_dir: meta.is_dir(),
            link: meta.is_symlink(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Code,
    Encoded(Encoding),
    Pdf(usize),
    History,
    Diff(Option<String>),
    /// Two commits, the older one first.
    Compare(String, String),
}

#[derive(Clone, Debug)]
pub struct Source {
    pub page: Option<Page>,
    pub bytes: Vec<u8>,
    pub text: Option<Rope>,
    pub encoding: Encoding,
    /// The user picked the encoding, so do not detect it again.
    chosen: bool,
    /// None until a new document is saved for the first time.
    metadata: Option<Metadata>,
}

#[derive(Debug, Default)]
pub struct Document {
    pub(super) history: Option<Box<git::History>>,
    pub(super) patch: Option<Box<git::Patch>>,
    pub source: Option<Source>,
    pub inspection: Option<Inspection>,
    pub rows: Vec<Row>,
    /// The file behind a partial preview, to notice when it changes.
    pub(super) metadata: Option<Metadata>,
    pub truncated: bool,
    pub binary: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Row {
    pub text: String,
    pub spans: Vec<(Range<usize>, crate::theme::syntax::Ink)>,
    pub commit: Option<String>,
    pub metadata: String,
    /// What to copy when tabs or invisible characters look different.
    pub(super) original: Option<Box<str>>,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) struct Details {
    pub(super) mode: u32,
    pub bytes: Option<u64>,
}

impl Details {
    pub(super) fn new(meta: &Metadata) -> Self {
        Self {
            mode: meta.mode(),
            bytes: meta.is_file().then_some(meta.len()),
        }
    }

    pub fn permissions(self) -> String {
        // The file type in st_mode.
        let kind = match self.mode & 0o170000 {
            0o040000 => "d",
            0o120000 => "l",
            _ => "-",
        };
        let mut text = String::from(kind);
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
        format!("{text}  {:04o}", self.mode & 0o7777)
    }

    pub fn size(self) -> Option<String> {
        self.bytes.map(byte_size)
    }
}

pub(crate) fn byte_size(bytes: u64) -> String {
    let mut value = bytes as f64;
    for unit in ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        if value < 1024. {
            break;
        }
        value /= 1024.;
        if value < 1024. {
            return format!("{value:.1} {unit}");
        }
    }
    format!("{bytes} B")
}

/// Whether an open document has to read its file again. Without the file, it keeps
/// what it shows. The file may only have moved, a program writes it again, or its
/// folder or network is away.
pub(super) fn changed_on_disk(old: &Metadata, root: &Path, path: &Path) -> bool {
    let Ok(relative) = relative_file(root, path) else {
        return true;
    };
    files::with_project_file(root, relative, files::link_info).is_ok_and(|now| {
        now.dev() != old.dev()
            || now.ino() != old.ino()
            || now.len() != old.len()
            || now.modified().ok() != old.modified().ok()
    })
}

/// What an open document should do after its file was reported as changed.
#[derive(Debug)]
pub(super) enum Reread {
    Same,
    /// Only the metadata changed.
    Touched(Arc<Source>),
    Text(Arc<Source>, Option<Arc<Inspection>>),
    /// Load it again. The file is binary or unreadable.
    Other,
}

/// Read a changed text file without replacing the open document. Skip the new
/// content if local edits have to be resolved first.
pub(super) fn reread(source: &Source, root: &Path, path: &Path, edited: bool) -> Reread {
    if !changed_on_disk(source.metadata(), root, path) {
        return Reread::Same;
    }
    if let Some(metadata) = source.touched(root, path) {
        return Reread::Touched(Arc::new(Source {
            metadata: Some(metadata),
            ..source.clone()
        }));
    }
    if edited || source.text.is_none() {
        return Reread::Other;
    }
    let read = |view| {
        let doc = load_view(root, Some(path), view)?;
        let Some(mut next) = doc.source.filter(|next| next.text.is_some()) else {
            return Ok(Reread::Other);
        };
        if let (Some(old), Some(page)) = (source.page, next.page)
            && old.start > 0
        {
            let at = old.start.min(page.total - 1);
            next = load_segment(root, path, &next, Segment::At(at))?;
        }
        Ok::<_, String>(Reread::Text(Arc::new(next), doc.inspection.map(Arc::new)))
    };
    let chosen = source
        .chosen
        .then(|| View::Encoded(source.encoding.without_bom()));
    // The file can change again during the read.
    chosen
        .into_iter()
        .chain([View::Code])
        .flat_map(|view| std::iter::repeat_n(view, 3))
        .find_map(|view| read(view).ok())
        .unwrap_or_else(|| {
            // It can also be gone by now.
            if changed_on_disk(source.metadata(), root, path) {
                Reread::Other
            } else {
                Reread::Same
            }
        })
}

impl Source {
    /// A new document without a file.
    pub(super) fn blank() -> Self {
        Self {
            page: None,
            bytes: Vec::new(),
            text: Some(Rope::new()),
            encoding: Encoding::UTF8,
            chosen: false,
            metadata: None,
        }
    }

    pub(super) fn is_new(&self) -> bool {
        self.metadata.is_none()
    }

    fn metadata(&self) -> &Metadata {
        self.metadata.as_ref().expect("a source read from a file")
    }

    /// The new metadata of a file whose content is still the same. A page says
    /// nothing about the rest of its file.
    fn touched(&self, root: &Path, path: &Path) -> Option<Metadata> {
        if self.page.is_some() {
            return None;
        }
        let relative = relative_file(root, path).ok()?;
        files::with_project_file(root, relative, |target| {
            let mut file = files::open_no_follow(target)?;
            let metadata = file.info()?;
            let same = metadata.is_file()
                && metadata.len() == self.metadata().len()
                && self.unchanged(&mut file)?
                && paged::same_version(&metadata, &file.info()?);
            Ok(same.then_some(metadata))
        })
        .ok()?
    }

    pub(super) fn details(&self) -> Details {
        Details::new(self.metadata())
    }

    pub(super) fn inode(&self) -> u64 {
        self.metadata().ino()
    }
}

impl Row {
    pub(super) fn copy_text(&self) -> String {
        self.original.as_deref().unwrap_or(&self.text).to_owned()
    }
}

impl Entry {
    pub(super) fn fetch_details(&self) -> Option<Details> {
        let meta = files::link_info(&self.path).ok()?;
        self.identifies(&meta).then(|| Details::new(&meta))
    }

    /// Whether the path still leads to the entry that was listed.
    pub(super) fn identifies(&self, meta: &Metadata) -> bool {
        self.inode == meta.ino()
            && if self.is_dir {
                meta.is_dir()
            } else if self.link {
                meta.is_symlink()
            } else {
                meta.is_file()
            }
    }
}

#[cfg(test)]
fn load_dir(path: &Path) -> Result<Vec<Arc<Entry>>, String> {
    list_directory(path, |_| {})
}

/// Files shows folders, regular files and links, but no pipes or devices.
pub(super) fn listed(entry: &fs::DirEntry) -> io::Result<Option<fs::FileType>> {
    if entry.file_name() == ".git" {
        return Ok(None);
    }
    match entry.file_type() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        result => result.map(|ty| (ty.is_file() || ty.is_dir() || ty.is_symlink()).then_some(ty)),
    }
}

/// Show a small sorted prefix while a slow listing runs. Only the complete
/// directory is committed to the tree on refresh, preserving existing rows.
pub(super) fn list_directory(
    path: &Path,
    mut preview: impl FnMut(&[Arc<Entry>]),
) -> Result<Vec<Arc<Entry>>, String> {
    let error = |e: io::Error| msg("Cannot list {}. {}", &[&path.display(), &e]);
    let mut entries = Vec::new();
    let inodes = files::Inodes::read(path);
    let sort = |items: &mut Vec<Arc<Entry>>| {
        items.sort_unstable_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.path.cmp(&b.path)));
    };
    for entry in fs::read_dir(path).map_err(error)? {
        if crate::platform::process::load_canceled() {
            return Err(error(io::ErrorKind::Interrupted.into()));
        }
        let entry = entry.map_err(error)?;
        if let Some(ty) = listed(&entry).map_err(error)? {
            // At a directory mount point readdir reports the covered inode.
            // Regular files need no stat until selected.
            let meta = ty.is_dir().then(|| entry.info().ok()).flatten();
            entries.push(Arc::new(Entry {
                details: meta.as_ref().map(Details::new),
                inode: meta.map_or_else(|| inodes.of(&entry), |meta| meta.ino()),
                path: entry.path(),
                is_dir: ty.is_dir(),
                link: ty.is_symlink(),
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
        View::Compare(from, to) => git::compare(root, relative, &from, &to),
    }
}

/// The moving part of a Live Photo, if this is one.
pub(super) fn live_video(root: &Path, photo: &Path) -> Option<Video> {
    let relative = relative_file(root, photo).ok()?;
    files::with_project_file(root, relative, |photo| Ok(media::live(photo))).ok()?
}

/// Read a whole picture to edit it. A preview keeps only the start of its file.
pub(super) fn load_picture(root: &Path, path: &Path) -> Result<(Source, image::Picture), String> {
    let relative = relative_file(root, path)?;
    files::with_project_file(root, relative, |target| {
        let file = files::open_no_follow(target)?;
        let metadata = file.info()?;
        if !metadata.is_file() {
            return Err(io::Error::other(tr("Choose a regular file.")));
        }
        let bytes = image::read(file)?;
        let picture = image::from_bytes(&bytes);
        let source = Source {
            page: None,
            bytes,
            text: None,
            encoding: Encoding::UTF8,
            chosen: false,
            metadata: Some(metadata),
        };
        Ok((source, picture))
    })
    .map_err(|e| msg("Cannot preview {}. {}", &[&path.display(), &e]))
}

fn preview(path: &Path, kind: View) -> io::Result<Document> {
    let mut f = files::open_no_follow(path)?;
    let metadata = f.info()?;
    if !metadata.is_file() {
        return Err(io::Error::other(tr("Choose a regular file.")));
    }
    let mut bytes = Vec::new();
    (&mut f).take(BYTES as u64 + 1).read_to_end(&mut bytes)?;
    let raster = image::is_raster(&bytes);
    let mime = inspection::mime(&bytes);
    let office = mime.and_then(|mime| office::document(&f, mime));
    let media = raster
        || office.is_some_and(|mime| mime != office::RTF)
        || mime.is_some_and(|m| media::supports(m) || Kind::supports(m));
    let truncated = bytes.len() > BYTES;
    let page = if let View::Pdf(page) = kind { page } else { 1 };
    let decoded = if let View::Encoded(encoding) = kind {
        let decoded = text_in(encoding, &bytes, truncated);
        Some(decoded.ok_or_else(|| decode_error(encoding))?)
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
        let utf8 = encoding.without_bom() == Encoding::UTF8;
        let text = if !truncated {
            Ok(Rope::from(prefix))
        } else if utf8 {
            // A partial decode may leave the first bytes of a scalar unread.
            let used = prefix.len() + encoding.signature_bytes().len();
            read_utf8(&mut f, prefix, &bytes[used..], &metadata)
        } else {
            (&mut f)
                .take(metadata.len().saturating_sub(bytes.len() as u64) + 1)
                .read_to_end(&mut bytes)?;
            encoding
                .decode(&bytes, false)
                .map(Rope::from)
                .ok_or_else(|| decode_error(encoding))
        };
        match text {
            // Only the start of the file looked like text. Show its bytes
            // unless the user chose the encoding.
            Err(e)
                if e.kind() == io::ErrorKind::InvalidData && !matches!(kind, View::Encoded(_)) => {}
            text => {
                let source = Source {
                    page: None,
                    text: Some(text?),
                    // The rope itself is the exact disk snapshot for UTF-8.
                    bytes: if utf8 { Vec::new() } else { bytes },
                    metadata: Some(metadata),
                    encoding,
                    chosen: matches!(kind, View::Encoded(_)),
                };
                let inspection = match office {
                    Some(mime) if matches!(kind, View::Pdf(_)) => {
                        Some(Inspection::office(&f, mime, page))
                    }
                    _ => inspection(&source),
                };
                return Ok(Document {
                    inspection,
                    source: Some(source),
                    ..Default::default()
                });
            }
        }
    }
    let inspection = if raster {
        f.rewind()?;
        Inspection::Image(image::load(f))
    } else if let Some(mime) = office {
        Inspection::office(&f, mime, page)
    } else {
        Inspection::binary(&f, &bytes, mime, page)
    };
    let mut doc = if truncated {
        Document {
            metadata: Some(metadata),
            ..hex_dump(&bytes)
        }
    } else {
        Document {
            source: Some(Source {
                page: None,
                bytes,
                metadata: Some(metadata),
                encoding: Encoding::UTF8,
                chosen: false,
                text: None,
            }),
            binary: true,
            ..Default::default()
        }
    };
    doc.inspection = Some(inspection);
    Ok(doc)
}

/// Text in an encoding that the user chose.
pub(super) fn text_in(
    encoding: Encoding,
    bytes: &[u8],
    truncated: bool,
) -> Option<(Encoding, String)> {
    let encoding = Encoding::signature(bytes)
        .filter(|e| e.without_bom() == encoding)
        .unwrap_or(encoding);
    Some((encoding, encoding.decode(bytes, truncated)?))
}

pub(super) fn decode_error(encoding: Encoding) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        msg(
            "Cannot decode as {}. Refresh to restore automatic detection.",
            &[&encoding.label()],
        ),
    )
}

/// Read a search candidate without invoking media previews or guessing a
/// legacy encoding. Keep exactly the snapshot checked by `save_text`.
pub(crate) fn search_text(mut file: fs::File, budget: usize) -> io::Result<Source> {
    let metadata = file.info()?;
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
        chosen: false,
        metadata: Some(metadata),
    })
}

fn read_utf8(
    file: &mut fs::File,
    prefix: String,
    tail: &[u8],
    meta: &Metadata,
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
    let now = file.info()?;
    // Text appended to a busy log does not affect the part already read.
    if carry != 0
        || now.len() < meta.len()
        || now.len() == meta.len() && meta.modified()? != now.modified()?
    {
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
        Some(text) if image::holds_svg(text) => Some(Inspection::Image(image::from_svg(text))),
        // The preview looks at the same bytes, where a byte order mark counts.
        Some(_)
            if inspection::mime(
                &source
                    .chunks()
                    .flatten()
                    .take(5)
                    .copied()
                    .collect::<Vec<_>>(),
            ) == Some(office::RTF)
                && office::installed() =>
        {
            Some(Inspection::Convertible)
        }
        // The bytes show themselves.
        _ => None,
    }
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
    convert_text(root, path, original, text, encoding, false)
}

pub(super) fn rewrite_warning(encoding: Encoding) -> String {
    msg(
        "Saving as {} could also change bytes that you did not edit. In the Editor, convert to UTF-8, or to {} to save anyway.",
        &[&encoding.label(), &encoding.label()],
    )
}

/// Save text. Without `rewrite`, refuse to change bytes that nobody edited:
/// some encodings have several byte sequences for one character.
pub(super) fn convert_text(
    root: &Path,
    path: &Path,
    original: &Source,
    text: Rope,
    encoding: Encoding,
    rewrite: bool,
) -> Result<Source, String> {
    if original.page.is_some() && encoding != original.encoding {
        return Err(paged::utf8_required().into());
    }
    let bytes = if encoding.without_bom() == Encoding::UTF8 {
        Vec::new()
    } else {
        let bytes = encoding.encode(&text.to_string()).ok_or_else(|| {
            msg(
                "Cannot save as {} without losing text. Choose UTF-8.",
                &[&encoding.label()],
            )
        })?;
        if !rewrite
            && encoding == original.encoding
            && let Some(old) = &original.text
            && encoding.encode(&old.to_string()).as_ref() != Some(&original.bytes)
        {
            return Err(rewrite_warning(encoding));
        }
        bytes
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
            chosen: original.chosen || encoding != original.encoding,
            metadata: original.metadata.clone(),
        },
    )
}

pub(super) const WAIT: &str = "Wait for Files to finish updating, then save again.";

/// Saving cannot recreate a file that a move or Trash took away.
pub(super) fn gone() -> &'static str {
    tr("This file was moved or deleted. Copy your edits before discarding them.")
}

/// Refresh the viewer from the saved bytes without replacing the Hex buffer.
pub(super) fn save_hex(
    root: &Path,
    path: &Path,
    original: &Source,
    bytes: &[u8],
) -> Result<(Source, Option<Arc<Inspection>>), String> {
    let source = save(root, path, original, bytes)?;
    let inspection = load_view(root, Some(path), View::Code)
        .ok()
        .filter(|doc| doc.source.as_ref().is_some_and(|s| s.bytes == bytes))
        .and_then(|doc| doc.inspection)
        .map(Arc::new);
    Ok((source, inspection))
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
            chosen: false,
            metadata: original.metadata.clone(),
        },
    )
}

/// Write a new file under its own name. A failed one stays, because another
/// program could put its own there just before a removal.
fn create_directly(
    target: &Path,
    write: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<fs::File> {
    let mut file = fs::File::create_new(target)?;
    write(&mut file).map_err(|error| {
        let text = msg("An incomplete file stays under this name. {}", &[&error]);
        io::Error::new(error.kind(), text)
    })?;
    Ok(file)
}

#[cfg(test)]
#[test]
fn a_new_file_that_cannot_be_written_stays_and_is_named() -> io::Result<()> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("new");
    let full = |file: &mut fs::File| {
        file.write_all(b"half")?;
        Err(io::ErrorKind::StorageFull.into())
    };
    let error = create_directly(&path, full).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::StorageFull);
    assert!(error.to_string().contains("incomplete file"));
    assert_eq!(fs::read(&path)?, b"half");
    // The name is taken now, and nothing replaces what is there.
    let error = create_directly(&path, |_| Ok(())).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read(&path)?, b"half");
    Ok(())
}

/// Save a new document. This never replaces or removes another file. The name
/// appears with the whole text or not at all, if the file system can do that.
fn create(root: &Path, path: &Path, relative: &Path, source: &Source) -> Result<Metadata, String> {
    files::with_project_file(root, relative, |target| {
        #[cfg_attr(windows, allow(unused_mut))]
        let mut new = tempfile::Builder::new();
        #[cfg(unix)]
        new.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
        let write = |file: &mut fs::File| {
            for chunk in source.chunks() {
                file.write_all(chunk)?;
            }
            files::sync(file)
        };
        let mut temp = new.tempfile_in(target.parent().unwrap())?;
        write(temp.as_file_mut())?;
        let file = match temp.persist_noclobber(target) {
            Ok(file) => file,
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => return Err(e.error),
            // This file system may lack such a rename, as FAT does on a Mac.
            Err(e) => {
                // The disk may have no room for the text twice.
                drop(e);
                create_directly(target, write)?
            }
        };
        file.info()
    })
    .map_err(|error| msg("Cannot save {}. {}", &[&path.display(), &error]))
}

/// Whether a new file of `ours`, as user and group, can take the place of one
/// with this mode and owner. Special permission bits would not survive.
fn may_replace(mode: u32, owner: (u32, u32), ours: (u32, u32)) -> bool {
    mode & 0o7200 == 0o200 && owner == ours
}

fn persist(
    root: &Path,
    path: &Path,
    original: &Source,
    mut next: Source,
) -> Result<Source, String> {
    let relative = relative_file(root, path)?;
    let Some(old) = &original.metadata else {
        next.metadata = Some(create(root, path, relative, &next)?);
        return Ok(next);
    };
    files::with_project_file(root, relative, |target| {
        let mut current = files::open_no_follow(target)?;
        let metadata = current.info()?;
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
        let replacement = temp.as_file().info()?;
        let owner = |file: &Metadata| (file.uid(), file.gid());
        if metadata.nlink() != 1
            || !may_replace(metadata.mode(), owner(&metadata), owner(&replacement))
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
        files::sync(temp.as_file())?;
        let replacement = temp.as_file().info()?;

        // Compare again after staging. An uncooperative writer may still race rename.
        // The lock keeps two GladTerm windows from saving at the same time.
        let _lock = files::lock_to_save(&current).map_err(|error| match error {
            fs::TryLockError::WouldBlock => changed(),
            fs::TryLockError::Error(error) if error.kind() == io::ErrorKind::TimedOut => {
                io::Error::other(tr("Wait for Files to finish updating, then save again."))
            }
            fs::TryLockError::Error(error) => error,
        })?;
        let unchanged = original.unchanged(&mut current)?;
        let latest = files::link_info(target)?;
        if !unchanged
            || latest.dev() != metadata.dev()
            || latest.ino() != metadata.ino()
            || latest.mode() != metadata.mode()
            || latest.nlink() != 1
            || original.page.is_some() && !paged::same_version(old, &latest)
        {
            return Err(changed());
        }
        if !files::keep_extended_attributes(&current, temp.as_file())? {
            return Err(io::Error::other(tr(
                "This file has extended attributes. Use an editor that preserves them.",
            )));
        }
        // Renaming the staged file may update ctime, used by segmented saves.
        let saved = files::replace(temp, target)?;
        next.metadata = Some(saved.info().unwrap_or(replacement));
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
        let original =
            (!clipped && text != line && !line.chars().any(|c| c.is_control() && c != '\t'))
                .then(|| line.into());
        doc.rows.push(Row {
            text,
            original,
            ..Default::default()
        });
    }
    doc
}

fn display(line: &str, truncated: &mut bool) -> String {
    let text = line.replace('\t', "    ").replace(char::is_control, "�");
    let mut text = super::mark_directions(&text).into_owned();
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
pub(super) mod tests;
