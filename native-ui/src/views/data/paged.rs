//! Seek by byte without building a line index. Each anchor chooses the same
//! nearby line break from either direction. A single line can span many pages.
use super::{Encoding, Source, files, msg, relative_file, tr};
use crate::{
    chat_view::{Column, near_column},
    platform::{
        files::{Inspect, Metadata, MetadataExt},
        process::load_canceled,
    },
};
use crop::Rope;
use gladterm_control::file::read_exact_at;
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    ops::Range,
    path::Path,
};

pub(super) const THRESHOLD: u64 = 64 * 1024 * 1024;
const STEP: u64 = 2 * 1024 * 1024;
const LOOK: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Page {
    // Half-open disk byte range, including the BOM on the first page.
    pub start: u64,
    pub end: u64,
    pub total: u64,
}

#[derive(Clone, Copy, Debug)]
pub enum Segment {
    Previous,
    Next,
    At(u64),
}

impl Page {
    pub(super) fn resized(self, size: u64, encoding: Encoding) -> Self {
        let bom = if self.start == 0 {
            encoding.signature_bytes().len() as u64
        } else {
            0
        };
        let end = self.start + size + bom;
        Self {
            start: self.start,
            end,
            total: self.total - self.end + end,
        }
    }
}

pub(super) fn utf8_required() -> &'static str {
    tr("Large files require UTF-8. Convert a copy to UTF-8 before editing.")
}

fn changed() -> io::Error {
    io::Error::other(tr("The file changed. Refresh to reopen it."))
}

pub(in crate::views) fn same_version(old: &Metadata, new: &Metadata) -> bool {
    old.dev() == new.dev()
        && old.ino() == new.ino()
        && old.len() == new.len()
        && old.mtime() == new.mtime()
        && old.mtime_nsec() == new.mtime_nsec()
        && old.ctime() == new.ctime()
        && old.ctime_nsec() == new.ctime_nsec()
}

pub(super) fn copy(from: &mut File, to: &mut File, range: Range<u64>) -> io::Result<()> {
    let count = range.end - range.start;
    from.seek(SeekFrom::Start(range.start))?;
    if io::copy(&mut from.take(count), to)? != count {
        return Err(changed());
    }
    Ok(())
}

fn boundary(file: &File, anchor: u64, total: u64) -> io::Result<u64> {
    if anchor == 0 {
        return Ok(0);
    }
    if anchor + LOOK >= total {
        return Ok(total);
    }
    let mut bytes = vec![0; LOOK as usize + 1];
    read_exact_at(file, &mut bytes, anchor - 1)?;
    if let Some(i) = bytes.iter().position(|&b| b == b'\n') {
        return Ok(anchor + i as u64);
    }
    // A valid UTF-8 character has at most three continuation bytes.
    let count = bytes[1..4]
        .iter()
        .take_while(|&&b| b & 0xc0 == 0x80)
        .count();
    Ok(anchor + count as u64)
}

fn containing(file: &File, at: u64, total: u64) -> io::Result<Page> {
    if at >= total {
        return Err(changed());
    }
    let anchor = at / STEP * STEP;
    let cut = boundary(file, anchor, total)?;
    let (start, end) = if cut > at {
        (boundary(file, anchor - STEP, total)?, cut)
    } else {
        (cut, boundary(file, anchor + STEP, total)?)
    };
    Ok(Page { start, end, total })
}

fn read(file: &File, metadata: Metadata, encoding: Encoding, page: Page) -> io::Result<Source> {
    let mut bytes = vec![0; (page.end - page.start) as usize];
    read_exact_at(file, &mut bytes, page.start)?;
    if !same_version(&metadata, &file.info()?) {
        return Err(changed());
    }
    let decoder = if page.start == 0 {
        encoding
    } else {
        Encoding::UTF8
    };
    let text = decoder
        .decode(&bytes, false)
        .ok_or_else(|| io::Error::other(utf8_required()))?;
    Ok(Source {
        page: Some(page),
        text: Some(Rope::from(text)),
        bytes: Vec::new(),
        encoding,
        chosen: false,
        metadata: Some(metadata),
    })
}

