//! The catalog of `gladterm GROUP COMMAND`. Each command is defined once, in
//! the file of its group. Parsing, help, completion, the reference, Lua and the
//! permission check all read that definition.
#[macro_use]
mod define;
mod complete;
#[cfg(test)]
mod coverage;
mod help;
mod parse;
#[cfg(test)]
mod published;
mod values;

pub use complete::complete;
pub use help::{group_help, overview, reference};
pub use parse::{Parsed, parse};
pub use values::{Fields, FilePath, Kind, Nothing, Reply, Secret, Shape, Value};

use crate::permission::Level;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value as Json};
use std::time::Duration;

/// Which program answers a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// A desktop window.
    Window,
    /// The service, also without a window.
    Service,
    /// The `gladterm` program itself.
    Launcher,
}

/// What a command works on. It decides which target options exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Object {
    Nothing,
    Window,
    Tab,
    Pane,
    /// A terminal session of the service, with or without a window.
    Terminal,
}

#[derive(Debug)]
pub struct Arg {
    pub key: &'static str,
    /// `NAME`, `--name NAME`, `--flag` or `-- NAME ...`, as in the help.
    pub syntax: &'static str,
    pub help: &'static str,
    pub kind: Kind,
    pub shape: Shape,
}

#[derive(Debug)]
pub struct Spec {
    pub group: &'static str,
    /// Empty if the group is itself the command.
    pub command: &'static str,
    /// The first line is the summary.
    pub help: &'static str,
    pub args: &'static [Arg],
    pub place: Place,
    pub level: Level,
    pub object: Object,
    /// Accepts `--focus`.
    pub focus: bool,
    /// Actions and menu commands that this command replaces.
    pub covers: &'static [&'static str],
    /// The fields of the JSON result.
    pub fields: &'static [(&'static str, &'static str)],
    pub show: fn(Json) -> Result<String, String>,
    /// See `Reply::problem`.
    pub problem: fn(&Json) -> Option<String>,
}

pub struct Group {
    pub name: &'static str,
    pub summary: &'static str,
    parts: [&'static [Spec]; 3],
    #[cfg(test)]
    exceptions: &'static str,
}

impl Group {
    pub fn commands(&self) -> impl Iterator<Item = &'static Spec> + use<> {
        self.parts.into_iter().flatten()
    }
}

impl Spec {
    /// The name on the command line, in requests and in Lua.
    pub fn name(&self) -> String {
        format!("{} {}", self.group, self.command)
            .trim_end()
            .to_owned()
    }

    pub fn summary(&self) -> &'static str {
        self.help.lines().next().unwrap_or_default().trim()
    }

    /// Add what the caller left out and reject what the command does not know.
    pub fn complete(&self, args: &mut Map<String, Json>) -> Result<(), Failure> {
        if let Some(key) = args
            .keys()
            .find(|key| self.args.iter().all(|arg| arg.key != **key))
        {
            return Err(Failure::usage(format!(
                "Unknown argument {key:?} for {}.",
                self.name()
            )));
        }
        for arg in self.args {
            if args.get(arg.key).is_some_and(|value| !value.is_null()) {
                continue;
            }
            let value = match arg.shape {
                Shape::Flag => Json::Bool(false),
                Shape::Many => Json::Array(vec![]),
                Shape::Optional => Json::Null,
                Shape::Required => {
                    return Err(Failure::usage(format!("Missing {}.", arg.syntax)));
                }
            };
            args.insert(arg.key.into(), value);
        }
        // The receiver has another folder than the caller, such as a Lua script.
        let relative = |value: &Json| {
            value
                .as_str()
                .is_some_and(|path| !std::path::Path::new(path).is_absolute())
        };
        for arg in self.args.iter().filter(|arg| arg.kind == Kind::Path) {
            let wrong = match &args[arg.key] {
                Json::Array(list) => list.iter().any(relative),
                value => relative(value),
            };
            if wrong {
                return Err(Failure::usage(format!(
                    "Use an absolute path for {}.",
                    arg.syntax
                )));
            }
        }
        Ok(())
    }
}

