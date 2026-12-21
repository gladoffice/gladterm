//! Optional structured sessions. Discovery is local and never starts a runtime.
use crate::AgentPath;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Structured {
    Claude,
    ClaudeSdk,
    Codex,
}

impl Structured {
    pub const ALL: [Self; 3] = [Self::Claude, Self::ClaudeSdk, Self::Codex];

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude-headless",
            Self::ClaudeSdk => "claude-sdk",
            Self::Codex => "codex-headless",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code · Stream JSON",
            Self::ClaudeSdk => "Claude Agent SDK",
            Self::Codex => "Codex · App Server",
        }
    }

    pub fn program(self, paths: &AgentPath) -> Option<PathBuf> {
        match self {
            Self::Claude => paths.find("claude"),
            Self::Codex => paths.find("codex"),
            Self::ClaudeSdk => paths.claude_sdk(),
        }
    }
}
