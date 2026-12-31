//! Project only ACP state that belongs in a compact status line. Selector IDs
//! are enough; names, descriptions, plan text and extension metadata stay out.
//! A tool call adds the one line that Chat shows for it.
use crate::{
    acp::Status,
    activity::{LINE, clip, short},
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// OpenCode's default projection marks child updates on the root session.
/// Explicit activity requires the separate, negotiated lifecycle extension.
pub const CHILD_UPDATES: &str = "opencode/child-session-updates";

pub fn from_child(update: &Value) -> bool {
    !update["_meta"]["opencode/child-session"].is_null()
}

fn child_id<'a>(root: &str, id: &'a Value, parent: &Value, depth: &Value) -> Option<&'a str> {
    let (id, parent, depth) = (id.as_str()?, parent.as_str()?, depth.as_u64()?);
    let linked = depth == 1 && parent == root || depth > 1 && parent != root;
    // IDs stay in memory while a child outlives the turn. Never retain a
    // whole arbitrary-length payload as an ID.
    (linked && (1..=256).contains(&id.len()) && id != root && id != parent && !parent.is_empty())
        .then_some(id)
}

pub fn projected_child<'a>(update: &'a Value, root: &str) -> Option<&'a str> {
    let child = &update["_meta"]["opencode/child-session"];
    child_id(root, &child["id"], &child["parentID"], &child["depth"])
}

pub fn tool_id(call: &Value) -> Option<&str> {
    let id = call["toolCallId"].as_str()?;
    ((1..=1024).contains(&id.len()) && !id.chars().any(char::is_control)).then_some(id)
}

const KINDS: [&str; 10] = [
    "read",
    "edit",
    "delete",
    "move",
    "search",
    "execute",
    "think",
    "fetch",
    "switch_mode",
    "other",
];

pub fn kind(call: &Value) -> Option<&'static str> {
    KINDS.into_iter().find(|kind| call["kind"] == *kind)
}

/// Agents send a command as text or as a list of words.
fn command(value: &Value) -> Option<String> {
    if let Some(text) = value.as_str() {
        return Some(text.to_owned());
    }
    let words = value.as_array()?.iter().map(Value::as_str);
    let words: Vec<_> = words.collect::<Option<_>>()?;
    Some(match words[..] {
        // Hide the shell, as Codex does.
        [shell, "-c" | "-lc", script] if shell.ends_with("sh") => script.to_owned(),
        _ => shlex::try_join(words.iter().copied()).unwrap_or_else(|_| words.join(" ")),
    })
}

/// The line of one call. An update can bring a better one than the start.
#[derive(Default)]
struct Call {
    kind: Option<&'static str>,
    rank: u8,
    line: String,
}

impl Call {
    /// Read only the command, the paths and the title. Never read the output,
    /// the content or any other input of the call.
    fn describe(&mut self, call: &Value) -> Option<String> {
        self.kind = kind(call).or(self.kind);
        let paths_rank = match self.kind {
            Some("read" | "edit" | "delete" | "move") => 4,
            None | Some("other") => 3,
            // The title of a command or a search says more than a folder.
            _ => 1,
        };
        // An editing tool can call its operation a command.
        let command = matches!(self.kind, None | Some("execute"))
            .then(|| command(&call["rawInput"]["command"]))
            .flatten();
        let paths = call["locations"].as_array().map(|places| {
            let paths = places.iter().filter_map(|place| place["path"].as_str());
            paths.map(short).collect::<Vec<_>>().join(", ")
        });
        let title = call["title"].as_str().map(str::to_owned);
        let (rank, line) = [(4, command), (paths_rank, paths), (2, title)]
            .into_iter()
            .filter_map(|(rank, text)| Some((rank, clip(&text?, LINE))))
            .filter(|(rank, line)| *rank >= self.rank && !line.is_empty())
            .max_by_key(|(rank, _)| *rank)?;
        self.rank = rank;
        if line == self.line {
            return None;
        }
        self.line.clone_from(&line);
        Some(line)
    }
}

#[derive(Default)]
pub struct Activity {
    calls: HashMap<String, Call>,
    children: HashSet<String>,
    running_children: Option<HashSet<String>>,
    running: HashSet<String>,
    pending: HashSet<String>,
}

impl Activity {
    /// A background child can outlive its parent prompt. Drop finished IDs
    /// on the next prompt and keep only explicitly running sessions.
    pub fn begin(&mut self, status: &Status) -> Option<Status> {
        // An update after the turn must not replace the line of its call by a
        // worse one.
        self.calls = HashMap::new();
        self.running_children = self.running_children.take().filter(|ids| !ids.is_empty());
        self.children = self.running_children.clone().unwrap_or_default();
        self.snapshot(status)
    }

