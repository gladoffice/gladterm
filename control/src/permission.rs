//! What a program inside a GladTerm terminal may do with the command line.
//! This prevents mistakes and naive prompt injection. A program that runs as
//! the same user can bypass it.
use crate::{commands::Call, platform::fold_case};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

/// A question without an answer ends after this time and counts as denied.
pub const ANSWER_LIMIT: Duration = Duration::from_secs(60);

/// More questions than this at once are refused in a window, so that no program
/// can keep the user busy. They appear one after the other.
pub const WAITING: u32 = 16;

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
    pub const ALL: [Self; 4] = [Self::Layout, Self::Read, Self::Input, Self::Manage];

    /// Managing needs a new answer every time.
    pub fn can_last(self) -> bool {
        self != Self::Manage
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Layout => "layout",
            Self::Read => "read",
            Self::Input => "input",
            Self::Manage => "manage",
        }
    }
}

/// Why nobody can type into a terminal whose agent asks something.
pub const WAITS: &str = "The agent in this terminal waits for the user's approval. Only the user can answer it in the window.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule {
    Ask,
    Allow,
    Deny,
}

impl Rule {
    pub const ALL: [Self; 3] = [Self::Ask, Self::Allow, Self::Deny];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Allow => "allow",
            Self::Deny => "deny",
        }
    }
}

/// The program behind a request.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Caller {
    /// The GladTerm session it runs in. Outside of GladTerm it is the user.
    pub session: Option<u64>,
    /// The agent in that session. A person types in a plain shell.
    pub agent: Option<String>,
}

const PLUGIN: &str = "plugin:";

/// Whether this can name a plugin and its folder.
pub fn is_plugin_id(id: &str) -> bool {
    let letter = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_');
    (1..=32).contains(&id.len()) && id.bytes().all(letter)
}

impl Caller {
    /// A plugin in a folder. It belongs to no session. `None` for a wrong ID.
    pub fn plugin(id: &str) -> Option<Self> {
        is_plugin_id(id).then(|| Self {
            session: None,
            agent: Some(format!("{PLUGIN}{id}")),
        })
    }

    /// The ID of the plugin, also for a program in a terminal that it typed in.
    pub fn plugin_id(&self) -> Option<&str> {
        Self::id_of(self.agent.as_deref()?)
    }

    /// The same for the name in an "Always allow" answer.
    pub fn id_of(agent: &str) -> Option<&str> {
        agent.strip_prefix(PLUGIN)
    }

    /// Input of a plugin to an existing terminal could answer a question there
    /// that nobody recognized. So the user looks at each one, whatever was
    /// allowed before.
    fn asks_each_time(&self, level: Level, terminal: bool) -> bool {
        terminal && level == Level::Input && self.plugin_id().is_some()
    }
}

/// A window asks the service about the process behind a command.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    pub pid: u32,
    pub call: Call,
    pub level: Level,
    /// The terminal that the command reads or writes, as INSTANCE:SESSION.
    pub object: Option<String>,
    /// The user already allowed this once in the window that asks.
    #[serde(default)]
    pub approved: bool,
}

/// The answer to a `Query`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    pub caller: Caller,
    pub decision: Decision,
    /// The number of the question if the decision is `Ask`.
    pub question: Option<u64>,
    /// The process group and the program that may get the input, if the user
    /// allowed it once.
    #[serde(default)]
    pub receiver: Option<(u32, String)>,
}

/// What the user has to decide. The service finds the caller. The call comes from
/// the caller: the service checks that its command exists and has this level.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    pub caller: Caller,
    pub call: Call,
    pub level: Level,
    /// The session that the command reads or writes.
    pub session: Option<u64>,
}

impl Question {
    /// Whether an answer can count for later commands of this kind.
    pub fn can_last(&self) -> bool {
        let terminal = self.session.is_some();
        self.level.can_last() && !self.caller.asks_each_time(self.level, terminal)
    }
}

