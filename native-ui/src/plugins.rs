//! Local Reader files. Discovery never loads code, starts a process or reads the PTY.
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs, io,
    io::Read,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

#[derive(Clone)]
pub struct Selection {
    pub plugin: String,
    pub rules: Vec<String>,
}

impl Default for Selection {
    fn default() -> Self {
        Self {
            plugin: "auto".into(),
            rules: vec![],
        }
    }
}

pub(crate) use crate::plugin_paths as paths;
pub use paths::adapter;
use paths::directory;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Auto,
    Builtin,
    Events,
    Lua,
    Program,
    Adapter,
    Rules,
}
impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Builtin => "Built-in",
            Self::Events => "Events",
            Self::Lua => "Lua",
            Self::Program => "Process",
            Self::Adapter => "Adapter",
            Self::Rules => "Rules",
        }
    }
}

// One file per install. Never interpret an unknown script suffix as a program.
fn kind(name: &str) -> Option<Kind> {
    if !paths::valid_name(name) {
        return None;
    }
    if name.ends_with(".adapter.lua") || name.ends_with(".chat.lua") {
        return Some(Kind::Adapter);
    }
    match Path::new(name).extension() {
        Some(s) if s == "lua" => Some(Kind::Lua),
        Some(s) if s == "json" => Some(Kind::Rules),
        None => Some(Kind::Program),
        _ => None,
    }
}

// A remote PTY can influence the program name. Only an explicitly named,
// installed Lua adapter is eligible. Never derive an executable path from it.
pub fn automatic(program: &str) -> Result<Option<String>> {
    let name = format!("{program}.auto.lua");
    if kind(&name) != Some(Kind::Lua) {
        return Ok(None);
    }
    let file = directory()?.join(name);
    match file.symlink_metadata() {
        Ok(meta) => {
            ensure!(meta.is_file(), "Use a regular file for {}", file.display());
            Ok(Some(file.into_os_string().into_string().map_err(|_| {
                anyhow::anyhow!("Choose a UTF-8 configuration directory.")
            })?))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            Ok(crate::chat::Harness::lookup(program).map(|h| h.program().to_owned()))
        }
        Err(e) => Err(e).context(format!("Cannot inspect {}", file.display())),
    }
}

pub fn installed() -> Result<Vec<(Kind, String)>> {
    let dir = directory()?;
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e).context(format!("Cannot list {}", dir.display())),
    };
    let mut files = vec![];
    for entry in entries {
        let entry = entry?;
        let Some(k) = entry.file_name().to_str().and_then(kind) else {
            continue;
        };
        if !entry.file_type()?.is_file()
            || k == Kind::Program && entry.metadata()?.permissions().mode() & 0o100 == 0
        {
            continue;
        }
        files.push((
            k,
            entry
                .path()
                .into_os_string()
                .into_string()
                .map_err(|_| anyhow::anyhow!("Choose a UTF-8 configuration directory."))?,
        ));
    }
    files.sort_unstable();
    Ok(files)
}

fn source(path: &str, native: bool) -> Result<(&str, Kind, fs::File)> {
    let name = Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .context("Specify a plugin file.")?;
    if let Some(id) = name.strip_suffix(".chat.lua") {
        ensure!(
            crate::chat::Harness::lookup(id).is_none(),
            "The hook name {id} is reserved. Choose another .chat.lua filename."
        );
    }
    let k = kind(name).context("Use a .lua script, .json rules or an extensionless executable. Start the name with a letter or digit and use ASCII letters, numbers, dots, - or _.")?;
    ensure!(
        (k == Kind::Program) == native,
        "Use --native only for trusted extensionless executables. They run with your full user permissions."
    );
    let src = fs::File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .with_context(|| format!("Cannot open {path}"))?;
    let meta = src.metadata()?;
    ensure!(meta.is_file(), "Choose a regular file.");
    ensure!(
        !native || meta.permissions().mode() & 0o111 != 0,
        "Choose an executable program."
    );
    Ok((name, k, src))
}

