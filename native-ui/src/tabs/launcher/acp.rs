//! Local stdio launch presets from docs/acp-agents.md. Discovery never runs an agent.
use super::terminal::{self, Tile};
use crate::agents::{Agent, Kind};
use gladterm_control::{AgentPath, commands::Failure};

pub(crate) struct Preset {
    pub program: &'static str,
    pub name: &'static str,
    pub reader: &'static str,
    pub args: &'static [&'static str],
}

impl Preset {
    pub fn agent(&self) -> Agent {
        Agent {
            id: self.program.into(),
            name: self.name.into(),
            program: installed_as(self.program, cfg!(target_os = "linux")).into(),
            args: self.args.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }
}

/// Some entries have the name of a download for Linux. Elsewhere, look for the
/// command that the installers of these agents make.
fn installed_as(program: &'static str, linux: bool) -> &'static str {
    match program {
        "duo-linux-x64" if !linux => "duo",
        "pool-linux-amd64" if !linux => "pool",
        "sigit-linux-amd64" if !linux => "sigit",
        _ => program,
    }
}

/// The launcher entry with this name, as `Placement::Chat` wants it.
pub fn reader(name: &str) -> anyhow::Result<String> {
    pick(name).map(|(reader, _)| reader)
}

/// The same with what the entry runs now.
pub fn pick(name: &str) -> anyhow::Result<(String, Agent)> {
    if Kind::Acp.known(name)
        && let Some(agent) = Kind::Acp.resolve(name)
    {
        return Ok((format!("acp:{name}"), agent));
    }
    if let Some(agent) = Kind::Tui.resolve(name) {
        return Ok((terminal::reader(name), agent));
    }
    let names: Vec<_> = installed()
        .tiles()
        .flat_map(Tile::commands)
        .map(|command| command.name)
        .collect();
    let names = if names.is_empty() {
        "none".into()
    } else {
        names.join(", ")
    };
    Err(Failure::missing(format!("Unknown agent {name:?}. Installed: {names}.")).into())
}

/// The agent of an entry. A program and its ACP adapter are one agent.
pub(super) fn family(id: &str) -> &str {
    match id {
        "claude-agent" | "claude-agent-acp" => "claude",
        _ => id.strip_suffix("-acp").unwrap_or(id),
    }
}

/// An agent's name and its place in the New menu. A program and its ACP adapter
/// count as one agent. Agents missing from the menu come last, by name.
pub fn place(id: &str) -> (usize, String) {
    let family = family(id);
    let own = || Kind::Tui.place(id).filter(|_| !terminal::known(id));
    let custom = Kind::Acp
        .place(id)
        .or_else(|| Kind::Acp.place(&format!("{family}-acp")))
        .or_else(own);
    match family {
        "claude" => return (0, "Claude Code".into()),
        "codex" => return (1, "Codex".into()),
        _ => {}
    }
    let preset = AGENTS
        .iter()
        .position(|p| self::family(p.program) == family);
    let terminal = terminal::place(family);
    let rank = match family {
        "agy" => 2,
        "opencode" => 3,
        _ => match (&custom, preset, terminal) {
            (Some((at, _)), ..) => 4 + at,
            (None, Some(at), _) => usize::MAX / 2 + at,
            (None, None, Some((at, _))) => usize::MAX / 2 + AGENTS.len() + at,
            (None, None, None) => usize::MAX,
        },
    };
    let name = custom
        .map(|(_, name)| name)
        .or_else(|| preset.map(|at| AGENTS[at].name.trim_end_matches(" ACP").into()))
        .or_else(|| terminal.map(|(_, name)| name.into()))
        .unwrap_or_else(|| family.into());
    (rank, name)
}

macro_rules! preset {
    ($cmd:literal, $name:literal, $args:expr) => {
        Preset {
            program: $cmd,
            name: $name,
            reader: concat!("acp:", $cmd),
            args: &$args,
        }
    };
}

pub(crate) const OPENCODE: Preset = preset!("opencode", "OpenCode", ["acp"]);

pub const AGENTS: &[Preset] = &[
    preset!("amp-acp", "Amp", []),
    preset!("agy", "Antigravity", ["acp", "--process-per-session"]),
    preset!("auggie", "Auggie CLI", ["--acp"]),
    preset!("autohand", "Autohand Code", ["--acp"]),
    preset!("bob", "Bob", ["acp"]),
    preset!("claude-agent-acp", "Claude Agent", []),
    preset!("cline", "Cline", ["--acp"]),
    preset!("codebuddy", "CodeBuddy Code", ["--acp"]),
    preset!("codex-acp", "Codex", []),
    preset!("cortex", "Cortex Code", ["acp", "serve"]),
    preset!("corust-agent-acp", "Corust Agent", []),
    preset!("crow-cli", "crow-cli", ["acp"]),
    preset!("cursor-agent", "Cursor", ["acp"]),
    preset!("deepagents-acp", "DeepAgents", []),
    preset!("dsh", "DeepSeek Harness", ["--profile", "acp"]),
    preset!("devin", "Devin", ["acp"]),
    preset!("dimcode", "DimCode", ["acp"]),
    preset!("dirac", "Dirac", ["--acp"]),
    preset!(
        "droid",
        "Factory Droid",
        ["exec", "--output-format", "acp-daemon"]
    ),
    preset!("fast-agent-acp", "fast-agent", ["-x"]),
    preset!("freehand", "Freehand", ["acp"]),
    preset!("gemini", "Gemini CLI", ["--acp"]),
    preset!("copilot", "GitHub Copilot", ["--acp"]),
    preset!("duo-linux-x64", "GitLab Duo", ["acp"]),
    preset!("glm-acp-agent", "GLM Agent", []),
    preset!("goose", "goose", ["acp"]),
    preset!("grok", "Grok Build", ["agent", "stdio"]),
    preset!("harn", "Harn", ["serve", "acp"]),
    preset!("junie", "Junie", ["--acp=true"]),
    preset!("kilo", "Kilo", ["acp"]),
    preset!("kimchi", "Kimchi", ["--mode", "acp"]),
    preset!("kimi", "Kimi Code", ["acp"]),
    preset!("kiro-cli", "Kiro CLI", ["acp"]),
    preset!("code-acp", "MiniMax Code", ["acp"]),
    preset!("minion-code", "Minion Code", ["acp"]),
    preset!("vibe-acp", "Mistral Vibe", []),
    preset!("muse", "Muse Code", ["acp"]),
    preset!("nova", "Nova", ["acp"]),
    OPENCODE,
    preset!("pi-acp", "pi ACP", []),
    preset!("pool-linux-amd64", "Poolside", ["acp"]),
    preset!("qodercli", "Qoder CLI", ["--acp"]),
    preset!("qwen", "Qwen Code", ["--acp", "--experimental-skills"]),
    preset!("sigit-linux-amd64", "siGit Code", []),
    preset!("stakpak", "Stakpak", ["acp"]),
    preset!("vtcode", "VT Code", ["acp"]),
];

#[derive(Default)]
pub(in crate::tabs) struct Installed {
    /// The first row, after Terminal.
    pub featured: Vec<Tile>,
    pub agents: Vec<Tile>,
    pub error: Option<String>,
}

impl Installed {
    pub fn tiles(&self) -> impl Iterator<Item = &Tile> {
        self.featured.iter().chain(&self.agents)
    }
}

/// Every installed agent, for names in commands.
pub(in crate::tabs) fn installed() -> Installed {
    find(Kind::entries)
}

/// The installed agents of the New menu and the command palette.
pub(in crate::tabs) fn offered() -> Installed {
    find(|kind| shown(kind.entries()))
}

pub(super) fn shown(agents: Vec<Agent>) -> Vec<Agent> {
    agents.into_iter().filter(|agent| !agent.off).collect()
}

fn find(entries: impl Fn(Kind) -> Vec<Agent>) -> Installed {
    let errors: Vec<_> = Kind::ALL.into_iter().filter_map(Kind::error).collect();
    let error = (!errors.is_empty()).then(|| errors.join("\n"));
    let [terminals, chats] = Kind::ALL.map(entries);
    let mut agents = terminal::tiles(&AgentPath::detect(), terminals, chats);
    let featured = ["claude", "codex", "agy", "opencode"]
        .into_iter()
        .filter_map(|id| {
            let first = |tile: &Tile| {
                let terminal = tile.terminal.as_ref();
                terminal.map_or(tile.id(), |agent| &agent.id) == id
            };
            Some(agents.remove(agents.iter().position(first)?))
        })
        .collect();
    Installed {
        featured,
        agents,
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn agents_follow_the_new_menu_and_share_a_place_with_their_adapter() {
        let names = [
            "zeta", "pi-acp", "gemini", "opencode", "agy", "codex", "claude",
        ];
        let mut places = names.map(place);
        places.sort();
        assert_eq!(
            places.map(|(_, name)| name),
            [
                "Claude Code",
                "Codex",
                "Antigravity",
                "OpenCode",
                "Gemini CLI",
                "pi",
                "zeta"
            ]
        );
        assert_eq!(place("claude-agent-acp"), place("claude"));
        assert_eq!(place("amp"), place("amp-acp"));
    }

    #[test]
    fn launcher_tooltips_show_the_exact_acp_command() {
        assert_eq!(OPENCODE.agent().hint(), "OpenCode ACP    opencode acp");
        let dsh = AGENTS.iter().find(|a| a.program == "dsh").unwrap();
        assert_eq!(
            dsh.agent().hint(),
            "DeepSeek Harness ACP    dsh --profile acp"
        );
        let agents = Kind::Acp.entries();
        let google: Vec<_> = agents.iter().filter(|a| a.name == "Antigravity").collect();
        assert_eq!(google.len(), 1);
        assert_eq!(google[0].id, "agy");
        assert_eq!(
            google[0].hint(),
            "Antigravity ACP    agy acp --process-per-session"
        );
        let freehand = Kind::Acp.resolve("freehand").unwrap();
        assert_eq!(freehand.hint(), "Freehand ACP    freehand acp");
        let qoder = AGENTS.iter().find(|a| a.program == "qodercli").unwrap();
        assert_eq!(qoder.agent().hint(), "Qoder CLI ACP    qodercli --acp");
    }

    #[test]
    fn names_of_linux_downloads_are_looked_for_on_linux_only() {
        for agent in AGENTS {
            assert_eq!(installed_as(agent.program, true), agent.program);
            let elsewhere = installed_as(agent.program, false);
            assert!(!elsewhere.contains("linux"), "{elsewhere}");
        }
        assert_eq!(installed_as("sigit-linux-amd64", false), "sigit");
    }

    #[test]
    fn presets_match_chat_readers_and_have_icons() {
        let mut readers = std::collections::HashSet::new();
        for agent in AGENTS {
            assert!(readers.insert(agent.reader));
            assert_eq!(
                crate::worker::profile::acp_name(agent.reader),
                Some(agent.program)
            );
            assert!(
                crate::icons::agent_mark(agent.program, 20.).is_some(),
                "{}",
                agent.name
            );
        }
    }
}