/// The object of a command. Without any field: the caller's own terminal, or
/// outside of GladTerm the active pane of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub current: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<u64>,
    /// Position in the window, from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<usize>,
}

impl Target {
    /// A terminal command must never pick one of several terminals in a tab.
    pub fn only_terminal<T>(mut panes: impl Iterator<Item = T>) -> Result<T, Failure> {
        let pane = panes
            .next()
            .ok_or_else(|| Failure::missing("No terminal there. See pane list."))?;
        if panes.next().is_some() {
            return Err(Failure::usage(
                "This tab has several terminals. Use --pane N, see pane list.",
            ));
        }
        Ok(pane)
    }

    /// Refuse a target that the command would ignore.
    pub fn check(&self, spec: &Spec) -> Result<(), Failure> {
        let chosen = [
            self.current,
            self.pane.is_some(),
            self.session.is_some(),
            self.tab.is_some(),
        ];
        let count = chosen.into_iter().filter(|set| *set).count();
        if count > 1 {
            return Err(Failure::usage(
                "Choose one of --current, --pane, --session and --tab.",
            ));
        }
        if count == 1 && matches!(spec.object, Object::Nothing | Object::Window) {
            return Err(Failure::usage(format!(
                "{} takes no pane, session or tab.",
                spec.name()
            )));
        }
        Ok(())
    }
}

/// Leave out what `Spec::complete` adds again at the receiver. An older one
/// refuses an argument that it does not know, even if it asks for nothing.
fn given<S: Serializer>(args: &Map<String, Json>, serializer: S) -> Result<S::Ok, S::Error> {
    let empty = |value: &Json| match value {
        Json::Null | Json::Bool(false) => true,
        Json::Array(list) => list.is_empty(),
        _ => false,
    };
    serializer.collect_map(args.iter().filter(|(_, value)| !empty(value)))
}

/// One command on its way to a window or the service.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub command: String,
    #[serde(default, serialize_with = "given")]
    pub args: Map<String, Json>,
    #[serde(default)]
    pub target: Target,
    #[serde(default)]
    pub focus: bool,
    /// GLADTERM_SESSION of the caller. It chooses the default target. For
    /// permissions it can only add limits. The receiver checks the process.
    #[serde(default)]
    pub caller: Option<String>,
    /// The desktop plugin whose button the user pressed. Only a window sets it,
    /// and it only takes rights away. A service that does not know it refuses
    /// the whole request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin: Option<String>,
    /// The service that the session number belongs to. Every service counts from
    /// 1, so another one at the same path must not take it for its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<String>,
}

impl Call {
    pub fn new(spec: &Spec) -> Self {
        Self {
            command: spec.name(),
            args: Map::new(),
            target: Target::default(),
            focus: false,
            caller: std::env::var("GLADTERM_SESSION").ok(),
            plugin: None,
            instance: None,
        }
    }

