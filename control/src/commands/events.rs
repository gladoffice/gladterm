//! `gladterm events`
use super::{Failure, Fields, GROUPS, Reply};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::time::{SystemTime, UNIX_EPOCH};

/// The end of a stream has no result. With --once the event is the result.
#[derive(Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Event(pub Json);

impl Fields for Event {
    const FIELDS: &'static [(&'static str, &'static str)] = &[
        ("time", "Seconds since 1970"),
        ("name", "What happened, such as tab.opened"),
        ("window", "Number of the window, if a window shows it"),
        ("tab", "Position of the tab, from 1"),
        ("pane", "Number of the pane"),
        ("session", "Number of the session"),
        (
            "count",
            "In events.dropped: how many events are missing here",
        ),
        ("text", "Text from a program, only with --text"),
    ];
}

impl Reply for Event {
    fn text(&self) -> String {
        match &self.0 {
            Json::Null => String::new(),
            event => event.to_string(),
        }
    }
}

/// Seconds since 1970, with milliseconds.
pub fn now() -> f64 {
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    time.as_millis() as f64 / 1000.
}

/// An event without its place. `data` must be an object.
pub fn event(name: &str, mut data: Json) -> Json {
    data["time"] = json!(now());
    data["name"] = name.into();
    data
}

/// Names that do not start with the name of a command group.
const SOURCES: [&str; 3] = ["session", "command", "events"];

/// Which events a listener wants.
#[derive(Debug, Default)]
pub struct Filter {
    names: Vec<String>,
    place: Vec<(&'static str, u64)>,
    text: bool,
}

impl Filter {
    pub fn new(
        names: Vec<String>,
        place: [(&'static str, Option<u64>); 3],
        text: bool,
    ) -> Result<Self, Failure> {
        for name in &names {
            let source = name.split('.').next().unwrap_or_default();
            if !SOURCES.contains(&source) && GROUPS.iter().all(|group| group.name != source) {
                return Err(Failure::usage(format!(
                    "No event starts with {source:?}. See events --help."
                )));
            }
        }
        Ok(Self {
            names,
            place: place
                .into_iter()
                .filter_map(|(key, value)| Some((key, value?)))
                .collect(),
            text,
        })
    }

    /// Returns what the listener may see of an event, if it wants the event.
    pub fn apply(&self, mut event: Json) -> Option<Json> {
        let name = event["name"].as_str()?;
        let named = |wanted: &String| {
            name.strip_prefix(wanted.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        if !(self.names.is_empty() || self.names.iter().any(named))
            || self
                .place
                .iter()
                .any(|(key, value)| event[*key].as_u64() != Some(*value))
        {
            return None;
        }
        if !self.text
            && let Some(event) = event.as_object_mut()
        {
            event.remove("text");
        }
        Some(event)
    }
}

commands! {
    "events" "Changes as a stream of JSON lines.";
    window {
        /// Print each change as one JSON line until you stop it.
        ///
        /// Follows one window and all sessions of its service. The first line is
        /// events.started. Nothing after it is lost without a notice: a reader that
        /// is too slow gets events.dropped with the number of missing events.
        ///
        /// Names: window.opened, window.closed, window.focused, window.unfocused,
        /// window.title, tab.opened, tab.closed, tab.moved, tab.title, tab.focused,
        /// pane.opened, pane.closed, pane.moved, pane.focused, layout.changed,
        /// session.opened, session.closed, session.exited, session.renamed,
        /// session.directory, session.notification, command.started,
        /// command.finished (with exit_code), agent.status (with status and
        /// previous), notification.added, notification.read, notification.cleared,
        /// settings.changed. Other commands can report more.
        ///
        /// Tab positions change when tabs move. Pane numbers stay the same.
        /// The start and end of commands need the shell integration.
        /// The status of agents is checked once a second while you listen.
        Follow "" Layout on Window -> Event, covers [] {
            /// Only these events: a name such as tab.opened or its first part such as tab. Every event by default.
            names: Vec<String> = "NAME ...",
            /// Only events of this pane.
            pane: Option<u64> = "--pane N",
            /// Only events of this session.
            session: Option<u64> = "--session N",
            /// Only events of the tab at this position.
            tab: Option<u64> = "--tab N",
            /// Also follow the other windows of this GladTerm process, and new ones.
            all_windows: bool = "--all-windows",
            /// Include text that programs sent, such as notifications. Agents need the read permission.
            text: bool = "--text",
            /// Print only the first matching event and stop. The change must happen after the start.
            once: bool = "--once",
            /// Stop after this time. With --once, a timeout has exit code 2.
            timeout: Option<f64> = "--timeout SECONDS",
        }
    }
    service {}
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filter(names: &[&str], pane: Option<u64>, text: bool) -> Filter {
        let names = names.iter().map(|name| (*name).to_owned()).collect();
        Filter::new(
            names,
            [("pane", pane), ("session", None), ("tab", None)],
            text,
        )
        .unwrap()
    }

    #[test]
    fn names_match_whole_parts() {
        let opened = || event("tab.opened", json!({"tab":1}));
        assert!(filter(&[], None, false).apply(opened()).is_some());
        assert!(filter(&["tab"], None, false).apply(opened()).is_some());
        assert!(
            filter(&["pane", "tab.opened"], None, false)
                .apply(opened())
                .is_some()
        );
        assert!(
            filter(&["tab.open"], None, false)
                .apply(opened())
                .is_none()
        );
        assert!(
            Filter::new(
                vec!["tabs".into()],
                [("pane", None), ("session", None), ("tab", None)],
                false
            )
            .is_err()
        );
    }

    #[test]
    fn a_target_excludes_events_without_it() {
        let filter = filter(&[], Some(3), false);
        assert!(filter.apply(event("a", json!({"pane":3}))).is_some());
        assert!(filter.apply(event("a", json!({"pane":4}))).is_none());
        assert!(filter.apply(event("a", json!({}))).is_none());
    }

    #[test]
    fn text_needs_the_option() {
        let notice = || event("session.notification", json!({"text":"secret"}));
        let hidden = filter(&[], None, false).apply(notice()).unwrap();
        assert!(!hidden.to_string().contains("secret"));
        let shown = filter(&[], None, true).apply(notice()).unwrap();
        assert_eq!(shown["text"], "secret");
    }
}
