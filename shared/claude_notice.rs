//! Claude records task notifications and compaction summaries as user messages.
//! Chat shows them as folded notices, not as something the user wrote.
use serde_json::Value;
use std::collections::HashMap;

pub const ID: &str = "notice-";
/// A notice that a turn was interrupted or failed.
pub const STATUS: &str = "notice-status-";
/// Something else that happened, in one line.
pub const EVENT: &str = "notice-status-event-";
/// What a command such as `/context` printed.
pub const OUTPUT: &str = "notice-output-";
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

/// Whether this is the output of a command, possibly without any text.
pub fn printed(text: &str) -> bool {
    INTERNAL[3..]
        .iter()
        .any(|tag| text.trim_start().starts_with(tag))
}

/// Claude Code records Esc as a user message.
pub fn interrupted(text: &str) -> bool {
    text.starts_with("[Request interrupted by user")
}

/// What a command that ran in Claude Code itself printed, as the program shows
/// it. Newer versions record the command and its output as system rows.
pub fn output(row: &Value) -> Option<String> {
    // The user can write such tags too.
    if row["origin"]["kind"] == "human" {
        return None;
    }
    let text = match row["type"].as_str()? {
        "system" if row["subtype"] == "local_command" => row["content"].as_str()?,
        "user" if row["isMeta"] != true => row["message"]["content"].as_str()?,
        _ => return None,
    };
    let mut rest = text.trim();
    let mut out = String::new();
    while let Some((tag, inner)) = rest.strip_prefix('<').and_then(|s| s.split_once('>')) {
        if !matches!(
            tag,
            "local-command-stdout" | "local-command-stderr" | "bash-stdout" | "bash-stderr"
        ) {
            return None;
        }
        let (part, next) = inner.split_once(&format!("</{tag}>"))?;
        let mut part = without_escapes(part);
        if tag.starts_with("local") {
            part = without_code_marks(&part);
        }
        let part = part.trim_matches('\n').trim_end();
        if !part.trim().is_empty() {
            out.push_str(if out.is_empty() { "" } else { "\n" });
            out.push_str(part);
        }
        rest = next.trim_start();
    }
    (rest.is_empty() && !out.is_empty() && row["isSidechain"] != true).then(|| shorten(&out))
}

/// Claude Code draws what stands between two such marks on a line in a color.
fn without_code_marks(text: &str) -> String {
    let lines = text.split('\n').map(|line| {
        let parts: Vec<_> = line.split('`').collect();
        // An empty part is a longer mark, as around a block of code.
        let inside = parts.iter().skip(1).step_by(2);
        if parts.len() % 2 == 1 && inside.clone().all(|part| !part.is_empty()) {
            parts.concat()
        } else {
            line.to_owned()
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Drop colors, links and other control sequences from the output of a program.
fn without_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                Some('[') => {
                    chars.find(|c| ('@'..='~').contains(c));
                }
                // These end with BEL or ESC and a backslash.
                Some(']' | 'P' | '_' | '^' | 'X') => {
                    while let Some(c) = chars.next() {
                        if c == '\x07' || c == '\x1b' && chars.next_if_eq(&'\\').is_some() {
                            break;
                        }
                    }
                }
                _ => {}
            },
            '\n' | '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// One line that Claude Code itself adds, such as a warning about an unknown
/// command or what happened while the user was away.
pub fn remark(row: &Value) -> Option<String> {
    let shown = row["type"] == "system"
        && matches!(
            row["subtype"].as_str(),
            Some("informational" | "away_summary")
        )
        && row["isMeta"] != true
        && row["isSidechain"] != true;
    let text = without_escapes(row["content"].as_str().filter(|_| shown)?);
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then_some(line)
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

/// A name for a prompt that says nothing about its text. The hook records it, and
/// Chat finds the text in the transcript of the session. Both have the same text,
/// but the row of a command does not keep the spaces behind its name.
pub fn check(session: &str, text: &str) -> String {
    let (name, args) = match text.split_once(char::is_whitespace) {
        Some((name, args)) if name.starts_with('/') => (name, args.trim()),
        _ => (text, ""),
    };
    let gap = if args.is_empty() { "" } else { " " };
    let hash = [session, name, gap, args]
        .into_iter()
        .flat_map(str::bytes)
        .fold(0x811c_9dc5_u32, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        });
    format!("{hash:08x}")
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
        return Some(format!("! {}", pasted(inside(text, "bash-input")?)));
    }
    if !start.starts_with("<command-name>") && !start.starts_with("<command-message>") {
        return None;
    }
    let args = pasted(inside(text, "command-args").unwrap_or_default());
    let line = format!("{} {args}", inside(text, "command-name")?);
    Some(line.trim_end().to_owned())
}

/// Claude Code puts long pasted text between two tags with the same ID, on lines
/// of their own. Return the message as it was typed. Text that only talks about
/// such tags stays. Never do this twice: a pasted message can have tags too.
pub fn pasted(text: &str) -> String {
    const OPEN: &str = "<pasted_content id=\"";
    const CLOSE: &str = "\n</pasted_content id=\"";
    /// The rest of a tag after its ID of four digits.
    const END: &str = "\">";
    let id = |at: usize| {
        let id = text.get(at..at + 4)?;
        let plain = id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        (plain && text[at + 4..].starts_with(END)).then_some(id)
    };
    // A message can have many tags without a partner. Look for each only once.
    let mut ends = HashMap::<_, Vec<usize>>::new();
    for (at, _) in text.match_indices(CLOSE) {
        if let Some(id) = id(at + CLOSE.len()) {
            ends.entry(id).or_default().push(at);
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for (at, _) in text.match_indices(OPEN) {
        if at < done {
            continue;
        }
        let part = || {
            let ends = ends.get(id(at + OPEN.len())?)?;
            let start = at + OPEN.len() + 4 + END.len();
            text[start..].strip_prefix('\n')?;
            let end = *ends.get(ends.partition_point(|&end| end <= start))?;
            // The empty lines around the tags are not from the user. A message
            // can lose them at its start and at its end.
            let before = &text[done..at];
            let before = before
                .strip_suffix("\n\n")
                .or(before.is_empty().then_some(before))?;
            let after = end + CLOSE.len() + 4 + END.len();
            let next = match &text[after..] {
                "" | "\n" => text.len(),
                rest if rest.starts_with("\n\n") => after + 2,
                _ => return None,
            };
            Some((before, &text[start + 1..end], next))
        };
        if let Some((before, body, next)) = part() {
            out.push_str(before);
            out.push_str(body);
            done = next;
        }
    }
    out + &text[done..]
}

/// What the user wrote, from the text of a user row or of the queue.
pub fn written(text: &str) -> String {
    typed(text).unwrap_or_else(|| pasted(text))
}

/// Whether Claude Code recorded exactly this message. It drops empty lines at
/// the ends. A message with such tags of its own can be there without others.
pub fn same(recorded: &str, sent: &str) -> bool {
    recorded.trim() == sent.trim() || pasted(recorded).trim() == sent.trim()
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
