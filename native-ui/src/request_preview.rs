//! What a waiting agent asks, for the popup on the desktop. Only the form that
//! Chat shows counts, because GladTerm compared it with the screen.
use crate::{
    chat::{
        Chat,
        form::{Action, Body, Form, Kind, Records},
    },
    i18n::msg,
    worker::acp::Review,
};
use regex::Regex;
use serde_json::Value;
use std::sync::LazyLock;

pub fn describe(chat: &Chat) -> Option<String> {
    if chat.answered.is_some() || chat.retrying {
        return None;
    }
    // A program that asks a question need not call it a permission.
    if let Some(form) = chat.form.as_ref().and_then(|view| view.shown()) {
        return of_form(form, chat.lookup.records.as_ref());
    }
    // Chat shows the oldest request, but the news can be about another one.
    if !chat.state.permission || chat.live.as_ref().is_none_or(|live| live.waiting != 1) {
        return None;
    }
    if let Some(q) = &chat.question {
        return question(&q.fields.first()?.text);
    }
    of_review(chat.review.as_ref()?)
}

fn of_form(form: &Form, records: Option<&Records>) -> Option<String> {
    if matches!(form.kind, Kind::Single | Kind::Multiple) {
        return question(&form.question);
    }
    let request = form.request.as_ref()?;
    match &request.body {
        Body::Text(text) => {
            let command = match records? {
                Records::Claude(calls) => calls
                    .iter()
                    .any(|c| c.id == request.id && matches!(&*c.name, "Bash" | "PowerShell")),
                Records::Codex(pending) => pending.iter().any(|p| {
                    let id = p.id.to_string();
                    id == request.id && p.method == "item/commandExecution/requestApproval"
                }),
                Records::Agy(_) => true,
            };
            command.then(|| run(text))?
        }
        Body::Changes(changes) => match changes.as_slice() {
            [change] if matches!(change.action, Action::Edit | Action::Add) => edit(&change.path),
            _ => None,
        },
        Body::Plan(_) | Body::Question => None,
    }
}

fn of_review(review: &Review) -> Option<String> {
    let field = |name| {
        let mut found = review.fields.iter().filter(|(k, _)| k == name);
        found
            .next()
            .filter(|_| found.next().is_none())
            .map(|(_, v)| v.as_str())
    };
    if let Some(command) = field("Command") {
        return run(command);
    }
    // A File field alone could also be a read.
    let full: Value = serde_json::from_str(field("Full request")?).ok()?;
    let edits = full["action"] == "edit" || full["kind"] == "edit";
    edits.then(|| edit(field("File")?))?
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
        credential | cookie | (?:^|\s)-[pu] | (?:^|\s)(?:-[aw]|--user)[\s=] | sk- | ghp_ | github_pat_ | xox | AKIA | AIza |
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
    use crate::chat::form::{Change, Request, claude, codex};
    use crate::theme::Preferences;
    use serde_json::json;

    fn form(id: &str, body: Body) -> Form {
        Form {
            kind: Kind::Permission,
            request: Some(Request {
                id: id.into(),
                about: Vec::new(),
                folder: String::new(),
                body,
                notes: Vec::new(),
            }),
            ..Default::default()
        }
    }

    fn change(path: &str, action: Action) -> Change {
        let (path, lines) = (path.into(), vec!["+private content".into()]);
        Change {
            path,
            action,
            lines,
        }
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
    fn a_form_names_only_the_operation() {
        let calls = |name: &str| {
            Records::Claude(vec![claude::Call {
                id: "a".into(),
                name: name.into(),
                input: Value::Null,
                folder: String::new(),
            }])
        };
        let text = |id| form(id, Body::Text("npm test".into()));
        let bash = calls("Bash");
        assert_eq!(
            of_form(&text("a"), Some(&bash)).as_deref(),
            Some("Run: npm test")
        );
        // The arguments of another tool, another call and no record at all.
        assert_eq!(of_form(&text("a"), Some(&calls("WebFetch"))), None);
        assert_eq!(of_form(&text("b"), Some(&bash)), None);
        assert_eq!(of_form(&text("a"), None), None);
        let pending = |method: &str| {
            Records::Codex(vec![codex::Pending {
                id: json!(8),
                method: method.into(),
                params: Value::Null,
                changes: Value::Null,
                agent: None,
            }])
        };
        let codex = pending("item/commandExecution/requestApproval");
        assert_eq!(
            of_form(&text("8"), Some(&codex)).as_deref(),
            Some("Run: npm test")
        );
        let other = pending("mcpServer/elicitation/request");
        assert_eq!(of_form(&text("8"), Some(&other)), None);

        let one = vec![change("/private/project/main.rs", Action::Edit)];
        let two = [one.clone(), one.clone()].concat();
        let shown = |changes| of_form(&form("a", Body::Changes(changes)), None);
        assert_eq!(shown(one).as_deref(), Some("Edit: main.rs"));
        assert_eq!(shown(two), None);
        assert_eq!(shown(vec![change("a.rs", Action::Delete)]), None);
        assert_eq!(
            of_form(&form("a", Body::Plan("private".into())), None),
            None
        );
        assert_eq!(edit(r"C:\work\main.rs").as_deref(), Some("Edit: main.rs"));

        let asked = Form {
            question: "Which branch?\nPrivate notes".into(),
            ..Default::default()
        };
        assert_eq!(
            of_form(&asked, None).as_deref(),
            Some("Question: Which branch?")
        );
        assert_eq!(run(" \n\t "), None);
    }

    #[test]
    fn a_review_counts_only_while_the_agent_waits() {
        let review = |fields: &[(&str, &str)]| Review {
            key: 8,
            detail: String::new(),
            can_allow: true,
            fields: fields
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        };
        let mut chat = Chat::new("codex", None).unwrap();
        chat.review = Some(review(&[("Command", "echo ok")]));
        assert_eq!(describe(&chat), None);
        chat.state.permission = true;
        chat.live = Some(crate::worker::Live {
            waiting: 1,
            ..Default::default()
        });
        assert_eq!(describe(&chat).as_deref(), Some("Run: echo ok"));
        chat.live.as_mut().unwrap().waiting = 2;
        assert_eq!(describe(&chat), None);
        chat.live.as_mut().unwrap().waiting = 1;
        chat.review = Some(review(&[("File", "/a/b.rs"), ("Full request", "{}")]));
        assert_eq!(describe(&chat), None);
        let full = ("Full request", r#"{"kind":"edit"}"#);
        chat.review = Some(review(&[("File", "/a/b.rs"), full]));
        assert_eq!(describe(&chat).as_deref(), Some("Edit: b.rs"));
        chat.review = Some(review(&[("File", "/a/b.rs"), ("File", "/a/c.rs"), full]));
        assert_eq!(describe(&chat), None);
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
            "curl -u alice:hidden https://example.org",
            "curl --user alice:hidden x",
            "redis-cli -a hidden ping",
            "ldapsearch -w hidden",
            "smbclient -Uuser%hidden //a/b",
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
