//! What a plugin hears about in `on(event)`. Events only inform. Apart from the
//! result of its own command they hold no commands, paths or text.
use super::worker::Context;
use crate::{overview::State, wire, worker::caption};
use async_channel::Sender;
use async_io::Timer;
use gladterm_control::commands::Failure;
use mlua::{Lua, LuaSerdeExt, Table, serde::SerializeOptions};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::{io, time::Duration};

/// Bytes of a result as JSON.
const RESULT: usize = 256 * 1024;
/// Before the next try after the connection to the service ended.
const AGAIN: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(try_from = "String")]
pub(crate) enum Kind {
    /// A press on a button with an `id`.
    Click,
    /// The end of a command from a button.
    Result,
    /// A line of its own program.
    Program,
    AgentStatus,
    AgentTool,
    CommandFinished,
    PaneFocused,
    ThemeChanged,
}

impl Kind {
    const ALL: [Self; 8] = [
        Self::Click,
        Self::Result,
        Self::Program,
        Self::AgentStatus,
        Self::AgentTool,
        Self::CommandFinished,
        Self::PaneFocused,
        Self::ThemeChanged,
    ];

    /// Those that `gladterm events` has too are called the same.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Click => "click",
            Self::Result => "result",
            Self::Program => "program",
            Self::AgentStatus => "agent.status",
            Self::AgentTool => "agent.tool",
            Self::CommandFinished => "command.finished",
            Self::PaneFocused => "pane.focused",
            Self::ThemeChanged => "theme.changed",
        }
    }

    fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Only these need a connection to the service. For `agent.status` it then
    /// checks all sessions once a second.
    pub(super) fn needs_service(self) -> bool {
        matches!(self, Self::AgentStatus | Self::CommandFinished)
    }
}

/// An entry in the manifest.
impl TryFrom<String> for Kind {
    type Error = String;

