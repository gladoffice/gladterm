//! `gladterm skill`
use super::Reply;

choices! {
    pub enum Harness {
        Claude "claude",
        Codex "codex",
    }
}

impl Harness {
    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

record! {
    pub struct Skill {
        /// The instructions, or a message about the installed file
        pub text: String,
        /// The file that --install wrote
        pub path: Option<String>,
    }
}

impl Reply for Skill {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.text.trim_end().to_owned()
    }
}

commands! {
    "skill" "Instructions for agents.";
    window {}
    service {}
    launcher {
        /// Print what an agent has to know before it uses these commands.
        ///
        /// Nothing is written without --install. With it, the user stores the
        /// text as a skill of Claude Code or Codex. An agent cannot do that.
        Skill "" Layout on Nothing -> Skill, covers [] {
            /// Store the text as a skill of this agent.
            install: Option<Harness> = "--install AGENT",
        }
    }
}
