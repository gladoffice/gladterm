//! Local Chat adapters. Discovery never loads code, starts a process or reads the PTY.
use crate::{
    i18n::{msg, tr},
    platform::files,
};
use anyhow::{Context, Result, ensure};
use gladterm_control::commands::Failure;
use std::{
    fs, io,
    io::Read,
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

pub(crate) use crate::plugin_paths as paths;
pub use paths::adapter;
use paths::directory;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Adapter,
}
impl Kind {
    pub fn label(self) -> &'static str {
        "Adapter"
    }
}

fn kind(name: &str) -> Option<Kind> {
    name.strip_suffix(".chat.lua")
        .filter(|id| paths::valid_name(id))
        .map(|_| Kind::Adapter)
}
pub fn installed() -> Result<Vec<(Kind, String)>> {
    let dir = directory()?;
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e).context(msg("Cannot list {}", &[&dir.display()])),
    };
    let mut files = vec![];
    for entry in entries {
        let entry = entry?;
        let Some(k) = entry.file_name().to_str().and_then(kind) else {
            continue;
        };
        if !entry.file_type()?.is_file() {
            continue;
        }
        files.push((
            k,
            entry
                .path()
                .into_os_string()
                .into_string()
                .map_err(|_| anyhow::anyhow!(tr("Choose a UTF-8 configuration directory.")))?,
        ));
    }
    files.sort_unstable();
    Ok(files)
}

fn checked_name(path: &str) -> Result<(&str, Kind)> {
    let name = Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .context(tr("Specify a plugin file."))?;
    if let Some(id) = name.strip_suffix(".chat.lua") {
        ensure!(
            crate::chat::Harness::followed(id).is_none(),
            msg(
                "The hook name {} is reserved. Choose another .chat.lua filename.",
                &[&id]
            )
        );
    }
    let k = kind(name).context(tr("Choose an installed Chat adapter."))?;
    Ok((name, k))
}

fn source(path: &str) -> Result<(&str, Kind, fs::File)> {
    let (name, k) = checked_name(path)?;
    let src = files::open_source(path).with_context(|| msg("Cannot open {}", &[&path]))?;
    let meta = src.metadata()?;
    ensure!(meta.is_file(), tr("Choose a regular file."));
    Ok((name, k, src))
}

fn save(dest: &Path, mut src: impl Read, previous: Option<&str>) -> Result<()> {
    let dir = dest.parent().unwrap();
    files::create_private_dir(dir)?;
    let mut tmp = NamedTempFile::new_in(dir)?;
    io::copy(&mut src, &mut tmp)?;
    if let Some(previous) = previous {
        // Serialize the compare-and-replace across local installer windows.
        let guard = files::lock_file(&files::canonicalize(dir)?)?;
        guard
            .try_lock()
            .context(tr("Another update is in progress. Try again."))?;
        ensure!(
            installed_text(dest)?.as_deref() == Some(previous),
            tr("The installed file changed. Choose it again to review the latest changes.")
        );
        tmp.persist(dest)
            .map_err(|e| e.error)
            .context(tr("Cannot update the plugin. Check directory permissions."))?;
    } else {
        tmp.persist_noclobber(dest)
            .map_err(|e| e.error)
            .with_context(|| {
                msg(
                    "Cannot install at {}. Check permissions or remove the installed copy first.",
                    &[&dest.display()],
                )
            })?;
    }
    Ok(())
}

fn install(path: &str) -> Result<()> {
    let (name, _, src) = source(path)?;
    install_as(name, src)
}

/// The launcher read the file before it asked for permission. Install exactly
/// that text and only take the name from the path.
pub fn install_piped(args: &[String]) -> Result<()> {
    let [path] = args else {
        return Err(Failure::usage("Use gladterm plugin install FILE.").into());
    };
    install_as(checked_name(path)?.0, io::stdin().lock())
}

fn install_as(name: &str, src: impl Read) -> Result<()> {
    let dest = directory()?.join(name);
    save(&dest, src, None)?;
    println!("Installed {}", dest.display());
    Ok(())
}

// A review owns the exact UTF-8 bytes that will be installed. A file
// selected in a downloads directory may change while the dialog is open.
pub struct Review {
    pub source: String,
    pub dest: PathBuf,
    pub kind: Kind,
    pub previous: Option<String>,
    pub next: String,
}

fn read_text(file: fs::File) -> Result<String> {
    ensure!(file.metadata()?.is_file(), tr("Choose a regular file."));
    let mut text = String::new();
    file.take(262145)
        .read_to_string(&mut text)
        .context(tr("Choose a UTF-8 plugin."))?;
    ensure!(text.len() <= 262144, tr("Shorten this plugin to 256 KiB."));
    Ok(text)
}

fn installed_text(dest: &Path) -> Result<Option<String>> {
    match files::open_no_follow(dest) {
        Ok(file) => Ok(Some(read_text(file)?)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).context(tr(
            "Cannot review the installed copy. Check permissions and remove any symlink.",
        )),
    }
}

