//! What a program inside a GladTerm terminal may do with the command line.
//! This prevents mistakes and naive prompt injection. A program that runs as
//! the same user can bypass it.
use crate::commands::Failure;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// In ascending order of harm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// List, focus, split, move, resize, titles.
    Layout,
    /// Text of a terminal other than the caller's, conversations.
    Read,
    /// Text, keys and messages to a terminal, or a program in a new pane.
    Input,
    /// End sessions, clear history, change settings, remote hosts.
    Manage,
}

impl Level {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Layout => "layout",
            Self::Read => "read",
            Self::Input => "input",
            Self::Manage => "manage",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    Ask,
    Allow,
    Deny,
}

/// The program behind a request.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caller {
    /// The GladTerm session it runs in. Outside of GladTerm it is the user.
    pub session: Option<u64>,
    /// The agent in that session. A person types in a plain shell.
    pub agent: Option<String>,
}

/// A window asks the service about the process behind a command.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub pid: u32,
    /// GLADTERM_SESSION of the caller, see `Call::caller`.
    pub caller: Option<String>,
    pub level: Level,
    /// The terminal that the command reads or writes, as INSTANCE:SESSION.
    pub object: Option<String>,
}

/// The answer to a `Query`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verdict {
    pub caller: Caller,
    pub decision: Decision,
}

/// The terminal that a request reads or writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Accessed {
    pub session: u64,
    /// An agent in it waits for the approval of a person.
    pub waits: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Allow,
    Ask,
    /// With a sentence for the caller.
    Deny(String),
}

impl Decision {
    /// Only a window can ask. Everybody else has to refuse.
    pub fn check(self) -> Result<(), Failure> {
        match self {
            Self::Allow => Ok(()),
            Self::Ask => Err(Failure::denied(
                "This needs the user's permission, which only a GladTerm window can ask for.",
            )),
            Self::Deny(reason) => Err(Failure::denied(reason)),
        }
    }
}

/// An "Always allow" answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub agent: String,
    pub level: Level,
}

/// `permissions` in settings.json.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Policy {
    pub layout: Rule,
    pub read: Rule,
    pub input: Rule,
    pub manage: Rule,
    pub saved: Vec<Saved>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            layout: Rule::Allow,
            read: Rule::Ask,
            input: Rule::Ask,
            manage: Rule::Ask,
            saved: vec![],
        }
    }
}

