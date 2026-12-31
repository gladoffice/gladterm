//! Names in a ZIP file without the mark for UTF-8. Old programs, and many on
//! Chinese and Japanese Windows, write them in the encoding of their system.
//! 7-Zip keeps the bytes. Only on Windows it knows that encoding.
use super::super::transfer::numbered;
use crate::platform::{archive, files};
use chardetng::EncodingDetector;
use encoding_rs::{
    Encoding, ISO_8859_2, ISO_8859_4, WINDOWS_1250, WINDOWS_1252, WINDOWS_1254, WINDOWS_1257,
    WINDOWS_1258,
};
use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    fs::{self, DirEntry, File},
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

/// The upper half of code page 437, which the ZIP format names for old files.
const DOS: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐\
    └┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}";

/// How to read the names of one archive.
pub(super) struct Names {
    /// None for that of DOS.
    encoding: Option<&'static Encoding>,
    /// Parts of old names that are UTF-8 by accident, such as 图 in GBK.
    accidents: HashSet<Vec<u8>>,
}

/// The members in a list of 7-Zip.
fn records(mut list: &[u8]) -> impl Iterator<Item = &[u8]> {
    std::iter::from_fn(move || {
        if list.is_empty() {
            return None;
        }
        let end = list.windows(2).position(|pair| pair == b"\n\n");
        let (record, rest) = match end {
            Some(end) => (&list[..end], &list[end + 2..]),
            None => list.split_at(list.len()),
        };
        list = rest;
        Some(record)
    })
}

/// The name in a record, and whether nothing says that it is UTF-8.
fn name(record: &[u8]) -> Option<(&[u8], bool)> {
    let mut lines = record.split(|byte| *byte == b'\n');
    let name = lines.next()?.strip_prefix(b"Path = ")?;
    // A comment before it can look the same.
    let about = lines
        .rev()
        .find_map(|line| line.strip_prefix(b"Characteristics = "))
        .unwrap_or_default();
    // The second one is a field with the name in UTF-8.
    let marked = about
        .split(|byte| *byte == b' ')
        .any(|word| word == b"UTF8" || word == b"up");
    // Some programs forget the mark. Two characters of an old encoding can look
    // like one or two short ones of UTF-8, but hardly ever like longer ones.
    let clear = |text: &str| text.is_ascii() || text.contains(|c: char| c >= '\u{800}');
    Some((name, !marked && !str::from_utf8(name).is_ok_and(clear)))
}

impl Names {
    /// From the bytes that 7-Zip lists for a ZIP file. None if its names can stay
    /// as they are.
    pub fn of(list: &[u8]) -> Option<Self> {
        if cfg!(windows) || str::from_utf8(list).is_ok() {
            return None;
        }
        let (old, new): (Vec<_>, Vec<_>) =
            records(list).filter_map(name).partition(|(_, old)| *old);
        if old.iter().all(|(name, _)| str::from_utf8(name).is_ok()) {
            return None;
        }
        let parts = |names: &[(&[u8], bool)]| -> HashSet<Vec<u8>> {
            let parts = names
                .iter()
                .flat_map(|(name, _)| name.split(|b| *b == b'/'));
            let parts = parts.filter(|part| !part.is_ascii() && str::from_utf8(part).is_ok());
            parts.map(<[u8]>::to_vec).collect()
        };
        let accidents = &parts(&old) - &parts(&new);
        // One short name says little, so all of them decide.
        let all = old.iter().map(|(name, _)| *name).collect::<Vec<_>>();
        Some(Self {
            encoding: guess(&all.join(&b'\n')),
            accidents,
        })
    }

    fn decode(&self, name: &[u8]) -> Option<String> {
        let text = match self.encoding {
            Some(encoding) => encoding
                .decode_without_bom_handling_and_without_replacement(name)?
                .into_owned(),
            None => name
                .iter()
                .map(|byte| match byte.checked_sub(128) {
                    Some(at) => DOS.chars().nth(at.into()).unwrap(),
                    None => char::from(*byte),
                })
                .collect(),
        };
        (!text.contains(char::is_control)).then_some(text)
    }

    /// The readable name of a file or folder that has another one now.
    fn part(&self, name: &OsStr) -> Option<OsString> {
        let bytes = archive::raw(name.as_encoded_bytes());
        if str::from_utf8(&bytes).is_ok() && !self.accidents.contains(&*bytes) {
            return None;
        }
        let text = self.decode(&bytes)?;
        (!text.contains('/')).then(|| text.into())
    }

    pub fn path(&self, path: &Path) -> PathBuf {
        path.iter()
            .map(|part| self.part(part).unwrap_or_else(|| part.into()))
            .collect()
    }

