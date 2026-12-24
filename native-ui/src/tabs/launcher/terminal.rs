//! Agents that start as their original program in a terminal. The service
//! recognizes them there and reads their status with screen rules.
use super::acp;
use crate::{
    agents::{Agent, acp_label},
    i18n::tr,
    opencode_config::Folders,
};
use gladterm_control::{AgentPath, commands::agent::InstalledAgent};

/// The agents with rules in src/agents.rs: program and name. Without arguments
/// each one starts its interactive interface.
const PROGRAMS: &[(&str, &str)] = &[
    ("claude", "Claude Code"),
    ("codex", "Codex"),
    ("agy", "Google Antigravity"),
    ("opencode", "OpenCode"),
    ("amp", "Amp"),
    ("cline", "Cline"),
    ("copilot", "GitHub Copilot"),
    ("cursor-agent", "Cursor"),
    ("devin", "Devin"),
    ("droid", "Factory Droid"),
    ("gemini", "Gemini CLI"),
    ("grok", "Grok Build"),
    ("hermes", "Hermes Agent"),
    ("kilo", "Kilo"),
    ("kimi", "Kimi Code"),
    ("kiro-cli", "Kiro CLI"),
    ("letta", "Letta Code"),
    ("maki", "Maki"),
    ("muse", "Muse Code"),
    ("pi", "pi"),
    ("qodercli", "Qoder CLI"),
    ("qwen", "Qwen Code"),
];

/// The position and name of an agent with a terminal program.
pub(super) fn place(program: &str) -> Option<(usize, &'static str)> {
    let at = PROGRAMS.iter().position(|(id, _)| *id == program)?;
    Some((at, PROGRAMS[at].1))
}

pub fn known(program: &str) -> bool {
    place(program).is_some()
}

/// `agent start NAME` opens this agent in a terminal, since it has no ACP entry.
pub fn only(name: &str) -> bool {
    !matches!(name, "claude" | "codex") && known(name) && !acp::known(name)
}

/// What starts this program. These also send events.
pub fn reader(program: &str) -> String {
    match program {
        "claude" | "codex" => program.into(),
        // Without Chat if nobody can tell which plugins the user has.
        "opencode" if Folders::detect().is_some_and(|folders| folders.ready()) => program.into(),
        _ => format!("tui:{program}"),
    }
}

/// The program and name of a `reader` that needs no Chat.
pub fn resolve(reader: &str) -> Option<(&'static str, &'static str)> {
    let program = reader.strip_prefix("tui:")?;
    PROGRAMS.iter().copied().find(|(id, _)| *id == program)
}

pub fn program(name: &str) -> Option<&'static str> {
    Some(PROGRAMS[place(name)?.0].0)
}

pub fn title(program: &str) -> Option<&'static str> {
    Some(place(program)?.1)
}

/// One agent of the New menu with everything that is installed of it.
pub(in crate::tabs) struct Tile {
    pub name: String,
    pub terminal: Option<&'static str>,
    pub acp: Option<Agent>,
}

impl Tile {
    /// The ACP entry decides about the logo, since the user can change it.
    pub fn id(&self) -> &str {
        let acp = self.acp.as_ref().map(|agent| agent.id.as_str());
        acp.or(self.terminal).unwrap_or_default()
    }

    /// Labels and readers. A click starts the first.
    pub fn choices(&self) -> Vec<(String, String)> {
        let terminal = self
            .terminal
            .map(|program| (format!("{} TUI", self.name), reader(program)));
        let acp = self
            .acp
            .as_ref()
            .map(|agent| (acp_label(&self.name), format!("acp:{}", agent.id)));
        terminal.into_iter().chain(acp).collect()
    }

    /// What `agent start` runs, by name. An agent with one name for both keeps ACP.
    pub fn commands(&self) -> Vec<InstalledAgent> {
        let terminal = self
            .terminal
            .filter(|program| self.acp.as_ref().is_none_or(|agent| agent.id != *program))
            .map(|program| InstalledAgent {
                name: program.into(),
                title: acp::place(program).1,
                command: vec![program.into()],
                acp: false,
            });
        let acp = self.acp.as_ref().map(|agent| InstalledAgent {
            name: agent.id.clone(),
            title: agent.name.clone(),
            command: std::iter::once(&agent.program)
                .chain(&agent.args)
                .cloned()
                .collect(),
            acp: true,
        });
        terminal.into_iter().chain(acp).collect()
    }

