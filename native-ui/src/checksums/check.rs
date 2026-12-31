//! Find the files to calculate, and compare files with a list.
use super::{Algorithm, Entry, List, of_file, read, write};
use crate::{
    i18n::tr,
    platform::{files, process::load_canceled},
};
use std::{
    collections::{HashMap, HashSet},
    io::{self, Read, Write as _},
    path::{Path, PathBuf},
    sync::atomic::AtomicU64,
};

/// Larger ones are no lists.
const LIST: u64 = 64 * 1024 * 1024;

/// A file below the folder of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub path: PathBuf,
    /// Relative to that folder, with slashes.
    pub name: String,
    pub size: u64,
    /// Why it cannot be read.
    pub error: Option<String>,
}

/// The relative path as it appears in a list.
pub fn list_name(name: &Path) -> String {
    let name = name.to_string_lossy();
    if cfg!(windows) {
        name.replace('\\', "/")
    } else {
        name.into_owned()
    }
}

/// The folder that has all of these. A single folder is that folder itself.
pub fn folder_of(paths: &[PathBuf]) -> Option<&Path> {
    if let [one] = paths
        && one.is_dir()
    {
        return Some(one);
    }
    let mut folders = paths.first()?.ancestors().skip(1);
    folders.find(|folder| paths.iter().all(|path| path.starts_with(folder)))
}

/// These files and all inside these folders. Links and devices inside are left out.
/// What cannot be read has an error. Only canceling ends this early.
pub fn gather(folder: &Path, paths: &[PathBuf]) -> io::Result<Vec<Item>> {
    let mut seen = HashSet::new();
    let single = matches!(paths, [one] if !one.is_dir());
    let mut found = Vec::new();
    let mut waiting: Vec<_> = paths
        .iter()
        .rev()
        .map(|path| (path.clone(), true))
        .collect();
    while let Some((path, chosen)) = waiting.pop() {
        if load_canceled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let mut size = 0;
        let name = path.strip_prefix(folder).unwrap_or(&path);
        let looked = path.symlink_metadata().and_then(|info| {
            if info.is_dir() {
                let entries = path.read_dir()?.map(|entry| Ok((entry?.path(), false)));
                let mut entries = entries.collect::<io::Result<Vec<_>>>()?;
                entries.sort_unstable_by(|a, b| b.cmp(a));
                waiting.extend(entries);
                return Ok(false);
            }
            size = info.len();
            match info.is_file() {
                // A list could not name it.
                true if !single && name.to_str().is_none() => {
                    Err(io::Error::other(tr("Use a UTF-8 path.")))
                }
                false if chosen => Err(io::Error::other(tr("Choose a regular file."))),
                regular => Ok(regular),
            }
        });
        let error = match looked {
            Ok(false) => continue,
            Ok(true) => None,
            Err(e) => Some(e.to_string()),
        };
        if seen.insert(path.clone()) {
            found.push(Item {
                name: list_name(name),
                size,
                path,
                error,
            });
        }
    }
    Ok(found)
}

