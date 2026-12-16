//! Local project files. The caller runs these operations off the UI thread.
mod git;

use crate::{
    i18n::{msg, tr},
    platform::files,
    worker::rich::{Ink, Line, syntax::Syntax},
};
use gladterm_plugin::Block;
use std::{
    fmt::Write,
    fs,
    io::{self, Read, Write as _},
    ops::Range,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
};

pub(super) const MAX_ENTRIES: usize = 2048;
const BYTES: usize = 256 * 1024;
const ROWS: usize = 4096;
const WIDTH: usize = 4096;
pub(super) const HEX_WIDTH: usize = 8;

#[derive(Debug, Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub is_dir: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum View {
    Code,
    Hex,
    History,
    Diff(Option<String>),
}

#[derive(Clone, Debug)]
pub struct Source {
    pub bytes: Vec<u8>,
    metadata: fs::Metadata,
}

#[derive(Debug, Default)]
pub struct Document {
    pub source: Option<Source>,
    pub rows: Vec<Row>,
    pub truncated: bool,
    pub binary: bool,
}

#[derive(Debug, Default)]
pub struct Row {
    pub text: String,
    pub spans: Vec<(Range<usize>, u32)>,
    pub commit: Option<String>,
    pub metadata: String,
    tabbed: Option<Box<str>>,
}

impl Row {
    pub(crate) fn plain(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }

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
            entries.push(Entry {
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
        View::Code | View::Hex => {
            let path = relative.ok_or_else(|| tr("Choose a file to preview."))?;
            files::with_project_file(root, path, |p| preview(p, kind == View::Hex))
                .map_err(|e| msg("Cannot preview {}. {}", &[&path.display(), &e]))
        }
        View::History => git::history(root, relative),
        View::Diff(id) => git::diff(root, relative, id.as_deref()),
    }
}

fn preview(path: &Path, hex: bool) -> io::Result<Document> {
    let f = files::open_no_follow(path)?;
    let metadata = f.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::other(tr("Choose a regular file.")));
    }
    let limit = if hex { HEX_WIDTH * ROWS } else { BYTES };
    let mut bytes = Vec::new();
    f.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    let truncated = bytes.len() > limit;
    bytes.truncate(limit);
    let mut doc = render(path, &bytes, hex, truncated);
    // The preview may clip long lines. Only original, complete bytes can be edited.
    if !truncated && (!doc.binary || bytes.len() <= HEX_WIDTH * ROWS) {
        doc.source = Some(Source { bytes, metadata });
    }
    Ok(doc)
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
        current.try_lock().map_err(io::Error::from)?;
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
        if files::has_extended_attributes(&current)?
            || files::has_extended_attributes(temp.as_file())?
        {
            return Err(io::Error::other(tr(
                "This file has extended attributes. Use an editor that preserves them.",
            )));
        }
        temp.persist(target)?;
        Ok(Source {
            bytes: bytes.to_vec(),
            metadata: replacement,
        })
    })
    .map_err(|error| msg("Cannot save {}. {}", &[&path.display(), &error]))
}

fn render(path: &Path, bytes: &[u8], hex: bool, truncated: bool) -> Document {
    if hex || bytes.contains(&0) {
        return hex_dump(bytes, truncated);
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => text,
        // A byte limit inside the final character doesn't make a file binary.
        Err(err) if truncated && err.error_len().is_none() => {
            std::str::from_utf8(&bytes[..err.valid_up_to()]).unwrap()
        }
        Err(_) => return hex_dump(bytes, truncated),
    };
    let mut document = lines(text, truncated);
    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
        highlight(ext, &mut document.rows);
    }
    document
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

pub(crate) fn highlight(ext: &str, rows: &mut [Row]) {
    // Match the Reader's parse budget. Leave the rest of the preview plain.
    let mut bytes = 0;
    let blocks: Vec<_> = rows
        .iter()
        .take_while(|row| {
            bytes += row.text.len() + 1;
            bytes <= 32768
        })
        .map(|row| Block {
            text: row.text.clone(),
            style: String::new(),
            links: vec![],
        })
        .collect();
    let mut painted = Vec::new();
    painted.resize_with(blocks.len(), Line::default);
    Syntax::default().paint(ext, &blocks, &mut painted);
    for (row, line) in rows.iter_mut().zip(painted) {
        for (span, ink) in line.spans {
            let color = match ink {
                Ink::Keyword => 0xd4adff,
                Ink::Function => 0x88c8ff,
                Ink::Type => 0x72e0ce,
                Ink::String => 0xb9df91,
                Ink::Number => 0xffc18c,
                Ink::Comment => 0x91a3ba,
                Ink::Property => 0xffdd9d,
                _ => continue,
            };
            row.spans.push((span, color));
        }
    }
}

fn hex_dump(bytes: &[u8], truncated: bool) -> Document {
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
            let spans = vec![(0..8, 0x91a3ba), (ascii..text.len(), 0xb9df91)];
            Row {
                text,
                spans,
                ..Default::default()
            }
        })
        .collect();
    Document {
        rows,
        truncated: truncated || bytes.len() > HEX_WIDTH * ROWS,
        binary: true,
        source: None,
    }
}

#[cfg(test)]
mod tests;