    /// Give everything in a folder its readable name. What cannot have it keeps
    /// the old one. If two entries get the same name, one gets a number, and
    /// links with that name could lead to the wrong one. Returns those links,
    /// which are left out.
    pub fn rename(&self, root: &Path) -> io::Result<Vec<PathBuf>> {
        let (mut shared, mut unclear) = (HashSet::new(), Vec::new());
        self.rename_in(root, &mut shared)?;
        if shared.is_empty() {
            return Ok(unclear);
        }
        archive::walk(root, |path, info, _| {
            if info.is_symlink()
                && fs::read_link(path)?
                    .iter()
                    .any(|part| shared.contains(part))
            {
                fs::remove_file(path)?;
                unclear.push(path.strip_prefix(root).unwrap().to_owned());
            }
            Ok(true)
        })?;
        Ok(unclear)
    }

    /// Adds the names that more than one entry wanted.
    fn rename_in(&self, folder: &Path, shared: &mut HashSet<OsString>) -> io::Result<()> {
        let modified = folder.metadata()?.modified()?;
        for entry in entries(folder)? {
            let (path, kind) = (entry.path(), entry.file_type()?);
            if kind.is_dir() {
                self.rename_in(&path, shared)?;
            } else if kind.is_symlink() {
                let target = fs::read_link(&path)?;
                let new = self.path(&target);
                if new != target {
                    fs::remove_file(&path)?;
                    files::symlink(new, &path)?;
                }
            }
            if let Some(name) = self.part(&entry.file_name()) {
                place(&path, kind.is_dir(), &folder.join(name), shared)?;
            }
        }
        // The date in the archive, not that of the new names.
        let _ = File::open(folder).and_then(|folder| folder.set_modified(modified));
        Ok(())
    }
}

/// The rows of a ZIP file with readable names, if they are not already.
pub(super) fn readable(list: &[u8]) -> Option<Vec<u8>> {
    let list = archive::raw(list);
    let names = Names::of(&list)?;
    let mut text = Vec::with_capacity(list.len());
    for record in records(&list) {
        let old = name(record).filter(|(_, old)| *old);
        let new = old.and_then(|(name, _)| Some((name, names.decode(name)?)));
        if let Some((name, new)) = new {
            text.extend(b"Path = ");
            text.extend(new.as_bytes());
            text.extend(&record[b"Path = ".len() + name.len()..]);
        } else {
            text.extend(record);
        }
        text.extend(b"\n\n");
    }
    Some(text)
}

fn guess(names: &[u8]) -> Option<&'static Encoding> {
    let mut detector = EncodingDetector::new();
    detector.feed(names, true);
    let found = detector.guess(None, false);
    // The detector does not know that of DOS. Its accented letters are where
    // those of Windows have quotes and dashes.
    let latin = [
        WINDOWS_1252,
        WINDOWS_1250,
        WINDOWS_1254,
        WINDOWS_1257,
        WINDOWS_1258,
        ISO_8859_2,
        ISO_8859_4,
    ];
    let dos = latin.contains(&found) && names.iter().any(|byte| matches!(byte, 0x80..=0xa5));
    (!dos).then_some(found)
}

fn entries(folder: &Path) -> io::Result<Vec<DirEntry>> {
    fs::read_dir(folder)?.collect()
}

/// Move something to a name that can be taken. Folders of one name become one,
/// because programs mark only some of the names inside. Anything else gets a
/// number, and its name goes to `shared`.
fn place(from: &Path, is_dir: bool, to: &Path, shared: &mut HashSet<OsString>) -> io::Result<()> {
    let mut n = 1;
    loop {
        let path = numbered(to, is_dir, "", n);
        match files::rename_new(from, &path) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            // UTF-8 needs more bytes.
            Err(e) if e.kind() == ErrorKind::InvalidFilename => return Ok(()),
            other => return other,
        }
        if n == 1 && is_dir && path.symlink_metadata()?.is_dir() {
            for entry in entries(from)? {
                let is_dir = entry.file_type()?.is_dir();
                place(&entry.path(), is_dir, &path.join(entry.file_name()), shared)?;
            }
            return match fs::remove_dir(from) {
                // A name inside was too long to move.
                Err(e) if e.kind() == ErrorKind::DirectoryNotEmpty => Ok(()),
                other => other,
            };
        }
        shared.extend(to.file_name().map(OsStr::to_owned));
        n += 1;
    }
}

#[cfg(all(test, not(windows)))]
mod tests {
    use super::super::{list, work};
    use super::*;
    use encoding_rs::{GBK, SHIFT_JIS};
    use std::sync::{Arc, atomic::AtomicBool};