/// What a window tells the service about a question. "Always" is a setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reply {
    Once,
    /// This level for the agent in the calling session.
    Session,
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
    /// The one that permits less.
    pub fn stricter(self, other: Self) -> Self {
        match (self, other) {
            (Self::Deny(reason), _) | (_, Self::Deny(reason)) => Self::Deny(reason),
            (Self::Ask, _) | (_, Self::Ask) => Self::Ask,
            _ => Self::Allow,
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

/// A rule that is not understood refuses and leaves the others alone. A newer
/// version may have written a stricter one.
fn rule<'de, D: Deserializer<'de>>(value: D) -> Result<Rule, D::Error> {
    let value = Value::deserialize(value)?;
    Ok(serde_json::from_value(value).unwrap_or(Rule::Deny))
}

/// An invalid answer permits nothing and leaves the others alone.
fn saved<'de, D: Deserializer<'de>>(value: D) -> Result<Vec<Saved>, D::Error> {
    let list = Vec::<Value>::deserialize(Value::deserialize(value)?).unwrap_or_default();
    Ok(list
        .into_iter()
        .filter_map(|entry| serde_json::from_value(entry).ok())
        .collect())
}

/// The permissions in settings.json. The desktop has the same fields in its
/// `Preferences`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Policy {
    #[serde(rename = "agent_layout", deserialize_with = "rule")]
    pub layout: Rule,
    #[serde(rename = "agent_read", deserialize_with = "rule")]
    pub read: Rule,
    #[serde(rename = "agent_input", deserialize_with = "rule")]
    pub input: Rule,
    #[serde(rename = "agent_manage", deserialize_with = "rule")]
    pub manage: Rule,
    #[serde(rename = "agent_permissions", deserialize_with = "saved")]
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
    /// Read the settings of this profile. A file that cannot be read may hold
    /// stricter rules than the defaults, so refuse then.
    pub fn load(config: &Path) -> Self {
        let bytes = match crate::settings(config) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !broken_link(config) => {
                return Self::default();
            }
            bytes => bytes.unwrap_or_default(),
        };
        // Serde would also read the rules from a list.
        let object = bytes.trim_ascii_start().starts_with(b"{");
        let policy = object.then(|| serde_json::from_slice(&bytes).ok());
        policy.flatten().unwrap_or(Self {
            layout: Rule::Deny,
            read: Rule::Deny,
            input: Rule::Deny,
            manage: Rule::Deny,
            saved: vec![],
        })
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
            return Decision::Deny(WAITS.into());
        }
        let Some(agent) = &caller.agent else {
            return Decision::Allow;
        };
        if level == Level::Read && object.is_some_and(|o| Some(o.session) == caller.session) {
            return Decision::Allow;
        }
        let each = caller.asks_each_time(level, object.is_some());
        match self.rule(level) {
            Rule::Deny => Decision::Deny(format!(
                "The user does not allow agents the permission \"{}\". Do not try another way.",
                level.name()
            )),
            Rule::Allow if !each => Decision::Allow,
            Rule::Allow | Rule::Ask => {
                let saved = |s: &Saved| s.agent == *agent && s.level == level;
                let can_last = level.can_last() && !each;
                if can_last && (granted.contains(&level) || self.saved.iter().any(saved)) {
                    Decision::Allow
                } else {
                    Decision::Ask
                }
            }
        }
    }
}

/// Whether the settings or their folder are a link to something that is
/// missing. There are settings then, but nobody can read them.
pub fn broken_link(config: &Path) -> bool {
    let broken = |path: &Path| path.is_symlink() && !path.exists();
    broken(config) || broken(&config.join("settings.json"))
}

/// Follow symlinks as far as the path exists.
fn real(path: &Path) -> PathBuf {
    path.ancestors()
        .find_map(|parent| {
            let rest = path.strip_prefix(parent).ok()?;
            Some(parent.canonicalize().ok()?.join(rest))
        })
        .map_or_else(|| fold_case(path.to_owned()), fold_case)
}

