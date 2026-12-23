//! `gladterm terminal`
use super::{Reply, values::table};

record! {
    /// One session of the service.
    pub struct TerminalInfo {
        /// Number of the session
        pub session: u64,
        /// Program in the foreground
        pub program: Option<String>,
        /// Recognized agent
        pub agent: Option<String>,
        /// Status, as in `gladterm wait`
        pub state: String,
        /// Whether a window or another client controls the terminal
        pub controlled: bool,
        /// Folder in which the session started
        pub directory: Option<String>,
    }
}

record! {
    pub struct TerminalList {
        /// Identity of the service. Session numbers belong to it
        pub instance: String,
        /// One entry per session: session, program, agent, state, controlled, directory
        pub terminals: Vec<TerminalInfo>,
    }
}

impl Reply for TerminalList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |t: &TerminalInfo| {
            [
                t.session.to_string(),
                t.agent.clone().or_else(|| t.program.clone()).unwrap_or_default(),
                t.state.clone(),
                if t.controlled { "yes" } else { "no" }.into(),
                t.directory.clone().unwrap_or_default(),
            ]
        };
        table(
            ["SESSION", "PROGRAM", "STATE", "CONTROLLED", "DIRECTORY"],
            self.terminals.iter().map(row),
        )
    }
}

commands! {
    "terminal" "Terminal sessions, with or without a window.";
    window {}
    service {
        /// List the sessions of the service.
        ///
        /// Includes sessions that no window shows.
        List "list" Layout on Nothing -> TerminalList, covers [] {}
    }
    launcher {}
}