    /// A ZIP file of Windows. The mark comes after the name. A text such as
    /// `-> name` makes a link, as on Linux.
    fn zip(members: &[(&[u8], bool, &str)]) -> Vec<u8> {
        let (mut zip, mut index) = (Vec::new(), Vec::new());
        for (name, marked, text) in members {
            let target = text.strip_prefix("-> ");
            let text = target.unwrap_or(text);
            let (system, mode) = target.map_or((0, 0), |_| (3, 0o120777_u32));
            let mut fields = Vec::new();
            // Version, flags, method, time and a date in 1980.
            for value in [20_u16, u16::from(*marked) << 11, 0, 0, 0x21] {
                fields.extend(value.to_le_bytes());
            }
            let crc = crc32fast::hash(text.as_bytes());
            for value in [crc, text.len() as u32, text.len() as u32] {
                fields.extend(value.to_le_bytes());
            }
            fields.extend((name.len() as u32).to_le_bytes());
            index.extend(b"PK\x01\x02\x14");
            index.push(system);
            index.extend(&fields);
            index.extend([0; 6]);
            index.extend((mode << 16).to_le_bytes());
            index.extend((zip.len() as u32).to_le_bytes());
            index.extend(*name);
            zip.extend(b"PK\x03\x04");
            zip.extend(&fields);
            zip.extend(*name);
            zip.extend(text.as_bytes());
        }
        let start = zip.len() as u32;
        zip.extend(&index);
        zip.extend(b"PK\x05\x06\0\0\0\0");
        for _ in 0..2 {
            zip.extend((members.len() as u16).to_le_bytes());
        }
        zip.extend((index.len() as u32).to_le_bytes());
        zip.extend(start.to_le_bytes());
        zip.extend([0; 2]);
        zip
    }