fn save(dest: &Path, mut src: impl Read, native: bool, previous: Option<&str>) -> Result<()> {
    let dir = dest.parent().unwrap();
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let mut tmp = NamedTempFile::new_in(dir)?;
    io::copy(&mut src, &mut tmp)?;
    if native {
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o700))?;
    }
    if let Some(previous) = previous {
        // Serialize the compare-and-replace across local installer windows.
        let guard = fs::File::open(dir)?;
        guard
            .try_lock()
            .context("Another update is in progress. Try again.")?;
        ensure!(
            installed_text(dest)?.as_deref() == Some(previous),
            "The installed file changed. Choose it again to review the latest changes."
        );
        tmp.persist(dest)
            .map_err(|e| e.error)
            .context("Cannot update the plugin. Check directory permissions.")?;
    } else {
        tmp.persist_noclobber(dest)
            .map_err(|e| e.error)
            .with_context(|| {
                format!(
                    "Cannot install at {}. Check permissions or remove the installed copy first.",
                    dest.display()
                )
            })?;
    }
    Ok(())
}

fn install(path: &str, native: bool) -> Result<()> {
    let (name, _, src) = source(path, native)?;
    let dest = directory()?.join(name);
    save(&dest, src, native, None)?;
    if let Some(adapter) = name
        .strip_suffix(".adapter.lua")
        .or_else(|| name.strip_suffix(".chat.lua"))
    {
        println!(
            "Installed {}. Run ./gladterm run {adapter} only if you trust its launch command.",
            dest.display()
        );
    } else if let Some(program) = name.strip_suffix(".auto.lua") {
        println!(
            "Installed {}. Auto will use it for {program} when you open Reader.",
            dest.display()
        );
    } else {
        println!(
            "Installed {}. Select it with Ctrl+Shift+P in a tab.",
            dest.display()
        );
    }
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
    ensure!(file.metadata()?.is_file(), "Choose a regular file.");
    let mut text = String::new();
    file.take(262145)
        .read_to_string(&mut text)
        .context("Choose a UTF-8 plugin.")?;
    ensure!(text.len() <= 262144, "Shorten this plugin to 256 KiB.");
    Ok(text)
}

fn installed_text(dest: &Path) -> Result<Option<String>> {
    match fs::File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(dest)
    {
        Ok(file) => Ok(Some(read_text(file)?)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e)
            .context("Cannot review the installed copy. Check permissions and remove any symlink."),
    }
}

impl Review {
    pub fn open(path: String) -> Result<Self> {
        ensure!(
            Path::new(&path).is_absolute() && !path.chars().any(char::is_control),
            "Copy one absolute path to a Lua or JSON file, then choose Paste path."
        );
        let (name, kind, file) = source(&path, false)?;
        let dest = directory()?.join(name);
        let next = read_text(file)?;
        if kind == Kind::Rules {
            ensure!(next.len() <= 65536, "Shorten this rules file to 64 KiB.");
            crate::rules::parse(&next).context("Fix the JSON rules before installing.")?;
        } else {
            // Compile for syntax only. Loading a Script would execute its top level.
            mlua::Lua::new()
                .load(&next)
                .set_mode(mlua::chunk::ChunkMode::Text)
                .into_function()
                .map_err(|e| anyhow::anyhow!("Fix the Lua syntax before installing. {e}"))?;
        }
        let previous = installed_text(&dest)?;
        ensure!(
            previous.as_ref() != Some(&next),
            "{name} is already up to date."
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
        save(
            &self.dest,
            self.next.as_bytes(),
            false,
            self.previous.as_deref(),
        )
    }
}

pub fn command(args: &[String]) -> Result<()> {
    match args {
        [op, path] if op == "install" => install(path, false),
        [op, flag, path] if op == "install" && flag == "--native" => install(path, true),
        #[cfg(target_os = "linux")]
        [op, name, file] if op == "replay" => {
            let path = adapter(name, true)?;
            crate::feed::replay(
                path.to_str().context("Use a UTF-8 install directory")?,
                Path::new(file),
            )
        }
        [op] if op == "list" => {
            println!("Built-in\tRust Lens");
            for (kind, path) in installed()? {
                println!("{}\t{path}", kind.label());
            }
            Ok(())
        }
        [op, name] if op == "remove" => {
            ensure!(
                kind(name).is_some(),
                "Use the installed file name without a path. See ./gladterm plugin list."
            );
            let path = installed()?
                .into_iter()
                .map(|(_, p)| p)
                .find(|p| Path::new(p).file_name() == Some(name.as_ref()))
                .context("Plugin not listed. Check ./gladterm plugin list.")?;
            fs::remove_file(path)
                .with_context(|| format!("Cannot remove {name}. Check ./gladterm plugin list."))?;
            println!(
                "Removed {name}. Open tabs keep running until you switch or close their Reader."
            );
            Ok(())
        }
        _ => bail!(
            "Usage: ./gladterm plugin install [--native] FILE | list | remove NAME | replay NAME EVENTS.jsonl"
        ),
    }
}