/// Whether a file belongs to this profile: its settings with the permissions,
/// startup scripts and plugins. Commands of an agent do not write there.
pub fn protects(config: &Path, path: &Path) -> bool {
    let path = real(path);
    path.starts_with(real(config)) || path == real(&config.join("settings.json"))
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
    }

    #[test]
    fn a_plugin_is_asked_about_every_input_to_a_terminal() {
        let plugin = Caller::plugin("cat").unwrap();
        assert_eq!(plugin.agent.as_deref(), Some("plugin:cat"));
        assert_eq!(plugin.plugin_id(), Some("cat"));
        for id in ["", "a b", "a\n", "ä", &"a".repeat(33)] {
            assert_eq!(Caller::plugin(id), None, "{id:?}");
        }
        let saved = Level::ALL.map(|level| Saved {
            agent: "plugin:cat".into(),
            level,
        });
        // Whatever the user allowed before.
        for input in [Rule::Ask, Rule::Allow] {
            let policy = Policy {
                input,
                saved: saved.to_vec(),
                ..Policy::default()
            };
            let decide = |level, object| policy.decide(&plugin, level, object, &Level::ALL);
            assert_eq!(decide(Input, terminal(2, false)), Decision::Ask);
            assert!(matches!(
                decide(Input, terminal(2, true)),
                Decision::Deny(_)
            ));
            // A program in a new pane and reading can be allowed for good.
            assert_eq!(decide(Input, None), Decision::Allow);
            assert_eq!(decide(Read, terminal(2, false)), Decision::Allow);
            assert_eq!(decide(Manage, None), Decision::Ask);
        }
        let policy = Policy::default();
        assert_eq!(policy.decide(&plugin, Layout, None, &[]), Decision::Allow);
        for level in [Read, Input, Manage] {
            assert_eq!(policy.decide(&plugin, level, None, &[]), Decision::Ask);
        }
        let question = |level, session| Question {
            caller: plugin.clone(),
            call: Call::new(crate::commands::find("pane list").unwrap()),
            level,
            session,
        };
        assert!(!question(Input, Some(2)).can_last());
        assert!(question(Input, None).can_last());
        assert!(question(Read, Some(2)).can_last());
        assert!(!question(Manage, None).can_last());
    }

    #[test]
    fn the_files_of_the_profile_are_protected() {
        let dir = tempfile::tempdir().unwrap();
        let (config, other) = (dir.path().join("config"), dir.path().join("other"));
        std::fs::create_dir(&config).unwrap();
        std::fs::create_dir(&other).unwrap();
        assert!(protects(&config, &config.join("startup.lua")));
        assert!(protects(&config, &other.join("../config/new/file")));
        assert!(!protects(&config, &other.join("settings.json")));
        #[cfg(windows)]
        assert!(protects(&config, &config.join("STARTUP.lua")));
        // A link to the folder, and settings.json as a link into a dotfiles folder.
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&config, other.join("link")).unwrap();
            assert!(protects(&config, &other.join("link/window.lua")));
            std::fs::write(other.join("mine.json"), "{}").unwrap();
            std::os::unix::fs::symlink(other.join("mine.json"), config.join("settings.json"))
                .unwrap();
            assert!(protects(&config, &other.join("mine.json")));
        }
    }

    #[test]
    fn upgrade_only_honors_saved_permissions_in_the_published_format() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let text = r#"{"agent_input":"deny","agent_permissions":[
            {"agent":"first","level":"read"},"second",
            {"agent":"third","level":"read","scope":"local"}]}"#;
        std::fs::write(&path, text).unwrap();
        let rules = Policy::load(dir.path());
        let access = |name: &str| {
            let caller = Caller {
                session: Some(1),
                agent: Some(name.into()),
            };
            rules.decide(&caller, Level::Read, None, &[])
        };
        assert_eq!(access("first"), Decision::Allow);
        assert_eq!(access("second"), Decision::Ask);
        assert_eq!(access("third"), Decision::Ask);
        assert_eq!(rules.input, Rule::Deny);
        assert_eq!(std::fs::read_to_string(path).unwrap(), text);
    }

    #[test]
    fn settings_that_are_not_understood_refuse() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Policy::load(dir.path()), Policy::default());
        let file = dir.path().join("settings.json");
        std::fs::write(&file, r#"{"font_size":12,"agent_read":"allow"}"#).unwrap();
        assert_eq!(Policy::load(dir.path()).read, Rule::Allow);
        assert_eq!(Policy::load(dir.path()).input, Rule::Ask);
        std::fs::write(&file, r#"{"agent_read":"yes"}"#).unwrap();
        let policy = Policy::load(dir.path());
        assert_eq!((policy.read, policy.layout), (Rule::Deny, Rule::Allow));
        let twice = r#"{"agent_read":"deny","agent_read":"allow"}"#;
        for broken in ["{", "[]", r#"["allow","allow"]"#, "", twice] {
            std::fs::write(&file, broken).unwrap();
            let policy = Policy::load(dir.path());
            for level in [Level::Layout, Level::Read, Level::Input, Level::Manage] {
                assert_eq!(policy.rule(level), Rule::Deny, "{broken}");
            }
        }
        // One wrong value does not touch the others.
        let text = r#"{"agent_layout":1,"agent_input":"no","agent_manage":"deny",
            "agent_permissions":[{"agent":"a","level":"all"},{"agent":"b","level":"read"}]}"#;
        std::fs::write(&file, text).unwrap();
        let policy = Policy::load(dir.path());
        assert_eq!((policy.layout, policy.input), (Rule::Deny, Rule::Deny));
        assert_eq!((policy.read, policy.manage), (Rule::Ask, Rule::Deny));
        assert_eq!(policy.saved.len(), 1);
        std::fs::write(&file, r#"{"agent_manage":"deny","agent_permissions":7}"#).unwrap();
        assert_eq!(Policy::load(dir.path()).manage, Rule::Deny);
        #[cfg(unix)]
        {
            std::fs::remove_file(&file).unwrap();
            std::os::unix::fs::symlink(dir.path().join("missing"), &file).unwrap();
            assert_eq!(Policy::load(dir.path()).layout, Rule::Deny);
            // The folder is the link. One that works needs no settings file.
            let link = dir.path().join("link");
            std::os::unix::fs::symlink(dir.path().join("folder"), &link).unwrap();
            assert_eq!(Policy::load(&link).layout, Rule::Deny);
            std::fs::create_dir(dir.path().join("folder")).unwrap();
            assert_eq!(Policy::load(&link), Policy::default());
        }
    }
}
