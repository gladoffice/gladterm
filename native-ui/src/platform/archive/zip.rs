//! Read the table of contents of a ZIP file without unpacking anything.
use std::io::{self, ErrorKind, Read, Seek, SeekFrom};

/// More than a million files with short names.
const TABLE: u64 = 64 * 1024 * 1024;
const FILE: &[u8] = b"PK\x01\x02";
const END: &[u8] = b"PK\x05\x06";
const END_64: &[u8] = b"PK\x06\x06";
const LOCATOR_64: &[u8] = b"PK\x06\x07";

/// A little-endian number, or nothing if the bytes end before it.
fn number(bytes: &[u8], at: usize, len: usize) -> Option<u64> {
    let bytes = bytes.get(at..at.checked_add(len)?)?;
    Some(
        bytes
            .iter()
            .rev()
            .fold(0, |n, byte| n << 8 | u64::from(*byte)),
    )
}

fn read(input: &mut (impl Read + Seek), at: u64, len: u64) -> io::Result<Vec<u8>> {
    input.seek(SeekFrom::Start(at))?;
    let mut bytes = Vec::new();
    input.take(len).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The table with one record for each file.
pub fn table(input: &mut (impl Read + Seek)) -> io::Result<Vec<u8>> {
    let length = input.seek(SeekFrom::End(0))?;
    // A comment of up to 64 KiB can follow the last record.
    let start = length.saturating_sub(22 + 0xffff);
    let tail = read(input, start, 22 + 0xffff)?;
    let last = (0..tail.len().saturating_sub(21))
        .rev()
        .find(|&at| {
            let comment = number(&tail, at + 20, 2).unwrap_or(u64::MAX);
            tail[at..].starts_with(END) && comment <= (tail.len() - at - 22) as u64
        })
        .ok_or(ErrorKind::InvalidData)?;
    let mut end = start + last as u64;
    let field = |at, len| number(&tail, last + at, len).unwrap_or(0);
    let (mut size, mut place) = (field(12, 4), field(16, 4));

    // A large file has a second last record and a pointer to it.
    let locator = end.saturating_sub(20);
    let pointer = read(input, locator, 20)?;
    if pointer.starts_with(LOCATOR_64) {
        let named = number(&pointer, 8, 8).unwrap_or(0);
        // Data before the archive moves the record.
        for at in [named, locator.saturating_sub(56)] {
            let record = read(input, at, 56)?;
            if record.starts_with(END_64)
                && let (Some(long), Some(start)) = (number(&record, 40, 8), number(&record, 48, 8))
            {
                (end, size, place) = (at, long, start);
                break;
            }
        }
    }
    if size > TABLE {
        return Err(ErrorKind::FileTooLarge.into());
    }
    // The same data moves the table, which ends right before the last record.
    for at in [end.saturating_sub(size), place] {
        let table = read(input, at, size)?;
        if table.len() as u64 == size && (size == 0 || table.starts_with(FILE)) {
            return Ok(table);
        }
    }
    Err(ErrorKind::InvalidData.into())
}

/// The name and size of each file.
pub fn files(mut table: &[u8]) -> impl Iterator<Item = io::Result<(&[u8], u64)>> {
    std::iter::from_fn(move || {
        // A signature of the table can follow the files.
        if table.is_empty() || table.starts_with(b"PK\x05\x05") {
            return None;
        }
        let file = file(&mut table);
        if file.is_none() {
            table = &[];
        }
        Some(file.ok_or_else(|| ErrorKind::InvalidData.into()))
    })
}

fn file<'a>(table: &mut &'a [u8]) -> Option<(&'a [u8], u64)> {
    let record = table.strip_prefix(FILE).and(table.split_at_checked(46))?;
    let (record, rest) = record;
    let length = |at| number(record, at, 2).map(|n| n as usize);
    let (name, rest) = rest.split_at_checked(length(28)?)?;
    let (mut extra, rest) = rest.split_at_checked(length(30)?)?;
    (_, *table) = rest.split_at_checked(length(32)?)?;
    let mut size = number(record, 24, 4)?;
    while size == 0xffff_ffff
        && let Some(kind) = number(extra, 0, 2)
        && let Some(length) = number(extra, 2, 2)
    {
        if kind == 1 {
            size = number(extra, 4, 8).unwrap_or(size);
            break;
        }
        extra = extra.get(4 + length as usize..).unwrap_or_default();
    }
    Some((name, size))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn record(name: &str, size: u64) -> Vec<u8> {
        let long = size >= 0xffff_ffff;
        let mut record = FILE.to_vec();
        record.resize(46, 0);
        record[24..28].copy_from_slice(&(size.min(0xffff_ffff) as u32).to_le_bytes());
        record[28] = name.len() as u8;
        record.extend(name.as_bytes());
        if long {
            record[30] = 17;
            // Another field comes first.
            record.extend(b"\x09\0\x01\0x\x01\0\x08\0");
            record.extend(size.to_le_bytes());
        }
        record
    }

    /// The end of a file whose table has this size, by its last records.
    fn end(at: u64, size: u64, long: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        if long {
            bytes.extend(END_64);
            bytes.resize(40, 0);
            bytes.extend(size.to_le_bytes());
            bytes.extend(at.to_le_bytes());
            bytes.extend(LOCATOR_64);
            bytes.extend([0; 4]);
            bytes.extend((at + size).to_le_bytes());
            bytes.extend([1, 0, 0, 0]);
        }
        let short = |n: u64| if long { u32::MAX } else { n as u32 }.to_le_bytes();
        bytes.extend(END);
        bytes.extend([0; 8]);
        bytes.extend(short(size));
        bytes.extend(short(at));
        bytes.extend(b"\x04\0note");
        bytes
    }

    #[test]
    fn a_table_is_found_in_every_kind_of_archive() {
        let large = 5 << 32;
        let content = [record("a.txt", 5), record("项目/b", large)].concat();
        for long in [false, true] {
            for before in ["", "a program that unpacks itself"] {
                let mut bytes = before.as_bytes().to_vec();
                bytes.extend(b"PK\x03\x04");
                bytes.extend(&content);
                bytes.extend(end(4, content.len() as u64, long));
                let table = table(&mut Cursor::new(bytes)).unwrap();
                let files: Vec<_> = files(&table).map(Result::unwrap).collect();
                let names = ["a.txt".as_bytes(), "项目/b".as_bytes()];
                assert_eq!(files, [(names[0], 5), (names[1], large)]);
            }
        }
        assert!(
            table(&mut Cursor::new(end(0, 0, false)))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn large_and_damaged_tables_are_refused() {
        let kind = |bytes: Vec<u8>| table(&mut Cursor::new(bytes)).unwrap_err().kind();
        assert_eq!(kind(end(0, TABLE + 1, false)), ErrorKind::FileTooLarge);
        assert_eq!(kind(end(0, u64::MAX, true)), ErrorKind::FileTooLarge);
        assert_eq!(kind(end(9, 100, false)), ErrorKind::InvalidData);
        assert_eq!(kind(b"PK".to_vec()), ErrorKind::InvalidData);
        let whole = record("name", 1);
        for cut in 1..whole.len() {
            assert!(files(&whole[..cut]).any(|file| file.is_err()), "{cut}");
        }
    }
}
