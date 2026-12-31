//! Extract and compress for the menu, the buttons in Editor and commands. The
//! work happens in a private folder beside the result. Nothing is replaced.
use super::super::{
    Entry,
    data::same_version,
    display_path, filename, inspection, msg,
    navigation::named_path,
    tr,
    transfer::{self, numbered, pinned},
};
use super::names::Names;
use crate::platform::{
    archive::{
        self, Format, Kind, Level, Lock,
        staging::{self, LeftOut},
    },
    files::{self, Inspect, Metadata},
};
use gladterm_control::commands;
use std::{
    collections::HashMap,
    ffi::{OsStr, OsString},
    fs,
    io::{self, ErrorKind, Read as _},
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

/// Rarely the limit: 7-Zip has only the 5 seconds of `PATIENCE` for a list. After
/// that the names stay as they are.
const MAX_LIST: usize = 64 * 1024 * 1024;

#[derive(Clone)]
pub(crate) enum Work {
    Extract {
        archive: PathBuf,
        /// The folder for the contents. Without it they get one of their own
        /// beside the archive.
        to: Option<PathBuf>,
        password: Option<String>,
        /// The file that the user chose. The first look at it sets this, and a
        /// later one after a question has to find the same.
        seen: Arc<OnceLock<Metadata>>,
    },
    Compress {
        entries: Vec<Entry>,
        /// Without an extension.
        name: String,
        format: Format,
        level: Level,
        password: Option<String>,
        hide_names: bool,
    },
}

#[derive(Debug)]
pub(crate) struct Done {
    pub paths: Vec<PathBuf>,
    pub removed: LeftOut,
}

#[derive(Debug)]
pub(crate) enum Failure {
    /// The archive needs a password, or a different one.
    Password {
        wrong: bool,
    },
    Canceled,
    Refused(commands::Failure),
    Message(String),
}

impl Failure {
    pub fn text(self) -> Option<String> {
        Some(match self {
            Self::Password { wrong: true } => tr("Wrong password.").into(),
            Self::Password { wrong: false } => tr("This archive needs a password.").into(),
            Self::Canceled => return None,
            Self::Refused(error) => error.to_string(),
            Self::Message(text) => text,
        })
    }
}

/// Whether a command may put something at a path.
type Allowed<'a> = &'a dyn Fn(&Path) -> Result<(), commands::Failure>;

/// A name for a folder that every program of this system can handle.
fn usable(name: &OsStr) -> OsString {
    if !files::special(name) {
        return name.into();
    }
    let text = name.to_string_lossy();
    let text = text.trim_end_matches(['.', ' ']);
    if text.is_empty() {
        "archive".into()
    } else if files::special(text.as_ref()) {
        // Such as CON, also with an extension.
        format!("_{text}").into()
    } else {
        text.into()
    }
}

/// The name without the endings of archives.
pub(super) fn stem(name: &OsStr) -> OsString {
    let path = Path::new(name);
    if !name.to_str().is_some_and(crate::worker::archive) {
        return usable(name);
    }
    let stem = path.file_stem().unwrap_or(name);
    let tar = Path::new(stem).extension().is_some_and(|ext| ext == "tar");
    let stem = if tar {
        Path::new(stem).file_stem()
    } else {
        Some(stem)
    };
    usable(stem.unwrap_or(name))
}

/// The folder that holds all of them.
pub(super) fn common_folder(paths: &[PathBuf]) -> Option<&Path> {
    let mut folders = paths.first()?.ancestors().skip(1);
    folders.find(|folder| paths.iter().all(|path| path.starts_with(folder)))
}

/// A new archive is named after its only item, or after the folder of several.
pub(crate) fn default_name(paths: &[PathBuf]) -> String {
    let named = match paths {
        [path] => Some(&**path),
        _ => common_folder(paths),
    };
    // The top of a file system has no name.
    let name = named
        .and_then(Path::file_name)
        .unwrap_or("archive".as_ref());
    name.to_string_lossy().into_owned()
}

impl Work {
    /// The archive.
    pub fn title(&self) -> String {
        match self {
            Self::Extract { archive, .. } => filename(archive),
            Self::Compress { name, format, .. } => {
                display_path(Path::new(&format!("{name}.{}", format.extension())))
            }
        }
    }

    /// What a dialog can say before the work starts.
    pub fn check(&self) -> Result<(), String> {
        let Self::Compress {
            name,
            format,
            password,
            hide_names,
            ..
        } = self
        else {
            return Ok(());
        };
        named_path(Path::new(""), name)?;
        let Some(password) = password else {
            if *hide_names {
                return Err(tr("Enter a password to hide the file names.").into());
            }
            return Ok(());
        };
        if format.accepts(password) {
            return Ok(());
        }
        Err(if *format == Format::Zip {
            tr("A ZIP password has up to 99 letters, digits and symbols of a US keyboard. Change it or choose 7z.")
        } else {
            tr("A password must fit on one line.")
        }
        .into())
    }

    /// Blocks until the work ends.
    pub fn run(&self, canceled: &AtomicBool, allowed: Allowed) -> Result<Done, Failure> {
        match self {
            Self::Extract {
                archive,
                to,
                password,
                seen,
            } => extract(
                archive,
                to.as_deref(),
                password.as_deref(),
                seen,
                canceled,
                allowed,
            ),
            Self::Compress { .. } => self.compress(canceled, allowed),
        }
    }

    fn compress(&self, canceled: &AtomicBool, allowed: Allowed) -> Result<Done, Failure> {
        let Self::Compress {
            entries,
            name,
            format,
            level,
            password,
            hide_names,
        } = self
        else {
            unreachable!()
        };
        self.check().map_err(Failure::Message)?;
        let title = self.title();
        let cannot = |e| explain(e, "Cannot compress {}. {}", &title);
        let unchanged = || {
            let gone = entries.iter().find(|e| e.fetch_details().is_none());
            gone.map_or(Ok(()), |entry| Err(changed(&entry.path)))
        };
        unchanged()?;
        let paths = entries
            .iter()
            .map(|entry| files::entry_path(&entry.path))
            .collect::<io::Result<Vec<_>>>()
            .map_err(|e| cannot(e.into()))?;
        let folder = common_folder(&paths).ok_or(Failure::Canceled)?;
        let name = named_path(folder, &format!("{name}.{}", format.extension()))
            .map_err(Failure::Message)?;
        for path in &paths {
            archive::walk(path, |path, info, _| {
                if canceled.load(Ordering::Relaxed) {
                    return Err(ErrorKind::Interrupted.into());
                }
                let kind = info.file_type();
                // Reading a pipe would never end.
                if kind.is_dir() || kind.is_file() || kind.is_symlink() {
                    return Ok(true);
                }
                Err(io::Error::other(msg(
                    "{} is a device, pipe or socket.",
                    &[&display_path(path)],
                )))
            })
            .map_err(|e| cannot(e.into()))?;
        }
        let names: Vec<_> = paths
            .iter()
            .map(|path| path.strip_prefix(folder).unwrap().to_owned())
            .collect();
        staged(folder, allowed, |staging, pinned| {
            let file = format!("archive.{}", format.extension());
            let output = staging.contents().join(file);
            let relative = output.strip_prefix(pinned).unwrap();
            let lock = password.as_deref().map(|password| Lock {
                password,
                hide_names: *hide_names,
            });
            archive::compress(pinned, &names, relative, *format, *level, lock, canceled)
                .map_err(cannot)?;
            // 7-Zip opens the files by their names.
            unchanged()?;
            let name = name.file_name().unwrap();
            let path = publish(&output, pinned, folder, name, false, allowed)?;
            Ok(Done {
                paths: vec![path],
                removed: LeftOut::default(),
            })
        })
    }
}

fn changed(path: &Path) -> Failure {
    Failure::Message(msg(
        "{} changed since you selected it. Select it again.",
        &[&display_path(path)],
    ))
}

/// The archive as it is now, for a question before the work.
pub(super) fn look(archive: &Path) -> Result<Metadata, Failure> {
    let info = files::canonicalize(archive).and_then(|real| files::link_info(&real));
    info.map_err(|e| explain(e.into(), "Cannot extract {}. {}", &filename(archive)))
}

fn explain(error: archive::Failure, text: &'static str, name: &str) -> Failure {
    let reason = match error {
        archive::Failure::Password { wrong } => return Failure::Password { wrong },
        archive::Failure::DiskFull => {
            return Failure::Message(tr("The disk is full. Free some space and try again.").into());
        }
        archive::Failure::Io(e) if e.kind() == ErrorKind::Interrupted => return Failure::Canceled,
        archive::Failure::Io(e) => e.to_string(),
        archive::Failure::NoTar => tr(super::NO_TAR).into(),
        archive::Failure::NoSevenZip => tr(super::NO_SEVEN_ZIP).into(),
        archive::Failure::Helper(text) => display_path(Path::new(&text)),
    };
    Failure::Message(msg(text, &[&name, &reason]))
}

fn cannot_write(folder: &Path, error: io::Error) -> Failure {
    explain(
        error.into(),
        "Cannot write to {}. Check the folder and its permissions. {}",
        &display_path(folder),
    )
}

/// Work in a private folder inside `folder`, which stays the same one even if
/// somebody moves it. The second argument leads there.
fn staged<T>(
    folder: &Path,
    allowed: Allowed,
    work: impl FnOnce(&staging::Staging, &Path) -> Result<T, Failure>,
) -> Result<T, Failure> {
    let entry = folder.join(".gladterm-archive");
    allowed(&entry).map_err(Failure::Refused)?;
    pinned(&entry, |entry| {
        let folder = entry.parent().unwrap();
        let staging = staging::Staging::new(folder)?;
        Ok(work(&staging, folder))
    })
    .map_err(|e| cannot_write(folder, e))?
}

/// Give `from` a free name in the folder.
fn publish(
    from: &Path,
    pinned: &Path,
    folder: &Path,
    name: &OsStr,
    is_dir: bool,
    allowed: Allowed,
) -> Result<PathBuf, Failure> {
    for n in 1..1000 {
        let path = numbered(&folder.join(name), is_dir, "", n);
        if place(from, pinned, &path, allowed)? {
            return Ok(path);
        }
    }
    Err(name_taken())
}

/// Returns false if the name is taken.
fn place(from: &Path, pinned: &Path, path: &Path, allowed: Allowed) -> Result<bool, Failure> {
    allowed(path).map_err(Failure::Refused)?;
    match files::rename_new(from, &pinned.join(path.file_name().unwrap())) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(cannot_write(path.parent().unwrap(), e)),
    }
}

