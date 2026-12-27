//! Claude records task notifications and compaction summaries as user messages.
//! Chat shows them as folded notices, not as something the user wrote.
use serde_json::Value;

pub const ID: &str = "notice-";
/// A notice that a turn was interrupted or failed.
pub const STATUS: &str = "notice-status-";
/// Something else that happened, in one line.
pub const EVENT: &str = "notice-status-event-";
/// Older versions record no origin, so their text decides.
/// Claude Code submits the first three as prompts.
const INTERNAL: [&str; 6] = [
    "<task-notification",
    "<agent-message",
    "<cross-session-message",
    "<local-command-stdout",
    "<local-command-stderr",
    "<bash-stdout",
];
// The transcript keeps the whole text. A long one must not push out messages.
const BYTES: usize = 4096;
const LINES: usize = 40;

pub fn internal(text: &str) -> bool {
    INTERNAL
        .iter()
        .any(|tag| text.trim_start().starts_with(tag))
}

/// Claude Code records Esc as a user message.
pub fn interrupted(text: &str) -> bool {
    text.starts_with("[Request interrupted by user")
}

/// Whether a user row was written by Claude Code instead of the user.
pub fn automatic(row: &Value, text: &str) -> bool {
    row["isCompactSummary"] == true
        || interrupted(text)
        || match row["origin"]["kind"].as_str() {
            Some(kind) => kind != "human",
            None => internal(text),
        }
}

/// Whether Claude Code submitted this prompt by itself. No field of its hook
/// says so. A pasted log hardly ever is one whole message.
pub fn submitted(text: &str) -> bool {
    let text = text.trim();
    INTERNAL[..3]
        .iter()
        .any(|tag| text.starts_with(tag) && text.ends_with(&format!("</{}>", &tag[1..])))
}

pub fn inside<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let rest = text.split_once(&format!("<{tag}>"))?.1;
    Some(rest.split_once(&format!("</{tag}>"))?.0.trim())
}

/// Claude Code wraps a command in tags before it records it. Return what the
/// user typed.
pub fn typed(text: &str) -> Option<String> {
    let start = text.trim_start();
    if start.starts_with("<bash-input>") {
        return Some(format!("! {}", inside(text, "bash-input")?));
    }
    if !start.starts_with("<command-name>") && !start.starts_with("<command-message>") {
        return None;
    }
    let args = inside(text, "command-args").unwrap_or_default();
    let line = format!("{} {args}", inside(text, "command-name")?);
    Some(line.trim_end().to_owned())
}

/// Claude Code puts long pasted text between two tags with the same ID, on lines
/// of their own. Return the message as it was typed. Text that only talks about
/// such tags stays.
pub fn pasted(text: &str) -> String {
    const OPEN: &str = "<pasted_content id=\"";
    let mut out = String::with_capacity(text.len());
    let (mut rest, mut from) = (text, 0);
    while let Some(at) = rest[from..].find(OPEN).map(|at| from + at) {
        let (before, tail) = (&rest[..at], &rest[at + OPEN.len()..]);
        let found = tail.split_once("\">\n").and_then(|(id, body)| {
            let plain = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric());
            let close = format!("\n</pasted_content id=\"{id}\">");
            body.split_once(&close).filter(|_| plain)
        });
        // The empty lines around the tags are not from the user. A message can
        // lose them at its start and at its end.
        let before = before
            .strip_suffix("\n\n")
            .or(before.is_empty().then_some(before));
        let parts = found.zip(before).and_then(|((body, after), before)| {
            let after = match after {
                "" | "\n" => "",
                _ => after.strip_prefix("\n\n")?,
            };
            Some((before, body, after))
        });
        let Some((before, body, after)) = parts else {
            from = at + OPEN.len();
            continue;
        };
        out.push_str(before);
        out.push_str(body);
        (rest, from) = (after, 0);
    }
    out + rest
}

/// Whether Claude Code recorded exactly this message. It drops empty lines at
/// the ends.
pub fn same(recorded: &str, sent: &str) -> bool {
    pasted(recorded).trim() == sent.trim()
}

pub fn shorten(text: &str) -> String {
    let cut = &text[..text.floor_char_boundary(BYTES)];
    let mut short = cut.lines().take(LINES).collect::<Vec<_>>().join("\n");
    if short.len() < text.trim_end().len() {
        short.push_str(" …");
    }
    short
}

/// The one line that stands for a folded notice.
pub fn title(text: &str) -> Option<String> {
    let summary = inside(text, "summary")?;
    let words = summary.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut title: String = words.chars().take(119).collect();
    if title.len() < words.len() {
        title.push('…');
    }
    (!title.is_empty()).then_some(title)
}