/// The old list's canonical name is only for leaving it out of the new list.
pub fn previous_list(path: &Path) -> io::Result<Option<PathBuf>> {
    match path.symlink_metadata() {
        Ok(info) if info.is_symlink() => Err(io::Error::other(tr(
            "Cannot save a checksum list to a symbolic link. Choose another name.",
        ))),
        Ok(info) if info.is_file() => files::canonicalize(path).map(Some),
        Ok(_) => Err(io::Error::other(tr("Choose a regular file."))),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Write a list of these files, whose names start from `folder`. If the place of the
/// list has all of them, the names start there, and the result is true.
pub fn save(
    path: &Path,
    folder: &Path,
    entries: Vec<(PathBuf, Entry)>,
    algorithms: &[Algorithm],
    replace: bool,
) -> io::Result<bool> {
    let name = path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let to = &files::canonicalize(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
    let path = to.join(name);
    let old = previous_list(&path)?;
    let start = files::canonicalize(folder)?;
    let entries = entries.into_iter().map(|(file, entry)| {
        let inside = file.strip_prefix(folder).map(|name| start.join(name));
        (inside.unwrap_or(file), entry)
    });
    // It is about to change, so it cannot name itself.
    let entries: Vec<_> = entries
        .filter(|(file, _)| Some(file) != old.as_ref())
        .collect();
    // It would replace the only file with a list of nothing.
    if entries.is_empty() {
        let taken = tr("That name is taken. Choose a different name.");
        return Err(io::Error::other(taken));
    }
    let fits = entries.iter().all(|(file, _)| file.starts_with(to));
    let base = if fits { to } else { &start };
    let entries = entries.into_iter().map(|(file, entry)| Entry {
        name: list_name(file.strip_prefix(base).unwrap_or(&file)),
        ..entry
    });
    let text = write(algorithms, &entries.collect::<Vec<_>>(), Some(&path));
    #[cfg_attr(not(unix), expect(unused_mut))]
    let mut staged = tempfile::Builder::new();
    // Others may read a list, unlike other temporary files.
    #[cfg(unix)]
    staged.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
    let mut file = staged.tempfile_in(to)?;
    file.write_all(text.as_bytes())?;
    if load_canceled() {
        return Err(io::ErrorKind::Interrupted.into());
    }
    if replace {
        files::publish(file, &path)?;
    } else {
        file.persist_noclobber(&path)?;
    }
    Ok(fits)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// All values of the list are right.
    Same(Vec<Algorithm>),
    Different,
    Missing,
    Unreadable(String),
    /// The list names a file outside of its folder, which nobody reads.
    Outside,
    /// The user chose it, but it is not in the list.
    Unlisted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    pub name: String,
    pub verdict: Verdict,
}

pub fn read_list(path: &Path) -> io::Result<List> {
    let file = files::open_no_follow(path)?;
    let info = file.metadata()?;
    let wrong = || io::Error::other(tr("This file is not a list of checksums."));
    if !info.is_file() || info.len() > LIST {
        return Err(wrong());
    }
    let mut bytes = Vec::new();
    file.take(LIST).read_to_end(&mut bytes)?;
    // By its first bytes it can be UTF-16, which > writes in Windows PowerShell.
    let (text, _, damaged) = encoding_rs::UTF_8.decode(&bytes);
    if damaged {
        return Err(wrong());
    }
    let list = read(&text, path);
    if list.lines.is_empty() {
        return Err(wrong());
    }
    Ok(list)
}

/// Compare the files of a list, one after the other. `chosen` are files that
/// should be in it.
pub fn verify(
    path: &Path,
    list: &List,
    chosen: &[PathBuf],
    bytes: &AtomicU64,
    mut found: impl FnMut(Checked),
) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    // A file can have several lines. Read it once.
    let mut places = HashMap::new();
    let mut groups: Vec<Vec<_>> = Vec::new();
    for line in &list.lines {
        let place = *places.entry(&line.name).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[place].push(line);
    }
    // The same file can have several spellings.
    let real = |path: &Path| files::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mut listed = HashSet::from([real(path)]);
    for lines in groups {
        if load_canceled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let first = lines[0];
        let verdict = match &first.path {
            None => Verdict::Outside,
            Some(name) => {
                if !chosen.is_empty() {
                    listed.insert(real(&folder.join(name)));
                }
                let mut wanted: Vec<_> = lines.iter().flat_map(|line| &line.algorithms).collect();
                wanted.sort_unstable();
                wanted.dedup();
                let wanted: Vec<Algorithm> = wanted.into_iter().copied().collect();
                let values =
                    files::with_project_file(folder, name, |path| of_file(path, &wanted, bytes));
                match values {
                    Ok(values) => {
                        let right = lines.iter().map(|line| {
                            let mut both = wanted.iter().zip(&values);
                            let same = both.find(|(one, value)| {
                                line.algorithms.contains(one)
                                    && value.eq_ignore_ascii_case(&line.value)
                            });
                            same.map(|(one, _)| *one)
                        });
                        let right: Option<Vec<_>> = right.collect();
                        right.map_or(Verdict::Different, Verdict::Same)
                    }
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(e),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => Verdict::Missing,
                    Err(e) => Verdict::Unreadable(e.to_string()),
                }
            }
        };
        found(Checked {
            name: first.name.clone(),
            verdict,
        });
    }
    for item in gather(folder, chosen)? {
        if !listed.contains(&real(&item.path)) {
            found(Checked {
                name: item.name,
                verdict: Verdict::Unlisted,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[cfg(unix)]
    #[test]
    fn saving_a_list_refuses_links_and_leaves_the_target_alone() {
        let dir = files::tempdir().unwrap();
        let root = dir.path();
        let document = root.join("notes");
        fs::write(&document, "keep").unwrap();
        for (name, target) in [
            ("SHA256SUMS", "notes"),
            ("dangling", "missing"),
            ("root", "/"),
        ] {
            let list = root.join(name);
            files::symlink(target, &list).unwrap();
            let error = save(&list, root, vec![], &[Algorithm::Sha256], true).unwrap_err();
            assert!(error.to_string().contains("symbolic link"), "{error}");
            assert_eq!(fs::read_link(list).unwrap(), Path::new(target));
        }
        assert_eq!(fs::read_to_string(document).unwrap(), "keep");
        assert!(!root.join("missing").exists());
    }

    #[test]
    fn a_list_never_replaces_the_only_file_it_would_name() {
        let dir = files::tempdir().unwrap();
        let file = dir.path().join("notes");
        fs::write(&file, "keep").unwrap();
        let entry = Entry {
            name: "notes".into(),
            size: 4,
            values: vec!["ab".repeat(32)],
        };
        let entries = vec![(file.clone(), entry)];
        save(&file, dir.path(), entries, &[Algorithm::Sha256], true).unwrap_err();
        assert_eq!(fs::read_to_string(file).unwrap(), "keep");
    }

    #[test]
    fn a_list_of_windows_powershell_is_read() {
        let dir = files::tempdir().unwrap();
        let path = dir.path().join("list");
        let text = format!("\u{feff}{}  项目.txt\r\n", "ab".repeat(32));
        let bytes: Vec<_> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        fs::write(&path, bytes).unwrap();
        let list = read_list(&path).unwrap();
        assert_eq!(list.lines[0].name, "项目.txt");
        assert!(list.unknown.is_empty());
        fs::write(&path, b"abababab  \xcf\xee").unwrap();
        assert!(read_list(&path).is_err());
    }

    #[test]
    fn a_list_finds_what_is_different_missing_and_new() {
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        fs::create_dir(root.join("docs")).unwrap();
        for name in ["a", "b", "c", "docs/d"] {
            fs::write(root.join(name), name).unwrap();
        }
        let paths = ["docs", "a", "b", "c", "a"].map(|name| root.join(name));
        let folder = folder_of(&paths).unwrap();
        assert_eq!(folder, root);
        let items = gather(folder, &paths).unwrap();
        let names: Vec<_> = items.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, ["docs/d", "a", "b", "c"]);

        let algorithms = [Algorithm::Sha256, Algorithm::Md5];
        let bytes = AtomicU64::new(0);
        let entries: Vec<_> = items
            .iter()
            .map(|item| Entry {
                name: item.name.clone(),
                size: item.size,
                values: of_file(&item.path, &algorithms, &bytes).unwrap(),
            })
            .collect();
        let path = root.join("CHECKSUMS");
        let text =
            write(&algorithms, &entries, None) + "MD5 (../e) = 900150983cd24fb0d6963f7d28e17f72\n";
        fs::write(&path, text).unwrap();
        fs::write(root.join("a"), "A").unwrap();
        fs::remove_file(root.join("b")).unwrap();
        fs::write(root.join("new"), "").unwrap();

        let list = read_list(&path).unwrap();
        let mut found = Vec::new();
        verify(&path, &list, std::slice::from_ref(&root), &bytes, |one| {
            found.push((one.name, one.verdict));
        })
        .unwrap();
        assert_eq!(
            found,
            [
                ("docs/d".into(), Verdict::Same(algorithms.to_vec())),
                ("a".into(), Verdict::Different),
                ("b".into(), Verdict::Missing),
                ("c".into(), Verdict::Same(algorithms.to_vec())),
                ("../e".into(), Verdict::Outside),
                ("new".into(), Verdict::Unlisted),
            ]
        );
        assert!(read_list(&root.join("c")).is_err());
    }
}