fn name_taken() -> Failure {
    Failure::Message(tr("That name is taken. Choose a different folder.").into())
}

fn extract(
    path: &Path,
    to: Option<&Path>,
    password: Option<&str>,
    seen: &OnceLock<Metadata>,
    canceled: &AtomicBool,
    allowed: Allowed,
) -> Result<Done, Failure> {
    let title = filename(path);
    let cannot = |e| explain(e, "Cannot extract {}. {}", &title);
    let open = || {
        let real = files::canonicalize(path)?;
        let file = files::open_no_follow(&real)?;
        let mut start = Vec::new();
        if file.metadata()?.is_file() {
            (&file).take(8192).read_to_end(&mut start)?;
        }
        let info = file.info()?;
        Ok((real, file, info, start))
    };
    let (real, file, info, start) = open().map_err(|e: io::Error| cannot(e.into()))?;
    if !same_version(seen.get_or_init(|| info.clone()), &info) {
        return Err(changed(path));
    }
    let mime = inspection::mime(&start);
    let kind = mime.map(|mime| Kind::of(&file, mime));
    let kind = kind.transpose().map_err(|e| cannot(e.into()))?.flatten();
    let kind = kind.ok_or_else(|| {
        let reason = tr("The file is not an archive that GladTerm knows.").to_owned();
        cannot(archive::Failure::Helper(reason))
    })?;
    let folder = to.or(path.parent()).unwrap_or(Path::new("/"));
    let folder = &files::canonicalize(folder).map_err(|e| cannot_write(folder, e))?;
    staged(folder, allowed, |staging, pinned| {
        let contents = staging.contents();
        let ignored =
            archive::extract(&real, &file, kind, &contents, password, canceled).map_err(cannot)?;
        // 7-Zip opens the archive by its name.
        if !files::link_info(&real).is_ok_and(|now| same_version(&info, &now)) {
            return Err(changed(path));
        }
        let broken = |e: io::Error| cannot(e.into());
        let old_names = staging::unlock(&contents).map_err(broken)?;
        let Some((mut made, mut outside)) =
            staging::make_links(&contents, ignored).map_err(broken)?
        else {
            let reason = "Dangerous link".to_owned();
            return Err(cannot(archive::Failure::Helper(reason)));
        };
        if old_names && mime == Some(super::ZIP) {
            // Without a list the names stay as they are.
            let list = archive::list(&file, kind, MAX_LIST).unwrap_or_default();
            if let Some(names) = Names::of(&archive::raw(&list)) {
                let unclear = names.rename(&contents).map_err(broken)?;
                for path in made.iter_mut().chain(&mut outside) {
                    *path = names.path(path);
                }
                outside.extend(unclear);
            }
        }
        let items = || {
            fs::read_dir(&contents)?
                .map(|entry| {
                    let entry = entry?;
                    Ok((entry.file_name(), entry.file_type()?.is_dir()))
                })
                .collect::<io::Result<Vec<_>>>()
        };
        let found = items().map_err(broken)?;
        if found.is_empty() && outside.is_empty() {
            return Err(Failure::Message(tr("This archive is empty.").into()));
        }
        let name = stem(path.file_name().unwrap_or_default());
        let own = to.is_none() && found == [(name.clone(), true)];
        let root = if own {
            contents.join(&name)
        } else {
            contents.clone()
        };
        let mut removed = staging::tidy(&root).map_err(broken)?;
        loop {
            stop_if(canceled)?;
            let dangling = staging::remove_dangling(&contents, &made).map_err(broken)?;
            if dangling.is_empty() {
                break;
            }
            outside.extend(dangling);
        }
        // On Windows 7-Zip does it.
        #[cfg(target_os = "macos")]
        files::copy_mark(&file, &root).map_err(broken)?;
        if own {
            for path in &mut outside {
                *path = path.strip_prefix(&name).unwrap_or(path).to_owned();
            }
        }
        removed.outside.extend(outside);
        removed.outside.sort();
        if to.is_none() {
            let path = publish(&root, pinned, folder, &name, true, allowed)?;
            return Ok(Done {
                paths: vec![path],
                removed,
            });
        }
        // Without what was left out. Another entry can have the name of that.
        let mut found = items().map_err(broken)?;
        found.sort();
        for (name, _) in &found {
            allowed(&folder.join(name)).map_err(Failure::Refused)?;
        }
        // An entry whose name is taken gets its number here already. A link to it
        // leads to nothing then, wherever it is and whatever the disk compares.
        let mut old_names = HashMap::new();
        let free = |path: PathBuf| path.symlink_metadata().is_err();
        for (name, is_dir) in found {
            if free(pinned.join(&name)) {
                continue;
            }
            let new = (2..)
                .map(|n| numbered(Path::new(&name), is_dir, "", n))
                .filter(|new| free(contents.join(new)))
                .take(1000)
                .find(|new| free(pinned.join(new)))
                .ok_or_else(name_taken)?;
            files::rename_new(&contents.join(&name), &contents.join(&new)).map_err(broken)?;
            old_names.insert(new, name);
        }
        let left_out = staging::remove_links_to(&contents, pinned).map_err(broken)?;
        removed.outside.extend(left_out.into_iter().map(|path| {
            let top = path.iter().next().map(Path::new);
            match top.and_then(|top| Some((top, old_names.get(top)?))) {
                Some((top, old)) if top == path => old.into(),
                Some((top, old)) => Path::new(old).join(path.strip_prefix(top).unwrap()),
                None => path,
            }
        }));
        removed.outside.sort();
        let mut items = items().map_err(broken)?;
        items.sort();
        stop_if(canceled)?;
        let mut paths: Vec<PathBuf> = Vec::new();
        for (name, _) in &items {
            let path = folder.join(name);
            // Another name now could be the one that a link leads to.
            match place(&contents.join(name), pinned, &path, allowed) {
                Ok(true) => paths.push(path),
                Ok(false) => return Err(partly(name_taken(), &paths)),
                Err(error) => return Err(partly(error, &paths)),
            }
        }
        Ok(Done { paths, removed })
    })
}

