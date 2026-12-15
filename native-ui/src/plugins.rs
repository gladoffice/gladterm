//! Local Reader files. Discovery never loads code, starts a process or reads the PTY.
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs, io,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::Path,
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

fn install(path: &str, native: bool) -> Result<()> {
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
    let mut src = fs::File::options()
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
    let dir = directory()?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    let dest = dir.join(name);
    let mut tmp = NamedTempFile::new_in(&dir)?;
    io::copy(&mut src, &mut tmp)?;
    if native {
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o700))?;
    }
    tmp.persist_noclobber(&dest).map_err(|e| e.error).with_context(|| format!(
        "Cannot install at {}. To replace an existing copy, remove it with ./gladterm plugin remove {name} first.",dest.display()
    ))?;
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
