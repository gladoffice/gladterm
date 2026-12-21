//! A negative filter for literal searches. Only a file with the same identity,
//! size and change times can be ruled out. The live walk still decides scope,
//! so newly visible files, changed ignore rules and unsaved buffers work normally.
use super::{
    Snapshot, Stats, cancelled_or_continue, directory_info, files, root_digest, sensitive,
    storage::Format, walk,
};
use regex_syntax::hir::{ClassUnicode, ClassUnicodeRange};
use std::{
    fs::Metadata,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufWriter, Read, Seek, Write},
    os::unix::fs::MetadataExt,
    path::Path,
    sync::atomic::AtomicBool,
};

const CONTENT: Format = Format {
    dir: "content-index",
    magic: b"GTgrams1",
    max_size: 1024 * 1024 * 1024,
};
// A query keeps at most 32 MiB of sorted file fingerprints. Neither posting
// lists nor cached source text stay resident between queries.
const MAX_ENTRIES: u64 = 4 * 1024 * 1024;
const WIDTH: usize = 2048;

pub(crate) fn build(root: &Path, cancelled: &AtomicBool) -> io::Result<Stats> {
    create(&Snapshot::new(root, CONTENT)?, cancelled)
}

pub(crate) fn remove(root: &Path) -> io::Result<()> {
    Snapshot::new(root, CONTENT)?.remove()
}

fn fingerprint(meta: &Metadata) -> u64 {
    let mut hash = DefaultHasher::new();
    (
        meta.dev(),
        meta.ino(),
        meta.len(),
        meta.ctime(),
        meta.ctime_nsec(),
        meta.mtime(),
        meta.mtime_nsec(),
    )
        .hash(&mut hash);
    hash.finish()
}

// Hash three adjacent bytes into a bit position. Smaller signatures fold
// neighboring power-of-two halves together without losing set bits.
fn gram(bytes: &[u8]) -> usize {
    let n = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
    (n.wrapping_mul(0x9e3779b1) >> 18) as usize
}

fn signature(
    root: &files::SearchRoot<'_>,
    path: &Path,
    buf: &mut [u8],
    bits: &mut [u8; WIDTH],
    cancelled: &AtomicBool,
) -> io::Result<Option<(u64, usize)>> {
    let file = root.open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.len() == 0 {
        return Ok(None);
    }
    let mut input = file.take(meta.len());
    let mut carry = 0;
    bits.fill(0);
    while input.limit() > 0 {
        cancelled_or_continue(cancelled)?;
        let n = buf
            .len()
            .min(carry + input.limit().min(buf.len() as u64) as usize);
        input.read_exact(&mut buf[carry..n])?;
        if carry == 0 {
            // The live matcher decodes UTF-16 BOMs, so do not filter those files.
            if matches!(buf[..n], [0xfe, 0xff, ..] | [0xff, 0xfe, ..]) {
                return Ok(None);
            }
        }
        // Streaming search stops at the first NUL but may return earlier text.
        let end = buf[..n].iter().position(|&b| b == 0).unwrap_or(n);
        buf[..end].make_ascii_lowercase();
        for window in buf[..end].windows(3) {
            let bit = gram(window);
            bits[bit / 8] |= 1 << (bit % 8);
        }
        if end < n {
            break;
        }
        // Saturated signatures provide no benefit. Keep this file live.
        if input.limit() > 0 && bits.iter().all(|&b| b == 255) {
            return Ok(None);
        }
        carry = n.min(2);
        buf.copy_within(n - carry..n, 0);
    }
    let key = fingerprint(&meta);
    if key != fingerprint(&input.get_ref().metadata()?) {
        return Ok(None);
    }
    let occupied = bits.iter().map(|b| b.count_ones() as usize).sum::<usize>();
    if occupied > WIDTH * 7 {
        return Ok(None);
    }
    let mut len = WIDTH;
    while len > 8 && occupied < len {
        let (low, high) = bits[..len].split_at_mut(len / 2);
        for (a, b) in low.iter_mut().zip(high) {
            *a |= *b;
        }
        len /= 2;
    }
    Ok(Some((key, len)))
}

