//! Desktop notifications of the Kitty protocol, OSC 99. A program can only show
//! its own text. Icons, sounds, buttons and application names are ignored and
//! not advertised, so that no notification can pose as one of GladTerm.
use super::reports::unsafe_char;
use base64::prelude::*;
use gladterm_control::commands::notification::{TEXT, TITLE, Urgency};
use serde::Serialize;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

/// Notifications whose last chunk has not arrived.
const DRAFTS: usize = 8;
/// Shown notifications that a program can still replace or close.
const SHOWN: usize = 64;
/// Bytes of a title and of a body. Only the first characters are shown.
const PART: usize = 4096;
/// Bytes of the identifiers in the answer to `alive`, the newest first.
const ALIVE: usize = 1024;
/// The desktop accepts as many per minute from one session. Counting them here
/// too keeps a flood away from the windows.
const PER_MINUTE: usize = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum When {
    #[default]
    Always,
    Unfocused,
    Invisible,
}

/// A complete notification.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Notice {
    /// Never repeats in this terminal.
    pub number: u64,
    /// An earlier one with the same identifier.
    pub replaces: Option<u64>,
    pub title: String,
    pub text: Option<String>,
    pub urgency: Urgency,
    pub when: When,
    /// The program wants to know what becomes of it.
    pub report: bool,
}

impl Notice {
    /// The form of OSC 777.
    pub fn line(&self) -> String {
        match &self.text {
            Some(text) => format!("{} · {text}", self.title),
            None => self.title.clone(),
        }
    }
}

struct Draft {
    id: String,
    title: Vec<u8>,
    body: Vec<u8>,
    urgency: Urgency,
    when: When,
    report: bool,
    close: bool,
}

struct Shown {
    number: u64,
    id: String,
    report: bool,
    close: bool,
    /// The process group in front when it arrived. A report must not become
    /// input of another program.
    group: Option<u32>,
}

#[derive(Default)]
pub(super) struct Notices {
    drafts: VecDeque<Draft>,
    shown: VecDeque<Shown>,
    number: u64,
    recent: VecDeque<Instant>,
}

/// What a command leads to.
#[derive(Debug, PartialEq)]
pub(super) enum Effect {
    Show(Notice),
    Withdraw(u64),
    Reply(String),
}

fn response(id: &str, rest: &str) -> String {
    let id = if id.is_empty() { "0" } else { id };
    format!("\x1b]99;i={id}{rest}\x1b\\")
}

fn closed(id: &str) -> String {
    response(id, ":p=close;")
}

