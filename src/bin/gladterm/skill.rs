//! `gladterm skill`: what an agent has to know before it uses the commands.
use super::commands::{Authorized, authorize, older_agent, own_service, program};
use gladterm_control::{
    commands::{
        Call, Code, Failure,
        skill::{Harness, InLauncher, Skill},
    },
    permission::{Level, Query},
};
use std::{env, fs, io::Write, path::PathBuf};

const HEAD: &str = "---
name: gladterm
";
/// In every version of this skill. Another one can have the same name.
const OWN: &str = "Everything the user can do in the window has a command.";
const TEXT: &str = include_str!("skill.md");

/// An installed copy outlives this program, so it uses the variable.
const VARIABLE: &str = "\"$GLADTERM_CLI\"";

fn is_own(installed: &str) -> bool {
    installed.starts_with(HEAD) && installed.contains(OWN)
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
    let dir = config.join("skills/gladterm");
    let path = dir.join("SKILL.md");
    match fs::read_to_string(&path) {
        Ok(old) if !is_own(&old) => {
            return Err(Failure::new(
                Code::Failed,
                format!("{} is another skill. Move it first.", path.display()),
            ));
        }
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    fs::create_dir_all(&dir)?;
    let mut file = tempfile::NamedTempFile::new_in(&dir)?;
    file.write_all(text(VARIABLE).as_bytes())?;
    file.persist(&path).map_err(|e| e.error)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_copy_of_this_skill_is_replaced() {
        assert!(is_own(&text(VARIABLE)));
        // The start of the copy that alpha.1 installed.
        let alpha = "---\nname: gladterm\ndescription: Control and customize\n---\n\n# GladTerm\n\n\
            Everything the user can do in the window has a command. Start here:\n";
        assert!(is_own(alpha));
        let other = "---\nname: gladterm\ndescription: My notes on GladTerm\n---\n\n# GladTerm\n";
        assert!(!is_own(other) && !is_own("mine"));
    }

    #[test]
    fn the_text_names_the_program_and_stays_short() {
        let text = text("/opt/gladterm");
        assert!(text.starts_with(HEAD));
        assert!(text.contains("/opt/gladterm --help") && !text.contains("PROGRAM"));
        assert!(text.lines().count() < 60, "Agents read all of it");
    }
}
