//! Local stdio launch presets from docs/acp-agents.md. Discovery never runs an agent.
use gladterm_control::{Action, AgentPath};
use std::path::PathBuf;

pub(crate) struct Preset {
    pub program: &'static str,
    pub name: &'static str,
    pub reader: &'static str,
    pub args: &'static [&'static str],
}

impl Preset {
    pub(super) fn tooltip(&self) -> String {
        let command = std::iter::once(self.program)
            .chain(self.args.iter().copied())
            .collect::<Vec<_>>()
            .join(" ");
        format!("{} · ACP    {command}", self.name)
    }

    pub fn executable(&self, paths: &AgentPath) -> Option<PathBuf> {
        let path = paths.find(self.program)?;
        // VS Code ships a standalone installer shim even without Copilot CLI.
        if self.program == "copilot" && path.canonicalize().ok()?.ends_with("copilot-shim/copilot")
        {
            return None;
        }
        Some(path)
    }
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
    preset!(
        "antigravity",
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
    pub agents: Vec<&'static Preset>,
}

pub(super) fn installed() -> Installed {
    discover(&AgentPath::detect())
}
fn discover(paths: &AgentPath) -> Installed {
    let programs = [
        (Action::Claude, "claude"),
        (Action::Codex, "codex"),
        (Action::OpenCode, OPENCODE.program),
    ]
    .into_iter()
    .filter_map(|(action, name)| paths.find(name).map(|_| action))
    .collect();
    let agy = paths.find("agy").is_some();
    let agents = AGENTS
        .iter()
        .filter(|a| {
            a.program != OPENCODE.program
                && !(agy && a.program == "antigravity")
                && a.executable(paths).is_some()
        })
        .collect();
    Installed { programs, agents }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launcher_tooltips_show_the_exact_acp_command() {
        assert_eq!(OPENCODE.tooltip(), "OpenCode · ACP    opencode acp");
        let dsh = AGENTS.iter().find(|a| a.program == "dsh").unwrap();
        assert_eq!(dsh.tooltip(), "DeepSeek Harness · ACP    dsh --profile acp");
        let agy = AGENTS.iter().find(|a| a.program == "agy").unwrap();
        assert_eq!(
            agy.tooltip(),
            "Google Antigravity · ACP    agy acp --process-per-session"
        );
        let qoder = AGENTS.iter().find(|a| a.program == "qodercli").unwrap();
        assert_eq!(qoder.tooltip(), "Qoder CLI · ACP    qodercli --acp");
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
