//! `gladterm permission`
use super::{Nothing, Reply, values::table};
use crate::permission::{Caller, Level, Rule, Saved};

record! {
    /// What one level allows.
    pub struct LevelInfo {
        /// layout, read, input or manage
        pub level: Level,
        /// ask, allow or deny, from Settings
        pub rule: Rule,
        /// Whether the user allowed it for the calling session
        pub granted: bool,
    }
}

record! {
    /// What the user allowed until a session ends.
    pub struct SessionPermission {
        /// Number of the session that the agent runs in
        pub session: u64,
        /// Name of the agent
        pub agent: String,
        /// layout, read or input
        pub level: Level,
    }
}

record! {
    pub struct PermissionList {
        /// Who asks: session and agent. Without an agent it is the user
        pub caller: Caller,
        /// One entry per level: level, rule, granted
        pub levels: Vec<LevelInfo>,
        /// Permissions for good: agent, level
        pub saved: Vec<Saved>,
        /// Permissions until a session ends, of all agents: session, agent, level.
        /// Missing from a service older than this program
        pub sessions: Option<Vec<SessionPermission>>,
    }
}

impl Reply for PermissionList {
    fn text(&self) -> String {
        let row = |info: &LevelInfo| {
            [
                info.level.name().to_owned(),
                info.rule.name().to_owned(),
                if info.granted { "yes" } else { "no" }.to_owned(),
                self.saved
                    .iter()
                    .filter(|saved| saved.level == info.level)
                    .map(|saved| saved.agent.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
            ]
        };
        let mut text = table(
            ["LEVEL", "RULE", "THIS SESSION", "ALWAYS"],
            self.levels.iter().map(row),
        );
        let Some(sessions) = &self.sessions else {
            return text
                + "\n\nThe running service is older and does not list the permissions of sessions.";
        };
        if !sessions.is_empty() {
            let row = |allowed: &SessionPermission| {
                [
                    allowed.session.to_string(),
                    allowed.agent.clone(),
                    allowed.level.name().to_owned(),
                ]
            };
            text += "\n\n";
            text += &table(["SESSION", "AGENT", "LEVEL"], sessions.iter().map(row));
        }
        text
    }
}

commands! {
    "permission" "What agents may do with these commands.";
    window {}
    service {
        /// Show the rules and what the user allowed.
        ///
        /// Change the rules and remove saved permissions in Settings under CLI
        /// permissions. An agent waits for the user if the rule is ask.
        List "list" Layout on Nothing -> PermissionList, covers ["setting.agent_permissions"] {}
        /// Take back what the user allowed for sessions.
        ///
        /// Permissions for good stay. Remove those in Settings.
        Revoke "revoke" Layout on Nothing -> Nothing, covers [] {
            /// Only for this calling session. All of them without it.
            session: Option<u64> = "--session N",
        }
    }
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_names_the_sessions_with_a_permission() {
        // An older service does not send them.
        let old = serde_json::json!({
            "caller": {"session": null, "agent": null},
            "levels": [{"level": "read", "rule": "ask", "granted": false}],
            "saved": [],
        });
        let mut list: PermissionList = serde_json::from_value(old).unwrap();
        assert!(list.text().ends_with("does not list the permissions of sessions."));
        list.sessions = Some(Vec::new());
        assert!(!list.text().contains("older") && !list.text().contains("AGENT"));
        list.sessions = Some(vec![SessionPermission {
            session: 4,
            agent: "claude".into(),
            level: Level::Read,
        }]);
        let text = list.text();
        assert!(
            text.ends_with("\n\nSESSION  AGENT   LEVEL\n4        claude  read"),
            "{text}"
        );
    }
}