    pub fn label(&self) -> String {
        self.choices().swap_remove(0).0
    }

    /// What a click runs, and where the other choice is.
    pub fn hint(&self) -> String {
        match (self.terminal, &self.acp) {
            (None, Some(agent)) => agent.hint(),
            (program, acp) => {
                let click = format!("{}    {}", self.label(), program.unwrap_or_default());
                match acp {
                    Some(_) => format!("{click}\n{}", tr("Right-click for more ways to open")),
                    None => click,
                }
            }
        }
    }
}

/// The installed agents in the order of the menu. An agent with a terminal
/// program and an ACP entry has one tile.
pub(super) fn tiles(paths: &AgentPath, entries: Vec<Agent>) -> Vec<Tile> {
    let mut entries: Vec<_> = entries
        .into_iter()
        .filter(|agent| paths.find(&agent.program).is_some())
        .collect();
    let mut tiles = Vec::new();
    for &(program, _) in PROGRAMS {
        if paths.find(program).is_none() {
            continue;
        }
        let entry = entries.iter().position(|a| acp::family(&a.id) == program);
        let acp = entry.map(|at| entries.remove(at));
        let id = acp.as_ref().map_or(program, |agent| &agent.id);
        tiles.push(Tile {
            name: acp::place(id).1,
            terminal: Some(program),
            acp,
        });
    }
    tiles.extend(entries.into_iter().map(|agent| Tile {
        name: agent.name.clone(),
        terminal: None,
        acp: Some(agent),
    }));
    tiles.sort_by_cached_key(|tile| acp::place(tile.id()).0);
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, fs};

    #[test]
    fn every_agent_with_screen_rules_has_a_terminal_program_and_a_logo() {
        let source = include_str!("../../../../src/agents.rs");
        let table = source.split_once("\nagents! {\n").unwrap().1;
        let table = table.split_once("\n}").unwrap().0;
        let rules: BTreeSet<_> = table
            .lines()
            .map(|line| line.split('"').nth(1).unwrap())
            .collect();
        assert_eq!(rules, PROGRAMS.iter().map(|(id, _)| *id).collect());
        for (id, _) in PROGRAMS {
            assert!(crate::icons::agent_mark(id, 20.).is_some(), "{id}");
        }
    }

    #[test]
    fn one_tile_per_agent_prefers_its_terminal_program() {
        let bin = tempfile::tempdir().unwrap();
        let install = |name: &str| {
            let file = bin.path().join(gladterm_control::program_name(name));
            fs::write(&file, "").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
            }
        };
        // Two executables, one for both, one of each kind alone.
        for name in [
            "claude",
            "claude-agent-acp",
            "amp",
            "amp-acp",
            "agy",
            "pi-acp",
            "hermes",
            "goose",
        ] {
            install(name);
        }
        let entries = acp::AGENTS.iter().map(acp::Preset::agent).collect();
        let paths = AgentPath::only(bin.path());
        let tiles = tiles(&paths, entries);
        let found: Vec<_> = tiles
            .iter()
            .map(|tile| {
                let readers = tile.choices().into_iter().map(|(_, reader)| reader);
                (tile.name.as_str(), readers.collect::<Vec<_>>().join(" "))
            })
            .collect();
        let expected = [
            ("Claude Code", "claude acp:claude-agent-acp"),
            ("Google Antigravity", "tui:agy acp:agy"),
            ("Amp", "tui:amp acp:amp-acp"),
            ("goose", "acp:goose"),
            ("pi ACP", "acp:pi-acp"),
            ("Hermes Agent", "tui:hermes"),
        ];
        assert_eq!(found, expected.map(|(name, r)| (name, r.to_owned())));
        assert_eq!(
            tiles[1].hint(),
            "Google Antigravity TUI    agy\nRight-click for more ways to open"
        );
        assert_eq!(tiles[3].hint(), "goose ACP    goose acp");
    }

    #[test]
    fn commands_keep_acp_for_agents_with_both() {
        assert_eq!(acp::reader("agy").unwrap(), "acp:agy");
        assert_eq!(acp::reader("claude").unwrap(), "claude");
        assert_eq!(acp::reader("hermes").unwrap(), "tui:hermes");
        assert!(only("amp") && !only("agy") && !only("codex"));
        assert_eq!(resolve("tui:amp"), Some(("amp", "Amp")));
        assert!(resolve("acp:agy").is_none() && resolve("tui:bash").is_none());
    }
}