impl Policy {
    /// Read the settings of this profile. Without readable ones, ask.
    pub fn load(config: &Path) -> Self {
        #[derive(Deserialize)]
        struct Settings {
            #[serde(default)]
            permissions: Policy,
        }
        std::fs::read(config.join("settings.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Settings>(&bytes).ok())
            .map(|settings| settings.permissions)
            .unwrap_or_default()
    }

    pub fn rule(&self, level: Level) -> Rule {
        match level {
            Level::Layout => self.layout,
            Level::Read => self.read,
            Level::Input => self.input,
            Level::Manage => self.manage,
        }
    }

    /// Decide about one request. `granted` holds what the user allowed for the
    /// calling session.
    pub fn decide(
        &self,
        caller: &Caller,
        level: Level,
        object: Option<Accessed>,
        granted: &[Level],
    ) -> Decision {
        // Only a person answers an agent's question. This has no exception.
        if level == Level::Input && object.is_some_and(|object| object.waits) {
            return Decision::Deny(
                "The agent in this terminal waits for the user's approval. Only the user can answer it in the window."
                    .into(),
            );
        }
        let Some(agent) = &caller.agent else {
            return Decision::Allow;
        };
        if level == Level::Read && object.is_some_and(|o| Some(o.session) == caller.session) {
            return Decision::Allow;
        }
        match self.rule(level) {
            Rule::Deny => Decision::Deny(format!(
                "The user does not allow agents the permission \"{}\". Do not try another way.",
                level.name()
            )),
            Rule::Allow => Decision::Allow,
            Rule::Ask => {
                let saved = |s: &Saved| s.agent == *agent && s.level == level;
                // Managing needs a new answer every time.
                if level != Level::Manage
                    && (granted.contains(&level) || self.saved.iter().any(saved))
                {
                    Decision::Allow
                } else {
                    Decision::Ask
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Level::*;

    fn agent() -> Caller {
        Caller {
            session: Some(1),
            agent: Some("claude".into()),
        }
    }

    fn terminal(session: u64, waits: bool) -> Option<Accessed> {
        Some(Accessed { session, waits })
    }

    #[test]
    fn the_user_may_do_everything_except_answer_an_agent() {
        let policy = Policy {
            read: Rule::Deny,
            ..Policy::default()
        };
        // Outside of GladTerm, and in a plain shell inside.
        for session in [None, Some(1)] {
            let user = Caller {
                session,
                agent: None,
            };
            for level in [Layout, Read, Input, Manage] {
                let decision = policy.decide(&user, level, terminal(2, false), &[]);
                assert_eq!(decision, Decision::Allow);
            }
            assert!(matches!(
                policy.decide(&user, Input, terminal(2, true), &[]),
                Decision::Deny(_)
            ));
            assert_eq!(
                policy.decide(&user, Read, terminal(2, true), &[]),
                Decision::Allow
            );
        }
    }

    #[test]
    fn agents_are_asked_about_other_terminals() {
        let policy = Policy::default();
        let decide =
            |level, object, granted: &[Level]| policy.decide(&agent(), level, object, granted);
        assert_eq!(decide(Layout, None, &[]), Decision::Allow);
        assert_eq!(decide(Read, terminal(1, false), &[]), Decision::Allow);
        assert_eq!(decide(Read, terminal(2, false), &[]), Decision::Ask);
        assert_eq!(decide(Read, terminal(2, false), &[Read]), Decision::Allow);
        // A permission to read is no permission to write.
        assert_eq!(decide(Input, terminal(2, false), &[Read]), Decision::Ask);
        assert_eq!(decide(Input, terminal(1, false), &[]), Decision::Ask);
        assert_eq!(decide(Manage, None, &[Manage]), Decision::Ask);
        assert!(matches!(
            decide(Input, terminal(2, true), &[Input]),
            Decision::Deny(_)
        ));
    }

    #[test]
    fn settings_win_over_saved_answers() {
        let saved = |agent: &str, level| Saved {
            agent: agent.into(),
            level,
        };
        let mut policy = Policy {
            saved: vec![saved("claude", Read), saved("codex", Input)],
            manage: Rule::Allow,
            ..Policy::default()
        };
        let object = terminal(2, false);
        assert_eq!(policy.decide(&agent(), Read, object, &[]), Decision::Allow);
        assert_eq!(policy.decide(&agent(), Input, object, &[]), Decision::Ask);
        assert_eq!(policy.decide(&agent(), Manage, None, &[]), Decision::Allow);
        policy.read = Rule::Deny;
        assert!(matches!(
            policy.decide(&agent(), Read, object, &[Read]),
            Decision::Deny(_)
        ));
        assert_eq!(
            Decision::Ask.check().unwrap_err().code,
            crate::commands::Code::Denied
        );
    }

    #[test]
    fn unreadable_settings_ask() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Policy::load(dir.path()), Policy::default());
        let file = dir.path().join("settings.json");
        std::fs::write(&file, r#"{"font_size":12,"permissions":{"read":"allow"}}"#).unwrap();
        assert_eq!(Policy::load(dir.path()).read, Rule::Allow);
        assert_eq!(Policy::load(dir.path()).input, Rule::Ask);
        std::fs::write(&file, r#"{"permissions":{"read":"yes"}}"#).unwrap();
        assert_eq!(Policy::load(dir.path()), Policy::default());
    }
}
