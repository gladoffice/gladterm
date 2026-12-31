//! Checksums of files, and the lists that programs such as `sha256sum` write.
mod check;
mod list;

pub use check::{
    Checked, Item, Verdict, folder_of, gather, list_name, previous_list, read_list, save, verify,
};
pub use list::{Entry, List, ed2k_link, file_name, named_like_one, pasted, read, write};

use crate::{
    i18n::tr,
    platform::{
        files::{self, Inspect, MetadataExt},
        process::load_canceled,
    },
};
use sha2::Digest;
use std::{
    fmt::Write as _,
    io::{self, Read},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc::sync_channel,
    },
    thread,
};

/// How much a match tells about a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Safety {
    Safe,
    /// Somebody can make another file with the same value.
    Broken,
    /// It only finds accidents.
    Accidents,
}

macro_rules! algorithms {
    ($($name:ident $text:literal $digits:literal $safety:ident,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Algorithm { $($name),* }

        impl Algorithm {
            pub const ALL: &[Self] = &[$(Self::$name),*];

            pub fn name(self) -> &'static str {
                match self { $(Self::$name => $text),* }
            }

            /// The length of a value in characters.
            pub fn digits(self) -> usize {
                match self { $(Self::$name => $digits),* }
            }

            pub fn safety(self) -> Safety {
                match self { $(Self::$name => Safety::$safety),* }
            }
        }
    };
}

// For values of the same length, the most common one comes first.
algorithms! {
    Sha256 "SHA-256" 64 Safe,
    Sha384 "SHA-384" 96 Safe,
    Sha512 "SHA-512" 128 Safe,
    Sha3_256 "SHA3-256" 64 Safe,
    Sha3_512 "SHA3-512" 128 Safe,
    Blake2b "BLAKE2b" 128 Safe,
    Blake3 "BLAKE3" 64 Safe,
    Sm3 "SM3" 64 Safe,
    Sha1 "SHA-1" 40 Broken,
    Md5 "MD5" 32 Broken,
    Md4 "MD4" 32 Broken,
    Ripemd160 "RIPEMD-160" 40 Broken,
    Ed2k "ED2K" 32 Broken,
    Tth "TTH" 39 Broken,
    Crc32 "CRC32" 8 Accidents,
    Crc32c "CRC32C" 8 Accidents,
    Crc64 "CRC64" 16 Accidents,
    Adler32 "Adler-32" 8 Accidents,
    Xxh64 "XXH64" 16 Accidents,
}

impl Algorithm {
    /// Find it by its name without regard to case and dashes.
    pub fn named(name: &str) -> Option<Self> {
        let plain = |name: &str| {
            let name = name.to_ascii_lowercase();
            name.replace(['-', '_', '/', ' '], "")
        };
        let name = plain(name);
        let other = match name.as_str() {
            // OpenSSL, BSD and Perl.
            "sha2256" => "sha256",
            "sha2384" => "sha384",
            "sha2512" => "sha512",
            "rmd160" => "ripemd160",
            "blake2b512" | "b2" => "blake2b",
            "b3" => "blake3",
            "emule" | "edonkey" => "ed2k",
            "xxhash" | "xxhash64" => "xxh64",
            "crc64xz" => "crc64",
            name => name,
        };
        Self::ALL.iter().copied().find(|a| plain(a.name()) == other)
    }

    /// The algorithms whose values look like this one.
    pub fn matching(value: &str) -> Vec<Self> {
        let all = Self::ALL.iter().copied();
        all.filter(|a| a.accepts(value)).collect()
    }

    pub fn accepts(self, value: &str) -> bool {
        value.len() == self.digits()
            && value.bytes().all(|byte| match self {
                Self::Tth => matches!(byte.to_ascii_uppercase(), b'A'..=b'Z' | b'2'..=b'7'),
                _ => byte.is_ascii_hexdigit(),
            })
    }

    fn start(self) -> Box<dyn Hasher> {
        fn digest<D: Digest + Send + 'static>() -> Box<dyn Hasher> {
            Box::new(Standard(D::new()))
        }
        match self {
            Self::Sha256 => digest::<sha2::Sha256>(),
            Self::Sha384 => digest::<sha2::Sha384>(),
            Self::Sha512 => digest::<sha2::Sha512>(),
            Self::Sha3_256 => digest::<sha3::Sha3_256>(),
            Self::Sha3_512 => digest::<sha3::Sha3_512>(),
            Self::Blake2b => digest::<blake2::Blake2b512>(),
            Self::Blake3 => Box::new(Blake3(blake3::Hasher::new())),
            Self::Sm3 => digest::<sm3::Sm3>(),
            Self::Sha1 => digest::<sha1::Sha1>(),
            Self::Md5 => digest::<md5::Md5>(),
            Self::Md4 => digest::<md4::Md4>(),
            Self::Ripemd160 => digest::<ripemd::Ripemd160>(),
            Self::Ed2k => Box::new(Ed2k::default()),
            Self::Tth => Box::new(Tree::default()),
            Self::Crc32 => Box::new(Crc32(crc32fast::Hasher::new())),
            Self::Crc32c => Box::new(Crc32c(CRC32C.digest())),
            Self::Crc64 => Box::new(Crc64(CRC64.digest())),
            Self::Adler32 => Box::new(Adler(1, 0)),
            Self::Xxh64 => Box::new(Xxh64(xxhash_rust::xxh64::Xxh64::new(0))),
        }
    }
}

