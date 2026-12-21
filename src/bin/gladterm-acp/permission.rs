//! Keep RPC ids and option ids in the agent process boundary. The UI can
//! select only one-time outcomes on a currently outstanding request.
use super::{Review, Value, json};
use serde::Deserialize;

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
    pub original_input: Option<Value>,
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
                detail.push_str(&format!("{label:<11}{text:?}\n"));
            }
        }
        for entry in [allow, reject].into_iter().flatten() {
            detail.push_str(&format!("{:<11}{:?}\n", entry.kind, entry.name));
        }
        detail.push_str("\nFull request\n");
        detail.push_str(&serde_json::to_string_pretty(call).ok()?);
        let described = ["rawInput", "locations", "content"]
            .iter()
            .any(|k| match &call[k] {
                Value::Object(v) => !v.is_empty(),
                Value::Array(v) => !v.is_empty(),
                Value::String(v) => !v.trim().is_empty(),
                _ => false,
            });
        let safe = detail.len() <= 16384 && !detail.chars().any(|c| {
            matches!(c,'\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}')
        });
        let can_allow = allow.is_some() && described && safe;
        if !safe {
            detail = "Cannot safely display this request. Reject it or stop the turn.".into();
        } else if !can_allow {
            detail.push_str("\nNo clear one-time operation. Reject it or stop the turn.");
        }
        Some(Self {
            rpc,
            original_input: None,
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