    pub fn spec(&self) -> Result<&'static Spec, Failure> {
        find(&self.command).ok_or_else(|| {
            Failure::usage(format!(
                "Unknown command {:?}. Restart GladTerm after an update.",
                self.command
            ))
        })
    }

    /// The secrets that the command line asks for or that arrived.
    pub fn secrets(&mut self) -> impl Iterator<Item = &mut Json> {
        let args = find(&self.command).map_or(&[][..], |spec| spec.args);
        self.args.iter_mut().filter_map(|(key, value)| {
            let secret = args
                .iter()
                .any(|arg| arg.key == key && arg.kind == Kind::Secret);
            (secret && !value.is_null()).then_some(value)
        })
    }

    /// The command line for a person who decides about it. Control characters
    /// are visible, so that no text can hide.
    pub fn line(&self) -> String {
        let quote = |value: &Json| {
            let text = match value {
                Json::String(text) => text.clone(),
                other => other.to_string(),
            };
            let plain = |c: char| c.is_alphanumeric() || "-_./:=,+@%".contains(c);
            if !text.is_empty() && text.chars().all(plain) {
                text
            } else {
                format!("{text:?}")
            }
        };
        // The caller can send any name.
        let mut words: Vec<_> = (self.command.split(' '))
            .map(|word| quote(&word.into()))
            .collect();
        let Target {
            current,
            pane,
            session,
            tab,
        } = self.target;
        if current {
            words.push("--current".into());
        }
        let numbers = [
            ("pane", pane),
            ("session", session),
            ("tab", tab.map(|n| n as u64)),
        ];
        for (name, number) in numbers {
            words.extend(number.map(|number| format!("--{name} {number}")));
        }
        if self.focus {
            words.push("--focus".into());
        }
        let known: &[Arg] = find(&self.command).map_or(&[], |spec| spec.args);
        for arg in known {
            let option = arg.syntax.split(' ').next().unwrap_or_default();
            let mut push = |value: &Json| {
                if option.starts_with("--") && option.len() > 2 {
                    words.push(option.to_owned());
                }
                words.push(quote(value));
            };
            match self.args.get(arg.key) {
                None | Some(Json::Null | Json::Bool(false)) => {}
                Some(Json::Bool(true)) => words.push(option.to_owned()),
                Some(_) if arg.kind == Kind::Secret => words.push(option.to_owned()),
                Some(Json::Array(list)) => {
                    if option == "--" && !list.is_empty() {
                        push(&Json::from("--"));
                    }
                    list.iter().for_each(push);
                }
                Some(value) => push(value),
            }
        }
        // A newer program can send what this version does not know.
        for (key, value) in &self.args {
            // The older commands of the launcher send their words as typed.
            if let ("arguments", Json::Array(list)) = (key.as_str(), value) {
                words.extend(list.iter().map(quote));
            } else if known.iter().all(|arg| arg.key != key) {
                words.push(format!("{}={}", quote(&key.as_str().into()), quote(value)));
            }
        }
        words.join(" ")
    }

    /// The level that a question about this command names at least. Also knows
    /// the commands of the launcher from before the catalog.
    pub fn least_level(&self) -> Result<Level, Failure> {
        Ok(match self.command.as_str() {
            "explain" => Level::Read,
            "open" | "run" | "codex" | "claude" => Level::Input,
            "close" | "stop" | "mobile" | "share" | "plugin install" | "plugin remove" => {
                Level::Manage
            }
            _ => self.level(self.spec()?),
        })
    }

    /// A dry run changes nothing. An export to a file, `--replace` and a program
    /// in a new pane work with the user's rights, like typed input.
    pub fn level(&self, spec: &Spec) -> Level {
        let dry_run = spec.args.iter().any(|arg| arg.key == "dry_run");
        if dry_run && self.args.get("dry_run") == Some(&Json::Bool(true)) {
            return Level::Layout;
        }
        let program = spec.args.iter().any(|arg| {
            arg.syntax.starts_with("-- ")
                && self
                    .args
                    .get(arg.key)
                    .and_then(Json::as_array)
                    .is_some_and(|argv| !argv.is_empty())
        });
        // One rule for every file that a command writes. Screenshots check theirs
        // next to their own level: raising it here would skip the question whether
        // the agent may read the target.
        let text = |key| self.args.get(key).is_some_and(Json::is_string);
        let export = text("save")
            || (spec.command == "export" || spec.name() == "layout save") && text("file");
        let replace =
            spec.level != Level::Read && self.args.get("replace") == Some(&Json::Bool(true));
        if program || export || replace {
            spec.level.max(Level::Input)
        } else {
            spec.level
        }
    }
}

