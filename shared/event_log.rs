//! A revision identifies the exact managed log prefix behind a Chat view.
use gladterm_control::file;
use std::{
    fs::{File, Metadata},
    io,
    path::Path,
};

#[path = "journal_format.rs"]
mod format;
pub const LIMIT: u64 = format::LINE as u64;

// A managed producer can discard whole old turns. Offsets include the
// discarded bytes so an up-to-date observer need not replay retained turns.
const CHUNK: u64 = 64 * 1024;
const MAX_JOURNAL: u64 = format::LIMIT as u64;

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Batch {
    pub revision: Revision,
    pub text: String,
    pub base: u64,
    pub offset: u64,
    pub more: bool,
}

impl Batch {
    pub fn start(&self) -> u64 {
        self.base + self.offset
    }

    // The service gives up on a writer that never ends, see `Activity`.
    #[allow(dead_code)]
    pub fn read(file: &File, after: u64) -> io::Result<Self> {
        // Only managed writers take the matching exclusive lock. Never hold it
        // during JSON decoding, network delivery, rendering or hook execution.
        file::lock_shared(file)?;
        Self::read_locked(file, after)
    }

    // Both blocking Chat reads and opportunistic overview reads release the
    // shared lock as soon as the batch has been copied.
    pub fn read_locked(file: &File, after: u64) -> io::Result<Self> {
        let batch = Self::snapshot(file, after);
        file::unlock(file)?;
        batch
    }

    fn snapshot(file: &File, after: u64) -> io::Result<Self> {
        let revision = Revision::new(&file.metadata()?);
        if revision.bytes > MAX_JOURNAL {
            return Err(io::Error::other(
                "Chat log too large. Check the original program.",
            ));
        }
        let mut header = [0; format::PREFIX.len() + format::DIGITS];
        let mut base = 0;
        if revision.bytes >= header.len() as u64 {
            file::read_exact_at(file, &mut header, 0)?;
            if let Some(value) = header.strip_prefix(format::PREFIX) {
                base = std::str::from_utf8(value)
                    .ok()
                    .and_then(|s| s.parse().ok())
                    .filter(|&n| n <= u64::MAX - revision.bytes)
                    .ok_or_else(|| io::Error::other("Invalid Chat checkpoint."))?;
            }
        }
        if after > base + revision.bytes {
            return Err(io::Error::other(
                "Chat log truncated. Check the original program.",
            ));
        }
        let mut offset = after.saturating_sub(base);
        // A sleeping reader may have fallen behind the oldest retained record,
        // even into the byte range now occupied by the checkpoint itself.
        if base != 0 && offset != 0 && offset < LIMIT {
            let mut last = [0];
            file::read_exact_at(file, &mut last, offset - 1)?;
            if last[0] != b'\n' {
                offset = 0;
            }
        }
        let remaining = revision.bytes - offset;
        let mut bytes = Vec::new();
        let mut read = 0;
        while read < remaining {
            let end = (read + CHUNK).min(remaining);
            bytes.resize(end as usize, 0);
            file::read_exact_at(file, &mut bytes[read as usize..], offset + read)?;
            let start = read as usize;
            read = end;
            if let Some(last) = bytes[start..].iter().rposition(|b| *b == b'\n') {
                bytes.truncate(start + last + 1);
                break;
            }
            if read == LIMIT {
                return Err(io::Error::other(
                    "Chat event exceeds 1 MiB. Check the original program.",
                ));
            }
            // An unterminated UTF-8 record stays at the same offset.
            if read == remaining {
                bytes.clear();
            }
        }
        Ok(Self {
            revision,
            text: String::from_utf8(bytes).map_err(io::Error::other)?,
            base,
            offset,
            more: read < remaining,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Revision {
    device: u64,
    inode: u64,
    pub bytes: u64,
    changed: (i64, i64),
}

impl Revision {
    pub fn new(info: &Metadata) -> Self {
        let (device, inode, changed) = file::identity(info);
        Self {
            device,
            inode,
            bytes: info.len(),
            changed,
        }
    }

    pub fn matches(self, path: &Path) -> bool {
        path.symlink_metadata()
            .is_ok_and(|info| Self::new(&info) == self)
    }
}

#[cfg(test)]
#[test]
fn interrupted_rollover_hides_the_new_submission_and_stale_tail() {
    let file = tempfile::tempfile().unwrap();
    let header = "{\"base\":\"00000000000003000000\",\"event\":\"checkpoint\",\"prompts\":1}\n";
    let after = 3_000_000 + header.len() as u64;
    let submitted = "{\"event\":\"submitted\"}\n";
    let next = format!("{header}{submitted}");
    let end = next.len() as u64;
    file::write_all_at(&file, b"{\"event\":\"hook\",\"name\":\"Stop\"}\n", end).unwrap();

    // The writer exited after replacing the prefix but before truncating.
    file.set_len(MAX_JOURNAL + 1).unwrap();
    file::write_all_at(&file, next.as_bytes(), 0).unwrap();
    assert!(Batch::read(&file, 0).is_err());
    assert!(Batch::read(&file, after).is_err());

    file.set_len(end).unwrap();
    assert_eq!(Batch::read(&file, 0).unwrap().text, next);
    assert_eq!(Batch::read(&file, after).unwrap().text, submitted);
}