impl Review {
    pub fn open(path: String) -> Result<Self> {
        ensure!(
            Path::new(&path).is_absolute() && !path.chars().any(char::is_control),
            tr("Choose a local file.")
        );
        let (name, kind, file) = source(&path)?;
        let dest = directory()?.join(name);
        let next = read_text(file)?;
        {
            // Compile for syntax only. Loading a Script would execute its top level.
            mlua::Lua::new()
                .load(&next)
                .set_mode(mlua::chunk::ChunkMode::Text)
                .into_function()
                .map_err(|e| {
                    anyhow::anyhow!(msg("Fix the Lua syntax before installing. {}", &[&e]))
                })?;
        }
        let previous = installed_text(&dest)?;
        ensure!(
            previous.as_ref() != Some(&next),
            msg("{} is already up to date.", &[&name])
        );
        Ok(Self {
            source: path,
            dest,
            kind,
            previous,
            next,
        })
    }

    pub fn save(&self) -> Result<()> {
        save(&self.dest, self.next.as_bytes(), self.previous.as_deref())
    }
}

pub fn command(args: &[String]) -> Result<()> {
    match args {
        [op, path] if op == "install-folder" => crate::packages::installer::install(path.clone()),
        [op, path] if op == "install" => install(path),

        [op, name, file] if op == "replay" => {
            let path = adapter(name)
                .ok()
                .filter(|path| path.is_file())
                .ok_or_else(|| not_installed(name))?;
            crate::feed::replay(
                path.to_str().context("Use a UTF-8 install directory")?,
                Path::new(file),
            )
        }
        [op] if op == "list" => {
            for (kind, path) in installed()? {
                println!("{}\t{path}", kind.label());
            }
            for (_, package) in crate::packages::discover(&[])? {
                if let Ok(package) = package {
                    println!("Plugin\t{}", package.folder.display());
                }
            }
            Ok(())
        }
        [op, name] if op == "remove" && crate::worker::valid_id(name) => {
            if !directory()?.join(name).is_dir() {
                return Err(not_installed(name).into());
            }
            crate::packages::installer::remove(name)
        }
        [op, name] if op == "remove" => {
            let path = installed()?
                .into_iter()
                .map(|(_, p)| p)
                .find(|p| Path::new(p).file_name() == Some(name.as_ref()))
                .ok_or_else(|| not_installed(name))?;
            fs::remove_file(path).with_context(|| format!("Cannot remove {name}"))?;
            println!(
                "Removed {name}. Open tabs keep running until you switch or close their Chat."
            );
            Ok(())
        }
        _ => Err(Failure::usage(
            "Usage: gladterm plugin install FILE_OR_FOLDER | list | remove NAME | replay NAME EVENTS.jsonl",
        )
        .into()),
    }
}

fn not_installed(name: &str) -> Failure {
    Failure::missing(format!(
        "No plugin {name:?} is installed. See gladterm plugin list."
    ))
}

/// End a command that needs no window, with the exit codes of the others.
pub fn finish(result: Result<()>) -> ! {
    std::process::exit(match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e:#}");
            e.downcast_ref::<Failure>()
                .map_or(1, |failure| failure.code as i32)
        }
    })
}

#[test]
fn an_update_replaces_only_the_reviewed_text() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("x.chat.lua");
    save(&dest, &b"one"[..], None).unwrap();
    save(&dest, &b"two"[..], Some("one")).unwrap();
    assert!(save(&dest, &b"three"[..], Some("one")).is_err());
    assert_eq!(installed_text(&dest).unwrap().as_deref(), Some("two"));
}

#[test]
fn upgrade_replays_an_alpha_adapter_without_replacing_a_bad_copy() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let adapter = dir.path().join("demo.chat.lua");
    let events = dir.path().join("events.jsonl");
    fs::write(
        &events,
        b"{\"type\":\"submitted\",\"session\":\"s\",\"text\":\"hello\"}\n",
    )?;
    let alpha = r#"chat = {title="Demo", program="demo"}
        function launch() end
        function handle(row) return row end"#;
    let replay = || crate::feed::replay(adapter.to_str().unwrap(), &events);
    for bad in [
        b"".as_slice(),
        b"\xff",
        &alpha.as_bytes()[..40],
        b"chat = 1; function launch() end",
    ] {
        fs::write(&adapter, bad)?;
        assert!(replay().is_err());
        assert!(save(&adapter, alpha.as_bytes(), None).is_err());
        assert_eq!(fs::read(&adapter)?, bad);
    }
    fs::write(&adapter, alpha)?;
    replay()?;
    let newer = format!("{alpha}\nchat.future = true");
    save(&adapter, newer.as_bytes(), Some(alpha))?;
    replay()?;
    assert_eq!(fs::read_to_string(adapter)?, newer);
    Ok(())
}