/// Entries in their place stay there, because other programs can already use or
/// replace them. The error names them.
fn partly(mut error: Failure, paths: &[PathBuf]) -> Failure {
    if let Failure::Refused(commands::Failure { message, .. }) | Failure::Message(message) =
        &mut error
        && !paths.is_empty()
    {
        let names = paths.iter().map(|path| display_path(path)).collect();
        message.push(' ');
        message.push_str(&msg("Extracted to {}", &[&transfer::some(names)]));
    }
    error
}

fn stop_if(canceled: &AtomicBool) -> Result<(), Failure> {
    if canceled.load(Ordering::Relaxed) {
        return Err(Failure::Canceled);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn run(work: &Work) -> Result<Done, Failure> {
        work.run(&AtomicBool::new(false), &|_| Ok(()))
    }

    fn entries(root: &Path, names: &[&str]) -> Vec<Entry> {
        let read = |name| Entry::read(&root.join(name)).unwrap();
        names.iter().map(read).collect()
    }

    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_folder_has_the_name_without_the_endings_of_an_archive() {
        for (name, expected) in [
            ("foo.zip", "foo"),
            ("foo.tar.gz", "foo"),
            ("foo.TGZ", "foo"),
            ("foo-1.2.tar.xz", "foo-1.2"),
            ("notes.txt.gz", "notes.txt"),
            ("项目.7z", "项目"),
            (".zip", ".zip"),
            ("renamed", "renamed"),
        ] {
            assert_eq!(stem(OsStr::new(name)), expected, "{name}");
        }
        #[cfg(windows)]
        for (name, expected) in [
            ("foo .zip", "foo"),
            ("notes..zip", "notes"),
            ("CON.zip", "_CON"),
            ("nul.txt.gz", "_nul.txt"),
            (" .zip", "archive"),
        ] {
            assert_eq!(stem(OsStr::new(name)), expected, "{name}");
        }
    }

    #[test]
    fn a_new_archive_goes_into_the_folder_of_all_items() {
        let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
        for (items, folder) in [
            (&["/a/b"][..], "/a"),
            (&["/a/b", "/a/c"], "/a"),
            (&["/a/b/c", "/a/d/e/f"], "/a"),
        ] {
            assert_eq!(common_folder(&paths(items)), Some(Path::new(folder)));
        }
    }

    #[test]
    fn items_come_back_from_every_format_without_replacing_anything() {
        items_come_back();
        archive::ONLY_SEVEN_ZIP.set(true);
        items_come_back();
    }

    fn items_come_back() {
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        fs::create_dir_all(root.join("项目/empty")).unwrap();
        fs::write(root.join("项目/a b.txt"), "hello").unwrap();
        fs::write(root.join("@list"), "second").unwrap();
        for (n, format) in Format::available().into_iter().enumerate() {
            let make = || Work::Compress {
                entries: entries(&root, &["项目", "@list"]),
                name: "all".into(),
                format,
                level: Level::ALL[n % 3],
                password: format.encrypts().then(|| "p w".into()),
                hide_names: format == Format::SevenZip,
            };
            let first = run(&make()).unwrap().paths;
            let extension = format.extension();
            assert_eq!(first, [root.join(format!("all.{extension}"))]);
            let second = run(&make()).unwrap().paths;
            assert_eq!(second, [root.join(format!("all 2.{extension}"))]);
            let open = |password: Option<&str>, to: Option<PathBuf>| {
                run(&Work::Extract {
                    seen: Arc::default(),
                    archive: first[0].clone(),
                    to,
                    password: password.map(Into::into),
                })
            };
            if format.encrypts() {
                assert!(matches!(
                    open(None, None),
                    Err(Failure::Password { wrong: false })
                ));
                assert!(matches!(
                    open(Some("no"), None),
                    Err(Failure::Password { wrong: true })
                ));
            }
            let done = open(Some("p w"), None).unwrap();
            let folder = &done.paths[0];
            assert_eq!(*folder, numbered(&root.join("all"), true, "", n + 1));
            assert_eq!(names(folder), ["@list", "项目"]);
            assert_eq!(
                fs::read_to_string(folder.join("项目/a b.txt")).unwrap(),
                "hello"
            );
            assert!(folder.join("项目/empty").is_dir());
            let loose = open(Some("p w"), Some(folder.clone())).unwrap().paths;
            assert_eq!(loose, [folder.join("@list 2"), folder.join("项目 2")]);
        }
        assert!(names(&root).iter().all(|name| !name.starts_with('.')));
    }

    #[test]
    fn a_higher_level_makes_a_smaller_archive() {
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        let text: String = (0..200_000_u64)
            .map(|n| format!("{} ", n.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 50))
            .collect();
        fs::write(root.join("text"), text).unwrap();
        for format in Format::available() {
            let [fast, normal, smallest] = Level::ALL.map(|level| {
                let work = Work::Compress {
                    entries: entries(&root, &["text"]),
                    name: "new".into(),
                    format,
                    level,
                    password: None,
                    hide_names: false,
                };
                fs::metadata(&run(&work).unwrap().paths[0]).unwrap().len()
            });
            // One run on macOS made the smallest xz file 2% larger than the normal one.
            let slack = if format == Format::TarXz {
                normal / 20
            } else {
                0
            };
            assert!(
                fast > normal && normal + slack > smallest && fast > smallest,
                "{format:?}: {fast} {normal} {smallest}"
            );
        }
    }

    /// Members with their contents, links to the second value, and the folder of
    /// the archive "foo.zip".
    fn unpack(
        members: &[(&str, &str)],
        links: &[(&str, &str)],
    ) -> (tempfile::TempDir, PathBuf, Result<Done, Failure>) {
        use zip::{ZipWriter, write::SimpleFileOptions};
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap().join("in");
        fs::create_dir(&root).unwrap();
        let archive = root.join("foo.zip");
        let mut zip = ZipWriter::new(fs::File::create(&archive).unwrap());
        let options = SimpleFileOptions::default();
        for (name, text) in members {
            zip.start_file(*name, options).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        for (name, target) in links {
            zip.add_symlink(*name, *target, options).unwrap();
        }
        zip.finish().unwrap();
        let done = run(&Work::Extract {
            seen: Arc::default(),
            archive,
            to: None,
            password: None,
        });
        (dir, root, done)
    }

    #[test]
    #[ignore = "run by reader_mutations"]
    fn mutate_reader_zip_paths() {
        let mut paths = Vec::new();
        crate::platform::mutations::text("../x", |name| {
            if name.ends_with('x') && name.len() < 100 && !name.contains(char::is_control) {
                paths.push(format!("{name}{}", paths.len()));
            }
        });
        let members: Vec<_> = paths.iter().map(|s| (s.as_str(), "a")).collect();
        let (dir, root, done) = unpack(&members, &[]);
        done.unwrap();
        assert_eq!(names(dir.path()), ["in"]);
        assert_eq!(names(&root), ["foo", "foo.zip"]);
    }

    #[test]
    fn a_folder_of_the_same_name_is_not_nested() {
        let (_dir, root, done) = unpack(&[("foo/a", "1"), ("foo/b/c", "2")], &[]);
        assert_eq!(done.unwrap().paths, [root.join("foo")]);
        assert_eq!(names(&root.join("foo")), ["a", "b"]);
        let (_dir, root, done) = unpack(&[("foo/a", "1"), ("b", "2")], &[]);
        assert_eq!(done.unwrap().paths, [root.join("foo")]);
        assert_eq!(names(&root.join("foo")), ["b", "foo"]);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn everything_from_a_downloaded_archive_keeps_its_mark() {
        use std::{os::unix::fs::PermissionsExt, process::Command};
        let mark = |path: &Path| {
            let mut cmd = Command::new("/usr/bin/xattr");
            let output = cmd.args(["-p", "com.apple.quarantine"]).arg(path).output();
            String::from_utf8(output.unwrap().stdout).unwrap()
        };
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::write(root.join("a/file"), "1").unwrap();
        fs::write(root.join("a/b/nested"), "2").unwrap();
        files::symlink("file", root.join("a/link")).unwrap();
        fs::set_permissions(root.join("a/file"), fs::Permissions::from_mode(0o444)).unwrap();
        for format in [Format::Zip, Format::SevenZip, Format::TarGz] {
            let archive = run(&Work::Compress {
                entries: entries(&root, &["a"]),
                name: "new".into(),
                format,
                level: Level::Normal,
                password: None,
                hide_names: false,
            });
            let archive = archive.unwrap().paths.remove(0);
            let extract = || {
                let done = run(&Work::Extract {
                    seen: Arc::default(),
                    archive: archive.clone(),
                    to: None,
                    password: None,
                });
                done.unwrap().paths.remove(0)
            };
            assert_eq!(mark(&extract().join("a/file")), "");
            let status = Command::new("/usr/bin/xattr")
                .args(["-w", "com.apple.quarantine", "0081;65000000;Safari;"])
                .arg(&archive)
                .status();
            assert!(status.unwrap().success());
            let folder = extract();
            let expected = mark(&archive);
            assert!(!expected.is_empty());
            for name in ["", "a", "a/file", "a/b", "a/b/nested"] {
                assert_eq!(mark(&folder.join(name)), expected, "{format:?} {name}");
            }
            let mode = fs::metadata(folder.join("a/file")).unwrap().permissions();
            assert_eq!(mode.mode() & 0o777, 0o444);
            assert!(folder.join("a/link").is_symlink());
        }
    }

    #[test]
    fn nothing_leaves_the_folder_of_a_hostile_archive() {
        // 7-Zip puts all of them inside.
        let members = [("../up", "1"), ("/top", "2"), ("a/../../b", "3")];
        let (dir, root, done) = unpack(&members, &[]);
        assert_eq!(done.unwrap().removed, LeftOut::default());
        assert_eq!(names(&root), ["foo", "foo.zip"]);
        assert_eq!(names(dir.path()), ["in"]);
        // 7-Zip refuses the first two and makes the last one. None stays, and
        // the user learns about each.
        for target in ["../../secret", "a/../../x", "/etc/passwd"] {
            for folder in ["", "foo/"] {
                let member = format!("{folder}ok");
                let link = format!("{folder}out");
                let (dir, root, done) = unpack(&[(&member, "1")], &[(&link, target)]);
                assert_eq!(
                    done.unwrap().removed.outside,
                    [PathBuf::from("out")],
                    "{target}"
                );
                assert_eq!(names(&root.join("foo")), ["ok"]);
                assert_eq!(names(dir.path()), ["in"]);
            }
        }
        // Nobody can tell which name this is, or a link pretends that another
        // one was left out. Nothing stays.
        let line = "ERROR: Dangerous link path was ignored : ok : ../../secret";
        for (name, target) in [
            ("a : b", "../../secret"),
            ("a\nb", "../../secret"),
            ("a", &format!("../../secret\n{line}")),
            // Its slashes put the link into some folders.
            (
                &format!("a : ../../secret\n{line}\nb"),
                "../../../../../../secret",
            ),
        ] {
            let (_dir, root, done) = unpack(&[("ok", "")], &[(name, target)]);
            assert!(matches!(done, Err(Failure::Message(_))), "{name}");
            assert_eq!(names(&root), ["foo.zip"]);
        }
    }

    #[test]
    fn links_to_links_inside_stay() {
        let framework = [
            ("X.framework/Versions/Current", "B"),
            ("X.framework/X", "Versions/Current/X"),
            ("X.framework/Services", "Versions/Current/Services"),
        ];
        let library = [("lib.1", "lib.1.2"), ("lib", "lib.1")];
        let files = [
            ("X.framework/Versions/B/X", "x"),
            ("X.framework/Versions/B/Services/x", "x"),
        ];
        for (members, links) in [
            (&[("lib.1.2", "x")][..], &library[..]),
            (&files, &framework),
        ] {
            let (_dir, root, done) = unpack(members, links);
            let Done { paths, removed } = done.unwrap();
            assert_eq!(removed, LeftOut::default());
            for (name, target) in links {
                // An archive with one folder of another name keeps it.
                let path = paths[0].join(name);
                assert_eq!(fs::read_link(&path).unwrap(), Path::new(target), "{name}");
            }
            assert_eq!(names(&root), ["foo", "foo.zip"]);
        }
        let (_dir, root, _done) = unpack(&[("lib.1.2", "x")], &library);
        assert_eq!(fs::read_to_string(root.join("foo/lib")).unwrap(), "x");
        // 7-Zip hides that this one is absolute.
        let links = [
            ("etc/alternatives/vi", "../../usr/bin/vim"),
            ("usr/bin/vi", "/etc/alternatives/vi"),
        ];
        let (_dir, root, done) = unpack(&[("usr/bin/vim", "x")], &links);
        assert_eq!(done.unwrap().removed.outside, [PathBuf::from("usr/bin/vi")]);
        assert_eq!(names(&root.join("foo/usr/bin")), ["vim"]);
        // More messages than a pipe holds.
        let many: Vec<_> = (0..1500)
            .map(|n| format!("{n}{}", "x".repeat(60)))
            .collect();
        let mut links = vec![("lib.1", "lib.1.2")];
        links.extend(many.iter().map(|name| (&**name, "lib.1")));
        let (_dir, root, done) = unpack(&[("lib.1.2", "x")], &links);
        assert_eq!(done.unwrap().removed, LeftOut::default());
        assert_eq!(names(&root.join("foo")).len(), 1502);
    }

    #[test]
    fn a_link_never_leads_to_an_older_entry_of_the_same_name() {
        let links = [("lib.1", "lib.1.2"), ("lib", "lib.1"), ("other", "ok")];
        let (_dir, root, _done) = unpack(&[("lib.1.2", "new"), ("ok", "")], &links);
        for old in ["lib.1.2", "lib.1"] {
            let to = root.join(format!("with {old}"));
            fs::create_dir(&to).unwrap();
            fs::write(to.join(old), "old").unwrap();
            let done = run(&Work::Extract {
                seen: Arc::default(),
                archive: root.join("foo.zip"),
                to: Some(to.clone()),
                password: None,
            });
            let outside = done.unwrap().removed.outside;
            if old == "lib.1" {
                assert_eq!(outside, [PathBuf::from("lib")]);
                assert_eq!(names(&to), ["lib 2.1", "lib.1", "lib.1.2", "ok", "other"]);
            } else {
                assert_eq!(outside, ["lib", "lib.1"].map(PathBuf::from));
                assert_eq!(names(&to).len(), 4);
            }
        }
    }

    /// Extract these beside an older `a`.
    fn beside_a(
        members: &[(&str, &str)],
        links: &[(&str, &str)],
    ) -> (tempfile::TempDir, PathBuf, Done) {
        let (dir, root, _done) = unpack(members, links);
        let to = root.join("to");
        fs::create_dir(&to).unwrap();
        fs::write(to.join("a"), "old").unwrap();
        let done = run(&Work::Extract {
            seen: Arc::default(),
            archive: root.join("foo.zip"),
            to: Some(to.clone()),
            password: None,
        });
        (dir, to, done.unwrap())
    }

    #[test]
    fn a_numbered_name_never_takes_that_of_another_entry() {
        let members = [("a", "first"), ("a 2", "second")];
        let (_dir, to, done) = beside_a(&members, &[("link", "a 2")]);
        assert!(done.removed.outside.is_empty());
        assert_eq!(names(&to), ["a", "a 2", "a 3", "link"]);
        let text = |name| fs::read_to_string(to.join(name)).unwrap();
        assert_eq!(
            ["a", "a 2", "a 3", "link"].map(text),
            ["old", "second", "first", "second"]
        );
        let many: Vec<_> = (2..1100).map(|n| format!("a {n}")).collect();
        let mut members = vec![("a", "first")];
        members.extend(many.iter().map(|name| (&**name, "")));
        let (_dir, to, _) = beside_a(&members, &[]);
        assert_eq!(fs::read_to_string(to.join("a 1100")).unwrap(), "first");
    }

    #[test]
    fn no_link_anywhere_leads_to_an_older_entry() {
        let members = [("a", "new"), ("dir/ok", "ok"), ("dir/sub/x", "")];
        let links = [
            ("dir/link", "../a"),
            ("dir/next", "link"),
            ("dir/good", "ok"),
            ("dir/sub/far", "../../dir/next"),
            ("top", "dir/../a"),
            ("upper", "A"),
        ];
        let (_dir, to, done) = beside_a(&members, &links);
        let mut outside = ["dir/link", "dir/next", "dir/sub/far", "top"]
            .map(PathBuf::from)
            .to_vec();
        // The disk decides whether this is the same name.
        if to.join("A").exists() {
            outside.push("upper".into());
        }
        assert_eq!(done.removed.outside, outside);
        assert_eq!(names(&to.join("dir")), ["good", "ok", "sub"]);
        assert_eq!(fs::read_to_string(to.join("a 2")).unwrap(), "new");
        // A folder that gets a number keeps the links that stay in it.
        let members = [("a/x", "new"), ("b", "")];
        let links = [("a/good", "x"), ("a/link", "../a/x"), ("deep", "a/x")];
        let (_dir, to, done) = beside_a(&members, &links);
        assert_eq!(done.removed.outside, ["a/link", "deep"].map(PathBuf::from));
        assert_eq!(names(&to.join("a 2")), ["good", "x"]);
        assert_eq!(names(&to), ["a", "a 2", "b"]);
    }

    #[test]
    fn missing_messages_do_not_hide_behind_forged_ones() {
        const LIMIT: usize = 1 << 20;
        let line = "ERROR: Dangerous link path was ignored : ";
        let long = format!("../../{}", "x".repeat(3000));
        let count = 390;
        let own: Vec<_> = (0..count).map(|n| format!("link{n:03}")).collect();
        let empty: Vec<_> = (0..count).map(|n| format!("empty{n:03}")).collect();
        // The first target pretends to be as many messages as the limit cuts.
        let forged = |extra: usize| {
            let lines = empty[..extra].iter();
            let lines = lines.map(|name| format!("\n{line}{name} : ../../x"));
            format!("../../x{}", lines.collect::<String>())
        };
        let length = |target: &str| line.len() + "link000 : \n".len() + target.len();
        let extra = (0..count)
            .find(|extra| {
                let rest = LIMIT - length(&forged(*extra));
                1 + extra + rest.div_ceil(length(&long)) == count
            })
            .unwrap();
        let first = forged(extra);
        let mut links: Vec<_> = own.iter().map(|name| (&**name, &*long)).collect();
        links[0].1 = &first;
        let members: Vec<_> = empty[..extra].iter().map(|name| (&**name, "")).collect();
        let (_dir, root, done) = unpack(&members, &links);
        assert!(matches!(done, Err(Failure::Message(_))));
        assert_eq!(names(&root), ["foo.zip"]);
    }

    #[test]
    fn nothing_goes_through_a_link_to_the_outside() {
        // In the folder of `unpack`, seen from the private folder.
        let out = "../../../outside";
        let folder = |name| (name, None, "");
        let file = |name| (name, Some(0o100644), "bad");
        let link = |name, target| (name, Some(0o120777), target);
        for members in [
            &[link("d", out), file("d/new")][..],
            &[file("d/new"), link("d", out)],
            &[link("d", out), folder("d/new/"), file("d/new/file")],
            &[folder("d/"), link("d", out)],
            &[folder("d/"), link("d", out), file("d/new")],
            &[link("d", out), link("d/new", "bad")],
            &[link("d", out), file("d")],
            &[file("d"), link("d", out)],
            &[link("d", "../../../outside/full"), file("d")],
            &[link("a", "b"), link("b", out), file("a/new")],
            &[link("a", "b"), link("b", "../.."), file("ok")],
            &[folder("d/"), link("a", out), link("d", "a"), file("d/new")],
        ] {
            let dir = files::tempdir().unwrap();
            let root = files::canonicalize(dir.path()).unwrap();
            let (inner, outside) = (root.join("in"), root.join("outside"));
            fs::create_dir(&inner).unwrap();
            fs::create_dir(&outside).unwrap();
            fs::write(outside.join("full"), "kept").unwrap();
            let before = outside.metadata().unwrap().modified().unwrap();
            let archive = inner.join("foo.zip");
            fs::write(&archive, stored(members)).unwrap();
            let done = run(&Work::Extract {
                seen: Arc::default(),
                archive,
                to: None,
                password: None,
            });
            assert_eq!(names(&outside), ["full"], "{members:?}");
            assert_eq!(fs::read_to_string(outside.join("full")).unwrap(), "kept");
            assert_eq!(outside.metadata().unwrap().modified().unwrap(), before);
            assert_eq!(names(&root), ["in", "outside"]);
            if let Ok(done) = done {
                archive::walk(&done.paths[0], |path, info, _| {
                    if info.is_symlink() && path.exists() {
                        assert!(files::canonicalize(path)?.starts_with(&done.paths[0]));
                    }
                    Ok(true)
                })
                .unwrap();
            } else {
                assert_eq!(names(&inner), ["foo.zip"]);
            }
        }
    }

    #[test]
    fn files_whose_names_meet_all_arrive() {
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        let extract = |name: &str, bytes: Vec<u8>| {
            fs::write(root.join(name), bytes).unwrap();
            let done = run(&Work::Extract {
                seen: Arc::default(),
                archive: root.join(name),
                to: None,
                password: None,
            });
            done.unwrap().paths.remove(0)
        };
        let texts = |folder: &Path| {
            let names = names(folder).into_iter();
            let read = |name| fs::read_to_string(folder.join(name)).unwrap();
            let mut texts: Vec<_> = names.map(read).collect();
            texts.sort();
            texts
        };
        let file = |name, text| (name, Some(0o100644), text);
        let same = extract(
            "same.zip",
            stored(&[file("a", "first"), file("a", "second")]),
        );
        assert_eq!(names(&same), ["a", "a_1"]);
        assert_eq!(texts(&same), ["first", "second"]);
        let case = [file("README", "first"), file("readme", "second")];
        let case = extract("case.zip", stored(&case));
        assert_eq!(texts(&case), ["first", "second"]);
        // In a tar the later one is a newer version.
        for seven in [false, true] {
            archive::ONLY_SEVEN_ZIP.set(seven);
            let tar = extract("same.tar", tar(&[("a", ""), ("a", "")]));
            assert_eq!(names(&tar), ["a"]);
        }
    }

    fn crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0, |crc, byte| {
            (0..8).fold(crc ^ u32::from(*byte), |crc, _| {
                (crc >> 1) ^ ((crc & 1) * 0xedb8_8320)
            })
        })
    }

    /// Without compression.
    fn gzip(bytes: &[u8]) -> Vec<u8> {
        let mut file = b"\x1f\x8b\x08\0\0\0\0\0\0\x03\x01".to_vec();
        let length = bytes.len() as u16;
        file.extend(length.to_le_bytes());
        file.extend((!length).to_le_bytes());
        file.extend(bytes);
        file.extend(crc(bytes).to_le_bytes());
        file.extend(u32::from(length).to_le_bytes());
        file
    }

    /// A ZIP file with members that a proper writer refuses, such as the same
    /// name twice. They have a mode, or are folders.
    fn stored(members: &[(&str, Option<u32>, &str)]) -> Vec<u8> {
        let (mut zip, mut index) = (Vec::new(), Vec::new());
        for (name, mode, text) in members {
            let mut fields = Vec::new();
            // Version, flags, method, time and a date in 1980.
            for value in [20_u16, 0, 0, 0, 0x21] {
                fields.extend(value.to_le_bytes());
            }
            let crc = crc(text.as_bytes());
            for value in [crc, text.len() as u32, text.len() as u32] {
                fields.extend(value.to_le_bytes());
            }
            fields.extend((name.len() as u32).to_le_bytes());
            index.extend(b"PK\x01\x02\x14\x03");
            index.extend(&fields);
            index.extend([0; 6]);
            index.extend((mode.unwrap_or(0o040755) << 16).to_le_bytes());
            index.extend((zip.len() as u32).to_le_bytes());
            index.extend(name.as_bytes());
            zip.extend(b"PK\x03\x04");
            zip.extend(fields);
            zip.extend(name.as_bytes());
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

    /// Headers of tar for empty files, or for hard links to the second value.
    fn tar(members: &[(&str, &str)]) -> Vec<u8> {
        let mut tar = Vec::new();
        for (name, target) in members {
            let mut header = [0; 512];
            let mut put =
                |at: usize, text: &[u8]| header[at..at + text.len()].copy_from_slice(text);
            put(0, name.as_bytes());
            put(100, b"0000644\0" as &[u8]);
            put(124, b"00000000000\0");
            put(136, b"00000000000\0");
            put(148, b"        ");
            put(156, if target.is_empty() { b"0" } else { b"1" });
            put(157, target.as_bytes());
            put(257, b"ustar\x0000");
            let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
            header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
            tar.extend(header);
        }
        tar.extend([0; 1024]);
        tar
    }

    #[test]
    fn a_tar_never_gets_a_hard_link_to_the_outside() {
        for seven in [false, true] {
            archive::ONLY_SEVEN_ZIP.set(seven);
            let dir = files::tempdir().unwrap();
            let root = files::canonicalize(dir.path()).unwrap().join("in");
            fs::create_dir(&root).unwrap();
            fs::write(dir.path().join("secret"), "text").unwrap();
            let archive = root.join("foo.tar");
            let members = [("ok", ""), ("same", "../../../secret")];
            fs::write(&archive, tar(&members)).unwrap();
            for to in [None, Some(root.clone())] {
                let done = run(&Work::Extract {
                    seen: Arc::default(),
                    archive: archive.clone(),
                    to,
                    password: None,
                });
                if Kind::Tar.needs_tar() {
                    assert!(matches!(done, Err(Failure::Message(_))));
                    assert_eq!(names(&root), ["foo.tar"]);
                } else {
                    assert_eq!(done.unwrap().removed.outside, [PathBuf::from("same")]);
                }
            }
            assert_eq!(names(dir.path()), ["in", "secret"]);
        }
    }

    #[test]
    fn seven_zip_refuses_a_damaged_tar_in_an_intact_file() {
        archive::ONLY_SEVEN_ZIP.set(true);
        let whole = tar(&[("a", ""), ("b", ""), ("c", "")]);
        let mut broken = whole.clone();
        broken[512 + 100] ^= 1;
        for (tar, fine) in [(&whole[..], true), (&whole[..512], false), (&broken, false)] {
            let dir = files::tempdir().unwrap();
            let root = files::canonicalize(dir.path()).unwrap();
            fs::write(root.join("foo.tar.gz"), gzip(tar)).unwrap();
            let done = run(&Work::Extract {
                seen: Arc::default(),
                archive: root.join("foo.tar.gz"),
                to: None,
                password: None,
            });
            if fine {
                assert_eq!(names(&done.unwrap().paths[0]), ["a", "b", "c"]);
                assert_eq!(names(&root), ["foo", "foo.tar.gz"]);
            } else {
                assert!(matches!(done, Err(Failure::Message(_))));
                assert_eq!(names(&root), ["foo.tar.gz"]);
            }
        }
    }

    #[test]
    fn a_file_replaced_during_a_question_is_left_alone() {
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        let [a, b] = ["a", "b"].map(|name| root.join(name));
        fs::write(&a, "one").unwrap();
        fs::write(&b, "two").unwrap();
        let compress = |path: &Path, name: &str| Work::Compress {
            entries: vec![Entry::read(path).unwrap()],
            name: name.into(),
            format: Format::Zip,
            level: Level::Fast,
            password: Some("p".into()),
            hide_names: false,
        };
        let [first, other] = [(&a, "first"), (&b, "other")]
            .map(|(path, name)| run(&compress(path, name)).unwrap().paths.remove(0));
        let mut work = Work::Extract {
            archive: first.clone(),
            to: None,
            password: None,
            seen: Arc::default(),
        };
        assert!(matches!(run(&work), Err(Failure::Password { .. })));
        fs::rename(&other, &first).unwrap();
        if let Work::Extract { password, .. } = &mut work {
            *password = Some("p".into());
        }
        assert!(matches!(run(&work), Err(Failure::Message(_))));
        let work = compress(&a, "again");
        fs::rename(&b, &a).unwrap();
        assert!(matches!(run(&work), Err(Failure::Message(_))));
        assert_eq!(names(&root), ["a", "first.zip"]);
    }

    #[test]
    fn a_file_replaced_just_before_the_program_starts_is_not_used() {
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        let [a, b] = ["a", "b"].map(|name| root.join(name));
        fs::write(&a, "one").unwrap();
        let compress = |name: &str| Work::Compress {
            entries: vec![Entry::read(&a).unwrap()],
            name: name.into(),
            format: Format::Zip,
            level: Level::Fast,
            password: None,
            hide_names: false,
        };
        let archive = run(&compress("first")).unwrap().paths.remove(0);
        let extract = Work::Extract {
            archive: archive.clone(),
            to: None,
            password: None,
            seen: Arc::default(),
        };
        for (work, path) in [(compress("again"), &a), (extract, &archive)] {
            fs::copy(path, &b).unwrap();
            // The work asks for its private folder after the first look.
            let result = work.run(&AtomicBool::new(false), &|_| {
                let _ = fs::rename(&b, path);
                Ok(())
            });
            assert!(matches!(result, Err(Failure::Message(_))), "{result:?}");
        }
        assert_eq!(names(&root), ["a", "first.zip"]);
        assert!(look(&root.join("gone.zip")).is_err());
    }

    #[test]
    fn a_failure_at_the_end_deletes_nothing_that_is_in_its_place() {
        let (_dir, root, _done) = unpack(&[("a", "new"), ("b", ""), ("c", "")], &[]);
        let to = root.join("to");
        fs::create_dir(&to).unwrap();
        let extract = |allowed: Allowed| {
            let work = Work::Extract {
                seen: Arc::default(),
                archive: root.join("foo.zip"),
                to: Some(to.clone()),
                password: None,
            };
            work.run(&AtomicBool::new(false), allowed).unwrap_err()
        };
        let check = |path: &Path, refused: bool| {
            if refused && path.ends_with("b") {
                return Err(commands::Failure::denied("no"));
            }
            Ok(())
        };
        // Known before the first one gets its place.
        extract(&|path| check(path, true));
        assert_eq!(names(&to), Vec::<String>::new());
        // Another program saves the first entry before the second one fails.
        let error = extract(&|path| {
            let placed = to.join("a").exists();
            if placed {
                fs::write(to.join("a"), "theirs").unwrap();
            }
            check(path, placed)
        });
        assert_eq!(names(&to), ["a"]);
        assert_eq!(fs::read_to_string(to.join("a")).unwrap(), "theirs");
        let text = error.text().unwrap();
        assert!(text.contains(&display_path(&to.join("a"))), "{text}");
    }

    #[test]
    fn a_name_taken_at_the_end_never_becomes_that_of_another_entry() {
        let members = [("a", "first"), ("a 2", "second")];
        let (_dir, root, _done) = unpack(&members, &[("link", "a 2")]);
        for (late, placed) in [("a", vec![]), ("a 2", vec!["a"])] {
            let to = root.join(format!("to {late}"));
            fs::create_dir(&to).unwrap();
            let work = Work::Extract {
                seen: Arc::default(),
                archive: root.join("foo.zip"),
                to: Some(to.clone()),
                password: None,
            };
            let seen = std::cell::Cell::new(0);
            let error = work.run(&AtomicBool::new(false), &|path| {
                if path.ends_with(late) {
                    seen.set(seen.get() + 1);
                    // The first question comes before the names are chosen.
                    if seen.get() == 2 {
                        fs::write(path, "theirs").unwrap();
                    }
                }
                Ok(())
            });
            let text = error.unwrap_err().text().unwrap();
            assert!(text.contains("That name is taken"), "{text}");
            let mut all = placed.clone();
            all.push(late);
            assert_eq!(names(&to), all);
            assert_eq!(fs::read_to_string(to.join(late)).unwrap(), "theirs");
            for name in placed {
                assert!(text.contains(&display_path(&to.join(name))), "{text}");
            }
        }
    }

    #[test]
    fn a_canceled_or_failed_extraction_leaves_nothing() {
        let dir = files::tempdir().unwrap();
        let root = files::canonicalize(dir.path()).unwrap();
        let archive = root.join("broken.zip");
        fs::write(&archive, b"PK\x03\x04 nothing").unwrap();
        let work = Work::Extract {
            seen: Arc::default(),
            archive,
            to: None,
            password: None,
        };
        assert!(matches!(run(&work), Err(Failure::Message(_))));
        let result = work.run(&AtomicBool::new(true), &|_| Ok(()));
        assert!(matches!(
            result,
            Err(Failure::Canceled | Failure::Message(_))
        ));
        let denied = |_: &Path| Err(commands::Failure::denied("no"));
        let result = work.run(&AtomicBool::new(false), &denied);
        assert!(matches!(result, Err(Failure::Refused(_))));
        assert_eq!(names(&root), ["broken.zip"]);
    }
}