pub(super) fn first(file: &File, metadata: Metadata, encoding: Encoding) -> io::Result<Source> {
    if encoding.without_bom() != Encoding::UTF8 {
        return Err(io::Error::other(utf8_required()));
    }
    let page = containing(file, 0, metadata.len())?;
    read(file, metadata, encoding, page)
}

pub fn load_segment(
    root: &Path,
    path: &Path,
    original: &Source,
    target: Segment,
) -> Result<Source, String> {
    let relative = relative_file(root, path)?;
    files::with_project_file(root, relative, |target_path| {
        let file = files::open_no_follow(target_path)?;
        let metadata = file.info()?;
        if !same_version(original.metadata(), &metadata) {
            return Err(changed());
        }
        let old = original.page.unwrap();
        // Keep adjacent pages contiguous even if an edit shifted the
        // boundary. Probe past small edits so one byte isn't its own page.
        let page = match target {
            Segment::At(at) => containing(&file, at, old.total)?,
            Segment::Previous => {
                let at = old.start.saturating_sub(LOOK + 1);
                Page {
                    end: old.start,
                    ..containing(&file, at, old.total)?
                }
            }
            Segment::Next => {
                let at = (old.end + LOOK).min(old.total - 1);
                Page {
                    start: old.end,
                    ..containing(&file, at, old.total)?
                }
            }
        };
        read(&file, metadata, original.encoding, page)
    })
    .map_err(|e| msg("Cannot preview {}. {}", &[&relative.display(), &e]))
}

/// Find a column as `offset_of` does in a small file.
fn character_offset(file: &File, start: u64, total: u64, column: usize) -> io::Result<u64> {
    let mut bytes = vec![0; 128 * 1024];
    let (mut at, mut units, mut before) = (start, 0, 0);
    while at < total {
        if load_canceled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let size = (total - at).min(bytes.len() as u64) as usize;
        read_exact_at(file, &mut bytes[..size], at)?;
        if at == start {
            let line = bytes[..size].split(|&b| b == b'\n').next().unwrap();
            let line = line.utf8_chunks().next().map_or("", |chunk| chunk.valid());
            if let Some(near) = near_column(line.strip_suffix('\r').unwrap_or(line), column) {
                return Ok(start + near as u64);
            }
        }
        for (i, &byte) in bytes[..size].iter().enumerate() {
            let place = at + i as u64;
            if byte == b'\n' {
                return Ok(place - u64::from(before == b'\r'));
            }
            // Count each character at its first byte.
            if byte & 0xc0 != 0x80 {
                if units >= column {
                    return Ok(place);
                }
                units += 1 + usize::from(byte >= 0xf0);
            }
            before = byte;
        }
        at += size as u64;
    }
    Ok(total)
}

// Count line endings in bounded blocks, even for a multi-gigabyte single line.
fn offset(mut file: File, original: &Source, line: usize, column: Column) -> io::Result<u64> {
    let mut rows = line.saturating_sub(1);
    let mut position = original.encoding.signature_bytes().len() as u64;
    let total = original.metadata().len();
    file.seek(SeekFrom::Start(position))?;
    let mut bytes = vec![0; 128 * 1024];
    'lines: while rows > 0 && position < total {
        if load_canceled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let size = (total - position).min(bytes.len() as u64) as usize;
        file.read_exact(&mut bytes[..size])?;
        for (i, &byte) in bytes[..size].iter().enumerate() {
            if byte == b'\n' {
                rows -= 1;
                if rows == 0 {
                    position += i as u64 + 1;
                    break 'lines;
                }
            }
        }
        position += size as u64;
    }
    if rows > 0 && matches!(column, Column::Characters(_)) {
        let last = line - rows;
        return Err(io::Error::other(msg("Use a line from 1 to {}.", &[&last])));
    }
    match column {
        Column::Bytes(bytes) => Ok(position.saturating_add(bytes as u64)),
        Column::Characters(count) => character_offset(&file, position, total, count),
    }
}

