//! Keep RPC ids and option ids in the agent process boundary. The UI can
//! select only one-time outcomes on a currently outstanding request.
use super::{Review, Value, json};
use gladterm_control::readable::{readable, reorders};
use serde::Deserialize;

/// As many characters as our own permission question shows. The command is in
/// the details twice: in lines to read, and exact in the full request.
const LONGEST: usize = 2 * 20_000 + 4_000;

#[derive(Deserialize)]
struct OptionEntry {
    #[serde(rename = "optionId")]
    id: String,
    kind: String,
    name: String,
}

pub struct Pending {
    pub rpc: Value,
    pub review: Review,
    allow: Option<String>,
    reject: Option<String>,
}

impl Pending {
    /// The parameters of a damaged request are not what the agent wrote.
    /// Rejecting it then cancels it, without one of its option IDs.
    pub fn parse(key: u64, rpc: Value, params: &Value, damaged: bool) -> Option<Self> {
        if damaged {
            return Some(Self {
                rpc,
                review: refused(key),
                allow: None,
                reject: None,
            });
        }
        let options: Vec<OptionEntry> = serde_json::from_value(params["options"].clone()).ok()?;
        let mut ids = std::collections::HashSet::new();
        if options
            .iter()
            .any(|o| o.id.is_empty() || !ids.insert(&o.id))
        {
            return None;
        }
        let call = &params["toolCall"];
        super::status::tool_id(call)?;
        let once = |kind: &str| {
            let mut matching = options.iter().filter(|o| o.kind == kind);
            let first = matching.next()?;
            matching.next().is_none().then_some(first)
        };
        let allow = once("allow_once");
        let reject = once("reject_once");
        // Preserve the full operation, agent's own option labels and scope.
        // Do not truncate a command, or mistake a title alone for details.
        let detail = if super::status::from_child(call) {
            "OpenCode child session. Review the child and operation below."
        } else {
            ""
        };
        let mut fields = Vec::new();
        for (field, label) in [
            ("command", "Command"),
            ("cwd", "Directory"),
            ("file_path", "File"),
        ] {
            if let Some(text) = call["rawInput"][field].as_str() {
                fields.push((label.to_owned(), text.to_owned()));
            }
        }
        for entry in [allow, reject].into_iter().flatten() {
            fields.push((entry.kind.clone(), entry.name.clone()));
        }
        let full = serde_json::to_string_pretty(call).ok()?;
        fields.push(("Full request".into(), full));
        let described = ["rawInput", "locations", "content"]
            .iter()
            .any(|k| match &call[k] {
                Value::Object(v) => !v.is_empty(),
                Value::Array(v) => !v.is_empty(),
                Value::String(v) => !v.trim().is_empty(),
                _ => false,
            });
        Some(Self {
            rpc,
            review: review(key, detail, fields, allow.is_some() && described),
            allow: allow.map(|o| o.id.clone()),
            reject: reject.map(|o| o.id.clone()),
        })
    }

    pub fn response(&self, allow: bool) -> Value {
        let option = if allow {
            self.allow.as_ref()
        } else {
            self.reject.as_ref()
        };
        outcome(&self.rpc, option)
    }
}

/// Show a request in full, or refuse to allow it. `clear` means that it names
/// one operation.
pub fn review(key: u64, detail: &str, fields: Vec<(String, String)>, clear: bool) -> Review {
    let fields: Vec<_> = fields
        .into_iter()
        .map(|(label, text)| (label, readable(&text)))
        .collect();
    let mut detail = detail.to_owned();
    let length: usize = fields.iter().map(|(_, text)| text.chars().count()).sum();
    let safe = length <= LONGEST && !fields.iter().any(|(_, text)| text.contains(reorders));
    if !safe {
        return refused(key);
    }
    if !clear {
        if !detail.is_empty() {
            detail.push('\n');
        }
        detail.push_str("No clear one-time operation. Reject it or stop the turn.");
    }
    Review {
        key,
        detail,
        fields,
        can_allow: clear,
    }
}

/// A request that cannot be shown exactly as the agent sent it.
pub fn refused(key: u64) -> Review {
    Review {
        key,
        detail: "Cannot safely display this request. Reject it or stop the turn.".into(),
        fields: Vec::new(),
        can_allow: false,
    }
}