    /// The new line of a call, if this update changes it.
    pub fn describe(&mut self, id: &str, call: &Value) -> Option<String> {
        self.calls.entry(id.to_owned()).or_default().describe(call)
    }

    pub fn finish(&mut self) {
        self.running = HashSet::new();
        self.pending = HashSet::new();
    }

    pub fn lifecycle(&mut self, status: &Status, msg: &Value, root: &str) -> Option<Status> {
        let id = child_id(
            root,
            &msg["childSessionId"],
            &msg["parentSessionId"],
            &msg["depth"],
        )?;
        match msg["status"].as_str()? {
            "created" => {
                self.running_children.get_or_insert_default();
            }
            "running" => {
                self.running_children
                    .get_or_insert_default()
                    .insert(id.to_owned());
            }
            "completed" | "interrupted" | "failed" => {
                self.running_children.get_or_insert_default().remove(id);
                // Interrupted children can disappear without closing their tools.
                let prefix = format!("{id}:");
                self.running.retain(|key| !key.starts_with(&prefix));
                self.pending.retain(|key| !key.starts_with(&prefix));
            }
            _ => return None,
        }
        self.children.insert(id.to_owned());
        self.snapshot(status)
    }

    pub fn updated(
        &mut self,
        status: &Status,
        child: Option<&str>,
        tool: Option<(&str, &str)>,
    ) -> Option<Status> {
        if let Some(id) = child
            && !self.children.contains(id)
        {
            self.children.insert(id.to_owned());
        }
        if let Some((id, phase)) = tool {
            match phase {
                "in_progress" => {
                    self.pending.remove(id);
                    self.running.insert(id.to_owned());
                }
                "pending" => {
                    self.running.remove(id);
                    self.pending.insert(id.to_owned());
                }
                "completed" | "failed" => {
                    self.pending.remove(id);
                    self.running.remove(id);
                }
                _ => {}
            }
        }
        self.snapshot(status)
    }

    fn snapshot(&self, status: &Status) -> Option<Status> {
        let children = (!self.children.is_empty()).then_some(self.children.len());
        let running_children = self.running_children.as_ref().map(HashSet::len);
        let counts = [self.running.len(), self.pending.len()];
        let tools = (counts != [0, 0]).then_some(counts);
        (children != status.children
            || running_children != status.running_children
            || tools != status.tools)
            .then(|| Status {
                children,
                running_children,
                tools,
                ..status.clone()
            })
    }
}

fn label(value: &Value, model: bool) -> Option<String> {
    let s = value.as_str()?;
    let token = |part: &str| {
        part.starts_with(char::is_alphanumeric)
            && part
                .chars()
                .all(|c| c.is_alphanumeric() || "._-+".contains(c))
    };
    // Some agents use provider/model IDs. Reject paths and free-form text.
    let valid = s.len() <= 96
        && (token(s) || model && s.split_once('/').is_some_and(|(a, b)| token(a) && token(b)));
    valid.then(|| s.to_owned())
}

fn cost(value: &Value) -> Option<String> {
    let amount = value["amount"].as_number()?;
    let n = amount.as_f64()?;
    let unit = value["currency"].as_str()?;
    let currency = unit.len() == 3 && unit.bytes().all(|c| c.is_ascii_uppercase());
    (n.is_finite() && n >= 0. && (currency || unit == "credits"))
        .then(|| format!("{amount} {unit}"))
}

fn plan(entries: &Value) -> Option<[usize; 3]> {
    let entries = entries.as_array()?;
    let (mut active, mut done) = (0, 0);
    for entry in entries {
        match entry["status"].as_str()? {
            "in_progress" => active += 1,
            "completed" => done += 1,
            "pending" => {}
            _ => return None,
        }
    }
    Some([active, done, entries.len()])
}

impl Status {
    pub fn session(session: &Value) -> Self {
        let mut state = Self::default();
        if let Some(options) = session["configOptions"].as_array() {
            state.config(options);
        } else {
            state.model = label(&session["models"]["currentModelId"], true);
            state.mode = label(&session["modes"]["currentModeId"], false);
        }
        state
    }

