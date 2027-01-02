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

    /// Whether a later look can go on where this one ended. Another or a
    /// shorter file has to be read from its start.
    #[allow(dead_code)]
    pub fn continues(self, now: Self) -> bool {
        (now.device, now.inode) == (self.device, self.inode) && now.bytes >= self.bytes
    }

    /// Whether nothing but more text of a Codex reply followed. While Codex
    /// writes, the log changes faster than a window can answer. The caller
    /// holds the lock.
    #[allow(dead_code)]
    pub fn only_text_since(self, file: &File) -> io::Result<bool> {
        let now = Self::new(&file.metadata()?);
        let Some(more) = now.bytes.checked_sub(self.bytes) else {
            return Ok(false);
        };
        if (now.device, now.inode) != (self.device, self.inode)
            || self.bytes == 0
            || !(1..=CHUNK).contains(&more)
        {
            return Ok(false);
        }
        // The last byte that the window saw ends a record.
        let mut tail = vec![0; more as usize + 1];
        file::read_exact_at(file, &mut tail, self.bytes - 1)?;
        let Some(rows) = tail
            .strip_prefix(b"\n")
            .and_then(|rows| rows.strip_suffix(b"\n"))
        else {
            return Ok(false);
        };
        Ok(rows.split(|&c| c == b'\n').all(|row| {
            serde_json::from_slice::<serde_json::Value>(row)
                .is_ok_and(|row| row["event"] == "item/agentMessage/delta")
        }))
    }

    pub fn matches(self, path: &Path) -> bool {
        path.symlink_metadata()
            .is_ok_and(|info| Self::new(&info) == self)
    }
}

#[cfg(test)]
#[test]
fn only_more_text_of_a_reply_leaves_a_revision_current() {
    use std::io::Write;
    let mut log = tempfile::NamedTempFile::new().unwrap();
    let delta = "{\"event\":\"item/agentMessage/delta\",\"text\":\"a\"}\n";
    let approval = "{\"event\":\"item/commandExecution/requestApproval\"}\n";
    log.write_all(delta.as_bytes()).unwrap();
    let seen = Revision::new(&log.as_file().metadata().unwrap());
    let current = || seen.only_text_since(&log.reopen().unwrap()).unwrap();
    let start = seen.bytes;
    let write = |text: &str| {
        log.as_file().set_len(start).unwrap();
        file::write_all_at(log.as_file(), text.as_bytes(), start).unwrap();
    };
    write(&delta.repeat(3));
    assert!(current());
    for text in [
        approval,
        &format!("{delta}{approval}"),
        &format!("{delta}{approval}{delta}"),
        delta.trim_end(),
    ] {
        write(text);
        assert!(!current(), "{text}");
    }
    log.as_file().set_len(start - 1).unwrap();
    assert!(!seen.only_text_since(&log.reopen().unwrap()).unwrap());
}

#[cfg(test)]
#[test]
fn interrupted_rollover_hides_the_new_submission_and_stale_tail() {
    let log = tempfile::NamedTempFile::new().unwrap();
    let reader = log.reopen().unwrap();
    let file = log.as_file();
    let old = "{\"event\":\"submitted\"}\n".repeat(12);
    let after = old.len() as u64;
    let mut header =
        "{\"base\":\"00000000000000000000\",\"event\":\"checkpoint\",\"prompts\":12}\n".to_owned();
    let base = after - header.len() as u64;
    header.replace_range(
        format::PREFIX.len()..format::PREFIX.len() + format::DIGITS,
        &format!("{base:020}"),
    );
    let submitted = "{\"event\":\"submitted\",\"text\":\"next\"}\n";
    let next = format!("{header}{submitted}");

    // Reopen at every interruption point in Journal::write_locked. Both a
    // fresh reader and one at the previous end must reject a mixed prefix.
    let interrupted = || {
        for offset in [0, after] {
            assert!(Batch::read(&log.reopen().unwrap(), offset).is_err());
        }
    };
    for rollback in [false, true] {
        file.set_len(after).unwrap();
        file::write_all_at(file, old.as_bytes(), 0).unwrap();
        assert_eq!(Batch::read(&reader, 0).unwrap().text, old);
        file.set_len(MAX_JOURNAL + 1).unwrap();
        interrupted();
        for end in [1, header.len(), next.len() - 1, next.len()] {
            file::write_all_at(file, &next.as_bytes()[..end], 0).unwrap();
            interrupted();
        }
        if rollback {
            for end in [1, old.len()] {
                file::write_all_at(file, &old.as_bytes()[..end], 0).unwrap();
                interrupted();
            }
            file.set_len(after).unwrap();
            assert_eq!(Batch::read(&reader, 0).unwrap().text, old);
            assert!(Batch::read(&reader, after).unwrap().text.is_empty());
        } else {
            file.set_len(next.len() as u64).unwrap();
            assert_eq!(Batch::read(&reader, 0).unwrap().text, next);
            assert_eq!(Batch::read(&reader, after).unwrap().text, submitted);
        }
    }
}
