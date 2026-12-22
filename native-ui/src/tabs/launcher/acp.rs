//! Local stdio launch presets from docs/acp-agents.md. Discovery never runs an agent.
use crate::agents::{self, Agent};
use gladterm_control::{Action, AgentPath};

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
            program: self.program.into(),
            args: self.args.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        }
    }
}
pub fn resolve(id: &str) -> Option<Agent> {
    agents::get(id).or_else(|| AGENTS.iter().find(|p| p.program == id).map(Preset::agent))
}
pub fn known(id: &str) -> bool {
    AGENTS.iter().any(|a| a.program == id) || agents::get(id).is_some()
}
pub fn entries() -> Vec<Agent> {
    let mut list = agents::custom();
    for p in AGENTS {
        if !list.iter().any(|a| a.id == p.program) {
            list.push(p.agent())
        }
    }
    list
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
    preset!(
        "agy",
        "Google Antigravity",
        ["acp", "--process-per-session"]
    ),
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
pub(super) struct Installed {
    pub programs: Vec<Action>,
    pub featured: Vec<Agent>,
    pub structured: Vec<gladterm_control::Structured>,
    pub agents: Vec<Agent>,
    pub error: Option<String>,
}

pub(super) fn installed() -> Installed {
    discover(&AgentPath::detect())
}
fn discover(paths: &AgentPath) -> Installed {
    let error = agents::error();
    let programs = [(Action::Claude, "claude"), (Action::Codex, "codex")]
        .into_iter()
        .filter_map(|(action, name)| paths.find(name).map(|_| action))
        .collect();
    let mut agents: Vec<_> = entries()
        .into_iter()
        .filter(|a| paths.find(&a.program).is_some())
        .collect();
    let featured = ["agy", "opencode"]
        .into_iter()
        .filter_map(|id| {
            let index = agents.iter().position(|a| a.id == id)?;
            Some(agents.remove(index))
        })
        .collect();
    let structured = gladterm_control::Structured::ALL
        .into_iter()
        .filter(|m| m.program(paths).is_some())
        .collect();
    Installed {
        programs,
        featured,
        agents,
        structured,
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launcher_tooltips_show_the_exact_acp_command() {
        assert_eq!(OPENCODE.agent().hint(), "OpenCode · ACP    opencode acp");
        let dsh = AGENTS.iter().find(|a| a.program == "dsh").unwrap();
        assert_eq!(
            dsh.agent().hint(),
            "DeepSeek Harness · ACP    dsh --profile acp"
        );
        let agents = entries();
        let google: Vec<_> = agents
            .iter()
            .filter(|a| a.name == "Google Antigravity")
            .collect();
        assert_eq!(google.len(), 1);
        assert_eq!(google[0].id, "agy");
        assert_eq!(
            google[0].hint(),
            "Google Antigravity · ACP    agy acp --process-per-session"
        );
        let freehand = resolve("freehand").unwrap();
        assert_eq!(freehand.hint(), "Freehand · ACP    freehand acp");
        let qoder = AGENTS.iter().find(|a| a.program == "qodercli").unwrap();
        assert_eq!(qoder.agent().hint(), "Qoder CLI · ACP    qodercli --acp");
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
