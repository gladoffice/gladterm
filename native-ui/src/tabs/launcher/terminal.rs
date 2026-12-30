//! Agents that start as their original program in a terminal. The service
//! recognizes them there and reads their status with screen rules.
use super::acp;
use crate::{
    agents::{Agent, Kind, acp_label, options},
    i18n::tr,
    opencode_config::Folders,
    worker::profile::Harness,
};
use gladterm_control::{AgentPath, Conversation, commands::agent::InstalledAgent};
use std::path::Path;

/// The agents with rules in src/agents.rs: program and name. Without arguments
/// each one starts its interactive interface.
const PROGRAMS: &[(&str, &str)] = &[
    ("claude", "Claude Code"),
    ("codex", "Codex"),
    ("agy", "Antigravity"),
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

pub fn presets() -> Vec<Agent> {
    let ids = PROGRAMS.iter().map(|(id, _)| id);
    ids.filter_map(|id| preset(id)).collect()
}

pub fn preset(id: &str) -> Option<Agent> {
    let (_, name) = place(id)?;
    Some(Agent {
        id: id.into(),
        name: name.into(),
        program: id.into(),
        ..Default::default()
    })
}

pub fn known(program: &str) -> bool {
    place(program).is_some()
}

/// The agent that a program is, by its file name.
pub fn family(program: &str) -> Option<&'static str> {
    let path = Path::new(program);
    let name = match cfg!(windows) {
        true => path.file_stem(),
        false => path.file_name(),
    };
    self::program(name?.to_str()?)
}

/// Whether an entry starts this agent and not, for example, a shell for it.
pub fn runs(id: &str, agent: &str) -> bool {
    let entry = Kind::Tui.resolve(id);
    entry.is_some_and(|entry| family(&entry.program) == Some(agent))
}

/// The agent whose launcher starts this program, so that it has Chat.
pub fn chat(program: &str) -> Option<Harness> {
    Harness::lookup(family(program)?).filter(|harness| {
        // Without Chat if nobody can tell which plugins the user has.
        *harness != Harness::OpenCode || Folders::detect().is_some_and(|folders| folders.ready())
    })
}

/// `agent start NAME` opens this agent in a terminal without Chat, since it
/// has no ACP entry.
pub fn only(name: &str) -> bool {
    !Kind::Acp.known(name)
        && Kind::Tui
            .resolve(name)
            .is_some_and(|agent| chat(&agent.program).is_none())
}

/// The launcher entry that starts this agent.
pub fn reader(id: &str) -> String {
    match Harness::lookup(id) {
        None if !id.starts_with("acp:") => format!("tui:{id}"),
        _ => id.into(),
    }
}

/// The ID of the agent that a `reader` starts in a terminal.
pub fn entry(reader: &str) -> Option<&str> {
    let harness = Harness::lookup(reader).map(Harness::program);
    reader.strip_prefix("tui:").or(harness)
}

/// The launcher entry that starts the agent of a conversation anew.
pub fn anew(conversation: &Conversation) -> String {
    match conversation.entry.as_str() {
        id if Kind::Tui.known(id) => reader(id),
        _ => conversation.agent.clone(),
    }
}

/// The recorded entry of a conversation if it still runs that agent. Without it,
/// as for a program typed in a shell, no arguments belong to the conversation.
pub fn resumed(
    conversation: &Conversation,
    resolve: impl Fn(&str) -> Option<Agent>,
) -> Option<Agent> {
    let mut agent = resolve(&conversation.entry).filter(|_| conversation.launcher)?;
    let family = family(&agent.program).filter(|name| *name == conversation.agent)?;
    let looser = agent.looser() && !conversation.unasked;
    if looser || !options::repeatable(Some(family), &agent.args) {
        agent.args.clear();
    }
    Some(agent)
}