/// One line without controls and invisible characters that change the order.
pub(super) fn line(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let clean: String = text
        .chars()
        .map(|c| {
            if c.is_whitespace() || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .filter(|c| !unsafe_char(*c))
        .collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn shorten(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let start: String = text.chars().take(max - 1).collect();
    start + "…"
}

impl Notices {
    pub fn reset(&mut self) {
        self.drafts.clear();
    }

    pub fn accept(&mut self, value: &str, now: Instant) -> Vec<Effect> {
        let Some((head, payload)) = value.split_once(';') else {
            return vec![];
        };
        let fields = || head.split(':').filter_map(|field| field.split_once('='));
        let get = |key| fields().rfind(|(k, _)| *k == key).map(|(_, v)| v);
        let id = get("i").unwrap_or_default();
        let safe = |b: u8| b.is_ascii_alphanumeric() || b"_-+.".contains(&b);
        if id.len() > 128 || !id.bytes().all(safe) {
            return vec![];
        }
        let part = get("p").unwrap_or("title");
        match part {
            "?" => {
                return vec![Effect::Reply(response(
                    id,
                    ":p=?;a=focus,report:c=1:o=always,unfocused,invisible:p=title,body,close,alive,?:u=0,1,2",
                ))];
            }
            "alive" => {
                let mut room = ALIVE;
                let ids: Vec<_> = self
                    .shown
                    .iter()
                    .rev()
                    .map(|n| n.id.as_str())
                    .filter(|id| !id.is_empty())
                    .take_while(|id| {
                        let left = room.checked_sub(id.len() + 1);
                        room = left.unwrap_or(0);
                        left.is_some()
                    })
                    .collect();
                let rest = format!(":p=alive;{}", ids.join(","));
                return vec![Effect::Reply(response(id, &rest))];
            }
            "close" => {
                self.drafts.retain(|d| d.id != id);
                let Some(old) = self.remove(id) else {
                    return vec![];
                };
                let mut effects = vec![Effect::Withdraw(old.number)];
                if old.close {
                    effects.push(Effect::Reply(closed(id)));
                }
                return effects;
            }
            _ => {}
        }
        let mut draft = match self.drafts.iter().position(|d| d.id == id) {
            Some(i) => self.drafts.remove(i).unwrap(),
            None => Draft {
                id: id.to_owned(),
                title: vec![],
                body: vec![],
                urgency: Urgency::Normal,
                when: When::Always,
                report: false,
                close: false,
            },
        };
        for (key, value) in fields() {
            match (key, value) {
                ("u", "0") => draft.urgency = Urgency::Low,
                ("u", "1") => draft.urgency = Urgency::Normal,
                ("u", "2") => draft.urgency = Urgency::Critical,
                ("o", "always") => draft.when = When::Always,
                ("o", "unfocused") => draft.when = When::Unfocused,
                ("o", "invisible") => draft.when = When::Invisible,
                ("c", value) => draft.close = value == "1",
                ("a", value) => {
                    for action in value.split(',') {
                        match action {
                            "report" => draft.report = true,
                            "-report" => draft.report = false,
                            // Choosing a notification always leads to its pane.
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        let target = match part {
            "title" => Some(&mut draft.title),
            "body" => Some(&mut draft.body),
            _ => None,
        };
        if let Some(target) = target {
            let decoded;
            let bytes = if get("e") == Some("1") {
                decoded = BASE64_STANDARD_NO_PAD
                    .decode(payload.trim_end_matches('='))
                    .unwrap_or_default();
                &decoded[..]
            } else {
                payload.as_bytes()
            };
            let room = PART - target.len();
            target.extend_from_slice(&bytes[..bytes.len().min(room)]);
        }
        if get("d") == Some("0") {
            if self.drafts.len() == DRAFTS {
                self.drafts.pop_front();
            }
            self.drafts.push_back(draft);
            return vec![];
        }
        self.finish(draft, now)
    }

    fn finish(&mut self, draft: Draft, now: Instant) -> Vec<Effect> {
        let (mut title, mut text) = (line(&draft.title), line(&draft.body));
        if title.is_empty() {
            title = std::mem::take(&mut text);
        }
        if title.is_empty() {
            return vec![];
        }
        if text.is_empty() && title.chars().count() > TITLE {
            text = title.clone();
        }
        while self
            .recent
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= Duration::from_secs(60))
        {
            self.recent.pop_front();
        }
        if self.recent.len() == PER_MINUTE {
            // A program that waits for the end must not wait forever.
            return if draft.close {
                vec![Effect::Reply(closed(&draft.id))]
            } else {
                vec![]
            };
        }
        self.recent.push_back(now);
        let replaces = (!draft.id.is_empty())
            .then(|| self.remove(&draft.id))
            .flatten()
            .map(|old| old.number);
        self.number += 1;
        if self.shown.len() == SHOWN {
            self.shown.pop_front();
        }
        self.shown.push_back(Shown {
            number: self.number,
            id: draft.id,
            report: draft.report,
            close: draft.close,
            group: None,
        });
        vec![Effect::Show(Notice {
            number: self.number,
            replaces,
            title: shorten(&title, TITLE),
            text: (!text.is_empty()).then(|| shorten(&text, TEXT)),
            urgency: draft.urgency,
            when: draft.when,
            report: draft.report || draft.close,
        })]
    }

    fn remove(&mut self, id: &str) -> Option<Shown> {
        let i = self.shown.iter().rposition(|n| n.id == id)?;
        self.shown.remove(i)
    }

    /// Remember which program sent it.
    pub fn sent_by(&mut self, number: u64, group: Option<u32>) {
        if let Some(shown) = self.shown.iter_mut().find(|n| n.number == number) {
            shown.group = group;
        }
    }

    /// The user opened or removed it, or nobody saw it. Returns the report for
    /// the program that asked for one, and its process group.
    pub fn answer(&mut self, number: u64, opened: bool) -> Option<(Option<u32>, String)> {
        let i = self.shown.iter().position(|n| n.number == number)?;
        let shown = self.shown.remove(i)?;
        let mut report = String::new();
        if opened && shown.report {
            report += &response(&shown.id, ";");
        }
        if shown.close {
            report += &closed(&shown.id);
        }
        (!report.is_empty()).then_some((shown.group, report))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(notices: &mut Notices, commands: &[&str]) -> Vec<Effect> {
        let now = Instant::now();
        let accept = |command: &&str| notices.accept(command, now);
        commands.iter().flat_map(accept).collect()
    }

    fn shown(effects: Vec<Effect>) -> Notice {
        match &effects[..] {
            [Effect::Show(notice)] => notice.clone(),
            other => panic!("expected one notification, got {other:?}"),
        }
    }

    #[test]
    fn chunks_of_title_and_body_make_one_notification() {
        let mut n = Notices::default();
        let notice = shown(send(
            &mut n,
            &[
                "i=a:d=0:u=2;Tests ",
                "i=b:d=0;Other",
                "i=a:d=0;failed",
                // The two halves of 好, without and with padding.
                "i=a:d=0:e=1:p=body;5aU",
                "i=a:e=1:p=body:o=unfocused;vQ==",
            ],
        ));
        assert_eq!(notice.title, "Tests failed");
        assert_eq!(notice.text.as_deref(), Some("好"));
        assert_eq!(notice.urgency, Urgency::Critical);
        assert_eq!((notice.when, notice.replaces), (When::Unfocused, None));
        assert_eq!(shown(send(&mut n, &["i=b;"])).title, "Other");
        // Only a body, and an unsupported part that ends the notification.
        let notice = shown(send(&mut n, &["i=c:d=0:p=body;Body", "i=c:p=icon;xx"]));
        assert_eq!((notice.title.as_str(), notice.text), ("Body", None));
        assert_eq!(send(&mut n, &[";", ";  ", "no payload", "i=a/b;x"]), []);
    }

    #[test]
    fn text_is_one_short_line_without_hidden_characters() {
        let mut n = Notices::default();
        let body = BASE64_STANDARD.encode("a\nb\x1b[31m\u{202e}c\u{200b}");
        let notice = shown(send(&mut n, &["d=0;Title", &format!("p=body:e=1;{body}")]));
        assert_eq!(notice.text.as_deref(), Some("a b [31mc"));
        let long = "x".repeat(9000);
        let notice = shown(send(&mut n, &[&format!(";{long}")]));
        assert_eq!(notice.title.chars().count(), TITLE);
        assert_eq!(notice.text.unwrap().chars().count(), TEXT);
    }

    #[test]
    fn replies_and_reports_have_exact_bytes() {
        let mut n = Notices::default();
        let reply = |text: &str| vec![Effect::Reply(text.into())];
        assert_eq!(
            send(&mut n, &["i=q:p=?;"]),
            reply(
                "\x1b]99;i=q:p=?;a=focus,report:c=1:o=always,unfocused,invisible:p=title,body,close,alive,?:u=0,1,2\x1b\\"
            )
        );
        let first = shown(send(&mut n, &["i=a:c=1:a=report;One"]));
        n.sent_by(first.number, Some(7));
        shown(send(&mut n, &["i=b;Two"]));
        assert_eq!(
            send(&mut n, &["i=x:p=alive;"]),
            reply("\x1b]99;i=x:p=alive;b,a\x1b\\")
        );
        assert_eq!(
            n.answer(first.number, true),
            Some((
                Some(7),
                "\x1b]99;i=a;\x1b\\\x1b]99;i=a:p=close;\x1b\\".into()
            ))
        );
        assert_eq!(n.answer(first.number, true), None);
        // Without an identifier the report names 0.
        let plain = shown(send(&mut n, &["a=report;Three"]));
        assert_eq!(
            n.answer(plain.number, true),
            Some((None, "\x1b]99;i=0;\x1b\\".into()))
        );
        // The program did not ask for reports.
        let quiet = shown(send(&mut n, &["i=c;Four"]));
        assert_eq!(n.answer(quiet.number, true), None);
    }

    #[test]
    fn programs_replace_and_close_their_own_notifications() {
        let mut n = Notices::default();
        let first = shown(send(&mut n, &["i=a;10%"]));
        let second = shown(send(&mut n, &["i=a:c=1;20%"]));
        assert_eq!(second.replaces, Some(first.number));
        assert_eq!(
            send(&mut n, &["i=a:p=close;"]),
            [
                Effect::Withdraw(second.number),
                Effect::Reply("\x1b]99;i=a:p=close;\x1b\\".into())
            ]
        );
        assert_eq!(send(&mut n, &["i=a:p=close;"]), []);
    }

    #[test]
    fn a_flood_stays_small() {
        let mut n = Notices::default();
        let start = Instant::now();
        for i in 0..1000 {
            n.accept(&format!("i=d{i}:d=0;x"), start);
        }
        assert_eq!(n.drafts.len(), DRAFTS);
        let count = (0..1000).filter(|_| !n.accept(";x", start).is_empty());
        assert_eq!(count.count(), PER_MINUTE);
        let full = n.accept("i=w:c=1;x", start);
        assert_eq!(full, [Effect::Reply("\x1b]99;i=w:p=close;\x1b\\".into())]);
        assert_eq!(n.accept(";x", start + Duration::from_secs(60)).len(), 1);
        // The list of what is shown stays short too.
        let mut n = Notices::default();
        for i in 0..64 {
            let at = start + Duration::from_secs(60 * i);
            n.accept(&format!("i={i:0128};x"), at);
        }
        assert_eq!(n.shown.len(), SHOWN);
        let [Effect::Reply(list)] = &n.accept("p=alive;", start)[..] else {
            panic!("no answer")
        };
        assert!(list.len() <= ALIVE + 32 && list.contains(&format!("{:0128}", 63)));
    }
}