    /// The names in the table, and the files with their contents.
    fn both(name: &str, members: &[(&[u8], bool, &str)]) -> (Vec<String>, Vec<(String, String)>) {
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        let archive = root.join(name);
        fs::write(&archive, zip(members)).unwrap();
        let file = fs::File::open(&archive).unwrap();
        let listing = list(&file, "application/zip").unwrap();
        let mut rows: Vec<_> = listing
            .rows
            .iter()
            .map(|row| row.name.to_string())
            .collect();
        rows.sort();
        let work = work::Work::Extract {
            seen: Arc::default(),
            archive,
            to: None,
            password: None,
        };
        let done = work.run(&AtomicBool::new(false), &|_| Ok(())).unwrap();
        assert_eq!(done.paths.len(), 1);
        let mut found = Vec::new();
        archive::walk(&root, |path, info, _| {
            if info.is_file() && path.parent() != Some(&*root) {
                let name = path.strip_prefix(&done.paths[0]).unwrap();
                let name = String::from_utf8_lossy(name.as_os_str().as_encoded_bytes());
                found.push((name.into_owned(), fs::read_to_string(path)?));
            }
            Ok(true)
        })
        .unwrap();
        found.sort();
        (rows, found)
    }

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut names: Vec<_> = names.iter().map(|name| name.to_string()).collect();
        names.sort();
        names
    }

    #[test]
    fn names_in_an_old_encoding_are_readable_in_the_table_and_on_disk() {
        let encoded = |encoding: &'static Encoding, names: &[&str]| -> Vec<Vec<u8>> {
            let encode = |name: &&str| encoding.encode(name).0.into_owned();
            names.iter().map(encode).collect()
        };
        // The first folder alone would be UTF-8.
        let chinese = [
            "图/说明文档.txt",
            "图/图",
            "项目计划/会议记录 2.doc",
            "a.txt",
        ];
        // The second byte of the first character is a backslash.
        let japanese = ["表示.txt", "写真/日本語のファイル.txt", "写真/テスト.txt"];
        let western = ["Größe.txt", "café.txt", "Übersicht/Müller.txt"];
        let dos = |name: &&str| -> Vec<u8> {
            let byte = |c: char| match DOS.chars().position(|other| other == c) {
                Some(at) => at as u8 + 128,
                None => c as u8,
            };
            name.chars().map(byte).collect()
        };
        for (names, bytes) in [
            (&chinese[..], encoded(GBK, &chinese)),
            (&japanese, encoded(SHIFT_JIS, &japanese)),
            (&western, western.iter().map(dos).collect()),
        ] {
            let members: Vec<_> = bytes.iter().map(|name| (&**name, false, "x")).collect();
            let (rows, found) = both("old.zip", &members);
            assert_eq!(rows, sorted(names));
            let found: Vec<_> = found.into_iter().map(|(name, _)| name).collect();
            assert_eq!(found, sorted(names));
        }
        assert_eq!(DOS.chars().count(), 128);
    }

    #[test]
    fn names_in_utf_8_stay_with_and_without_the_mark() {
        for marked in [false, true] {
            let names = ["项目/é.txt", "ͼ", "plain"];
            let members = names.map(|name| (name.as_bytes(), marked, "x"));
            let (rows, found) = both("new.zip", &members);
            assert_eq!(rows, sorted(&names));
            assert_eq!(found.len(), 3);
            assert!(found.iter().all(|(name, _)| names.contains(&&**name)));
        }
    }

    #[test]
    fn marked_and_old_names_share_a_folder_and_keep_all_files() {
        let old = |name| GBK.encode(name).0.into_owned();
        let (note, plan, picture) = (old("项目/说明文档"), old("项目/计划.txt"), old("图"));
        let members: [(&[u8], bool, &str); 8] = [
            (&note, false, "old"),
            ("项目/说明文档".as_bytes(), true, "marked"),
            (&note, false, "again"),
            (&plan, false, "plan"),
            ("项目/😀".as_bytes(), true, "smile"),
            // UTF-8 by accident as well.
            (&picture, false, "picture"),
            ("Ç".as_bytes(), true, "letter"),
            // Without the mark, but no program for Chinese writes this in GBK.
            ("项目/日志.txt".as_bytes(), false, "log"),
        ];
        let (rows, found) = both("all.zip", &members);
        assert_eq!(
            rows.iter().filter(|name| *name == "项目/说明文档").count(),
            3
        );
        let mut texts: Vec<_> = found.iter().map(|(_, text)| &**text).collect();
        texts.sort();
        assert_eq!(
            texts,
            [
                "again", "letter", "log", "marked", "old", "picture", "plan", "smile"
            ]
        );
        let text = |name: &str| &*found.iter().find(|(other, _)| other == name).unwrap().1;
        for (name, expected) in [
            ("项目/说明文档", "marked"),
            ("项目/计划.txt", "plan"),
            ("项目/日志.txt", "log"),
            ("图", "picture"),
            ("Ç", "letter"),
        ] {
            assert_eq!(text(name), expected);
        }
        // An archive with one folder of its own name gives that folder.
        let (_, found) = both("项目.zip", &members[..5]);
        assert!(found.iter().any(|(name, _)| name == "计划.txt"));
    }

    #[test]
    fn a_link_to_a_name_that_two_files_get_is_left_out() {
        let old = |name| GBK.encode(name).0.into_owned();
        let (note, plan) = (old("项目/说明文档"), old("项目/会议记录"));
        let (first, second) = (old("项目/快捷方式"), old("项目/其他链接"));
        let members: [(&[u8], bool, &str); 6] = [
            ("项目/plan".as_bytes(), true, "marked"),
            (&old("项目/plan"), false, "old"),
            (&note, false, "note"),
            (&plan, false, "minutes"),
            // In the folder with the old name this was the old one.
            (&first, false, "-> plan"),
            (&second, false, "-> note"),
        ];
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        let archive = root.join("all.zip");
        fs::write(&archive, zip(&members)).unwrap();
        let work = work::Work::Extract {
            seen: Arc::default(),
            archive,
            to: Some(root.clone()),
            password: None,
        };
        let done = work.run(&AtomicBool::new(false), &|_| Ok(())).unwrap();
        assert_eq!(done.removed.outside, [PathBuf::from("项目/快捷方式")]);
        let folder = root.join("项目");
        let text = |name: &str| fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!(
            (text("plan"), text("plan 2")),
            ("marked".into(), "old".into())
        );
        assert!(folder.join("快捷方式").symlink_metadata().is_err());
        let other = fs::read_link(folder.join("其他链接")).unwrap();
        assert_eq!(other, Path::new("note"));
    }

    #[test]
    fn old_names_stay_in_the_folder_and_control_characters_stay_out() {
        let up = GBK.encode("../../说明文档.txt").0;
        let strange = GBK.encode("会议\u{1}记录").0;
        let members: [(&[u8], bool, &str); 2] = [(&up, false, "up"), (&strange, false, "x")];
        let (rows, found) = both("up.zip", &members);
        assert!(rows.iter().all(|name| !name.contains(char::is_control)));
        assert_eq!(found.len(), 2);
        assert!(found.contains(&("说明文档.txt".into(), "up".into())));
        assert!(found.iter().all(|(name, _)| !name.contains("会议")));
    }
}