/// The ACP command that continues a conversation, and whether GladTerm knows
/// enough to start it without asking. Without a record, a built-in agent gets
/// its original arguments.
pub fn resumed_acp(
    conversation: &Conversation,
    resolve: impl Fn(&str) -> Option<Agent>,
) -> (Agent, bool) {
    let id = conversation.acp().unwrap_or(&conversation.agent);
    let mut agent = resolve(id).unwrap_or_else(|| Agent {
        name: id.into(),
        program: id.into(),
        ..Default::default()
    });
    let recorded = conversation.entry == conversation.agent;
    if recorded && (conversation.unasked || !agent.looser()) {
        return (agent, true);
    }
    let preset = Kind::Acp.preset(gladterm_control::acp_program(id));
    let known = preset.is_some();
    if let Some(preset) = preset {
        agent.args = preset.args;
    }
    (agent, known)
}

/// The arguments of one start come before those of the agent, which can end with
/// a prompt. Codex refuses a second model, so the one of this start replaces it.
pub fn join(start: Vec<String>, mut args: Vec<String>) -> Vec<String> {
    if start.first().is_some_and(|arg| arg == "--model") {
        let end = args.iter().position(|arg| arg == "--");
        let rest = args.split_off(end.unwrap_or(args.len()));
        while let Some(at) = args.iter().position(|arg| arg == "--model" || arg == "-m") {
            args.drain(at..(at + 2).min(args.len()));
        }
        args.retain(|arg| !arg.starts_with("--model=") && !arg.starts_with("-m"));
        args.extend(rest);
    }
    start.into_iter().chain(args).collect()
}

pub fn program(name: &str) -> Option<&'static str> {
    let name = match cfg!(windows) {
        true => &name.to_ascii_lowercase(),
        false => name,
    };
    Some(PROGRAMS[place(name)?.0].0)
}

pub fn title(program: &str) -> Option<&'static str> {
    Some(place(program)?.1)
}

/// One agent of the New menu with everything that is installed of it.
pub(in crate::tabs) struct Tile {
    pub name: String,
    pub terminal: Option<Agent>,
    pub acp: Option<Agent>,
}

impl Tile {
    pub fn id(&self) -> &str {
        let agent = self.acp.as_ref().or(self.terminal.as_ref());
        agent.map_or("", |agent| &agent.id)
    }

    /// The name of its logo for `agent_mark`. One that the user chose wins.
    pub fn logo(&self) -> String {
        let chosen = |agent: &Option<Agent>| agent.as_ref().is_some_and(|a| a.icon.is_some());
        match &self.terminal {
            Some(agent) if chosen(&self.terminal) || !chosen(&self.acp) => reader(&agent.id),
            _ => format!("acp:{}", self.id()),
        }
    }

    /// Labels and readers. A click starts the first.
    pub fn choices(&self) -> Vec<(String, String)> {
        let terminal = self
            .terminal
            .as_ref()
            .map(|agent| (Kind::Tui.label(&self.name), reader(&agent.id)));
        let acp = self.acp.as_ref().map(|agent| {
            // Both have the name of the agent unless the user renamed this one.
            let usual = Kind::Acp.preset(&agent.id);
            let name = match usual.is_some_and(|usual| usual.name == agent.name) {
                true => &self.name,
                false => &agent.name,
            };
            (acp_label(name), format!("acp:{}", agent.id))
        });
        terminal.into_iter().chain(acp).collect()
    }

    /// What `agent start` runs, by name. An agent with one name for both keeps ACP.
    pub fn commands(&self) -> Vec<InstalledAgent> {
        let command = |agent: &Agent, acp| InstalledAgent {
            name: agent.id.clone(),
            title: agent.name.clone(),
            command: std::iter::once(&agent.program)
                .chain(&agent.args)
                .cloned()
                .collect(),
            acp,
        };
        let terminal = self
            .terminal
            .as_ref()
            .filter(|agent| self.acp.as_ref().is_none_or(|acp| acp.id != agent.id))
            .map(|agent| command(agent, false));
        let acp = self.acp.as_ref().map(|agent| command(agent, true));
        terminal.into_iter().chain(acp).collect()
    }

    pub fn label(&self) -> String {
        self.choices().swap_remove(0).0
    }