fn create(index: &Snapshot, cancelled: &AtomicBool) -> io::Result<Stats> {
    cancelled_or_continue(cancelled)?;
    let root = index.root.canonicalize()?;
    let directory = files::SearchRoot::new(&index.root)?;
    if sensitive(&root) || root.starts_with(&index.dir) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let _lock = index.lock()?;
    let mut stage = index.staging()?;
    let mut out = BufWriter::with_capacity(128 * 1024, stage.as_file_mut());
    let mut stats = Stats::default();
    let mut digest = root_digest(&root, 0)?;
    stats.bytes = index.write_header(&mut out, &stats, 0, 0)?;
    let mut buf = vec![0; 64 * 1024];
    let mut bits = [0; WIDTH];
    for entry in walk(
        &root,
        directory_info(&root)?.stx_mnt_id,
        index.dir.canonicalize()?,
    ) {
        cancelled_or_continue(cancelled)?;
        let Ok(entry) = entry else {
            stats.skipped += 1;
            continue;
        };
        if !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        let relative = entry.path().strip_prefix(&root).unwrap();
        let (key, len) = match signature(&directory, relative, &mut buf, &mut bits, cancelled) {
            Ok(Some(record)) => record,
            Ok(None) => continue,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
            Err(_) => {
                stats.skipped += 1;
                continue;
            }
        };
        stats.bytes += 10 + len as u64;
        if stats.entries >= MAX_ENTRIES || stats.bytes > CONTENT.max_size {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        out.write_all(&key.to_le_bytes())?;
        out.write_all(&(len as u16).to_le_bytes())?;
        out.write_all(&bits[..len])?;
        (key, &bits[..len]).hash(&mut digest);
        stats.entries += 1;
    }
    out.rewind()?;
    index.write_header(&mut out, &stats, 0, digest.finish())?;
    out.flush()?;
    drop(out);
    cancelled_or_continue(cancelled)?;
    stage.persist(index.path()).map_err(|e| e.error)?;
    Ok(stats)
}

// Expand only query characters, using the same simple case classes as the
// matcher (including ſ/S and K/K). A probe is required only when every form
// produces at least three bytes. Limiting probes just admits more candidates.
fn probes(query: &str, case_sensitive: bool) -> Vec<Vec<usize>> {
    let forms: Vec<Vec<char>> = query
        .chars()
        .take(26)
        .map(|c| {
            if case_sensitive {
                return vec![c.to_ascii_lowercase()];
            }
            let mut class = ClassUnicode::new([ClassUnicodeRange::new(c, c)]);
            class.case_fold_simple();
            let mut forms: Vec<_> = class
                .iter()
                .flat_map(|r| r.start()..=r.end())
                .map(|x| x.to_ascii_lowercase())
                .collect();
            forms.sort_unstable();
            forms.dedup();
            forms
        })
        .collect();
    let mut probes = vec![];
    for i in 0..forms.len().min(24) {
        let mut prefixes = vec![String::new()];
        for variants in forms[i..].iter().take(3) {
            prefixes = prefixes
                .iter()
                .flat_map(|s| {
                    variants.iter().map(move |&c| {
                        let mut next = s.clone();
                        next.push(c);
                        next
                    })
                })
                .collect();
            if prefixes.iter().all(|s| s.len() >= 3) {
                probes.push(prefixes.iter().map(|s| gram(s.as_bytes())).collect());
                break;
            }
        }
    }
    probes
}

pub(crate) struct Excluded(Vec<u64>);

impl Excluded {
    pub fn contains(&self, meta: &Metadata) -> bool {
        self.0.binary_search(&fingerprint(meta)).is_ok()
    }
}

pub(crate) fn exclusions(
    root: &Path,
    query: &str,
    case_sensitive: bool,
    cancelled: &AtomicBool,
) -> io::Result<Option<Excluded>> {
    load(
        &Snapshot::new(root, CONTENT)?,
        query,
        case_sensitive,
        cancelled,
    )
}

fn load(
    index: &Snapshot,
    query: &str,
    case_sensitive: bool,
    cancelled: &AtomicBool,
) -> io::Result<Option<Excluded>> {
    let probes = probes(query, case_sensitive);
    if probes.is_empty() || query.contains('\u{fffd}') {
        return Ok(None);
    }
    let Some(mut source) = index.open()? else {
        return Ok(None);
    };
    let root = index.root.canonicalize()?;
    if sensitive(&root) || source.stats.entries > MAX_ENTRIES {
        return Ok(None);
    }
    let mut digest = root_digest(&root, 0)?;
    let mut excluded = Vec::new();
    let mut bits = [0; WIDTH];
    for _ in 0..source.stats.entries {
        cancelled_or_continue(cancelled)?;
        let mut key = [0; 8];
        let mut len = [0; 2];
        source.input.read_exact(&mut key)?;
        source.input.read_exact(&mut len)?;
        let key = u64::from_le_bytes(key);
        let len = u16::from_le_bytes(len) as usize;
        if !len.is_power_of_two() || len > WIDTH {
            return Err(io::ErrorKind::InvalidData.into());
        }
        source.input.read_exact(&mut bits[..len])?;
        (key, &bits[..len]).hash(&mut digest);
        if probes.iter().any(|alternatives| {
            alternatives
                .iter()
                .all(|&bit| bits[(bit / 8) % len] & (1 << (bit % 8)) == 0)
        }) {
            excluded.push(key);
        }
    }
    if digest.finish() != source.digest || source.input.stream_position()? != source.stats.bytes {
        return Ok(None);
    }
    excluded.sort_unstable();
    Ok(Some(Excluded(excluded)))
}

#[cfg(test)]
mod tests;