/// The exit code of the command line, also `code` in JSON errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Code {
    Failed = 1,
    /// The time limit passed.
    Timeout = 2,
    /// The target does not exist or was closed.
    Missing = 3,
    /// The result or the status is unknown. Check before trying again.
    Unknown = 4,
    /// Not permitted, or the terminal waits for a person.
    Denied = 5,
    Usage = 6,
}

impl Code {
    pub const ALL: &'static [(Self, &'static str)] = &[
        (Self::Failed, "The command failed"),
        (Self::Timeout, "The time limit passed"),
        (Self::Missing, "The target does not exist or was closed"),
        (
            Self::Unknown,
            "The result or the status is unknown. Check before trying again",
        ),
        (
            Self::Denied,
            "Not permitted, or the terminal waits for a person",
        ),
        (Self::Usage, "Wrong arguments"),
    ];
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    #[serde(rename = "error")]
    pub message: String,
    pub code: Code,
    /// A window has to ask the user this question of the service first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<u64>,
}

impl Failure {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            code,
            question: None,
        }
    }
    pub fn usage(message: impl Into<String>) -> Self {
        Self::new(Code::Usage, message)
    }
    pub fn missing(message: impl Into<String>) -> Self {
        Self::new(Code::Missing, message)
    }
    pub fn denied(message: impl Into<String>) -> Self {
        Self::new(Code::Denied, message)
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Failure {}

/// The answer of every service to a number that it does not know. Older windows
/// and services compare it, so the text must stay.
pub const UNKNOWN_SESSION: &str = "unknown session; use list";

impl Failure {
    /// The connection ended after the request was sent. `reason` says how.
    pub fn lost(reason: impl std::fmt::Display) -> Self {
        Self::new(
            Code::Unknown,
            format!("{reason} The result is unknown. Check it before you try again."),
        )
    }

    /// The failure that an error of a connection stands for, if it is not just
    /// any error of the system.
    pub fn within(e: &std::io::Error) -> Option<Self> {
        if let Some(failure) = e.get_ref().and_then(|e| e.downcast_ref::<Self>()) {
            return Some(failure.clone());
        }
        (e.to_string() == UNKNOWN_SESSION)
            .then(|| Self::missing("No session with this number. See terminal list."))
    }

    /// The error in a reply of the service, if there is one. Most have no code.
    pub fn reply(reply: &serde_json::Value) -> Option<std::io::Error> {
        let reason = reply["error"].as_str()?;
        Some(match Self::deserialize(reply) {
            Ok(failure) => failure.into(),
            Err(_) => std::io::Error::other(reason),
        })
    }

    /// An error before the command itself was sent or changed anything. Neither
    /// a time limit nor the target of the command is to blame.
    pub fn before(e: std::io::Error) -> Self {
        Self::without(e, "Nothing was done.")
    }

    /// Like `before`, with the words for what did not happen.
    pub fn without(e: std::io::Error, effect: &str) -> Self {
        Self::within(&e).unwrap_or_else(|| {
            let reason = match e.kind() {
                std::io::ErrorKind::WouldBlock => NO_ANSWER.to_owned(),
                _ => format!("{}.", e.to_string().trim_end_matches('.')),
            };
            Self::new(Code::Failed, format!("{reason} {effect}"))
        })
    }
}

/// The text of an empty list of finds. The JSON is an empty list.
const NO_MATCHES: &str = "No matches.";

pub(crate) const NO_ANSWER: &str = "GladTerm did not answer in time.";

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        if let Some(failure) = Self::within(&e) {
            return failure;
        }
        let code = match e.kind() {
            std::io::ErrorKind::NotFound => Code::Missing,
            std::io::ErrorKind::TimedOut => Code::Timeout,
            _ => Code::Failed,
        };
        Self::new(code, e.to_string())
    }
}

/// Carry a failure through code that knows only errors of the system.
impl From<Failure> for std::io::Error {
    fn from(failure: Failure) -> Self {
        Self::other(failure)
    }
}