pub fn outcome(id: &Value, option: Option<&String>) -> Value {
    let choice = match option {
        Some(id) => json!({"outcome":"selected","optionId":id}),
        None => json!({"outcome":"cancelled"}),
    };
    json!({"jsonrpc":"2.0","id":id,"result":{"outcome":choice}})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(command: &str) -> Value {
        json!({
            "toolCall": {"toolCallId": "t", "rawInput": {"command": command}},
            "options": [
                {"optionId": "a", "name": "Allow", "kind": "allow_once"},
                {"optionId": "r", "name": "Reject", "kind": "reject_once"}
            ]
        })
    }

    fn review(command: &str) -> Review {
        let pending = Pending::parse(1, json!(7), &params(command), false);
        pending.unwrap().review
    }

    #[test]
    fn a_damaged_request_can_only_be_canceled() {
        let pending = Pending::parse(1, json!(7), &params("rm a\u{fffd}"), true).unwrap();
        assert!(!pending.review.can_allow && pending.review.fields.is_empty());
        assert!(pending.review.detail.starts_with("Cannot safely display"));
        for allow in [true, false] {
            assert_eq!(pending.response(allow), outcome(&json!(7), None));
        }
        // The agent can write this character itself.
        assert!(review("rm a\u{fffd}").can_allow);
    }

    fn command(review: &Review) -> &str {
        assert_eq!(review.fields[0].0, "Command");
        &review.fields[0].1
    }

    #[test]
    fn a_command_keeps_its_lines_and_hides_nothing() {
        let text = "git add .\ngit commit -m \"新\"\nreject_once x";
        let shown = review(text);
        assert_eq!(command(&shown), text);
        let labels: Vec<_> = shown
            .fields
            .iter()
            .map(|(label, _)| label.as_str())
            .collect();
        assert_eq!(
            labels,
            ["Command", "allow_once", "reject_once", "Full request"]
        );
        assert!(shown.detail.is_empty() && shown.can_allow);
        // Neither blank lines nor spaces can push the end out of sight.
        for blank in [
            "",
            " ",
            "\t",
            "\u{200b}",
            "\u{fe0f}",
            "\u{2800}",
            "\u{3164} ",
        ] {
            let gap = format!("\n{blank}").repeat(80);
            let spaces = format!("{}{blank}", " ".repeat(20)).repeat(15);
            let shown = review(&format!("true{gap}\n{spaces}rm x\r\u{1b}[2K"));
            let shown = command(&shown);
            assert_eq!(shown.lines().count(), 2, "{shown}");
            assert!(shown.lines().last().unwrap().matches(' ').count() <= 33);
            assert!(shown.ends_with("rm x\\r\\u{1b}[2K"), "{shown}");
        }
    }

    #[test]
    fn an_older_window_refuses_what_it_cannot_show() {
        #[derive(Debug, Deserialize)]
        #[allow(dead_code)]
        struct Older {
            key: u64,
            detail: String,
            can_allow: bool,
        }
        let shown = review("rm x");
        assert!(shown.can_allow);
        let sent = serde_json::to_value(&shown).unwrap();
        let error = serde_json::from_value::<Older>(sent).unwrap_err();
        assert!(error.to_string().contains("can_allow"), "{error}");
        // An older helper still gets its answer from this window.
        let sent = json!({"key": 1, "detail": "Command    \"rm x\"", "can_allow": true});
        let shown: Review = serde_json::from_value(sent).unwrap();
        assert!(shown.can_allow && shown.fields.is_empty());
        assert_eq!(shown.detail, "Command    \"rm x\"");
    }

    #[test]
    fn characters_without_a_shape_are_escapes() {
        for c in [
            '\u{ad}',
            '\u{34f}',
            '\u{115f}',
            '\u{1160}',
            '\u{17b4}',
            '\u{17b5}',
            '\u{180b}',
            '\u{180f}',
            '\u{200b}',
            '\u{2060}',
            '\u{2800}',
            '\u{3164}',
            '\u{fe00}',
            '\u{fe0f}',
            '\u{feff}',
            '\u{ffa0}',
            '\u{1d173}',
            '\u{1d17a}',
            '\u{e0100}',
            '\u{e01ef}',
        ] {
            let shown = review(&format!("a{c}b"));
            assert_eq!(command(&shown), format!("a{}b", c.escape_unicode()));
            assert!(shown.fields.iter().all(|(_, text)| !text.contains(c)));
        }
    }

    #[test]
    fn a_long_command_is_shown_whole_or_refused() {
        let long = "echo 字 ".repeat(20_000 / 7);
        let shown = review(&long);
        assert!(shown.can_allow);
        assert_eq!(command(&shown), long);
        for refused in ["x".repeat(LONGEST), "echo \u{202e}x".into()] {
            let shown = review(&refused);
            assert!(!shown.can_allow && shown.fields.is_empty());
            assert!(shown.detail.starts_with("Cannot safely display"));
        }
    }
}
