//! `gladterm skill`: what an agent has to know before it uses the commands.
use super::commands::{Authorized, authorize, older_agent, own_service, program};
use gladterm_control::{
    commands::{
        Call, Code, Failure,
        skill::{Harness, InLauncher, Skill},
    },
    permission::{Level, Query},
};
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

#[cfg(test)]
const HEAD: &str = "---
name: gladterm
";
/// SHA-256 of every text that a release has installed. A new text needs another
/// line. An update replaces only these.
const INSTALLED: &[&str] = &[
    // 1.0.0-alpha.1
    "1763f58e97dbf246059a56d7efde2035e39450616e2e895423e44af74cc0b005",
];
const TEXT: &str = include_str!("skill.md");

/// An installed copy outlives this program, so it uses the variable.
const VARIABLE: &str = "\"$GLADTERM_CLI\"";

fn is_own(installed: &[u8]) -> bool {
    let hash: String = Sha256::digest(installed)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    INSTALLED.contains(&hash.as_str())
}

fn text(program: &str) -> String {
    TEXT.replace("PROGRAM", program)
}

pub fn run(
    socket: &std::path::Path,
    call: &Call,
    request: InLauncher,
) -> Result<serde_json::Value, Failure> {
    let InLauncher::Skill { install } = request;
    let Some(harness) = install else {
        let skill = Skill {
            text: text(&program()),
            path: None,
        };
        return serde_json::to_value(skill).map_err(|e| Failure::new(Code::Failed, e.to_string()));
    };
    if started_by_agent(socket, call).map_err(crate::failure)? {
        return Err(Failure::denied(format!(
            "Only the user installs a skill. Ask the user to run {} skill --install {}.",
            program(),
            harness.name()
        )));
    }
    let path = install_at(harness)?;
    let skill = Skill {
        text: format!("Installed {}", path.display()),
        path: Some(path.to_string_lossy().into_owned()),
    };
    serde_json::to_value(skill).map_err(|e| Failure::new(Code::Failed, e.to_string()))
}

/// The service knows which processes belong to an agent. Without it no terminal
/// of GladTerm runs.
pub fn started_by_agent(socket: &std::path::Path, call: &Call) -> crate::Result<bool> {
    let query = Query {
        pid: std::process::id(),
        call: call.clone(),
        level: Level::Layout,
        object: None,
        approved: false,
    };
    // The first one comes from the environment, so ask the other one too.
    for socket in [&own_service(socket), socket] {
        let agent = match authorize(socket, &query)? {
            Authorized::NoService => false,
            Authorized::OlderService => {
                older_agent(&crate::overview(socket)?, call.caller.as_deref()).is_some()
            }
            Authorized::Verdict(verdict) => verdict.caller.agent.is_some(),
        };
        if agent {
            return Ok(true);
        }
    }
    Ok(false)
}

fn install_at(harness: Harness) -> Result<PathBuf, Failure> {
    let (variable, folder) = match harness {
        Harness::Claude => ("CLAUDE_CONFIG_DIR", ".claude"),
        Harness::Codex => ("CODEX_HOME", ".codex"),
    };
    let config = env::var_os(variable)
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| Some(env::home_dir()?.join(folder)))
        .ok_or_else(|| Failure::new(Code::Failed, "HOME is not set."))?;
    put(&config.join("skills/gladterm"))
}

/// Write the text in this folder, but never over the work of someone else.
fn put(dir: &Path) -> Result<PathBuf, Failure> {
    let path = dir.join("SKILL.md");
    let new = text(VARIABLE);
    if installed(&path)?.is_some_and(|old| old == new.as_bytes()) {
        return Ok(path);
    }
    fs::create_dir_all(dir)?;
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(new.as_bytes())?;
    // An editor can have saved the file in the meantime.
    match installed(&path)? {
        Some(_) => file.persist(&path),
        None => file.persist_noclobber(&path),
    }
    .map_err(|e| e.error)?;
    Ok(path)
}

/// The copy that a release installed here. Anything else is an error, also a link.
fn installed(path: &Path) -> Result<Option<Vec<u8>>, Failure> {
    let old = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
        Ok(info) if info.is_file() => fs::read(path)?,
        Ok(_) => Vec::new(),
    };
    if is_own(&old) {
        return Ok(Some(old));
    }
    Err(Failure::new(
        Code::Failed,
        format!("{} is another skill. Move it first.", path.display()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_unchanged_copy_of_this_skill_is_replaced() {
        let copy = text(VARIABLE);
        assert!(is_own(copy.as_bytes()), "Add the hash of the new text");
        assert!(!is_own(format!("{copy}\nMine.\n").as_bytes()));
        assert!(!is_own(HEAD.as_bytes()));
    }

    #[test]
    fn an_installation_keeps_what_others_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path().join("gladterm");
        let path = put(&dir).unwrap();
        assert!(is_own(&fs::read(&path).unwrap()));
        // A current copy is not written again.
        let time = std::time::SystemTime::UNIX_EPOCH;
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(time).unwrap();
        put(&dir).unwrap();
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), time);
        fs::write(&path, "mine").unwrap();
        assert!(put(&dir).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"mine");
        #[cfg(unix)]
        for target in ["missing", "copy"] {
            fs::write(dir.join("copy"), text(VARIABLE)).unwrap();
            fs::rename(&path, dir.join(format!("before {target}"))).unwrap();
            std::os::unix::fs::symlink(target, &path).unwrap();
            assert!(put(&dir).is_err(), "{target}");
            assert!(path.is_symlink());
        }
    }

    #[test]
    fn the_text_names_the_program_and_stays_short() {
        let text = text("/opt/gladterm");
        assert!(text.starts_with(HEAD));
        assert!(text.contains("/opt/gladterm --help") && !text.contains("PROGRAM"));
        assert!(text.lines().count() < 60, "Agents read all of it");
    }
}