/// The groups in the order of the help. The module of a group holds its
/// requests: `InWindow`, `InService` and `InLauncher`.
macro_rules! groups {
    ($($module:ident $variant:ident;)+) => {
        $(pub mod $module;)+

        pub const GROUPS: &[&Group] = &[$(&$module::GROUP,)+];

        groups!(@request WindowRequest InWindow Window $($module $variant;)+);
        groups!(@request ServiceRequest InService Service $($module $variant;)+);
        groups!(@request LauncherRequest InLauncher Launcher $($module $variant;)+);
    };
    (@request $name:ident $part:ident $place:ident $($module:ident $variant:ident;)+) => {
        /// The typed requests of every group for one place.
        #[derive(Debug)]
        pub enum $name { $($variant($module::$part),)+ }

        impl $name {
            pub fn new(call: &Call) -> Result<Self, Failure> {
                let spec = call.spec()?;
                call.target.check(spec)?;
                let mut args = call.args.clone();
                spec.complete(&mut args)?;
                $(if spec.group == $module::GROUP.name
                    && let Some(request) = $module::$part::parse(spec.command, &args)
                {
                    return request.map(Self::$variant);
                })+
                Err(Failure::usage(format!(
                    "{} does not run in the {:?}.", call.command, Place::$place
                ).to_lowercase()))
            }
        }
    };
}

groups! {
    window Window;
    tab Tab;
    pane Pane;
    dock Dock;
    layout Layout;
    terminal Terminal;
    agent Agent;
    file File;
    editor Editor;
    edit Edit;
    git Git;
    search Search;
    screenshot Screenshot;
    notification Notification;
    events Events;
    settings Settings;
    theme Theme;
    icons Icons;
    shortcut Shortcut;
    plugin Plugin;
    host Host;
    update Update;
    restart Restart;
    permission Permission;
    guide Guide;
    skill Skill;
    status Status;
}

pub fn group(name: &str) -> Option<&'static Group> {
    GROUPS.iter().copied().find(|group| group.name == name)
}

/// Read a time limit. Do this before the command changes anything.
pub fn time_limit(seconds: Option<f64>) -> Result<Option<Duration>, Failure> {
    seconds
        .map(Duration::try_from_secs_f64)
        .transpose()
        .map_err(|_| Failure::usage("Use a time limit of zero or more seconds."))
}

