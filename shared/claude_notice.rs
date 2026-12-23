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
