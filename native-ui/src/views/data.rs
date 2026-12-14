//! Read-only local previews. The caller runs these operations off the UI thread.
mod git;

use crate::worker::rich::{Ink, Line, syntax::Syntax};
use gladterm_plugin::Block;
use std::{
    fmt::Write,
    fs::{self, File},
    io::{self, Read},
    ops::Range,
    os::unix::fs::OpenOptionsExt,
    path::{Component, Path, PathBuf},
};

pub(super) const MAX_ENTRIES: usize = 2048;
const BYTES: usize = 256 * 1024;
const ROWS: usize = 4096;
const WIDTH: usize = 4096;
const HEX_WIDTH: usize = 8;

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

#[derive(Debug, Default)]
pub struct Document {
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
    pub(super) fn copy_text(&self) -> String {
        self.tabbed.as_deref().unwrap_or(&self.text).to_owned()
    }
}

pub fn load_dir(path: &Path) -> Result<Vec<Entry>, String> {
    let error = |e: io::Error| format!("Cannot list {}. {e}", path.display());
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

pub fn load_view(root: &Path, file: Option<&Path>, kind: View) -> Result<Document, String> {
    let relative = file
        .map(|path| {
            path.strip_prefix(root)
                .ok()
                .filter(|p| {
                    !p.as_os_str().is_empty()
                        && p.components().all(|c| matches!(c, Component::Normal(_)))
                })
                .ok_or("Choose a file inside this folder.")
        })
        .transpose()?;
    match kind {
        View::Code | View::Hex => {
            let path = file.ok_or("Choose a file to preview.")?;
            preview(path, kind == View::Hex)
                .map_err(|e| format!("Cannot preview {}. {e}", path.display()))
        }
        View::History => git::history(root, relative),
        View::Diff(id) => git::diff(root, relative, id.as_deref()),
    }
}

fn preview(path: &Path, hex: bool) -> io::Result<Document> {
    // Recheck the opened file. It may have changed since the tree was expanded.
    let f = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)?;
    if !f.metadata()?.is_file() {
        return Err(io::Error::other("Choose a regular file."));
    }
    let limit = if hex { HEX_WIDTH * ROWS } else { BYTES };
    let mut bytes = Vec::new();
    f.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    let truncated = bytes.len() > limit;
    bytes.truncate(limit);
    if hex || bytes.contains(&0) {
        return Ok(hex_dump(&bytes, truncated));
    }
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        // A byte limit inside the final character doesn't make a file binary.
        Err(err) if truncated && err.error_len().is_none() => {
            std::str::from_utf8(&bytes[..err.valid_up_to()]).unwrap()
        }
        Err(_) => return Ok(hex_dump(&bytes, truncated)),
    };
    let mut document = lines(text, truncated);
    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
        highlight(ext, &mut document.rows);
    }
    Ok(document)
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

fn highlight(ext: &str, rows: &mut [Row]) {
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
    }
}

#[cfg(test)]
mod tests;
