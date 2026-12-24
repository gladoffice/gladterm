//! Shared Chat metadata, independent of PTY, GPUI and the Lua VM.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Harness {
    Claude,
    Codex,
    /// Google Antigravity. GladTerm has no launcher for it.
    Agy,
}

impl Harness {
    /// An agent that a launcher of GladTerm can start.
    pub fn lookup(program: &str) -> Option<Self> {
        [Self::Claude, Self::Codex]
            .into_iter()
            .find(|h| h.program() == program)
    }

    /// An agent whose terminal Chat can show, however it was started.
    pub fn in_terminal(program: &str) -> Option<Self> {
        // Only Linux tells which conversation the program holds.
        let agy = cfg!(target_os = "linux") && program == Self::Agy.program();
        Self::lookup(program).or(agy.then_some(Self::Agy))
    }

    pub fn program(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
            Self::Agy => "agy",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Agy => "Google Antigravity",
        }
    }
}

/// The UI sees one profile. Only host code inspects a live PTY frame.
/// A plugin can describe an exact prompt, never return a send decision.
#[derive(Debug)]
pub struct Profile {
    pub title: String,
    pub program: String,
    pub detector: Detector,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Detector {
    Acp(String),
    Native(Harness),
    Exact(String),
    Draft,
}

impl Profile {
    pub(crate) fn native(h: Harness) -> Self {
        Self {
            title: h.title().into(),
            program: h.program().into(),
            detector: Detector::Native(h),
        }
    }

    pub fn custom(title: String, program: String, prompt: Option<String>) -> Self {
        Self {
            title,
            program,
            detector: prompt.map_or(Detector::Draft, Detector::Exact),
        }
    }

    pub fn draft_only(&self) -> bool {
        matches!(self.detector, Detector::Draft)
    }
}

pub fn acp_name(reader: &str) -> Option<&str> {
    reader
        .strip_prefix("acp:")
        .filter(|name| crate::plugin_paths::valid_name(name) && !name.ends_with(".lua"))
}