    /// What a click runs, and where the other choice is.
    pub fn hint(&self) -> String {
        match (&self.terminal, &self.acp) {
            (None, Some(agent)) => agent.hint(),
            (terminal, acp) => {
                let command = terminal.as_ref().map(Agent::command_line);
                let click = format!("{}    {}", self.label(), command.unwrap_or_default());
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
pub(super) fn tiles(paths: &AgentPath, terminals: Vec<Agent>, entries: Vec<Agent>) -> Vec<Tile> {
    let installed = |agent: &Agent| paths.find(&agent.program).is_some();
    let mut entries: Vec<_> = entries.into_iter().filter(installed).collect();
    let mut tiles = Vec::new();
    for terminal in terminals.into_iter().filter(installed) {
        let same = |a: &Agent| a.id == terminal.id || acp::family(&a.id) == terminal.id;
        let acp = entries.iter().position(same).map(|at| entries.remove(at));
        tiles.push(Tile {
            name: terminal.name.clone(),
            terminal: Some(terminal),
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

    fn install(bin: &Path, name: &str) {
        let file = bin.join(gladterm_control::program_name(name));
        fs::write(&file, "").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
        }
    }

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
            install(bin.path(), name);
        }
        let paths = AgentPath::only(bin.path());
        let all = Kind::Acp.presets();
        let tiles = super::tiles(&paths, presets(), all);
        let found: Vec<_> = tiles
            .iter()
            .map(|tile| {
                let readers = tile.choices().into_iter().map(|(_, reader)| reader);
                (tile.name.as_str(), readers.collect::<Vec<_>>().join(" "))
            })
            .collect();
        let expected = [
            ("Claude Code", "claude acp:claude-agent-acp"),
            ("Antigravity", "tui:agy acp:agy"),
            ("Amp", "tui:amp acp:amp-acp"),
            ("goose", "acp:goose"),
            ("pi ACP", "acp:pi-acp"),
            ("Hermes Agent", "tui:hermes"),
        ];
        assert_eq!(found, expected.map(|(name, r)| (name, r.to_owned())));
        assert_eq!(
            tiles[1].hint(),
            "Antigravity TUI    agy\nRight-click for more ways to open"
        );
        assert_eq!(tiles[3].hint(), "goose ACP    goose acp");
    }

    #[test]
    fn commands_keep_acp_for_agents_with_both() {
        assert_eq!(acp::reader("agy").unwrap(), "acp:agy");
        assert_eq!(acp::reader("claude").unwrap(), "claude");
        assert_eq!(acp::reader("hermes").unwrap(), "tui:hermes");
        assert_eq!(acp::reader("codex").unwrap(), "codex");
        for (name, program) in [("codex", "codex-acp"), ("claude", "claude-agent-acp")] {
            assert_eq!(Kind::Acp.resolve(name).unwrap().program, program);
        }
        assert!(only("amp") && !only("agy") && !only("codex"));
        assert_eq!(entry("tui:amp"), Some("amp"));
        assert_eq!(entry("claude"), Some("claude"));
        assert!(entry("acp:agy").is_none() && entry("length.chat.lua").is_none());
    }

    #[test]
    fn an_agent_that_is_off_leaves_the_menu_but_keeps_its_name() {
        let bin = tempfile::tempdir().unwrap();
        install(bin.path(), "agy");
        install(bin.path(), "claude");
        let paths = AgentPath::only(bin.path());
        let readers = |off: [bool; 2]| {
            let [terminals, entries] = Kind::ALL.map(|kind| {
                let mut agents = kind.presets();
                let agy = agents.iter_mut().find(|agent| agent.id == "agy").unwrap();
                agy.off = off[kind as usize];
                acp::shown(agents)
            });
            let tiles = tiles(&paths, terminals, entries);
            let tiles = tiles.iter().filter(|tile| tile.id() == "agy");
            tiles
                .map(|tile| {
                    tile.choices()
                        .into_iter()
                        .map(|(_, reader)| reader)
                        .collect()
                })
                .collect::<Vec<Vec<_>>>()
        };
        assert_eq!(readers([false, false]), [["tui:agy", "acp:agy"]]);
        assert_eq!(readers([true, false]), [["acp:agy"]]);
        assert_eq!(readers([false, true]), [["tui:agy"]]);
        assert!(readers([true, true]).is_empty());
        // `agent start` and restored tabs never look at the switch.
        assert_eq!(acp::reader("agy").unwrap(), "acp:agy");
    }

    #[test]
    fn a_program_is_known_by_its_file_name() {
        let path = if cfg!(windows) {
            r"C:\tools\claude.exe"
        } else {
            "/opt/tools/claude"
        };
        assert_eq!(family(path), Some("claude"));
        assert_eq!(family("claude-wrapper"), None);
        let upper = cfg!(windows).then_some("codex");
        assert_eq!(family("CODEX.EXE"), upper);
        assert_eq!(chat(path), Some(Harness::Claude));
        assert_eq!(chat("hermes"), None);
    }

    #[test]
    fn only_the_recorded_entry_gives_arguments_to_a_conversation() {
        let mut conversation = Conversation {
            agent: "claude".into(),
            entry: "opus".into(),
            unasked: false,
            id: "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01".into(),
            argv: vec![],
            directory: "/tmp".into(),
            launcher: true,
        };
        let agent = |id: &str, program: &str, args: &[&str]| Agent {
            id: id.into(),
            program: program.into(),
            args: args.iter().map(|arg| arg.to_string()).collect(),
            ..Default::default()
        };
        let list = [
            agent("claude", "claude", &["--dangerously-skip-permissions"]),
            agent("opus", "/opt/claude", &["--model", "opus"]),
        ];
        let resumed = |conversation: &Conversation, list: &[Agent]| {
            let resolve = |id: &str| list.iter().find(|agent| agent.id == id).cloned();
            super::resumed(conversation, resolve)
                .map(|agent| format!("{} {}", agent.program, agent.args.join(" ")))
        };
        let own = Some("/opt/claude --model opus".to_owned());
        assert_eq!(resumed(&conversation, &list), own);
        // The entry is gone or runs another program now.
        assert_eq!(resumed(&conversation, &list[..1]), None);
        let other = [list[0].clone(), agent("opus", "codex", &["--yolo"])];
        assert_eq!(resumed(&conversation, &other), None);
        // A prompt would run a second time.
        let prompt = [agent(
            "opus",
            "/opt/claude",
            &["--model", "opus", "/review"],
        )];
        let plain = Some("/opt/claude ".to_owned());
        assert_eq!(resumed(&conversation, &prompt), plain);
        // The launcher also starts what somebody types in a shell. Files of
        // earlier versions look the same.
        conversation.entry.clear();
        assert_eq!(resumed(&conversation, &list), None);
        conversation.entry = "claude".into();
        // It started with questions, so it never continues without them.
        assert_eq!(resumed(&conversation, &list).as_deref(), Some("claude "));
        conversation.unasked = true;
        let built_in = Some("claude --dangerously-skip-permissions".to_owned());
        assert_eq!(resumed(&conversation, &list), built_in);
        conversation.launcher = false;
        assert_eq!(resumed(&conversation, &list), None);
    }

    #[test]
    fn a_model_for_one_start_replaces_that_of_the_agent() {
        let joined = |args: &str, start: &str| {
            let words = |line: &str| shlex::split(line).unwrap();
            join(words(start), words(args)).join(" ")
        };
        let start = "--model b";
        assert_eq!(joined("--model a --yolo", start), "--model b --yolo");
        assert_eq!(joined("-m a", start), "--model b");
        assert_eq!(joined("--model=a", start), "--model b");
        assert_eq!(joined("-ma --search", start), "--model b --search");
        assert_eq!(
            joined("--yolo -- --model", start),
            "--model b --yolo -- --model"
        );
        assert_eq!(joined("--model a", ""), "--model a");
    }
}