    fn config(&mut self, options: &[Value]) {
        // config_option_update replaces the entire selector list.
        self.model = None;
        self.mode = None;
        self.effort = None;
        for option in options {
            if option["type"] != "select" {
                continue;
            }
            let id = option["id"].as_str().unwrap_or_default();
            let value = &option["currentValue"];
            match option["category"].as_str().unwrap_or(id) {
                "model" => self.model = label(value, true),
                "mode" => self.mode = label(value, false),
                "thought_level" => self.effort = label(value, false),
                "model_config" if matches!(id, "effort" | "variant" | "reasoning_effort") => {
                    self.effort = label(value, false);
                }
                _ => {}
            }
        }
    }

    pub fn updated(&self, update: &Value) -> Option<Self> {
        // OpenCode forwards child notifications on the parent's session ID.
        // A child's context or plan must never replace the parent's.
        if from_child(update) {
            return None;
        }
        match update["sessionUpdate"].as_str()? {
            "config_option_update" => {
                let mut next = self.clone();
                next.config(update["configOptions"].as_array()?);
                Some(next)
            }
            "current_mode_update" => Some(Self {
                mode: label(&update["currentModeId"], false),
                ..self.clone()
            }),
            "usage_update" => Some(Self {
                used: Some(update["used"].as_u64()?),
                size: Some(update["size"].as_u64()?),
                cost: cost(&update["cost"]),
                ..self.clone()
            }),
            "plan" => Some(Self {
                plan: Some(plan(&update["entries"])?),
                ..self.clone()
            }),
            _ => None,
        }
    }