pub fn segment_location(
    root: &Path,
    path: &Path,
    original: &Source,
    line: usize,
    column: Column,
) -> Result<(Source, usize, usize), String> {
    let relative = relative_file(root, path)?;
    let at = files::with_project_file(root, relative, |p| {
        let file = files::open_no_follow(p)?;
        if !same_version(original.metadata(), &file.info()?) {
            return Err(changed());
        }
        offset(file, original, line, column)
    })
    .map_err(|e| msg("Cannot preview {}. {}", &[&relative.display(), &e]))?;
    // A stale search hit points at most to the final byte. A caret can also
    // rest at EOF, on the last page.
    let last = original.page.unwrap().total.saturating_sub(1);
    let source = load_segment(root, path, original, Segment::At(at.min(last)))?;
    let at = match column {
        Column::Bytes(_) => at.min(last),
        Column::Characters(_) => at,
    };
    let text = source.text.as_ref().unwrap();
    let start = source
        .page
        .unwrap()
        .start
        .max(source.encoding.signature_bytes().len() as u64);
    let mut local = (at.saturating_sub(start) as usize).min(text.byte_len());
    while !text.is_char_boundary(local) {
        local -= 1;
    }
    let row = text.line_of_byte(local);
    let col = local - text.byte_of_line(row);
    Ok((source, row + 1, col))
}

#[cfg(test)]
mod tests {
    use super::super::{View, load_view, save_text};
    use super::*;
    use std::{fs, io::Write};