static CRC32C: crc::Crc<u32, crc::Table<16>> = crc::Crc::<u32, _>::new(&crc::CRC_32_ISCSI);
/// Of 7-Zip and XZ.
static CRC64: crc::Crc<u64, crc::Table<16>> = crc::Crc::<u64, _>::new(&crc::CRC_64_XZ);

trait Hasher: Send {
    fn add(&mut self, bytes: &[u8]);
    fn end(self: Box<Self>) -> String;
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

struct Standard<D>(D);

impl<D: Digest + Send> Hasher for Standard<D> {
    fn add(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    fn end(self: Box<Self>) -> String {
        hex(&self.0.finalize())
    }
}

macro_rules! hashers {
    ($($name:ident($inner:ty) $end:expr,)*) => {
        $(
            struct $name($inner);

            impl Hasher for $name {
                fn add(&mut self, bytes: &[u8]) {
                    self.0.update(bytes);
                }

                fn end(self: Box<Self>) -> String {
                    let end: fn($inner) -> String = $end;
                    end(self.0)
                }
            }
        )*
    };
}

hashers! {
    Blake3(blake3::Hasher) |hash| hash.finalize().to_hex().to_string(),
    Crc32(crc32fast::Hasher) |hash| format!("{:08x}", hash.finalize()),
    Crc32c(crc::Digest<'static, u32, crc::Table<16>>) |hash| format!("{:08x}", hash.finalize()),
    Crc64(crc::Digest<'static, u64, crc::Table<16>>) |hash| format!("{:016x}", hash.finalize()),
    Xxh64(xxhash_rust::xxh64::Xxh64) |hash| format!("{:016x}", hash.digest()),
}

struct Adler(u32, u32);

impl Hasher for Adler {
    fn add(&mut self, bytes: &[u8]) {
        const PRIME: u32 = 65521;
        // The most bytes that cannot overflow the second sum.
        for part in bytes.chunks(5552) {
            for byte in part {
                self.0 += u32::from(*byte);
                self.1 += self.0;
            }
            self.0 %= PRIME;
            self.1 %= PRIME;
        }
    }

    fn end(self: Box<Self>) -> String {
        format!("{:08x}", self.1 << 16 | self.0)
    }
}

/// Of eDonkey and eMule: MD4 of the values of all parts.
#[derive(Default)]
struct Ed2k {
    part: md4::Md4,
    /// Bytes in this part.
    used: usize,
    parts: Vec<u8>,
}

impl Ed2k {
    const PART: usize = 9_728_000;
}

impl Hasher for Ed2k {
    fn add(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let (now, rest) = bytes.split_at(bytes.len().min(Self::PART - self.used));
            self.part.update(now);
            self.used += now.len();
            if self.used == Self::PART {
                self.parts.extend(self.part.finalize_reset());
                self.used = 0;
            }
            bytes = rest;
        }
    }

    /// After a whole last part, eMule counts an empty one.
    fn end(self: Box<Self>) -> String {
        let last = self.part.finalize();
        if self.parts.is_empty() {
            return hex(&last);
        }
        hex(&md4::Md4::new()
            .chain_update(&self.parts)
            .chain_update(last)
            .finalize())
    }
}

/// The tree of Tiger values of Direct Connect and Gnutella.
#[derive(Default)]
struct Tree {
    block: Vec<u8>,
    /// Finished parts of the tree with their heights, which only go down.
    parts: Vec<(u32, [u8; 24])>,
    any: bool,
}

impl Tree {
    const BLOCK: usize = 1024;

    fn node(left: &[u8], right: &[u8]) -> [u8; 24] {
        let hash = tiger::Tiger::new().chain_update([1]);
        hash.chain_update(left)
            .chain_update(right)
            .finalize()
            .into()
    }

    fn leaf(&mut self, block: &[u8]) {
        self.any = true;
        let hash = tiger::Tiger::new().chain_update([0]).chain_update(block);
        let mut hash: [u8; 24] = hash.finalize().into();
        let mut height = 0;
        while let Some((_, left)) = self.parts.pop_if(|(other, _)| *other == height) {
            hash = Self::node(&left, &hash);
            height += 1;
        }
        self.parts.push((height, hash));
    }
}

impl Hasher for Tree {
    fn add(&mut self, mut bytes: &[u8]) {
        if !self.block.is_empty() {
            let (now, rest) = bytes.split_at(bytes.len().min(Self::BLOCK - self.block.len()));
            self.block.extend_from_slice(now);
            bytes = rest;
            if self.block.len() < Self::BLOCK {
                return;
            }
            let block = std::mem::take(&mut self.block);
            self.leaf(&block);
        }
        let (blocks, rest) = bytes.as_chunks::<{ Self::BLOCK }>();
        for block in blocks {
            self.leaf(block);
        }
        self.block.extend_from_slice(rest);
    }

    fn end(mut self: Box<Self>) -> String {
        if !self.any || !self.block.is_empty() {
            let block = std::mem::take(&mut self.block);
            self.leaf(&block);
        }
        let (_, last) = self.parts.pop().unwrap();
        let parts = self.parts.iter().rev();
        let root = parts.fold(last, |right, (_, left)| Self::node(left, &right));
        base32(&root)
    }
}

fn base32(bytes: &[u8]) -> String {
    let letter = |value: u8| match value {
        0..26 => b'A' + value,
        _ => b'2' + value - 26,
    };
    let bit = |at: usize| bytes.get(at / 8).map_or(0, |byte| byte >> (7 - at % 8) & 1);
    (0..bytes.len() * 8)
        .step_by(5)
        .map(|at| {
            char::from(letter(
                (at..at + 5).fold(0, |value, at| value << 1 | bit(at)),
            ))
        })
        .collect()
}

const BLOCK: usize = 1024 * 1024;

/// Read a regular file once for all of these. `read` counts the bytes so far.
/// The values come in the same order.
pub fn of_file(path: &Path, wanted: &[Algorithm], read: &AtomicU64) -> io::Result<Vec<String>> {
    let file = files::open_no_follow(path)?;
    let info = file.info()?;
    // A device could go on forever.
    if !info.is_file() {
        return Err(io::Error::other(tr("Choose a regular file.")));
    }
    // A file that grows has an end too.
    let mut content = (&file).take(info.len());
    let mut hashers: Vec<_> = wanted.iter().map(|algorithm| algorithm.start()).collect();
    let mut next = |bytes: &mut Vec<u8>| {
        if load_canceled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        bytes.clear();
        let count = (&mut content).take(BLOCK as u64).read_to_end(bytes)?;
        read.fetch_add(count as u64, Relaxed);
        Ok::<_, io::Error>(count > 0)
    };
    let values = if wanted.len() < 2 || info.len() <= BLOCK as u64 {
        let mut bytes = Vec::with_capacity(BLOCK.min(info.len() as usize + 1));
        while next(&mut bytes)? {
            hashers.iter_mut().for_each(|hasher| hasher.add(&bytes));
        }
        hashers.into_iter().map(Hasher::end).collect()
    } else {
        // Each one gets a thread, and all read the same blocks.
        thread::scope(|scope| {
            let workers = hashers.into_iter().map(|mut hasher| {
                let (send, blocks) = sync_channel::<Arc<Vec<u8>>>(2);
                let work = scope.spawn(move || {
                    blocks.iter().for_each(|block| hasher.add(&block));
                    hasher.end()
                });
                (send, work)
            });
            let workers: Vec<_> = workers.collect();
            loop {
                let mut bytes = Vec::with_capacity(BLOCK);
                if !next(&mut bytes)? {
                    break;
                }
                let block = Arc::new(bytes);
                for (send, _) in &workers {
                    let _ = send.send(block.clone());
                }
            }
            let (ends, work): (Vec<_>, Vec<_>) = workers.into_iter().unzip();
            drop(ends);
            Ok::<_, io::Error>(work.into_iter().map(|work| work.join().unwrap()).collect())
        })?
    };
    // Files in /proc have contents but say that they are empty.
    let more = (&file).read(&mut [0])? > 0;
    // Another file can have this name now.
    let now = files::link_info(path)?;
    if (now.dev(), now.ino(), now.len()) != (info.dev(), info.ino(), info.len())
        || now.modified()? != info.modified()?
    {
        return Err(io::Error::other(tr(
            "The file changed while it was read. Calculate it again.",
        )));
    }
    if more {
        return Err(io::Error::other(tr("Choose a regular file.")));
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(bytes: &[u8]) -> Vec<String> {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), bytes).unwrap();
        of_file(file.path(), Algorithm::ALL, &AtomicU64::new(0)).unwrap()
    }

    #[test]
    fn the_values_are_those_of_other_programs() {
        // From the papers of the algorithms, coreutils, 7-Zip and OpenSSL.
        let expected = "
            ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
            cb00753f45a35e8bb5a03d699ac65007272c32ab0eded1631a8b605a43ff5bed8086072ba1e7cc2358baeca134c825a7
            ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f
            3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532
            b751850b1a57168a5693cd924b6b096e08f621827444f70d884f5d0240d2712e10e116e9192af3c91a7ec57647e3934057340b4cf408d5a56592f8274eec53f0
            ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923
            6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85
            66c7f0f462eeedd9d1f2d46bdc10e4e24167c4875cf2f7a2297da02b8f4ba8e0
            a9993e364706816aba3e25717850c26c9cd0d89d
            900150983cd24fb0d6963f7d28e17f72
            a448017aaf21d8525fc10ae87aa6729d
            8eb208f7e05d987a9b044a8e98c6b087f15a0bfc
            a448017aaf21d8525fc10ae87aa6729d
            ASD4UJSEH5M47PDYB46KBTSQTSGDKLBHYXOMUIA
            352441c2
            364b3fb7
            2cd8094a1a277627
            024d0127
            44bc2cf5ad770999";
        let expected: Vec<_> = expected.split_whitespace().collect();
        let found = values(b"abc");
        for ((algorithm, value), expected) in Algorithm::ALL.iter().zip(&found).zip(expected) {
            assert!(algorithm.accepts(value), "{algorithm:?} {value}");
            assert_eq!(value, expected, "{algorithm:?}");
        }
    }

    #[test]
    fn threads_give_the_same_values_as_one() {
        let bytes: Vec<u8> = (0..3 * BLOCK as u32 + 1500)
            .map(|n| ((n * 7) >> 3) as u8)
            .collect();
        let together = values(&bytes);
        for (algorithm, value) in Algorithm::ALL.iter().zip(together) {
            let mut one = algorithm.start();
            bytes.chunks(777).for_each(|part| one.add(part));
            assert_eq!(one.end(), value, "{algorithm:?}");
        }
    }

    #[test]
    fn emule_counts_an_empty_part_after_a_whole_one() {
        let value = |bytes: &[u8]| {
            let mut hash = Algorithm::Ed2k.start();
            hash.add(bytes);
            hash.end()
        };
        let zeros = vec![0; 2 * Ed2k::PART];
        assert_eq!(
            value(&zeros[..Ed2k::PART]),
            "fc21d9af828f92a8df64beac3357425d"
        );
        assert_eq!(value(&zeros), "114b21c63a74b6ca922291a11177dd5c");
    }

    #[test]
    fn a_file_replaced_while_it_is_read_has_no_values() {
        let dir = files::tempdir().unwrap();
        let (path, new) = (dir.path().join("a"), dir.path().join("b"));
        let old = vec![1; 32 * BLOCK];
        std::fs::write(&path, &old).unwrap();
        std::fs::write(&new, &old).unwrap();
        let read = AtomicU64::new(0);
        let values = thread::scope(|scope| {
            scope.spawn(|| {
                while read.load(Relaxed) == 0 {
                    thread::yield_now();
                }
                std::fs::rename(&new, &path).unwrap();
            });
            of_file(&path, Algorithm::ALL, &read)
        });
        assert!(values.is_err());
    }

    #[test]
    fn an_empty_file_has_values_too() {
        let values = values(b"");
        assert_eq!(values[13], "LWPNACQDBZRYXW3VHJVCJ64QBZNGHOHHHZWCLNQ");
        assert_eq!(values[14], "00000000");
        assert_eq!(values[18], "ef46db3751d8e999");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_with_more_than_its_size_has_no_values() {
        let path = Path::new("/proc/version");
        assert_eq!(path.metadata().unwrap().len(), 0);
        assert!(of_file(path, &[Algorithm::Sha256], &AtomicU64::new(0)).is_err());
    }

    #[test]
    fn algorithms_have_names_with_and_without_dashes() {
        for (name, found) in [
            ("sha256", Algorithm::Sha256),
            ("SHA2-512", Algorithm::Sha512),
            ("sha3-256", Algorithm::Sha3_256),
            ("RMD160", Algorithm::Ripemd160),
            ("BLAKE2b", Algorithm::Blake2b),
            ("adler32", Algorithm::Adler32),
        ] {
            assert_eq!(Algorithm::named(name), Some(found), "{name}");
        }
        assert_eq!(Algorithm::named("sha"), None);
    }
}