/// Find a command by its full name, such as `pane list`.
pub fn find(name: &str) -> Option<&'static Spec> {
    let (first, command) = name.split_once(' ').unwrap_or((name, ""));
    group(first)?
        .commands()
        .find(|spec| spec.command == command)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn definitions_are_complete_and_unambiguous() {
        let mut names = HashSet::new();
        for spec in GROUPS.iter().flat_map(|group| group.commands()) {
            let name = spec.name();
            assert!(names.insert(name.clone()), "{name} exists twice");
            assert_eq!(find(&name).unwrap().help, spec.help, "{name}");
            assert!(spec.summary().ends_with('.'), "{name}: summary");
            let mut syntax = HashSet::from(["--json", "--help", "--window"]);
            for (i, arg) in spec.args.iter().enumerate() {
                assert!(!arg.help.trim().is_empty(), "{name} {}", arg.key);
                let word = arg.syntax.split(' ').next().unwrap();
                assert!(syntax.insert(word), "{name}: {word} exists twice");
                // A flag and a secret have no value and anything else has one.
                assert_eq!(
                    arg.shape == Shape::Flag || arg.kind == Kind::Secret,
                    word.len() > 2 && word.starts_with("--") && word == arg.syntax,
                    "{name} {}",
                    arg.syntax
                );
                if word == "--" || word.starts_with(|c| c != '-') && arg.shape == Shape::Many {
                    assert!(
                        spec.args[i + 1..]
                            .iter()
                            .all(|a| a.syntax.starts_with("--") && !a.syntax.starts_with("-- ")),
                        "{name}: {} must be last",
                        arg.syntax
                    );
                }
            }
            if spec.place == Place::Launcher {
                assert_eq!(spec.object, Object::Nothing, "{name}");
            }
        }
    }

    #[test]
    fn a_program_in_a_new_pane_counts_as_input() {
        let spec = Spec {
            args: &[Arg {
                key: "argv",
                syntax: "-- COMMAND ...",
                help: "",
                kind: Kind::Text,
                shape: Shape::Many,
            }],
            ..*find("pane list").unwrap()
        };
        let mut call = Call::new(&spec);
        assert_eq!(call.level(&spec), Level::Layout);
        call.args.insert("argv".into(), serde_json::json!([]));
        assert_eq!(call.level(&spec), Level::Layout);
        call.args.insert("argv".into(), serde_json::json!(["make"]));
        assert_eq!(call.level(&spec), Level::Input);
    }

    #[test]
    fn an_export_to_a_file_counts_as_input() {
        for name in ["settings export", "shortcut export", "layout save"] {
            let spec = find(name).unwrap();
            let mut call = Call::new(spec);
            spec.complete(&mut call.args).unwrap();
            assert_eq!(call.level(spec), Level::Layout);
            call.args.insert("file".into(), "/tmp/new.json".into());
            assert_eq!(call.level(spec), Level::Input);
        }
        let file = if cfg!(windows) { r"C:\a" } else { "/a" };
        let spec = find("file checksum").unwrap();
        let mut call = Call::new(spec);
        call.args.insert("paths".into(), serde_json::json!([file]));
        spec.complete(&mut call.args).unwrap();
        assert_eq!(call.level(spec), Level::Layout);
        call.args.insert("save".into(), "/SHA256SUMS".into());
        assert_eq!(call.level(spec), Level::Input);
    }

    #[test]
    fn replacing_a_file_never_skips_the_permission_to_read() {
        let level = |name| {
            let spec = find(name).unwrap();
            let mut call = Call::new(spec);
            call.args.insert("replace".into(), true.into());
            call.level(spec)
        };
        assert_eq!(level("screenshot pane"), Level::Read);
        assert_eq!(level("settings export"), Level::Input);
        assert_eq!(level("theme export"), Level::Manage);
    }

    #[test]
    fn a_call_carries_only_what_was_given() {
        let path = if cfg!(windows) { r"C:\a" } else { "/a" };
        for spec in GROUPS.iter().flat_map(|group| group.commands()) {
            let mut call = Call::new(spec);
            for arg in spec.args {
                // A flag that is off must mean the same as one that is missing.
                assert!(arg.kind != Kind::Flag || arg.shape == Shape::Flag);
                if arg.shape == Shape::Required {
                    call.args.insert(arg.key.into(), path.into());
                }
            }
            let given = call.args.clone();
            spec.complete(&mut call.args).unwrap();
            let sent = serde_json::to_string(&call).unwrap();
            let mut received: Call = serde_json::from_str(&sent).unwrap();
            assert_eq!(received.args, given, "{}", spec.name());
            spec.complete(&mut received.args).unwrap();
            assert_eq!(received, call);
        }
        // An older window decodes this without `section`.
        let old = serde_json::json!({"column": "type", "title": "Type", "value": "Folder"});
        let row: file::Property = serde_json::from_value(old).unwrap();
        assert!(row.section.is_empty());
    }

    #[test]
    fn a_service_without_plugins_refuses_their_commands() {
        let mut call = Call::new(find("pane list").unwrap());
        // Nothing changes for the others.
        assert!(!serde_json::to_string(&call).unwrap().contains("plugin"));
        call.plugin = Some("cat".into());
        let sent = serde_json::to_value(&call).unwrap();
        assert_eq!(sent["plugin"], "cat");
        // An older service has the same strict request without this field.
        #[derive(Debug, Deserialize)]
        #[serde(deny_unknown_fields)]
        #[allow(dead_code)]
        struct Older {
            command: String,
            args: Map<String, Json>,
            target: Target,
            focus: bool,
            caller: Option<String>,
        }
        let error = serde_json::from_value::<Older>(sent).unwrap_err();
        assert!(error.to_string().starts_with("unknown field `plugin`"));
    }

    #[test]
    fn a_question_shows_the_whole_command() {
        let mut call = Call::new(find("pane list").unwrap());
        assert_eq!(call.line(), "pane list");
        call.args.insert("new".into(), "a\u{1b}[2J\nb".into());
        assert_eq!(call.line(), r#"pane list new="a\u{1b}[2J\nb""#);
        // Text that turns the reading direction could show another command.
        call.args.insert("new".into(), "a\u{202e}b".into());
        assert_eq!(call.line(), r#"pane list new="a\u{202e}b""#);

        let mut call = Call::new(find("tab close").unwrap());
        call.args.insert("end".into(), true.into());
        call.target.tab = Some(3);
        call.focus = true;
        assert_eq!(call.line(), "tab close --tab 3 --focus --end");
        call.target = Target::default();
        call.focus = false;
        call.command = "open".into();
        call.args = Map::from_iter([("arguments".into(), serde_json::json!(["--", "a b"]))]);
        assert_eq!(call.line(), r#"open -- "a b""#);

        // The names are quoted like the values.
        call.command = "pane list\nAllowed: yes".into();
        call.args = Map::from_iter([("a b\u{202e}".into(), true.into())]);
        let shown = r#"pane "list\nAllowed:" yes "a b\u{202e}"=true"#;
        assert_eq!(call.line(), shown);
    }

    #[test]
    fn a_question_needs_a_known_command_and_its_level() {
        let least = |command: &str, args: Json| {
            let mut call = Call::new(find("pane list").unwrap());
            call.command = command.into();
            call.args = args.as_object().unwrap().clone();
            call.least_level()
        };
        let none = serde_json::json!({});
        assert_eq!(least("terminal send", none.clone()).unwrap(), Level::Input);
        assert_eq!(least("open", none.clone()).unwrap(), Level::Input);
        assert_eq!(
            least("plugin install", none.clone()).unwrap(),
            Level::Manage
        );
        assert_eq!(least("Allowed: yes", none).unwrap_err().code, Code::Usage);
        // Only a command that has a dry run can be one.
        let dry = serde_json::json!({"dry_run": true});
        assert_eq!(least("terminal send", dry).unwrap(), Level::Input);
        for name in ["open", "run", "codex", "claude", "explain", "close", "stop"] {
            assert!(find(name).is_none(), "{name}");
        }
        for name in ["mobile", "share", "plugin install", "plugin remove"] {
            assert!(find(name).is_none(), "{name}");
        }
    }

    #[test]
    fn requests_reach_only_their_place() {
        let call = Call::new(find("pane list").unwrap());
        assert!(matches!(
            WindowRequest::new(&call),
            Ok(WindowRequest::Pane(pane::InWindow::List {}))
        ));
        assert_eq!(ServiceRequest::new(&call).unwrap_err().code, Code::Usage);
        let mut wrong = call.clone();
        wrong.args.insert("extra".into(), 1.into());
        assert_eq!(WindowRequest::new(&wrong).unwrap_err().code, Code::Usage);
        // Lua sends these without the check of the command line.
        let refused = |call: &Call| WindowRequest::new(call).unwrap_err().code == Code::Usage;
        let mut wrong = Call::new(find("window close").unwrap());
        wrong.target.pane = Some(2);
        assert!(refused(&wrong));
        let mut wrong = Call::new(find("tab close").unwrap());
        (wrong.target.pane, wrong.target.tab) = (Some(2), Some(1));
        assert!(refused(&wrong));
        let mut wrong = Call::new(find("tab new").unwrap());
        wrong.args.insert("directory".into(), "src".into());
        assert!(refused(&wrong));
    }
}
