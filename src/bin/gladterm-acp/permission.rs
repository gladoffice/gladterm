//! Keep RPC ids and option ids in the agent process boundary. The UI can
//! select only one-time outcomes on a currently outstanding request.
use super::{Review, Value, json};
use serde::Deserialize;

/// As many characters as our own permission question shows. The command is in
/// the details twice: in lines to read, and exact in the full request.
const LONGEST: usize = 2 * 20_000 + 4_000;
/// The width of the labels. Later lines of a value start below its first one,
/// so that a command cannot look like the next label.
const LABEL: usize = 12;
/// More spaces in a row than any indentation needs could push text away.
const SPACES: usize = 32;

/// Show line breaks as they are and everything else that has no shape as an
/// escape. Only a break before a blank line is an escape too, so that no gap
/// can hide what follows it.
fn readable(text: &str, indent: usize) -> String {
    let mut shown = String::new();
    for (i, line) in text.split('\n').enumerate() {
        if i > 0 && line.trim().is_empty() {
            shown.push_str("\\n");
        } else if i > 0 {
            shown.push_str(&format!("\n{:indent$}", ""));
        }
        let mut spaces = 0;
        for c in line.chars() {
            spaces = if c == ' ' { spaces + 1 } else { 0 };
            match c {
                ' ' if spaces > SPACES => shown.push_str("\\x20"),
                // The caller refuses the whole request.
                _ if reorders(c) => shown.push(c),
                // Letters that no font draws.
                '\u{115f}' | '\u{1160}' | '\u{2800}' | '\u{3164}' | '\u{ffa0}' => {
                    shown.extend(c.escape_unicode());
                }
                _ if c.is_control() || (c.is_whitespace() && c != ' ') || invisible(c) => {
                    shown.extend(c.escape_debug());
                }
                _ => shown.push(c),
            }
        }
    }
    shown
}

/// Characters that change the order in which the others appear.
fn reorders(c: char) -> bool {
    matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}')
}

/// Format characters that show nothing.
fn invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200d}'
        | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}'
        | '\u{e0000}'..='\u{e0fff}')
}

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
    pub fn parse(key: u64, rpc: Value, params: &Value) -> Option<Self> {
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
        let mut detail = String::new();
        if super::status::from_child(call) {
            detail.push_str("OpenCode child session. Review the child and operation below.\n");
        }
        for (field, label) in [
            ("command", "Command"),
            ("cwd", "Directory"),
            ("file_path", "File"),
        ] {
            if let Some(text) = call["rawInput"][field].as_str() {
                detail.push_str(&format!("{label:<LABEL$}{}\n", readable(text, LABEL)));
            }
        }
        for entry in [allow, reject].into_iter().flatten() {
            let name = readable(&entry.name, LABEL);
            detail.push_str(&format!("{:<LABEL$}{name}\n", entry.kind));
        }
        detail.push_str("\nFull request\n");
        detail.push_str(&readable(&serde_json::to_string_pretty(call).ok()?, 0));
        let described = ["rawInput", "locations", "content"]
            .iter()
            .any(|k| match &call[k] {
                Value::Object(v) => !v.is_empty(),
                Value::Array(v) => !v.is_empty(),
                Value::String(v) => !v.trim().is_empty(),
                _ => false,
            });
        let safe = detail.chars().count() <= LONGEST && !detail.chars().any(reorders);
        let can_allow = allow.is_some() && described && safe;
        if !safe {
            detail = "Cannot safely display this request. Reject it or stop the turn.".into();
        } else if !can_allow {
            detail.push_str("\nNo clear one-time operation. Reject it or stop the turn.");
        }
        Some(Self {
            rpc,
            review: Review {
                key,
                detail,
                can_allow,
            },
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

    fn review(command: &str) -> Review {
        let params = json!({
            "toolCall": {"toolCallId": "t", "rawInput": {"command": command}},
            "options": [
                {"optionId": "a", "name": "Allow", "kind": "allow_once"},
                {"optionId": "r", "name": "Reject", "kind": "reject_once"}
            ]
        });
        Pending::parse(1, json!(7), &params).unwrap().review
    }

    #[test]
    fn a_command_keeps_its_lines_and_hides_nothing() {
        let shown = review("git add .\ngit commit -m \"新\"\nreject_once x").detail;
        assert!(
            shown.starts_with(
                "Command     git add .\n            git commit -m \"新\"\n            reject_once x\n\
                 allow_once  Allow\nreject_once Reject\n"
            ),
            "{shown}"
        );
        // Neither blank lines nor spaces can push the end out of sight.
        let gap = format!(
            "true{}{}rm x\r\u{1b}[2K\u{200b}",
            "\n \n".repeat(40),
            " ".repeat(300)
        );
        let shown = review(&gap).detail;
        let command = shown.split("allow_once").next().unwrap();
        assert!(command.lines().all(|line| !line.trim().is_empty()));
        assert!(command.lines().count() < 3, "{command}");
        assert!(!command.contains(&" ".repeat(SPACES + LABEL + 1)));
        assert!(
            command.ends_with("rm x\\r\\u{1b}[2K\\u{200b}\n"),
            "{command}"
        );
    }

    #[test]
    fn a_long_command_is_shown_whole_or_refused() {
        let long = "echo 字 ".repeat(20_000 / 7);
        let shown = review(&long);
        assert!(shown.can_allow && shown.detail.contains(long.trim_end()));
        for refused in ["x".repeat(LONGEST), "echo \u{202e}x".into()] {
            let shown = review(&refused);
            assert!(!shown.can_allow);
            assert!(shown.detail.starts_with("Cannot safely display"));
        }
    }
}