    pub fn turn(&self, usage: &Value) -> Self {
        Self {
            input: usage["inputTokens"].as_u64(),
            output: usage["outputTokens"].as_u64(),
            total: usage["totalTokens"].as_u64(),
            tools: None,
            ..self.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line(call: Value) -> Option<String> {
        Activity::default().describe("a", &call)
    }

    #[test]
    fn a_call_records_one_short_line_and_nothing_else() {
        let run = |command: Value| line(json!({"kind":"execute","rawInput":{"command":command}}));
        assert_eq!(
            run(json!("cd app\n\tmake\r\n\u{202e}test\u{1b}")).as_deref(),
            Some("cd app make test")
        );
        let long = run(json!("界".repeat(70_000))).unwrap();
        assert_eq!(long.chars().count(), LINE);
        assert!(long.ends_with('…'));
        for (words, shown) in [
            (json!(["/bin/bash", "-lc", "make test"]), "make test"),
            (json!(["grep", "-c", "two words"]), "grep -c 'two words'"),
        ] {
            assert_eq!(run(words).as_deref(), Some(shown));
        }
        for call in [
            json!({"kind":"execute","title":"Deploy","rawInput":{"command":"./deploy",
                "env":{"TOKEN":"private"},"description":"private"},
                "content":[{"type":"content","content":{"type":"text","text":"private"}}],
                "rawOutput":{"output":"private"},"_meta":{"note":"private"}}),
            json!({"kind":"edit","title":"Edit a file","locations":[{"path":"/x/a.rs","line":3}],
                "rawInput":{"command":"private","file_text":"private"},
                "content":[{"type":"diff","path":"private","oldText":"private","newText":"private"}]}),
            json!({"kind":"other","title":"docs.search","rawInput":{"command":"private"}}),
        ] {
            let line = line(call).unwrap();
            assert!(
                ["./deploy", "/x/a.rs", "docs.search"].contains(&&*line),
                "{line}"
            );
        }
        for call in [
            json!({"rawInput":"private"}),
            json!({"kind":"execute","rawInput":{"command":["a", 1],"token":"private"}}),
            json!({"kind":"execute","title":" \n","locations":[],"rawOutput":"private"}),
        ] {
            assert_eq!(line(call), None);
        }
    }

    #[test]
    fn a_later_update_improves_the_line_of_a_call_and_never_worsens_it() {
        let mut activity = Activity::default();
        let mut next = |call: Value| activity.describe("a", &call);
        assert_eq!(
            next(json!({"kind":"execute","title":"bash"})).as_deref(),
            Some("bash")
        );
        assert_eq!(
            next(json!({"rawInput":{"command":"make"}})).as_deref(),
            Some("make")
        );
        for repeated in [
            json!({"status":"in_progress"}),
            json!({"rawInput":{"command":"make"},"title":"bash"}),
            json!({"title":"Runs make","locations":[{"path":"/x"}],"status":"completed"}),
        ] {
            assert_eq!(next(repeated), None);
        }
        // The turn can end before its call.
        activity.finish();
        assert_eq!(activity.describe("a", &json!({"title":"bash"})), None);
        // Another turn can use the same ID again.
        activity.begin(&Status::default());
        assert_eq!(
            activity.describe("a", &json!({"title":"Read"})).as_deref(),
            Some("Read")
        );
        let place = json!({"kind":"read","locations":[{"path":"/x/a"},{"path":"/x/b"}]});
        assert_eq!(
            activity.describe("a", &place).as_deref(),
            Some("/x/a, /x/b")
        );
    }

    #[test]
    fn an_unknown_kind_keeps_its_command_and_stays_out() {
        let call = json!({"kind":"private","title":"Shell","rawInput":{"command":"make"}});
        assert_eq!(kind(&call), None);
        assert_eq!(line(call).as_deref(), Some("make"));
        assert_eq!(
            line(json!({"kind":7,"title":"Shell"})).as_deref(),
            Some("Shell")
        );
        for (kind, shown) in [("search", "TODO"), ("execute", "TODO"), ("private", "/x")] {
            let call = json!({"kind":kind,"title":"TODO","locations":[{"path":"/x"}]});
            assert_eq!(line(call).as_deref(), Some(shown));
        }
    }

    #[test]
    fn config_replaces_selectors_without_touching_usage() {
        let session = Status::session(&json!({
            "configOptions": [
                {"id":"model","type":"select","currentValue":"opencode/big-pickle"},
                {"id":"mode","type":"select","currentValue":"plan"},
                {"id":"variant","type":"select","category":"model_config","currentValue":"low"},
                {"id":"context_size","type":"select","category":"model_config","currentValue":"200k"}
            ]
        }));
        assert_eq!(session.model.as_deref(), Some("opencode/big-pickle"));
        assert_eq!(session.mode.as_deref(), Some("plan"));
        assert_eq!(session.effort.as_deref(), Some("low"));
        let usage = session
            .updated(&json!({
                "sessionUpdate":"usage_update", "used":0, "size":8192,
                "cost":{"amount":0.0015,"currency":"USD"}
            }))
            .unwrap();
        let updated = usage
            .updated(&json!({
                "sessionUpdate":"config_option_update",
                "configOptions":[
                    {"id":"effort","type":"select","category":"model_config","currentValue":"high"},
                    {"id":"other","type":"select","category":"_private","currentValue":"ignored"}
                ]
            }))
            .unwrap();
        assert_eq!(
            updated,
            Status {
                effort: Some("high".into()),
                used: Some(0),
                size: Some(8192),
                cost: Some("0.0015 USD".into()),
                ..Status::default()
            }
        );
    }

    #[test]
    fn legacy_ids_are_display_only_and_private_values_are_rejected() {
        let state = Status::session(&json!({
            "modes":{"currentModeId":"build","availableModes":[{"name":"hidden"}]},
            "models":{"currentModelId":"model-1.0"}
        }));
        assert_eq!(state.mode.as_deref(), Some("build"));
        assert_eq!(state.model.as_deref(), Some("model-1.0"));
        for value in [
            "/tmp/input",
            "../private",
            "a/b/c",
            "line\nbreak",
            "a\u{202e}b",
            "some prose",
            &"x".repeat(97),
        ] {
            assert!(label(&json!(value), true).is_none());
        }
        assert!(label(&json!("provider/mode"), false).is_none());
        assert!(cost(&json!({"amount": -1, "currency":"USD"})).is_none());
        assert!(cost(&json!({"amount":"NaN","currency":"USD"})).is_none());
        assert!(cost(&json!({"amount":1,"currency":"private"})).is_none());
        assert_eq!(
            cost(&json!({"amount":5,"currency":"credits"})).as_deref(),
            Some("5 credits")
        );
    }

    #[test]
    fn plans_replace_counts_and_turn_totals_are_reported_not_inferred() {
        let state = Status::default()
            .updated(&json!({
                "sessionUpdate":"plan",
                "entries":[
                    {"status":"pending","content":"private"},
                    {"status":"in_progress"},
                    {"status":"completed"}
                ]
            }))
            .unwrap();
        assert_eq!(state.plan, Some([1, 1, 3]));
        assert!(
            state
                .updated(&json!({"sessionUpdate":"plan","entries":[{"status":"unknown"}]}))
                .is_none()
        );
        let next = state
            .updated(&json!({"sessionUpdate":"plan","entries":[]}))
            .unwrap()
            .turn(&json!({"inputTokens":12,"outputTokens":3,"totalTokens":19}))
            .turn(&json!({"inputTokens":5,"outputTokens":-2}));
        assert_eq!(
            next,
            Status {
                input: Some(5),
                plan: Some([0, 0, 0]),
                ..Status::default()
            }
        );
        assert!(
            next.updated(&json!({"sessionUpdate":"subagent_update","used":100}))
                .is_none()
        );
    }
}