    fn try_from(name: String) -> Result<Self, String> {
        match Self::named(&name) {
            Some(Self::Click | Self::Result | Self::Program) => {
                Err(format!("{name} needs no entry in events"))
            }
            Some(kind) => Ok(kind),
            None => Err(format!("unknown event {name:?}")),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Event {
    pub kind: Kind,
    fields: Map<String, Value>,
}

impl Event {
    fn new(kind: Kind, fields: Value) -> Self {
        let Value::Object(fields) = fields else {
            unreachable!("always an object");
        };
        Self { kind, fields }
    }

    pub fn click(id: &str) -> Self {
        Self::new(Kind::Click, json!({"id":id}))
    }

    pub fn program(data: Value) -> Self {
        Self::new(Kind::Program, json!({"data":data}))
    }

    /// How the command of a button ended. `value` is what it prints with --json.
    pub fn result(id: Option<&str>, command: &str, result: Result<Value, Failure>) -> Self {
        let mut fields = json!({"id":id, "command":command, "ok":result.is_ok()});
        match result {
            Ok(value) if is_long(&value) => {
                fields["ok"] = false.into();
                fields["error"] = "The result is too long for a plugin.".into();
            }
            Ok(value) => fields["value"] = value,
            Err(failure) => fields["error"] = failure.message.into(),
        }
        Self::new(Kind::Result, fields)
    }

    /// The tool of the agent in one place changed. Without `tool` it ended.
    pub fn tool(old: Option<&Context>, new: &Context) -> Option<Self> {
        let session = new.session?;
        let before = old
            .filter(|old| (old.pane, old.session) == (new.pane, new.session))
            .and_then(|old| old.tool);
        (before != new.tool).then(|| {
            let fields =
                json!({"session":session, "pane":new.pane, "agent":new.agent, "tool":new.tool});
            Self::new(Kind::AgentTool, fields)
        })
    }

    pub fn focused(pane: u64, session: Option<u64>) -> Self {
        Self::new(Kind::PaneFocused, json!({"pane":pane, "session":session}))
    }

    pub fn theme(dark: bool) -> Self {
        Self::new(Kind::ThemeChanged, json!({"dark":dark}))
    }

    /// A change that the service reports. This copies only what is listed here.
    fn service(change: &Value) -> Option<Self> {
        let kind = Kind::named(change["name"].as_str()?)?;
        let session = change["session"].as_u64()?;
        let fields = match kind {
            Kind::AgentStatus => {
                let known = |key| State::deserialize(&change[key]).ok();
                let agent = change["agent"].as_str().filter(|name| caption(name, 48));
                json!({"session":session, "agent":agent, "status":known("status")?,
                    "previous":known("previous")})
            }
            Kind::CommandFinished => {
                json!({"session":session, "exit_code":change["exit_code"].as_i64()})
            }
            _ => return None,
        };
        Some(Self::new(kind, fields))
    }

    /// Whether nobody needs `old` any more if it still waits.
    pub fn replaces(&self, old: &Self) -> bool {
        self.kind == old.kind && self.fields.get("session") == old.fields.get("session")
    }

    pub fn table(&self, lua: &Lua) -> mlua::Result<Table> {
        let options = SerializeOptions::new()
            .serialize_unit_to_null(false)
            .serialize_none_to_null(false);
        let table = lua.create_table()?;
        table.raw_set("kind", self.kind.name())?;
        for (key, value) in &self.fields {
            table.raw_set(key.as_str(), lua.to_value_with::<Value>(value, options)?)?;
        }
        Ok(table)
    }
}

/// Whether this value has more bytes than a plugin gets. It writes nothing down
/// and stops there.
fn is_long(value: &Value) -> bool {
    struct Room(usize);
    impl io::Write for Room {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let left = self.0.checked_sub(bytes.len());
            self.0 = left.ok_or(io::ErrorKind::WriteZero)?;
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    serde_json::to_writer(Room(RESULT), value).is_err()
}

/// Send what the service reports until nobody listens.
pub(super) async fn follow(service: String, statuses: bool, events: Sender<Event>) {
    loop {
        let changes = if statuses {
            wire::Changes::open(&service).await
        } else {
            wire::Changes::without_statuses(&service).await
        };
        match changes {
            Ok(mut changes) => {
                while let Ok(change) = changes.next().await {
                    if let Some(event) = Event::service(&change)
                        && events.send(event).await.is_err()
                    {
                        return;
                    }
                }
            }
            // An older service has no such events.
            Err(e) if e.kind() == io::ErrorKind::Unsupported => return,
            Err(_) => {}
        }
        Timer::after(AGAIN).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_manifest_names_only_what_can_be_subscribed() {
        for kind in Kind::ALL {
            let parsed = Kind::try_from(kind.name().to_owned());
            assert_eq!(
                parsed.is_ok(),
                !matches!(kind, Kind::Click | Kind::Result | Kind::Program),
                "{kind:?}"
            );
        }
        for name in ["agent", "session.directory", "agent.approval", ""] {
            assert!(Kind::try_from(name.to_owned()).is_err(), "{name}");
        }
    }

    #[test]
    fn events_of_the_service_lose_their_text() {
        let secret = json!({"name":"agent.status", "session":4, "agent":"codex", "time":1,
            "status":"ready", "previous":"working", "notice":null, "text":"secret",
            "directory":"/secret"});
        let event = Event::service(&secret).unwrap();
        assert!(!format!("{event:?}").contains("secret"));
        for name in [
            "session.directory",
            "session.notification",
            "click",
            "result",
        ] {
            let change = json!({"name":name, "session":4, "text":"secret", "id":"a"});
            assert_eq!(Event::service(&change), None, "{name}");
        }
        let strange = json!({"name":"agent.status", "session":4, "status":"secret"});
        assert_eq!(Event::service(&strange), None);
    }

    #[test]
    fn a_result_has_a_limit() {
        let long = Event::result(None, "terminal read", Ok("x".repeat(RESULT).into()));
        assert_eq!(long.fields["ok"], false);
        assert!(!long.fields.contains_key("value"));
        // With both quotes.
        assert!(!is_long(&"x".repeat(RESULT - 2).into()));
        assert!(is_long(&"x".repeat(RESULT - 1).into()));
    }
}
