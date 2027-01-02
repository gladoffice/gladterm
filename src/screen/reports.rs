//! Shell and program reports are display hints, never authorization or input.
use crate::{
    overview::State,
    terminal::{Report, Terminal},
};
use base64::prelude::*;
use std::collections::VecDeque;

#[derive(Default)]
pub(super) struct Reports {
    records: VecDeque<(String, Report, Option<String>)>,
    serial: u64,
    pub notice: Option<(u64, State)>,
}

/// Characters that hide text or change its order.
pub(super) fn unsafe_char(c: char) -> bool {
    c.is_control()
        || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200b}'..='\u{200f}'|'\u{061c}')
}

pub(super) fn clean(s: &str) -> bool {
    !s.chars().any(unsafe_char)
}

/// A text of a report. It only labels the state, which counts without it too.
fn decode(value: &str, limit: usize) -> String {
    // Four characters are three bytes, so the start of a long text is valid.
    let value = value.get(..limit.div_ceil(3) * 4).unwrap_or(value);
    let bytes = BASE64_STANDARD
        .decode(value)
        .or_else(|_| BASE64_STANDARD_NO_PAD.decode(value))
        .unwrap_or_default();
    let mut text = super::notices::line(&bytes);
    text.truncate(text.floor_char_boundary(limit));
    text
}

/// Whether these bytes together start a report.
pub(super) fn starts(sequence: &[u8], more: &[u8]) -> bool {
    let start = b"\x1b]7501;";
    sequence.iter().chain(more).take(start.len()).eq(start)
}

/// Take more of a report that is getting long, but only the start of each text.
/// `decode` needs no more, and what follows a text counts. False if it still
/// does not fit.
pub(super) fn append(report: &mut Vec<u8>, more: &[u8], limit: usize) -> bool {
    more.chunks(4096).all(|part| {
        report.extend_from_slice(part);
        if report.len() > limit {
            let fields = report.split(|b| *b == b':');
            let fields: Vec<_> = fields.map(|f| &f[..f.len().min(4096)]).collect();
            *report = fields.join(&b':');
        }
        report.len() <= limit
    })
}

fn segment(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
}

fn beneath(key: &str, parent: &str) -> bool {
    parent.is_empty()
        || key == parent
        || key.strip_prefix(parent).is_some_and(|s| s.starts_with('/'))
}

fn priority(state: State) -> u8 {
    match state {
        State::Approval | State::Blocked => 4,
        State::Failed => 3,
        State::Working => 2,
        State::Completed => 1,
        _ => 0,
    }
}

impl Reports {
    // A reset must not repeat a number that a client has already seen.
    pub fn reset(&mut self) {
        *self = Self {
            serial: self.serial,
            ..Default::default()
        }
    }
    pub fn notify(&mut self, state: State) {
        self.serial += 1;
        self.notice = Some((self.serial, state));
    }
    /// At the prompt of the shell only a result still counts. Copilot, for
    /// example, leaves its last `idle` behind.
    pub fn prompt(&mut self, terminal: &mut Terminal) {
        self.records
            .retain(|(_, r, _)| matches!(r.state, State::Completed | State::Failed));
        self.refresh(terminal);
        terminal.progress = None;
    }
    /// What an earlier command reported must not speak for this one.
    pub fn command(&mut self, terminal: &mut Terminal) {
        self.records.clear();
        self.refresh(terminal);
    }
    fn refresh(&mut self, t: &mut Terminal) {
        t.report = self
            .records
            .iter()
            .max_by_key(|(_, r, _)| priority(r.state))
            .map(|(id, r, _)| {
                let mut r = r.clone();
                if r.label.is_empty() {
                    r.label = self
                        .records
                        .iter()
                        .filter(|(k, _, app)| app.is_some() && beneath(id, k))
                        .max_by_key(|(k, _, _)| k.len())
                        .and_then(|(_, _, a)| a.clone())
                        .unwrap_or_default();
                }
                r
            });
        if self.notice.is_some_and(|(_, s)| {
            matches!(s, State::Approval | State::Blocked)
                && !self.records.iter().any(|(_, r, _)| r.state == s)
        }) {
            self.notice = None;
        }
    }
    pub fn update(&mut self, s: &str, t: &mut Terminal) -> Option<()> {
        let mut fields = std::collections::HashMap::new();
        for pair in s.split(':') {
            let Some((key, value)) = pair.split_once('=') else {
                continue;
            };
            if key.len() > 16 {
                return None;
            }
            if value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_.,+/=-".contains(&b))
            {
                fields.insert(key, value);
            }
        }
        let get = |key| fields.get(key).copied();
        let id = get("id").unwrap_or("");
        if id.len() > 128
            || (!id.is_empty() && (id.split('/').count() > 8 || !id.split('/').all(segment)))
        {
            return None;
        }
        let title = decode(get("title").unwrap_or(""), 192);
        let msg = decode(get("msg").unwrap_or(""), 2048);
        let state = match get("state")? {
            "clear" => {
                self.records.retain(|(key, _, _)| !beneath(key, id));
                self.refresh(t);
                return Some(());
            }
            "idle" => State::Ready,
            "working" => State::Working,
            "done" => State::Completed,
            "blocked" if get("kind") == Some("permission") => State::Approval,
            "blocked" => State::Blocked,
            "error" => State::Failed,
            _ => return None,
        };
        let progress = get("progress")
            .and_then(|v| v.parse::<u8>().ok())
            .filter(|v| {
                *v <= 100 && matches!(state, State::Working | State::Blocked | State::Approval)
            });
        let label = if title.is_empty() {
            msg
        } else if msg.is_empty() {
            title
        } else {
            format!("{title} · {msg}")
        };
        let app = get("app").filter(|v| segment(v)).map(str::to_owned);
        let report = Report {
            state,
            progress,
            label,
        };
        if let Some(i) = self.records.iter().position(|(key, _, _)| key == id) {
            if self.records[i].1 == report && self.records[i].2 == app {
                return Some(());
            }
            self.records.remove(i);
        }
        if self.records.len() == 64 {
            self.records.pop_front();
        }
        self.records.push_back((id.to_owned(), report, app));
        self.refresh(t);
        if matches!(
            state,
            State::Approval | State::Blocked | State::Failed | State::Completed
        ) {
            self.notify(state)
        }
        Some(())
    }
}

pub(super) fn cwd(uri: &str) -> Option<String> {
    let location = uri.strip_prefix("file://")?;
    let slash = location.find('/')?;
    if !gladterm_control::is_this_computer(&location[..slash]) {
        return None;
    }
    let path = &location[slash..];
    if path.len() > 12288 || path.contains(['?', '#']) {
        return None;
    }
    let path = percent_encoding::percent_decode_str(path)
        .decode_utf8()
        .ok()?;
    (path.len() <= 4096 && clean(&path)).then(|| native(path.into_owned()))?
}

#[cfg(unix)]
fn native(path: String) -> Option<String> {
    Some(path)
}

/// `/C:/a` in a proper address and `/c/a` in one of Git Bash. A distribution
/// of WSL has the same host name but other files.
#[cfg(windows)]
fn native(path: String) -> Option<String> {
    let (drive, rest) = path[1..].split_once('/').unwrap_or((&path[1..], ""));
    let letter = drive.strip_suffix(':').unwrap_or(drive);
    (letter.len() == 1 && letter.starts_with(|c: char| c.is_ascii_alphabetic())).then(|| {
        format!(
            "{}:\\{}",
            letter.to_ascii_uppercase(),
            rest.replace('/', "\\")
        )
    })
}
