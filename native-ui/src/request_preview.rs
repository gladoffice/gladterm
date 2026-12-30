//! Only a desktop popup gets a preview. Chat retains just the identity of
//! the request at the end of its managed event batch.
use crate::{
    chat::{
        Chat,
        form::{Records, codex},
    },
    i18n::msg,
};
use regex::Regex;
use serde_json::Value;
use std::sync::{
    LazyLock,
    atomic::{AtomicBool, Ordering},
};

// The background feed has no access to GPUI preferences.
static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn enable(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

pub struct Event {
    pub offset: u64,
    request: Request,
}

enum Request {
    Helper(u64),
    Codex(Value, &'static str),
    Claude(String),
}

impl Event {
    pub fn latest(offset: u64, records: &[Value]) -> Option<Self> {
        if !ENABLED.load(Ordering::Relaxed) {
            return None;
        }
        Self::read(offset, records.last()?)
    }

    fn read(offset: u64, row: &Value) -> Option<Self> {
        let codex = |method| {
            let id = &row["requestId"];
            (id.is_string() || id.is_number()).then(|| Request::Codex(id.clone(), method))
        };
        let request = match row["event"].as_str()? {
            "permission" => Request::Helper(row["data"].as_u64()?),
            "item/commandExecution/requestApproval" => {
                codex("item/commandExecution/requestApproval")?
            }
            "item/fileChange/requestApproval" => codex("item/fileChange/requestApproval")?,
            // The observer groups questions and other permission requests.
            "item/permissions/requestApproval" => codex("item/tool/requestUserInput")?,
            "tool" if row["phase"] == "PermissionRequest" => {
                Request::Claude(row["id"].as_str().filter(|s| !s.is_empty())?.to_owned())
            }
            _ => return None,
        };
        Some(Self { offset, request })
    }
}

pub fn describe(chat: &Chat, offset: u64) -> Option<String> {
    let event = chat.request_event.as_ref()?;
    if event.offset != offset || !chat.state.permission || chat.answered.is_some() || chat.retrying
    {
        return None;
    }
    match &event.request {
        Request::Helper(key) => {
            if let Some(q) = &chat.question {
                return (q.key == *key).then(|| question(&q.fields.first()?.text))?;
            }
            let review = chat.review.as_ref().filter(|r| r.key == *key)?;
            let field = |name| {
                review
                    .fields
                    .iter()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.as_str())
            };
            if let Some(command) = field("Command") {
                return run(command);
            }
            // A File field alone could also be a read.
            let full: Value = serde_json::from_str(field("Full request")?).ok()?;
            if full["action"] == "edit" || full["kind"] == "edit" {
                return edit(field("File")?);
            }
            None
        }
        _ if chat.lookup.request_offset != Some(offset) => None,
        Request::Codex(id, method) => {
            let Records::Codex(pending) = chat.lookup.records.as_ref()? else {
                return None;
            };
            let [p] = pending.as_slice() else { return None };
            if p.id != *id || p.method != *method {
                return None;
            }
            match *method {
                "item/commandExecution/requestApproval" => {
                    let words = shlex::split(p.params["command"].as_str()?)?;
                    run(&codex::script(&words)?)
                }
                "item/fileChange/requestApproval" => match p.changes.as_array()?.as_slice() {
                    [change] => edit(change["path"].as_str()?),
                    _ => None,
                },
                "item/tool/requestUserInput" => {
                    let q = &p.params["questions"][0];
                    (q["isSecret"] == false).then(|| question(q["question"].as_str()?))?
                }
                _ => None,
            }
        }
        Request::Claude(id) => {
            let Records::Claude(calls) = chat.lookup.records.as_ref()? else {
                return None;
            };
            let call = calls.iter().find(|call| call.id == *id)?;
            match call.name.as_str() {
                "Bash" => run(call.input["command"].as_str()?),
                "Edit" | "Write" => edit(call.input["file_path"].as_str()?),
                "AskUserQuestion" => question(call.input["questions"][0]["question"].as_str()?),
                _ => None,
            }
        }
    }
}

fn run(command: &str) -> Option<String> {
    preview("Run: {}", command, false)
}

fn edit(path: &str) -> Option<String> {
    let name = path.rsplit(['/', '\\']).next()?;
    if name.contains(['\n', '\r']) {
        return None;
    }
    preview("Edit: {}", name, false)
}

fn question(text: &str) -> Option<String> {
    preview("Question: {}", text, true)
}

fn preview(label: &str, text: &str, first_line: bool) -> Option<String> {
    // Drop the rest at the first suspect value. Quoting, line continuations
    // and incomplete private key blocks make guessing its end unsafe. A long
    // word is suspect without a separator or with a digit, unlike most paths.
    static SECRET: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r#"(?ix)
        token | key | pass(?:word|wd|phrase)? | pwd | secret | auth(?:orization)? | bearer |
        credential | cookie | (?:^|\s)-p | sk- | ghp_ | github_pat_ | xox | AKIA | AIza |
        -----\s*BEGIN | ://[^/@\s]+:[^@]*@ | [^\s/:@]+:[^\s/]*@ |
        [a-z0-9+=]{24,}
        "#,
        )
        .unwrap()
    });
    static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[[:graph:]]{24,}").unwrap());
    let mut clean: String = text
        .chars()
        .filter(|c| {
            !matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}')
                && (!c.is_control() || c.is_whitespace())
        })
        .collect();
    let word = WORD
        .find_iter(&clean)
        .find(|m| m.as_str().contains(|c: char| c.is_ascii_digit()));
    if let Some(at) = SECRET
        .find(&clean)
        .into_iter()
        .chain(word)
        .map(|m| m.start())
        .min()
    {
        clean.truncate(at);
        clean.push_str("[…]");
    }
    let text = if first_line {
        clean
            .split(['\r', '\n', '\u{85}', '\u{2028}', '\u{2029}'])
            .next()?
    } else {
        &clean
    };
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        return None;
    }
    let mut shown = msg(label, &[&line]);
    if let Some((at, _)) = shown.char_indices().nth(119)
        && shown[at..].chars().nth(1).is_some()
    {
        shown.truncate(at);
        shown.push('…');
    }
    Some(shown)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{theme::Preferences, worker::acp};
    use serde_json::json;

    fn waiting(method: &str, params: Value, changes: Value) -> Chat {
        let mut chat = Chat::new("codex", None).unwrap();
        chat.state.permission = true;
        let kind = if method == "item/tool/requestUserInput" {
            "item/permissions/requestApproval"
        } else {
            method
        };
        chat.request_event = Event::read(73, &json!({"event":kind,"requestId":8}));
        chat.lookup.request_offset = Some(73);
        chat.lookup.records = Some(Records::Codex(vec![codex::Pending {
            id: json!(8),
            method: method.into(),
            params,
            changes,
        }]));
        chat
    }

    #[test]
    fn desktop_request_text_is_opt_in() {
        let saved: Preferences = serde_json::from_str("{}").unwrap();
        assert!(!saved.notification_request);
        let enabled: Preferences =
            serde_json::from_str(r#"{"notification_request":true}"#).unwrap();
        assert!(enabled.notification_request);
    }

    #[test]
    fn the_current_request_names_only_the_operation() {
        let chat = waiting(
            "item/commandExecution/requestApproval",
            json!({"command":"/bin/sh -lc 'npm test'"}),
            Value::Null,
        );
        assert_eq!(describe(&chat, 73).as_deref(), Some("Run: npm test"));
        let chat = waiting(
            "item/fileChange/requestApproval",
            json!({}),
            json!([{"path":"/private/project/main.rs","diff":"private content"}]),
        );
        assert_eq!(describe(&chat, 73).as_deref(), Some("Edit: main.rs"));
        assert_eq!(edit(r"C:\work\main.rs").as_deref(), Some("Edit: main.rs"));
        let chat = waiting(
            "item/tool/requestUserInput",
            json!({"questions":[{"isSecret":false,"question":"Which branch?\nPrivate notes"}]}),
            Value::Null,
        );
        assert_eq!(
            describe(&chat, 73).as_deref(),
            Some("Question: Which branch?")
        );
    }

    #[test]
    fn a_new_event_never_uses_an_old_lookup_or_another_helpers_review() {
        let mut chat = waiting(
            "item/commandExecution/requestApproval",
            json!({"command":"old"}),
            Value::Null,
        );
        assert_eq!(describe(&chat, 74), None);
        chat.lookup.request_offset = Some(72);
        assert_eq!(describe(&chat, 73), None);
        chat.lookup.request_offset = Some(73);
        chat.request_event = Event::read(
            73,
            &json!({
                "event":"item/commandExecution/requestApproval","requestId":9
            }),
        );
        assert_eq!(describe(&chat, 73), None);
        chat.request_event = Event::read(73, &json!({"event":"permission","data":9}));
        chat.review = Some(acp::Review {
            key: 8,
            detail: String::new(),
            can_allow: true,
            fields: vec![("Command".into(), "echo ok".into())],
        });
        assert_eq!(describe(&chat, 73), None);
        chat.review.as_mut().unwrap().key = 9;
        assert_eq!(describe(&chat, 73).as_deref(), Some("Run: echo ok"));
        chat.state.permission = false;
        assert_eq!(describe(&chat, 73), None);
    }

    #[test]
    fn unknown_and_secret_requests_keep_the_status_alone() {
        for chat in [
            waiting("mcpServer/elicitation/request", json!({}), Value::Null),
            waiting(
                "item/commandExecution/requestApproval",
                Value::Null,
                Value::Null,
            ),
            waiting(
                "item/tool/requestUserInput",
                json!({"questions":[{"isSecret":true,"question":"private"}]}),
                Value::Null,
            ),
        ] {
            assert_eq!(describe(&chat, 73), None);
        }
        assert_eq!(run(" \n\t "), None);
    }

    #[test]
    fn probable_credentials_do_not_reach_the_popup() {
        for command in [
            "curl --token='hidden value'",
            "test --api-key \"hidden value\"",
            "PASSWORD=hidden",
            "export client_secret='hidden\nvalue'",
            "curl -H 'Authorization: Basic hidden'",
            "mysql -phidden",
            "mariadb -p 'hidden value'",
            "curl https://user:hidden@example.org",
            "echo hidden4a!Q2Fv8%07pTw3sD6L9cZ",
            "curl https://user:hid den@example.org",
            "Bearer hidden",
            "sk-hidden",
            "ghp_hidden",
            "github_pat_hidden",
            "xoxb-hidden",
            "AKIAhidden",
            "AIzahidden",
            "-----BEGIN RSA PRIVATE KEY-----\nhidden\n-----END RSA PRIVATE KEY-----",
            "echo hidden4aQ2Fv8x07pTw3sD6L9cZ",
            "echo ok\n--ToKeN\n'hidden value'",
            "to\u{202e}ken=hidden",
            "curl --password=hidden",
            "AWS_ACCESS_KEY_ID=hidden",
        ] {
            let shown = run(command).unwrap();
            assert!(
                shown.contains("[…]") && !shown.contains("hid"),
                "{command}: {shown}"
            );
        }
    }

    #[test]
    fn ordinary_commands_stay_readable() {
        for command in [
            "npm install --production",
            "python3 native-ui/tests/long/folder/alerts.py",
            "git cherry-pick main",
        ] {
            assert_eq!(run(command).unwrap(), format!("Run: {command}"));
        }
    }

    #[test]
    fn mask_before_cutting_even_when_the_pattern_straddles_the_last_character() {
        for secret in [
            "sk-private",
            "github_pat_private",
            "u:private@host",
            "a".repeat(36).as_str(),
        ] {
            let prefix = "go ".repeat(37);
            let shown = run(&format!("{prefix}{secret}")).unwrap();
            assert_eq!(shown, format!("Run: {prefix}[…]"));
        }
        let shown = run(&"界 ".repeat(90)).unwrap();
        assert_eq!(shown.chars().count(), 120);
        assert!(shown.ends_with('…'));
        assert_eq!(
            run("npm\n \ttest\u{0}\u{2067}").as_deref(),
            Some("Run: npm test")
        );
    }
}
