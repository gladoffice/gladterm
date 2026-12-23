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
    pub struct PermissionList {
        /// Who asks: session and agent. Without an agent it is the user
        pub caller: Caller,
        /// One entry per level: level, rule, granted
        pub levels: Vec<LevelInfo>,
        /// Permissions for good: agent, level
        pub saved: Vec<Saved>,
    }
}

impl Reply for PermissionList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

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
        table(
            ["LEVEL", "RULE", "THIS SESSION", "ALWAYS"],
            self.levels.iter().map(row),
        )
    }
}

commands! {
    "permission" "What agents may do with these commands.";
    window {}
    service {
        /// Show the rules and what the user allowed.
        ///
        /// Change the rules and remove saved permissions in Settings under Agent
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