    #[test]
    fn saving_a_middle_segment_preserves_other_bytes_bom_and_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join("large.log");
        let mut file = File::create(&path).unwrap();
        file.write_all(b"\xef\xbb\xbf").unwrap();
        let block = "12中文\r\n".repeat(100_000);
        for _ in 0..68 {
            file.write_all(block.as_bytes()).unwrap();
        }
        #[cfg(unix)]
        file.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o640))
            .unwrap();
        drop(file);

        let first = load_view(root, Some(&path), View::Code)
            .unwrap()
            .source
            .unwrap();
        let page = first.page.unwrap();
        assert_eq!(page.total, 68_000_003);
        assert!(first.text.as_ref().unwrap().byte_len() <= (STEP + LOOK) as usize);
        let middle = load_segment(root, &path, &first, Segment::Next).unwrap();
        assert_eq!(middle.page.unwrap().start, page.end);
        let back = load_segment(root, &path, &middle, Segment::Previous).unwrap();
        assert_eq!(back.page, first.page);
        let mut draft = middle.text.clone().unwrap();
        let marker = "edited 🙂\r\n";
        draft.insert(0, marker);
        let saved = save_text(root, &path, &middle, draft, middle.encoding).unwrap();
        let after = saved.page.unwrap();
        assert_eq!(after.end, middle.page.unwrap().end + marker.len() as u64);
        assert_eq!(after.total, page.total + marker.len() as u64);
        let next = load_segment(root, &path, &saved, Segment::Next).unwrap();
        assert_eq!(next.page.unwrap().start, after.end);

        let mut f = File::open(&path).unwrap();
        #[cfg(unix)]
        assert_eq!(f.info().unwrap().mode() & 0o777, 0o640);
        let mut bom = [0; 3];
        f.read_exact(&mut bom).unwrap();
        assert_eq!(bom, [0xef, 0xbb, 0xbf]);
        let mut bytes = vec![0; block.len()];
        let edit_offset = page.end as usize - bom.len();
        for i in 0..68 {
            if i == edit_offset / block.len() {
                let prefix = edit_offset % block.len();
                f.read_exact(&mut bytes[..prefix]).unwrap();
                let mut changed = vec![0; marker.len()];
                f.read_exact(&mut changed).unwrap();
                assert_eq!(changed, marker.as_bytes());
                f.read_exact(&mut bytes[prefix..]).unwrap();
            } else {
                f.read_exact(&mut bytes).unwrap();
            }
            assert!(bytes == block.as_bytes(), "Unexpected change in block {i}");
        }
        assert_eq!(f.stream_position().unwrap(), after.total);
        assert_eq!(f.info().unwrap().len(), after.total);

        // A change elsewhere in the file must also prevent saving this page.
        let mut writer = File::options().write(true).open(&path).unwrap();
        writer.seek(SeekFrom::End(-2)).unwrap();
        writer.write_all(b"!!").unwrap();
        assert!(save_text(root, &path, &saved, "x".into(), saved.encoding).is_err());
        assert!(load_segment(root, &path, &saved, Segment::Next).is_err());
        assert_eq!(fs::read_dir(root).unwrap().count(), 1);
    }

    #[test]
    fn long_lines_split_between_characters_and_search_uses_local_columns() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join("long.txt");
        let mut f = File::create(&path).unwrap();
        let head = "行首a\r\n";
        let line = "🙂".repeat(STEP as usize);
        writeln!(f, "{head}{line}").unwrap();
        // The middle need not be present or decoded to reach the final page.
        let total = 10 * 1024 * 1024 * 1024;
        f.seek(SeekFrom::Start(total - STEP)).unwrap();
        f.write_all(&vec![b'z'; STEP as usize]).unwrap();
        drop(f);
        let first = load_view(root, Some(&path), View::Code)
            .unwrap()
            .source
            .unwrap();
        let cut = first.page.unwrap().end as usize;
        assert!(cut as u64 > STEP);
        assert!(line.is_char_boundary(cut - head.len()));
        let target = cut - head.len() + 4;
        let (second, line, col) =
            segment_location(root, &path, &first, 2, Column::Bytes(target)).unwrap();
        assert_eq!((second.page.unwrap().start, line, col), (cut as u64, 1, 4));
        let (inside, line, col) =
            segment_location(root, &path, &first, 2, Column::Bytes(target + 1)).unwrap();
        assert_eq!((inside.page, line, col), (second.page, 1, 4));
        for (line, column) in [(2, usize::MAX), (3, usize::MAX)] {
            let (last, line, col) =
                segment_location(root, &path, &first, line, Column::Bytes(column)).unwrap();
            assert_eq!(last.page.unwrap().end, total);
            assert_eq!((line, col), (1, STEP as usize - 1));
        }
        let tail = load_segment(root, &path, &second, Segment::At(total - 1)).unwrap();
        assert_eq!(tail.page.unwrap().end, total);
        assert_eq!(tail.text.unwrap().byte_len(), STEP as usize);
    }

    #[test]
    fn paged_go_to_counts_characters_and_stops_before_the_line_break() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let path = root.join("large.txt");
        let mut f = File::create(&path).unwrap();
        let prefix = "a".repeat(128 * 1024 - 1);
        writeln!(
            f,
            "\u{feff}中A\r\n{prefix}e\u{301}🙂X\n{}",
            "z".repeat(STEP as usize)
        )
        .unwrap();
        f.set_len(THRESHOLD + 1).unwrap();
        drop(f);
        let first = load_view(root, Some(&path), View::Code)
            .unwrap()
            .source
            .unwrap();
        let go = |line, n| {
            let (_, row, col) =
                segment_location(root, &path, &first, line, Column::Characters(n)).unwrap();
            (row, col)
        };
        assert_eq!(go(1, 1), (1, "中".len()));
        assert_eq!(go(1, usize::MAX), (1, "中A".len()));
        assert_eq!(go(1, 3), (1, "中A".len()));
        for line in [5, usize::MAX] {
            let missing = segment_location(root, &path, &first, line, Column::Characters(0));
            assert!(missing.unwrap_err().ends_with("Use a line from 1 to 4."));
        }
        assert_eq!(
            // So far into a line, the accent and the emoji count as in the status bar.
            go(2, prefix.len() + 4),
            (2, prefix.len() + "e\u{301}🙂".len())
        );
    }

    #[test]
    fn large_legacy_files_require_conversion_before_editing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("utf16.txt");
        let mut f = File::create(&path).unwrap();
        f.write_all(&[0xff, 0xfe]).unwrap();
        f.write_all(&[b'a', 0].repeat(200_000)).unwrap();
        f.set_len(THRESHOLD + 2).unwrap();
        assert!(
            load_view(dir.path(), Some(&path), View::Code)
                .unwrap_err()
                .contains("UTF-8")
        );
    }
}
