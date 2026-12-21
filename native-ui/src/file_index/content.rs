//! A negative filter for literal searches. Only a file with the same identity,
//! size and change times can be ruled out. The live walk still decides scope,
//! so newly visible files, changed ignore rules and unsaved buffers work normally.
use super::{
    Snapshot, Stats, cancelled_or_continue, directory_info, files, root_digest, scope_exclusions,
    sensitive,
    storage::{Format, Source},
    walk_excluding,
};
use regex_syntax::hir::{ClassUnicode, ClassUnicodeRange};
use std::{
    fs::Metadata,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufWriter, Read, Seek, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

pub(super) const CONTENT: Format = Format {
    dir: "content-index",
    magic: b"GTgrams1",
    max_size: 1024 * 1024 * 1024,
};
// A query keeps at most 32 MiB of sorted file fingerprints. Neither posting
// lists nor cached source text stay resident between queries.
const MAX_ENTRIES: u64 = 4 * 1024 * 1024;
const WIDTH: usize = 2048;

pub(crate) fn build(root: &Path, cancelled: &AtomicBool) -> io::Result<Stats> {
    create(&Snapshot::new(root, CONTENT)?, &[], false, cancelled)
}

pub(crate) fn build_excluding(
    root: &Path,
    excluded: &[PathBuf],
    cancelled: &AtomicBool,
) -> io::Result<Stats> {
    if excluded.is_empty() {
        return build(root, cancelled);
    }
    create(&Snapshot::new(root, CONTENT)?, excluded, false, cancelled)
}

pub(crate) fn refresh(
    root: &Path,
    excluded: &[PathBuf],
    cancelled: &AtomicBool,
) -> io::Result<Stats> {
    create(&Snapshot::new(root, CONTENT)?, excluded, true, cancelled)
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
        // Remember saturated files as always eligible. Otherwise a large,
        // high-entropy file could be read from scratch on every refresh.
        if input.limit() > 0 && bits.iter().all(|&b| b == 255) {
            break;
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
        bits[..8].fill(255);
        return Ok(Some((key, 8)));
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

// Verify an entire snapshot before applying any negative results or reusing
// signatures in a replacement. A replaced root fails the same validation.
fn records(
    source: &mut Source,
    root: &Path,
    cancelled: &AtomicBool,
    mut visit: impl FnMut(u64, &[u8]) -> io::Result<()>,
) -> io::Result<()> {
    if source.stats.entries > MAX_ENTRIES {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut digest = root_digest(root, 0)?;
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
        let block = &mut bits[..len];
        source.input.read_exact(block)?;
        (key, &*block).hash(&mut digest);
        visit(key, block)?;
    }
    if digest.finish() != source.digest || source.input.stream_position()? != source.stats.bytes {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(())
}

// The sorted flags use at most 64 MiB. Keep hard links as separate entries:
// one link may become hidden or excluded while the others stay visible.
struct Previous {
    source: Source,
    rows: Vec<(u64, bool)>,
    reused: u64,
}

impl Previous {
    fn open(index: &Snapshot, root: &Path, cancelled: &AtomicBool) -> io::Result<Self> {
        let mut source = index.open()?.ok_or(io::ErrorKind::NotFound)?;
        let start = source.input.stream_position()?;
        let mut rows = Vec::new();
        records(&mut source, root, cancelled, |key, _| {
            rows.push((key, false));
            Ok(())
        })?;
        source.input.seek(io::SeekFrom::Start(start))?;
        rows.sort_unstable();
        Ok(Self {
            source,
            rows,
            reused: 0,
        })
    }

    fn reuse(&mut self, key: u64) -> bool {
        // Set the last unused occurrence, preserving tuple sort order.
        let split = self.rows.partition_point(|&row| row < (key, true));
        if let Some(row) = self.rows[..split].last_mut()
            && row.0 == key
        {
            row.1 = true;
            self.reused += 1;
            return true;
        }
        false
    }

    fn copy(mut self, root: &Path, cancelled: &AtomicBool, out: &mut Output) -> io::Result<()> {
        records(&mut self.source, root, cancelled, |key, bits| {
            let split = self.rows.partition_point(|&row| row < (key, true));
            if let Some(row) = self.rows.get_mut(split)
                && row.0 == key
            {
                row.1 = false;
                out.append(key, bits)?;
            }
            Ok(())
        })
    }
}

struct Output {
    out: BufWriter<tempfile::NamedTempFile>,
    stats: Stats,
    digest: DefaultHasher,
}

impl Output {
    fn start(index: &Snapshot, root: &Path) -> io::Result<Self> {
        let mut out = BufWriter::with_capacity(128 * 1024, index.staging()?);
        let mut stats = Stats::default();
        stats.bytes = index.write_header(&mut out, &stats, 0, 0)?;
        Ok(Self {
            out,
            stats,
            digest: root_digest(root, 0)?,
        })
    }

    fn append(&mut self, key: u64, bits: &[u8]) -> io::Result<()> {
        self.stats.bytes += 10 + bits.len() as u64;
        if self.stats.entries >= MAX_ENTRIES || self.stats.bytes > CONTENT.max_size {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        self.out.write_all(&key.to_le_bytes())?;
        self.out.write_all(&(bits.len() as u16).to_le_bytes())?;
        self.out.write_all(bits)?;
        (key, bits).hash(&mut self.digest);
        self.stats.entries += 1;
        Ok(())
    }

    fn publish(mut self, index: &Snapshot, cancelled: &AtomicBool) -> io::Result<Stats> {
        self.out.rewind()?;
        index.write_header(&mut self.out, &self.stats, 0, self.digest.finish())?;
        let stage = self.out.into_inner().map_err(|e| e.into_error())?;
        cancelled_or_continue(cancelled)?;
        stage.persist(index.path()).map_err(|e| e.error)?;
        Ok(self.stats)
    }
}

fn create(
    index: &Snapshot,
    excluded: &[PathBuf],
    incremental: bool,
    cancelled: &AtomicBool,
) -> io::Result<Stats> {
    cancelled_or_continue(cancelled)?;
    let root = index.root.canonicalize()?;
    let directory = files::SearchRoot::new(&index.root)?;
    if sensitive(&root) || root.starts_with(&index.dir) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let excluded = scope_exclusions(&root, excluded)?;
    if incremental && !index.dir.try_exists()? {
        return Err(io::ErrorKind::NotFound.into());
    }
    let _lock = index.lock()?;
    let mut old = incremental
        .then(|| Previous::open(index, &root, cancelled))
        .transpose()?;
    let mut output = None;
    let mut skipped = 0;
    let mut buf = vec![0; 64 * 1024];
    let mut bits = [0; WIDTH];
    for entry in walk_excluding(
        &root,
        directory_info(&root)?.stx_mnt_id,
        index.dir.canonicalize()?,
        &excluded,
    ) {
        cancelled_or_continue(cancelled)?;
        let Ok(entry) = entry else {
            skipped += 1;
            continue;
        };
        if !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        if let Some(old) = &mut old
            && entry
                .metadata()
                .is_ok_and(|meta| old.reuse(fingerprint(&meta)))
        {
            continue;
        }
        let relative = entry.path().strip_prefix(&root).unwrap();
        let (key, len) = match signature(&directory, relative, &mut buf, &mut bits, cancelled) {
            Ok(Some(record)) => record,
            Ok(None) => continue,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => return Err(error),
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        let current = match &mut output {
            Some(current) => current,
            None => output.insert(Output::start(index, &root)?),
        };
        current.append(key, &bits[..len])?;
    }
    cancelled_or_continue(cancelled)?;
    if let Some(previous) = &old
        && output.is_none()
        && previous.reused == previous.source.stats.entries
        && skipped == previous.source.stats.skipped
    {
        return Ok(previous.source.stats);
    }
    let mut output = match output {
        Some(output) => output,
        None => Output::start(index, &root)?,
    };
    if let Some(previous) = old
        && previous.reused != 0
    {
        previous.copy(&root, cancelled, &mut output)?;
    }
    output.stats.skipped = skipped;
    output.publish(index, cancelled)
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
    if sensitive(&root) {
        return Ok(None);
    }
    let mut excluded = Vec::new();
    records(&mut source, &root, cancelled, |key, bits| {
        if probes.iter().any(|alternatives| {
            alternatives
                .iter()
                .all(|&bit| bits[(bit / 8) % bits.len()] & (1 << (bit % 8)) == 0)
        }) {
            excluded.push(key);
        }
        Ok(())
    })?;
    excluded.sort_unstable();
    Ok(Some(Excluded(excluded)))
}

#[cfg(test)]
mod tests;
