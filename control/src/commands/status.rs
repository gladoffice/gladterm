//! `gladterm status`
use super::{Reply, update::Build, values::table};

record! {
    /// One terminal with a recognized agent.
    pub struct AgentState {
        /// Number of the session
        pub session: u64,
        /// Recognized agent
        pub agent: String,
        /// Status, as in `gladterm wait`
        pub state: String,
        /// Whether it waits for a person
        pub waiting: bool,
        /// Folder of the project
        pub directory: Option<String>,
    }
}

record! {
    pub struct Status {
        /// The running service: version, commit
        pub service: Build,
        /// Number of sessions
        pub sessions: usize,
        /// Sessions that no window or other client controls
        pub detached: usize,
        /// Terminals with an agent: session, agent, state, waiting, directory
        pub agents: Vec<AgentState>,
    }
}

impl Reply for Status {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let waiting = self.agents.iter().filter(|a| a.waiting).count();
        let mut text = format!(
            "Service:  {}\nSessions: {}, {} detached\nAgents:   {}, {waiting} waiting for you",
            self.service.text(),
            self.sessions,
            self.detached,
            self.agents.len(),
        );
        if !self.agents.is_empty() {
            let row = |a: &AgentState| {
                [
                    a.session.to_string(),
                    a.agent.clone(),
                    a.state.clone(),
                    a.directory.clone().unwrap_or_default(),
                ]
            };
            text += "\n\n";
            text += &table(
                ["SESSION", "AGENT", "STATE", "DIRECTORY"],
                self.agents.iter().map(row),
            );
        }
        text
    }
}

commands! {
    "status" "The service, its sessions and what the agents do.";
    window {}
    service {
        /// Show the service, the number of sessions and the state of each agent.
        ///
        /// Works without a window. See terminal list for all sessions and update
        /// status for the versions of the window and the installed program.
        Show "" Layout on Nothing -> Status, covers [] {}
    }
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_lines_say_who_waits() {
        let agent = |session, state: &str, waiting| AgentState {
            session,
            agent: "Codex".into(),
            state: state.into(),
            waiting,
            directory: None,
        };
        let status = Status {
            service: Build::parse("1.0.0 (abc)"),
            sessions: 3,
            detached: 1,
            agents: vec![agent(1, "working", false), agent(2, "approval", true)],
        };
        let text = status.text();
        assert!(text.contains("Agents:   2, 1 waiting for you"), "{text}");
        assert!(text.contains("Service:  1.0.0 (abc)"), "{text}");
    }
}
