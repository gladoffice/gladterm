//! A managed tab owns the composer and its local sent text. The adapter owns
//! the event stream and the original program still owns every dialog.
pub(crate) mod answer;
pub(crate) mod deliver;
pub(crate) mod form;
mod queue;
use crate::feed::Review;
use crate::history::{Agent, Held, Transcript};
use crate::i18n::{msg, tr};
use crate::platform::transcript::{Claude, Dialog, Phase, QueueBookmark};
use crate::{Client, Frame, Mode, Projection, chat_view, worker::Conversation};
use gladterm_plugin::{Composer, Screen};
use gpui::{App, AppContext, Context, Task, Window};
use queue::Sent;
use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

pub(crate) const REVIEW: &str = "F6: review the permission request.";
/// How long one press of Send keeps looking for a quiet moment.
pub(crate) const PATIENCE: Duration = Duration::from_secs(3);
/// How long the program can take to report a message that was written.
const REPORT: Duration = Duration::from_secs(15);

pub(crate) use crate::worker::profile::{Harness, Profile};
use crate::worker::{
    BUSY, Live, Place, SessionKey, acp, not_sent, notice, profile::Detector, rich::Line,
};

pub(crate) const PROMPT_CHANGED: &str =
    "Draft or session changed. Check the message and send again.";

/// The program can have the text, so the user has to look.
pub(crate) const UNCONFIRMED: &str = "Delivery unknown. Check the terminal before continuing.";

pub(crate) const CONVERSATION_CHANGED: &str =
    "Conversation changed. Check the latest message before sending.";

pub(crate) const ANOTHER_CLAUDE: &str =
    "Another Claude Code reports here. Use Terminal or start Claude Code in a new tab.";

/// Counts only for a moment, so it does not stay longer.
const PRESS_AGAIN: &str = "Press Esc again to stop.";
const TWICE: Duration = Duration::from_secs(1);

const CLEAR_DRAFT: &str = "Clear the original draft in Terminal before sending from Chat.";

pub(crate) const OPEN_COMPOSER: &str = "Ctrl+Shift+E: open the composer.";

const CHECK_PROMPT: &str = "F6: check the prompt or move to the end of a single line.";

/// The user released the terminal before a prompt was written. Never try again.
pub(crate) const RELEASED: &str = "Watching only. Take control to type or scroll.";

// These refusals all come before the first byte reaches the program. Any other
// failure leaves delivery unknown and must never be tried again.
// This gives the text for the user.
pub(crate) fn refused_before_writing(reason: &str) -> Option<&'static str> {
    match reason {
        CONVERSATION_CHANGED => Some(CONVERSATION_CHANGED),
        PROMPT_CHANGED | "screen changed; review the new frame before pasting" => {
            Some(PROMPT_CHANGED)
        }
        _ => None,
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Blocker {
    Paused(&'static str),
    OriginalDraft(String),
}

impl Blocker {
    pub fn message(&self) -> &'static str {
        match self {
            Self::Paused(message) => message,
            Self::OriginalDraft(_) => CLEAR_DRAFT,
        }
    }
}

impl crate::worker::profile::Profile {
    /// A list or a dialog of a known program takes the place of its prompt.
    pub(crate) fn hides_prompt(&self, frame: &Frame) -> bool {
        match self.detector {
            Detector::Native(Harness::OpenCode) => false,
            Detector::Native(harness) => !harness.shows_prompt(frame),
            _ => false,
        }
    }
}

impl Harness {
    /// The original program shows an empty prompt that takes typed text now.
    /// A dialog or a draft replaces it, whatever the event log says.
    pub(crate) fn accepts_prompt(self, frame: &Frame) -> bool {
        !self.asks_beside_prompt(frame) && self.prompt_blocker(frame).is_none()
    }

    /// The original prompt is on screen, also with a draft or during a turn.
    /// A dialog, which would take a key as its answer, replaces it.
    pub(crate) fn shows_prompt(self, frame: &Frame) -> bool {
        !self.asks_beside_prompt(frame) && prompt_row(frame, self).is_some()
    }

    /// The prompt of Antigravity stays while a subagent waits for an approval.
    /// The log tells it later than the screen.
    fn asks_beside_prompt(self, frame: &Frame) -> bool {
        self == Self::Agy && matches!(agy_phase(frame), Phase::Asks(_))
    }

    fn prompt_blocker(self, frame: &Frame) -> Option<Blocker> {
        match self {
            Self::Claude if claude_prompt(frame).is_some() => return None,
            Self::Codex if codex_prompt(frame) => return None,
            // Only the home screen takes typed text. It has no other draft.
            Self::OpenCode if opencode_prompt(frame) => return None,
            Self::OpenCode => return Some(Blocker::Paused("F6: check the prompt in Terminal.")),
            Self::Agy => return agy_blocker(frame),
            Self::Codex if let Some(reason) = codex_waits(frame) => {
                return Some(Blocker::Paused(reason));
            }
            _ => {}
        }
        Some(match original_draft(frame, self) {
            Some(text) => Blocker::OriginalDraft(text),
            None => Blocker::Paused(CHECK_PROMPT),
        })
    }

    // The transcript comes from structured events. Repainting the hidden
    // raw transcript is unnecessary unless the composer or status changed.
    pub fn same_surface(self, a: &Frame, b: &Frame) -> bool {
        let same_input = match self {
            Self::Claude => {
                let input = |f: &Frame| prompt_row(f, self).map(|row| (row, f.lines[row].clone()));
                a.cursor == b.cursor
                    && a.mode("bracketed") == b.mode("bracketed")
                    && input(a) == input(b)
            }
            Self::Codex | Self::OpenCode | Self::Agy => {
                self.prompt_blocker(a) == self.prompt_blocker(b)
            }
        };
        same_input && status_lines(a, self).eq(status_lines(b, self))
    }
}

/// A border of Claude with a padded label just before its last stroke, such as
/// the state or the name of the conversation.
fn labeled(border: &str) -> bool {
    let rest = border.trim_start_matches('─');
    let label = rest.strip_prefix(' ').and_then(|s| s.strip_suffix(" ─"));
    rest.len() < border.len() && label.is_some_and(|s| !s.trim().is_empty() && !s.contains('─'))
}

// Bind to the last framed prompt, never to an arbitrary row number. Scrolling
// away from live output disqualifies both the status extraction and input.
fn prompt_row(f: &Frame, h: Harness) -> Option<usize> {
    if f.exit.is_some() || f.offset != 0 || h == Harness::OpenCode {
        return None;
    }
    if h == Harness::Codex {
        let (_, row) = f.cursor?;
        return f.lines.get(row)?.first()?.1.starts_with('›').then_some(row);
    }
    if h == Harness::Agy {
        return agy_input(f).map(|(row, _)| row);
    }
    let divider = |row: usize, upper: bool| {
        let mut col = 0;
        let mut text = String::new();
        for run in f.lines[row].iter() {
            if run.0 != col {
                return false;
            }
            col += run.5;
            text.push_str(&run.1);
        }
        // The bottom border stays unbroken. Colors split the row differently in
        // each version, so only the text counts.
        let plain = text.starts_with('─') && text.trim_start_matches('─').is_empty();
        col == f.cols && (plain || upper && labeled(&text))
    };
    (1..f.lines.len().saturating_sub(1)).rev().find(|&y| {
        let line = &f.lines[y];
        line.first().is_some_and(|r| r.0 == 0 && r.1 == "❯")
            && line.get(1).is_some_and(|r| r.0 == 1 && r.1 == "\u{a0}")
            && divider(y - 1, true)
            && divider(y + 1, false)
            && f.wraps.binary_search(&y).is_err()
    })
}

// The input of Antigravity stands between two unbroken rules. A draft of several
// lines goes on below the arrow with an indent. Returns the rows of the arrow
// and of the lower rule.
fn agy_input(f: &Frame) -> Option<(usize, usize)> {
    let rule = |row: usize| {
        let line = &f.lines[row];
        let ends = line.last().map(|run| run.0 + run.5);
        ends == Some(f.cols) && line.iter().all(|run| run.1.chars().all(|c| c == '─'))
    };
    // A blank row belongs to the conversation above, which has rules too.
    let indented = |row: usize| {
        let mut runs = f.lines[row].iter();
        runs.find(|run| !run.1.trim().is_empty())
            .is_some_and(|run| run.0 + run.1.len() - run.1.trim_start().len() >= 2)
    };
    let mut below = None;
    for row in (1..f.lines.len()).rev() {
        let first = f.lines[row].first();
        if rule(row) {
            below = Some(row);
        } else if let Some(end) = below
            && first.is_some_and(|run| run.0 == 0 && (run.1 == ">" || run.1.starts_with("> ")))
        {
            return rule(row - 1).then_some((row, end));
        } else if !indented(row) {
            below = None;
        }
    }
    None
}

/// The text of a row with every character in its column.
pub(crate) fn run_text(runs: &[crate::wire::Run]) -> String {
    let mut text = String::new();
    let mut col = 0;
    for run in runs {
        text.extend(std::iter::repeat_n(' ', run.0.saturating_sub(col)));
        text.push_str(&run.1);
        col = run.0 + run.5;
    }
    text
}

/// Whether the first row of a prompt can be the start of this message.
fn shows(row: &str, message: &str) -> bool {
    let first = message.trim_start().lines().next().unwrap_or_default();
    !row.is_empty()
        && (row == first.trim_end() || row.chars().count() >= 8 && first.starts_with(row))
}

/// The text of each row, without its place.
fn rows(f: &Frame) -> impl DoubleEndedIterator<Item = String> {
    f.lines.iter().map(|line| {
        let text: String = line.iter().map(|run| run.1.as_str()).collect();
        text.trim().to_owned()
    })
}

/// Why Codex takes no message, if a view of its own says so. This only names
/// the reason. Without the cursor nothing is sent anyway.
fn codex_waits(f: &Frame) -> Option<&'static str> {
    if f.cursor.is_some() || f.offset != 0 || f.exit.is_some() {
        return None;
    }
    // Chat asks this whenever it paints, so look at the screen once.
    let mut shown = [false; 4];
    for row in rows(f) {
        for (shown, text) in shown.iter_mut().zip([
            "Resume paused goal?",
            "Leave paused",
            "This conversation is open in another app",
            "r retry",
        ]) {
            *shown |= row.contains(text);
        }
    }
    let [goal, leave, open, retry] = shown;
    if goal && leave {
        Some("Codex asks whether to resume the paused goal. Answer in Terminal.")
    } else if open && retry {
        Some("This conversation is open in another app. Close it there, then press R in Terminal.")
    } else {
        None
    }
}

/// Antigravity shows these instead of its prompt. The name stands above a rule.
fn agy_waits(f: &Frame) -> Option<&'static str> {
    let mut rule = false;
    let title = rows(f).rev().find(|row| {
        let below = std::mem::replace(&mut rule, !row.is_empty() && row.chars().all(|c| c == '─'));
        below && !row.is_empty()
    });
    match title?.as_str() {
        "Quota limit reached" => Some("Antigravity has reached its quota. Continue in Terminal."),
        "Out of AI credits" => Some("Antigravity is out of AI credits. Continue in Terminal."),
        _ => None,
    }
}

// Antigravity paints a hint in the color of its rules, and typed text in the
// normal one. Only an idle, empty prompt has the line for shortcuts below it.
fn agy_blocker(f: &Frame) -> Option<Blocker> {
    let input = if f.exit.is_none() && f.offset == 0 && f.mode("bracketed") {
        agy_input(f)
    } else {
        None
    };
    let Some((row, end)) = input else {
        let live = f.exit.is_none() && f.offset == 0;
        let reason = live.then(|| agy_waits(f)).flatten();
        return Some(Blocker::Paused(reason.unwrap_or(CHECK_PROMPT)));
    };
    let line = &f.lines[row];
    let muted = f.lines[end][0].2;
    let hint = line[1..]
        .iter()
        .all(|run| run.1.trim().is_empty() || run.2 == muted);
    if end != row + 1 || line[0].1.trim_end() != ">" || !hint || muted == line[0].2 {
        return Some(Blocker::Paused(CLEAR_DRAFT));
    }
    let idle = f.lines[end + 1..].iter().any(|line| {
        let first = line.first();
        first.is_some_and(|run| run.0 == 0 && run.1.starts_with("? for shortcuts"))
    });
    let ready = idle && f.cursor == Some((2, row));
    (!ready).then_some(Blocker::Paused(CHECK_PROMPT))
}

/// The messages that wait for the end of the turn in Antigravity, as far as it
/// shows them. They stand right above the prompt, and the line below it names
/// the key to edit them. None of them counts if the screen looks different.
pub(crate) fn agy_queue(f: &Frame) -> Vec<String> {
    let queue = || {
        if f.exit.is_some() || f.offset != 0 {
            return None;
        }
        let (row, end) = agy_input(f)?;
        let mut below = f.lines[end + 1..].iter().map(|line| run_text(line));
        below.find(|text| {
            text.trim_start()
                .starts_with("Press up to edit queued messages")
        })?;
        // The upper rule of the prompt stands between them.
        let above = f.lines[..row - 1].iter().rev().map(|line| run_text(line));
        let mut items = above
            .map_while(|text| {
                text.strip_prefix("▸ ")
                    .map(|text| text.trim_end().to_owned())
            })
            .map(|text| {
                let (text, key) = text
                    .strip_suffix(" to send immediately)")?
                    .rsplit_once(" (")?;
                (!key.contains(' ')).then(|| text.to_owned())
            })
            .collect::<Option<Vec<_>>>()?;
        items.reverse();
        Some(items)
    };
    queue().unwrap_or_default()
}

/// Whether only the welcome of Antigravity stands above its prompt. Messages,
/// their rules and notes about a conversation start in the first column.
fn agy_welcome(f: &Frame) -> bool {
    let Some((row, _)) = agy_input(f) else {
        return false;
    };
    let above = &f.lines[..row - 1];
    let title = |line: &std::sync::Arc<[crate::wire::Run]>| {
        line.iter().any(|run| run.1.contains("Antigravity CLI"))
    };
    let Some(top) = above.iter().rposition(title) else {
        return false;
    };
    above[top..].iter().all(|line| {
        let first = line.first();
        first.is_none_or(|run| run.0 > 0 || run.1.is_empty() || run.1.starts_with(' '))
    })
}

/// What Antigravity does now, from its own report. A plan to review counts as
/// a request there, but the prompt takes the answer. The prompt also stays
/// while a subagent waits for an approval, which needs other keys.
pub(crate) fn agy_phase(f: &Frame) -> Phase {
    use crate::overview::State;
    let Some(report) = &f.terminal.report else {
        return Phase::Unknown;
    };
    // The title of the conversation can stand before the message.
    let reviews_plan = |label: &str| label.rsplit(" · ").next() == Some("Approve plan");
    match report.state {
        State::Working => Phase::Working,
        State::Failed => Phase::Failed,
        State::Ready if agy_welcome(f) => Phase::New,
        State::Ready | State::Completed => Phase::Free,
        State::Approval if reviews_plan(&report.label) && agy_input(f).is_some() => Phase::Free,
        State::Approval => Phase::Asks(Dialog::Approval),
        State::Blocked => Phase::Asks(Dialog::Question),
        _ => Phase::Unknown,
    }
}

// A shared app-server can own many Codex threads. Without a verified
// thread ID show only this PTY's visible output, never a neighbor's log.
pub(super) fn viewport(f: &Frame, h: Harness) -> String {
    let end = prompt_row(f, h).map_or(f.lines.len(), |i| i.saturating_sub(1));
    let mut text = String::new();
    for row in &f.lines[..end] {
        text.push_str(run_text(row).trim_end_matches(' '));
        text.push('\n');
    }
    text.trim().to_owned()
}

/// The first row of the input of Codex. The cursor can be in a later one.
fn codex_input_start(f: &Frame) -> Option<usize> {
    let (_, cursor) = f.cursor?;
    if f.exit.is_some()
        || f.offset != 0
        || !f.mode("alt")
        || !f.mode("bracketed")
        || cursor >= f.lines.len()
    {
        return None;
    }
    let starts = |&row: &usize| f.lines[row].first().is_some_and(|r| r.1.starts_with('›'));
    let row = (0..=cursor).rev().find(starts)?;
    let arrow = &f.lines[row][0];
    let ours = row > 0
        && arrow.0 == 0
        && arrow.1 == "›"
        && arrow.4 & 1 != 0
        && f.wraps.binary_search(&(row - 1)).is_err()
        && codex_margin(f, row - 1, arrow)
        // Between an older message and the input are rows of another color.
        && f.lines[row..=cursor]
            .iter()
            .all(|line| line.iter().all(|r| r.3 == arrow.3));
    ours.then_some(row)
}

/// Whether this is the blank row above or below the input with this arrow.
fn codex_margin(f: &Frame, row: usize, arrow: &crate::wire::Run) -> bool {
    let line = &f.lines[row];
    // With NO_COLOR a whole row of unstyled spaces is trimmed.
    line.is_empty() && arrow.3 == 0x10151e
        || line.first().is_some_and(|r| r.0 == 0)
            && line.last().is_some_and(|r| r.0 + r.5 == f.cols)
            && line
                .iter()
                .all(|r| r.3 == arrow.3 && r.1.trim_matches(' ').is_empty())
}

/// The input of Codex, if it is a single row.
fn codex_input_row(f: &Frame) -> Option<usize> {
    let row = codex_input_start(f)?;
    let single = f.cursor.is_some_and(|(_, y)| y == row)
        && row + 1 < f.lines.len()
        && (row..=row + 1).all(|i| f.wraps.binary_search(&i).is_err())
        && codex_margin(f, row + 1, &f.lines[row][0]);
    single.then_some(row)
}

// Codex paints its placeholder with SGR 2. The same text typed by the
// user with Home pressed is otherwise indistinguishable.
fn codex_prompt(f: &Frame) -> bool {
    if !matches!(f.cursor, Some((2, _))) {
        return false;
    }
    let Some(row) = codex_input_row(f) else {
        return false;
    };
    let [arrow, space, hint, rest @ ..] = &*f.lines[row] else {
        return false;
    };
    space.0 == 1
        && space.1 == " "
        && hint.0 == 2
        && hint.4 & 16 != 0
        && hint.3 == arrow.3
        && !hint.1.trim().is_empty()
        && rest
            .iter()
            .all(|r| r.3 == arrow.3 && r.1.trim_matches(' ').is_empty())
}

// The home screen of OpenCode shows a hint with an example while its prompt is
// empty. Its color, and so the start of its run, tells it from typed text.
// OpenCode ignores Enter until the line below names a model.
fn opencode_prompt(f: &Frame) -> bool {
    let Some((x, y)) = f.cursor else {
        return false;
    };
    let line = f.lines.get(y).map_or(&[][..], |line| line);
    let Some(at) = line.iter().position(|run| run.0 == x) else {
        return false;
    };
    let mut before = line[..at].iter().filter(|run| !run.1.trim().is_empty());
    let model = f.lines.get(y + 2).map_or(&[][..], |line| line);
    let model: String = model.iter().map(|run| &*run.1).collect();
    f.exit.is_none()
        && f.offset == 0
        && f.mode("bracketed")
        && model.contains('·')
        && !model.contains("No provider selected")
        && line[at].1.starts_with("Ask anything")
        && before.next().is_some_and(|run| run.1.trim() == "┃")
        && before.next().is_none()
}

/// The agent that the TUI of OpenCode has selected, from the line below its
/// prompt, such as `┃  Plan · Model Provider`. It tells others only when the user
/// sends there. A dialog can hide the line, and a narrow pane the agent or the
/// model.
fn opencode_agent(f: &Frame) -> Option<String> {
    let row = |i: usize| run_text(&f.lines[i]);
    let edge = (1..f.lines.len()).rfind(|i| row(*i).trim_start().starts_with("╹▀"))?;
    let line = row(edge - 1);
    let (agent, model) = line.trim().strip_prefix('┃')?.split_once(" ·")?;
    let agent = agent.trim();
    let whole = model.is_empty() || model.starts_with(' ');
    (whole && !agent.is_empty()).then(|| agent.to_owned())
}

// Only copy visible, single-line text up to an end caret. A terminal row
// cannot recover hidden paste buffers, attachments or an application's model.
fn original_draft(f: &Frame, h: Harness) -> Option<String> {
    if !f.mode("bracketed") {
        return None;
    }
    let row = match h {
        Harness::Claude => prompt_row(f, h)?,
        Harness::Codex => codex_input_row(f)?,
        Harness::OpenCode => return None,
        // Nobody tested a key that clears its draft.
        Harness::Agy => return None,
    };
    let line = &f.lines[row];
    let (end, runs) = match f.cursor {
        Some((x, y)) if y == row => (x, &line[1..]),
        None if h == Harness::Claude => {
            let (caret, body) = line[1..].split_last()?;
            if !inverse_caret(&line[0], caret) {
                return None;
            }
            (caret.0, body)
        }
        _ => return None,
    };
    if end <= 2 || end >= f.cols {
        return None;
    }
    let mut col = 1;
    let mut text = String::new();
    for run in runs {
        if run.0 != col || run.4 != 0 || run.3 != line[0].3 {
            return None;
        }
        // Codex can coalesce the leading space, text and right padding.
        // Only ASCII can be sliced by cell count.
        if col >= end {
            if !run.1.trim_matches(' ').is_empty() {
                return None;
            }
        } else if col + run.5 > end {
            if !run.1.is_ascii() || run.1.len() != run.5 {
                return None;
            }
            let (part, padding) = run.1.split_at(end - col);
            if !padding.trim_matches(' ').is_empty() {
                return None;
            }
            text.push_str(part);
        } else {
            text.push_str(&run.1);
        }
        col += run.5;
    }
    let body = text.strip_prefix(if h == Harness::Claude { '\u{a0}' } else { ' ' })?;
    if col < end
        || body.trim().is_empty()
        || body.starts_with("[Pasted ")
        || body.starts_with("[Image ")
        || chat_view::check_paste(body, false).is_err()
    {
        return None;
    }
    Some(body.to_owned())
}

fn claude_cursor_colors(arrow: &crate::wire::Run, run: &crate::wire::Run) -> bool {
    // While thinking, Claude dims the prompt arrow but continues to invert
    // the terminal's default foreground on the software cursor.
    run.2 == arrow.3 && (run.3 == arrow.2 || run.3 == 0xd9e2ef)
}

fn inverse_caret(arrow: &crate::wire::Run, run: &crate::wire::Run) -> bool {
    run.1 == " " && claude_cursor_colors(arrow, run)
}

// A live, empty Claude input may contain a dim suggestion. With a software
// cursor the first grapheme is inverted and only the remaining cells are dim.
// A lone inverted letter could be a real draft with Home pressed.
fn claude_prompt(f: &Frame) -> Option<String> {
    use unicode_segmentation::UnicodeSegmentation;
    if !f.mode("bracketed") {
        return None;
    }
    let y = prompt_row(f, Harness::Claude)?;
    let line = &f.lines[y];
    let arrow = &line[0];
    let body = &line[2..];
    let mut col = 2;
    let mut text = String::new();
    let tail = match (f.cursor, body) {
        (Some((2, row)), _) if row == y => body,
        (None, [caret]) if caret.0 == 2 && inverse_caret(arrow, caret) => return Some(text),
        (None, [first, rest @ ..])
            if !rest.is_empty()
                && first.0 == 2
                && claude_cursor_colors(arrow, first)
                && first.4 == 0
                && first.1.graphemes(true).count() == 1
                && !first.1.trim().is_empty() =>
        {
            col += first.5;
            text.push_str(&first.1);
            rest
        }
        // Without the keyboard, in a hidden tab or behind another window,
        // Claude draws no cursor. A selected entry in its footer, which would
        // take the keys instead, stays inverted.
        (None, _)
            if f.mode("focus")
                && !(f.lines[y + 2..].iter())
                    .any(|line| line.iter().any(|run| run.2 == arrow.3)) =>
        {
            body
        }
        _ => return None,
    };
    for run in tail {
        if run.0 != col || run.4 != 16 || run.3 != arrow.3 {
            return None;
        }
        text.push_str(&run.1);
        col += run.5;
    }
    if !text.is_empty() && (text.trim().is_empty() || chat_view::check_paste(&text, false).is_err())
    {
        return None;
    }
    Some(text)
}

impl Profile {
    pub(crate) fn suggestion(&self, frame: &Frame) -> Option<String> {
        if !matches!(self.detector, Detector::Native(Harness::Claude)) {
            return None;
        }
        let text = claude_prompt(frame)?;
        // Claude shows this after an error. It is no text to send.
        if text == "Send a message to try again" {
            return None;
        }
        let text = text
            .strip_prefix("Try \"")
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(&text);
        (!text.trim().is_empty() && !text.ends_with('…')).then(|| text.to_owned())
    }
}

pub(crate) fn status_lines(f: &Frame, h: Harness) -> impl Iterator<Item = &[crate::wire::Run]> {
    let start = prompt_row(f, h).map_or(f.lines.len(), |y| {
        y + if h == Harness::Codex { 1 } else { 2 }
    });
    f.lines[start..]
        .iter()
        .take(5)
        .map(|row| row.as_ref())
        .filter(|row| row.iter().any(|r| !r.1.trim().is_empty()))
}

pub(crate) const CLAUDE_COMMANDS: &[(&str, &str)] = &[
    ("/model", "Switch models"),
    ("/help", "Show available commands"),
    ("/context", "Inspect context usage"),
    ("/compact", "Summarize the conversation"),
    ("/effort", "Set reasoning effort"),
    ("/status", "Check session status"),
    ("/memory", "Edit project memory"),
    ("/permissions", "Manage tool permissions"),
    ("/skills", "List available skills"),
    ("/config", "Settings"),
];

/// Claude Code's other commands. A complete one must not become a longer
/// custom command, such as `/review-all`, when the user presses Enter.
pub(crate) const CLAUDE_OTHERS: &str = "/add-dir /agents /branch /btw /bug /cd /clear \
    /code-review /copy /cost /debug /diff /doctor /exit /export /fast /feedback /fork /goal \
    /hooks /ide /init /insights /keybindings /login /logout /loop /mcp /mobile /plan /plugin \
    /recap /remote-control /rename /resume /review /rewind /run /sandbox /schedule \
    /security-review /ship /simplify /stats /statusline /stop /tasks /theme /tui /upgrade \
    /usage /verify /vim /voice /workflows";

pub(crate) fn slash_token(text: &str) -> bool {
    text.starts_with('/') && !text.contains(char::is_whitespace)
}

#[derive(Clone, Copy, PartialEq)]
enum Intent {
    Message,
    Command,
    Complete,
}

/// A message of the user on its way to the program.
struct Outgoing {
    text: String,
    intent: Intent,
    /// What the program showed when the user sent it.
    place: Place,
    /// Until then a write that was refused is tried again.
    until: Instant,
}

impl Outgoing {
    fn new(text: String, intent: Intent, place: Place) -> Self {
        Self {
            text,
            intent,
            place,
            until: Instant::now() + PATIENCE,
        }
    }
}

impl Profile {
    fn check_draft(&self, text: &str) -> Result<(), &'static str> {
        let trimmed = text.trim_start();
        if self.is_acp() {
            if trimmed.starts_with('!') || trimmed.split_whitespace().next() == Some("/model") {
                return Err("ACP Chat cannot run ! or /model here. Use the original CLI.");
            }
            return if text.trim().is_empty() || text.len() > chat_view::MAX_MESSAGE {
                Err("Enter a non-empty message up to 64 KiB.")
            } else {
                Ok(())
            };
        }
        if self.is_opencode() {
            let first = trimmed.split_whitespace().next().unwrap_or_default();
            // A path has more than one slash.
            if trimmed.starts_with('!') || first.rfind('/') == Some(0) {
                return Err("Use F6 to run commands in the original terminal.");
            }
            if text.len() > chat_view::MAX_MESSAGE {
                return Err("Enter a non-empty message up to 64 KiB.");
            }
            return chat_view::check_paste(text, true);
        }
        let multiline = matches!(self.detector, Detector::Native(_));
        let commands = matches!(
            self.detector,
            Detector::Native(Harness::Claude | Harness::Codex)
        );
        if trimmed.starts_with(['!', '/']) && (!commands || !text.starts_with(['!', '/'])) {
            return Err("Use F6 to run commands in the original terminal.");
        }
        // Codex folds a longer paste, which is a message then and no command.
        let codex = matches!(self.detector, Detector::Native(Harness::Codex));
        let length = text.chars().count() + usize::from(opens_list(text, Some(Harness::Codex)));
        if codex && text.starts_with(['!', '/']) && length > 1000 {
            return Err("Use F6 to run commands in the original terminal.");
        }
        if !multiline && text.contains('\n') {
            return Err("This adapter sends one line at a time. Use F6 for multiline input.");
        }
        chat_view::check_paste(text, multiline)
    }

    /// The text as Send passes it on, or why it cannot be sent.
    pub(crate) fn message(&self, text: &str) -> Result<String, &'static str> {
        let text = if self.is_acp() {
            text.to_owned()
        } else {
            chat_view::clean_paste(text)
        };
        self.check_draft(&text)?;
        Ok(text)
    }

    /// The same for a text that a button offers. The user did not write it, so it
    /// must not hold characters that nobody can see.
    pub(crate) fn offered(&self, text: &str) -> Result<String, &'static str> {
        let text = self.message(text)?;
        chat_view::check_paste(&text, true)?;
        Ok(text)
    }

    /// Whether the program runs this text instead of answering it.
    pub(crate) fn is_command(&self, text: &str) -> bool {
        // OpenCode runs no command from here. Its messages can start with a path.
        matches!(
            self.detector,
            Detector::Native(Harness::Claude | Harness::Codex)
        ) && text.starts_with(['!', '/'])
    }

    pub(crate) fn is_acp(&self) -> bool {
        matches!(self.detector, Detector::Acp(_))
    }

    /// The service of OpenCode takes a message for the conversation on screen.
    /// Only the first one is typed into the home screen.
    fn sends_directly(&self, state: &Conversation) -> bool {
        self.is_opencode() && state.session.is_some()
    }

    /// How to send this through our helper, if that takes messages. It compares
    /// the view or the turn itself, so nothing else that the agent reports in
    /// the meantime, such as its usage, holds a message back.
    fn helper_command(
        &self,
        state: &Conversation,
        text: &str,
        frame: &Frame,
    ) -> Option<acp::Command> {
        let text = text.to_owned();
        if self.sends_directly(state) {
            return Some(acp::Command::Send {
                view: state.view,
                text,
                agent: opencode_agent(frame),
            });
        }
        self.is_acp().then_some(acp::Command::Prompt {
            after: state.prompts,
            text,
        })
    }

    /// The process that takes commands for this Chat. It is the terminal
    /// program itself, or for OpenCode the one that started it.
    pub(crate) fn helper(&self, target: &crate::Foreground) -> Option<u32> {
        if self.is_opencode() {
            (target.program == self.program)
                .then(|| crate::platform::process::parent(target.group))
                .flatten()
        } else {
            (self.is_acp() && target.acp_helper()).then_some(target.group)
        }
    }

    pub(crate) fn prompt_blocker(&self, frame: &Frame) -> Option<Blocker> {
        match &self.detector {
            Detector::Acp(_) => None,
            Detector::Native(h) => h.prompt_blocker(frame),
            Detector::Draft => Some(Blocker::Paused(
                "Copy the draft and use F6 to paste in Terminal.",
            )),
            Detector::Exact(prompt) => {
                if frame.exit.is_none()
                    && frame.offset == 0
                    && frame.mode("bracketed")
                    && !frame.reports_mouse()
                    && !frame.mode("alt")
                    && crate::feed::exact_prompt(prompt, frame)
                    && frame.cursor.is_some_and(|(_, row)| {
                        frame.lines[row + 1..].iter().all(|line| line.is_empty())
                    })
                {
                    None
                } else {
                    Some(Blocker::Paused("F6: check the empty prompt in Terminal."))
                }
            }
        }
    }

    pub fn same_surface(&self, a: &Frame, b: &Frame) -> bool {
        match self.detector {
            Detector::Native(h) => h.same_surface(a, b),
            _ => self.prompt_blocker(a) == self.prompt_blocker(b),
        }
    }

    pub fn footer<'a>(&self, f: &'a Frame) -> impl Iterator<Item = &'a [crate::wire::Run]> {
        let native = match self.detector {
            Detector::Native(h) => Some(h),
            _ => None,
        };
        native.into_iter().flat_map(move |h| status_lines(f, h))
    }
}

/// What the window knows about a message besides the log and the screen.
#[derive(Clone, Copy)]
pub(crate) struct Page {
    pub watching: bool,
    pub form: bool,
    pub checking: bool,
    /// The program of this Chat runs in the foreground.
    pub foreground: bool,
    /// The log was read to a point that a write can name.
    pub reviewed: bool,
    pub composer: bool,
}

pub(crate) struct Chat {
    pub harness: Profile,
    pub directory: Option<String>,
    pub open_when_ready: bool,
    pub state: Conversation,
    pub live: Option<Live>,
    pub review: Option<acp::Review>,
    /// The keyboard was moved to this request.
    pub keys: Option<chat_view::PermissionKeys>,
    pub question: Option<acp::Question>,
    pub tasks: crate::worker::tasks::Tasks,
    pub tasks_open: bool,
    pub details_open: bool,
    pub screen_advice: Option<(u64, Option<&'static str>)>,
    pub original: chat_view::OriginalPrompt,
    /// The dialog of the program on screen as a form.
    pub form: Option<Box<chat_view::FormView>>,
    pub lookup: chat_view::Lookup,
    /// The conversation that the form and the lookup belong to.
    pub asked_in: Option<SessionKey>,
    /// A form was just answered. The log does not say so yet.
    pub answered: Option<Task<()>>,
    pub retrying: bool,
    /// Claude Code says that it waits in a dialog that a hook may not report.
    pub other_dialog: bool,
    /// The name that the user gave the conversation in Claude Code.
    pub named: Option<String>,
    pub sending: bool,
    pub starting: Option<Task<()>>,
    /// A request was just logged. Its dialog may not be on screen yet.
    pub asking: Option<Task<()>>,
    /// The screen when the last request was reported. None for those in an old log.
    pub asked_at: Option<u64>,
    /// The user asked this agent to exit.
    pub exiting: bool,
    // Absolute prompt numbers survive journal rotation. User text stays in this tab.
    sent: VecDeque<Sent>,
    /// Codex does not show a message that it queued before. Its log can be late.
    leaving: Option<Task<()>>,
    pending: Option<Task<()>>,
    /// The write that `pending` waits for.
    write: Option<crate::wire::Claim>,
    /// Chat gave up a message that was being written. Its result only tells
    /// whether the text is still a draft.
    left: bool,
    /// Ends the wait for a report of the last message.
    overdue: Option<Task<()>>,
    /// What the program queued before the result of the write was known.
    early: Vec<String>,
    /// A key on its way to the original program, and whether it stops the turn.
    pressing: Option<(bool, Task<()>)>,
    /// The first Escape of two that stop the turn.
    pub escaped: Option<Instant>,
}
impl Chat {
    pub fn new(name: &str, directory: Option<String>) -> Option<Self> {
        let harness = if let Some(name) = crate::worker::profile::acp_name(name) {
            let custom = crate::agents::Kind::Acp.get(name);
            let title = custom
                .as_ref()
                .map(|a| a.name.as_str())
                .unwrap_or(match name {
                    "codex" => "Codex",
                    "claude" => "Claude Agent",
                    "opencode" => "OpenCode",
                    "dsh" => "DeepSeek Harness",
                    "agy" => "Antigravity",
                    "freehand" => "Freehand",
                    other => other,
                });
            Profile {
                title: crate::agents::acp_label(title),
                program: "gladterm-acp".into(),
                detector: Detector::Acp(name.into()),
            }
        } else if let Some(h) = Harness::find(name) {
            Profile::native(h)
        } else {
            // Metadata is loaded off the UI thread, once per ChatView activation.
            let name = std::path::Path::new(name)
                .file_name()?
                .to_str()?
                .strip_suffix(".chat.lua")?;
            Profile::custom(name.into(), String::new(), None)
        };
        Some(Self {
            harness,
            directory,
            open_when_ready: true,
            state: Conversation::default(),
            live: None,
            review: None,
            keys: None,
            question: None,
            tasks: Default::default(),
            tasks_open: false,
            details_open: false,
            screen_advice: None,
            original: Default::default(),
            form: None,
            lookup: Default::default(),
            asked_in: None,
            answered: None,
            retrying: false,
            other_dialog: false,
            named: None,
            sending: false,
            starting: None,
            asking: None,
            asked_at: None,
            exiting: false,
            sent: VecDeque::new(),
            leaving: None,
            pending: None,
            write: None,
            left: false,
            overdue: None,
            early: vec![],
            pressing: None,
            escaped: None,
        })
    }
    pub fn open(&mut self) -> Composer {
        self.open_when_ready = false;
        self.retrying = false;
        // A request may have expired while the feed was suspended.
        self.review = None;
        self.question = None;
        Composer {
            label: tr("Message").into(),
            placeholder: String::new(),
            rows: 2,
            monospace: false,
            side: false,
        }
    }

    /// The folder of the conversation, or else the one where its program started.
    pub fn folder(&self) -> Option<&str> {
        let moved = self.live.as_ref().and_then(|l| l.directory.as_deref());
        moved.or(self.directory.as_deref())
    }

    /// The log settles a request only when its whole tool batch ends, long after
    /// the answer. Claude replaces its prompt with the dialog, so an empty live
    /// prompt shows that nothing is waiting for the user. A screen from before the
    /// report shows nothing, as a busy Claude can paint its dialog late.
    pub fn permission_blocks(&self, frame: &Frame) -> bool {
        let answered = match self.harness.detector {
            Detector::Native(Harness::Claude) => {
                self.asking.is_none()
                    && self.asked_at != Some(frame.seq)
                    && Harness::Claude.accepts_prompt(frame)
            }
            // Its report comes with the screen.
            Detector::Native(Harness::Agy) => !matches!(agy_phase(frame), Phase::Asks(_)),
            _ => false,
        };
        self.state.permission && !answered
    }

    /// Claude Code waits in a dialog that is not in the log, such as one about a
    /// setting or for an MCP server. Its status can be late, so the dialog must
    /// still be in place of the prompt.
    pub fn other_dialog(&self, frame: &Frame) -> bool {
        self.other_dialog && !self.state.permission && self.harness.hides_prompt(frame)
    }

    /// A dialog of the program takes the place of its prompt.
    pub fn dialog_open(&self, frame: &Frame) -> bool {
        self.permission_blocks(frame) || self.other_dialog(frame)
    }

    /// A request or question is open, also before its form can be shown.
    pub fn asks(&self, frame: &Frame) -> bool {
        self.permission_blocks(frame) || self.form.is_some()
    }

    /// Why no message can be sent now. The write checks the screen and the log
    /// once more.
    pub fn blocker(&self, frame: &Frame, page: Page) -> Option<Blocker> {
        let acp = self.harness.is_acp();
        let reason = if frame.exit.is_some() {
            "Session ended. Open a new tab."
        } else if page.watching {
            "Read-only. Reattach with control to send messages."
        } else if self.retrying {
            crate::feed::RETRYING
        } else if self.question.is_some() && !page.form {
            "F6: answer this question in Terminal."
        } else if page.form {
            "Answer the question above first."
        } else if self.harness.has_helper() && self.state.permission {
            "Review the tool request above."
        } else if self.permission_blocks(frame) {
            if self.state.dialog == Some(Dialog::Other) {
                "Close the open dialog in Terminal first."
            } else {
                REVIEW
            }
        } else if self.harness.draft_only() {
            return self.harness.prompt_blocker(frame);
        } else if self.starting.is_some() {
            "Wait for Codex to finish starting, then press Send."
        } else if page.checking {
            "Checking the draft…"
        } else if self.sending && self.left_in_prompt(frame) {
            "The text is still in the original input. Check it in Terminal."
        } else if self.sending {
            "Waiting for submission. Check F6 before retrying."
        } else if self.live.as_ref().is_some_and(|live| live.readonly) {
            "Open the main conversation in Terminal to send a message."
        } else if acp && self.live.as_ref().is_some_and(|s| s.running) {
            "Wait for the reply or click Stop."
        } else if acp && !self.state.idle {
            "Connecting to ACP. Press F6 for the connection log."
        } else if !page.foreground {
            "F6: check the foreground app, then reload with F5."
        } else if !page.reviewed
            || (!self.state.idle
                && !matches!(
                    self.harness.detector,
                    Detector::Native(Harness::Claude | Harness::Codex | Harness::OpenCode)
                ))
        {
            "Waiting for the app. Check its status with F6."
        } else if !page.composer {
            OPEN_COMPOSER
        } else if self.harness.sends_directly(&self.state) {
            return None;
        } else {
            return self.harness.prompt_blocker(frame);
        };
        Some(Blocker::Paused(reason))
    }

    /// The message was written, but the original prompt still shows it. Another
    /// Enter could submit something else by now, so this is only a hint.
    fn left_in_prompt(&self, frame: &Frame) -> bool {
        let Detector::Native(harness) = self.harness.detector else {
            return false;
        };
        let (None, Some(sent)) = (&self.pending, self.sent.back()) else {
            return false;
        };
        // Empty, also with a suggestion.
        if harness.accepts_prompt(frame) {
            return false;
        }
        let Some(row) = prompt_row(frame, harness).and_then(|row| rows(frame).nth(row)) else {
            return false;
        };
        let shown = row.trim_start_matches(['❯', '›', '>']).trim();
        shows(shown, &sent.text) || shown.starts_with("[Pasted ")
    }

    /// The terminal gets or has a message that no report confirmed yet. That
    /// ends in time, at the latest after `REPORT`.
    pub fn unreported(&self) -> bool {
        self.sending && (self.write.is_some() || self.overdue.is_some())
    }

    /// The task belongs to the window that sent the message, so its page must
    /// stay there until the reply arrives.
    pub fn awaiting_reply(&self) -> bool {
        self.pending.is_some()
    }

    /// Returns whether the terminal has a message by now that nothing confirmed.
    pub fn leave_pty_chat(&mut self) -> bool {
        // A key that was not written yet is given up.
        self.pressing = None;
        // The user can edit there what Codex gave back.
        if matches!(self.harness.detector, Detector::Native(Harness::Codex))
            && matches!(self.state.status, "Interrupted" | "Failed")
            && !self.sending
        {
            self.sent.retain(|s| s.index < self.state.prompts);
        }
        // The first message to OpenCode was typed, also if it has a session by now.
        let direct = self.pending.is_some() && self.harness.sends_directly(&self.state);
        if !self.sending || self.harness.is_acp() || direct {
            return false;
        }
        if self.pending.is_some() {
            // Without a claim it was written, and `watch_prompt` looks for it.
            let written = self.write.is_none();
            self.withdraw();
            return written;
        }
        self.sending = false;
        // Terminal or a new controller may submit a different prompt at the
        // same ordinal.
        self.sent.pop_back().is_some()
    }

    /// Take back what the writer does not have yet. The text stays a draft.
    pub fn take_back(&mut self) {
        self.pressing = None;
        if self.write.take_if(|write| write.take()).is_some() {
            self.withdraw();
        }
    }

    /// Do not wait for a message that Chat gave up while it was being written.
    /// Returns whether there was one. Nobody knows what becomes of it.
    pub fn abandon(&mut self) -> bool {
        let left = std::mem::take(&mut self.left);
        if left {
            self.write = None;
            self.withdraw();
        }
        left
    }

    /// Give up the message on its way. If the writer has it already, the task
    /// that waits for the result stays and settles the draft.
    fn withdraw(&mut self) {
        if self.pending.is_some() && self.write.as_ref().is_some_and(|write| !write.take()) {
            self.left = true;
            return;
        }
        self.pending = None;
        self.write = None;
        self.sending = false;
    }

    /// Another conversation in the same terminal has its own numbers, or goes on
    /// with those of Codex. Nothing in it can confirm what was sent before, except
    /// the message that made it, and a message that waits there is not part of it.
    /// Returns whether a message was on its way.
    fn leaves(&mut self, next: &Conversation, direct: bool) -> bool {
        let first = self.state.session == Some(SessionKey::FIRST);
        // The first message of Codex names its conversation only after it was sent.
        let codex = self.codex() && self.state.session.is_some();
        (direct || codex) && !first && self.state.left(next.session) && {
            self.sent.clear();
            let sending = self.sending;
            self.withdraw();
            sending
        }
    }

    /// The text of the last message once the program has it in its queue. That
    /// can be reported before the result of the write, and only once.
    fn confirmed(&mut self, queued: &[String]) -> Option<String> {
        if !self.sending {
            return None;
        }
        if self.pending.is_some() {
            self.early.extend_from_slice(queued);
            return None;
        }
        let sent = self.sent.back()?;
        let found = queued.iter().any(|q| notice::same(q, &sent.text));
        self.sending = !found;
        found.then(|| sent.text.clone())
    }

    fn record_pty_write(
        &mut self,
        reply: Result<Result<crate::wire::Answer, String>, async_channel::RecvError>,
        index: usize,
        text: String,
    ) -> Result<(), String> {
        self.pending = None;
        // A lost reply leaves the draft in the editor. A later submission
        // on the reconnected terminal may belong to a different prompt.
        let result = reply.unwrap_or_else(|_| Err(UNCONFIRMED.into()));
        if let Err(reason) = result {
            self.sending = false;
            return Err(reason);
        }
        self.send_as(index, text);
        self.trim_sent();
        Ok(())
    }

    /// Not part of `remember`, because a helper can still refuse the message.
    fn trim_sent(&mut self) {
        if self.sent.len() > 32 {
            self.sent.pop_front();
        }
    }

    fn send_as(&mut self, index: usize, text: String) {
        // A replay can rewind the submission count. Never let a cached
        // earlier turn win a lookup for a re-used position.
        self.sent
            .truncate(self.sent.partition_point(|s| s.index < index));
        self.remember(index, text);
    }

    /// The command line can report its message after Chat sent the next one.
    fn remember(&mut self, index: usize, text: String) {
        let sent = Sent {
            index,
            shown: crate::worker::rich::prompt(&text),
            text,
            bookmark: None,
            withdrawn: false,
            listed: false,
            opens: false,
            notices: self.state.notices,
        };
        let at = self.sent.partition_point(|s| s.index < index);
        self.sent.insert(at, sent);
    }

    /// Only this tab knows the text of the prompts it sent.
    fn name_held(&self, held: &mut Held) {
        self.name_prompts(held);
        held.messages.retain(|m| !m.text.trim().is_empty());
        if let Detector::Acp(name) = &self.harness.detector {
            held.native = Agent::over_acp(name);
        }
    }

    pub(crate) fn name_prompts(&self, held: &mut Held) {
        held.agent.clone_from(&self.harness.title);
        held.detector = Some(self.harness.detector.clone());
        for message in &mut held.messages {
            if let Some(sent) = self
                .sent
                .iter()
                .find(|s| Some(s.index) == message.prompt && !s.withdrawn)
                // A reloaded transcript has the text and can number it anew.
                .filter(|_| message.text.is_empty())
            {
                message.text.clone_from(&sent.text);
            }
        }
    }

    /// All of a prompt that this tab sent. The view can show less of it.
    pub(crate) fn sent_text(&self, id: &str, shown: &str) -> Option<&str> {
        let sent = self.sent.iter();
        let mut same = sent.filter(|s| id == format!("user-{}", s.index));
        same.find(|s| crate::worker::prompt_text(&s.text) == shown)
            .map(|s| &*s.text)
    }

    /// Fill in what this tab sent. Everything below moves with its lines. Returns
    /// the numbers of the sections that went away, one after the other.
    fn populate(
        &self,
        doc: &mut Screen,
        lines: &mut Vec<Line>,
        edits: &mut HashMap<usize, String>,
    ) -> Vec<usize> {
        let mut gone = Vec::new();
        for i in 0..doc.sections.len() {
            let section = &doc.sections[i];
            let number = section.id.strip_prefix("user-").map(str::parse::<usize>);
            let Some(Ok(number)) = number else { continue };
            let Some(sent) = self.sent.iter().find(|s| s.index == number) else {
                continue;
            };
            let (start, before, count) = (section.start, section.count, sent.shown.len());
            let old = start..start + before;
            let blocks = &doc.blocks[old.clone()];
            let missing = matches!(blocks, [only] if crate::worker::is_placeholder(&only.text));
            let same = || {
                let text = crate::worker::prompt_text(&sent.text);
                blocks.iter().map(|b| &*b.text).eq(text.split('\n'))
            };
            if sent.withdrawn && (missing || same()) {
                doc.sections[i].title = not_sent();
            }
            // The number of a message can go to another one. Its own text wins.
            if !missing {
                continue;
            }
            let (blocks, looks) = sent.shown.iter().cloned().unzip::<_, _, Vec<_>, Vec<_>>();
            doc.blocks.splice(old.clone(), blocks);
            lines.splice(old, looks);
            doc.sections[i].count = count;
            for section in &mut doc.sections[i + 1..] {
                section.start = section.start + count - before;
            }
            let moved = |(at, id)| (if at > start { at + count - before } else { at }, id);
            *edits = edits.drain().map(moved).collect();
        }
        // Nobody knows what the user took back at once, and no program saw it.
        while let Some(i) = doc.sections.iter().position(|section| {
            section.title == not_sent()
                && crate::worker::is_placeholder(&doc.blocks[section.start].text)
        }) {
            gone.push(i);
            let start = doc.sections.remove(i).start;
            doc.blocks.remove(start);
            lines.remove(start);
            for section in &mut doc.sections[i..] {
                section.start -= 1;
            }
            let moved = |(at, id)| (if at > start { at - 1 } else { at }, id);
            *edits = edits.drain().map(moved).collect();
        }
        crate::worker::limit_links(doc, self.state.pages);
        gone
    }
}

impl Client {
    pub(crate) fn auto_chat(&self, frame: &Frame, cx: &App) -> bool {
        matches!(self.mode, Mode::Terminal)
            && self.active
            && !self.chat_off(cx)
            && self.chat.as_ref().is_some_and(|c| {
                c.open_when_ready
                    && frame.exit.is_none()
                    && match c.harness.detector {
                        // Its prompt looks the same with and without a draft.
                        Detector::Native(h) if h != Harness::OpenCode => {
                            h.prompt_blocker(frame).is_none()
                        }
                        _ => frame.mode("bracketed") && frame.offset == 0,
                    }
            })
            && !self.composing(cx)
            && !self.view.watching()
    }

    pub(crate) fn in_chat(&self) -> bool {
        self.chat.is_some() && matches!(self.mode, Mode::Chat(Projection::Events { .. }))
    }

    /// Find what a search of this conversation can read.
    pub(crate) fn transcript(
        &self,
        cx: &mut Context<Self>,
    ) -> Result<Task<Result<Transcript, &'static str>>, &'static str> {
        const LOADING: &str = "Wait for Chat to finish loading.";
        let Mode::Chat(Projection::Events { channel, .. }) = &self.mode else {
            return Err(LOADING);
        };
        let channel = channel.as_ref().ok_or(LOADING)?;
        let reply = channel.held()?;
        let saved = channel.saved.as_deref().cloned();
        let events = self.feed.as_ref().and_then(crate::feed::Source::local_path);
        let events = events.and_then(std::path::Path::parent).map(Into::into);
        let remote = self.route.host().is_some();
        Ok(cx.spawn(async move |this, cx| {
            let mut held = reply.recv().await.map_err(|_| BUSY)?;
            let _ = this.update(cx, |page, _| {
                if let Some(chat) = &page.chat {
                    chat.name_held(&mut held);
                }
            });
            let find = cx.background_spawn(async move {
                held.identify(saved, events);
                if remote {
                    held.native = None;
                }
                Transcript::find(held)
            });
            Ok(find.await)
        }))
    }

    pub(crate) fn live_activity(&self) -> Option<crate::overview::State> {
        if self.frame.exit.is_some() {
            return Some(crate::overview::State::Exited);
        }
        self.in_chat().then(|| {
            let chat = self.chat.as_ref().unwrap();
            if chat.other_dialog(&self.frame) {
                return crate::overview::State::Blocked;
            }
            chat.state.activity()
        })
    }

    pub(crate) fn receive_chat(
        &mut self,
        state: Conversation,
        (doc, lines, edits): (&mut Screen, &mut Vec<Line>, &mut HashMap<usize, String>),
        cx: &mut Context<Self>,
    ) {
        let direct = self.direct_group().is_some();
        let chat = self.chat.as_mut().unwrap();
        // On startup Codex can show a valid prompt while still redrawing
        // its welcome screen. Wait for one quiet interval before showing
        // Send as ready. This task never queues or retries an input.
        if matches!(chat.harness.detector, Detector::Native(Harness::Codex))
            && !chat.state.idle
            && state.idle
            && state.prompts == 0
        {
            let mut seq = self.frame.seq;
            chat.starting = Some(cx.spawn(async move |this, cx| {
                loop {
                    async_io::Timer::after(Duration::from_millis(180)).await;
                    let waiting = this.update(cx, |this, cx| {
                        if this.in_chat() && this.frame.seq != seq {
                            seq = this.frame.seq;
                            return true;
                        }
                        this.chat.as_mut().unwrap().starting = None;
                        cx.notify();
                        false
                    });
                    if !matches!(waiting, Ok(true)) {
                        break;
                    }
                }
            }));
        } else if !state.idle || state.prompts > 0 {
            chat.starting = None;
        }
        let moved = chat.leaves(&state, direct);
        if state.prompts < chat.state.prompts {
            // A reloaded stream lost part of its tail. Do not assign an old
            // message to the next terminal submission or clear an unsent draft.
            chat.sent.retain(|s| s.index < state.prompts);
            if chat.sending {
                chat.withdraw();
            }
        }
        if state.asked {
            chat.forget_records();
            chat.asking = Some(cx.spawn(async move |this, cx| {
                async_io::Timer::after(Duration::from_secs(1)).await;
                let _ = this.update(cx, |this, cx| {
                    this.chat.as_mut().unwrap().asking = None;
                    cx.notify();
                });
            }));
        }
        // Codex puts what waited back into its own prompt, or sends it as one.
        // A single message keeps its text, unless `settle` misses it soon.
        if matches!(chat.harness.detector, Detector::Native(Harness::Codex))
            && matches!(state.status, "Interrupted" | "Failed")
            && !chat.sending
            && chat
                .sent
                .iter()
                .filter(|s| s.index >= state.prompts)
                .count()
                > 1
        {
            chat.sent.retain(|s| s.index < state.prompts);
        }
        chat.state = state;
        if chat.harness.is_opencode() {
            let queue = chat.live.as_ref().map(|live| live.queue.clone());
            self.conversation
                .set_queue(queue.unwrap_or_default(), false);
        } else if self.direct_group().is_none() {
            // Direct transcripts already contain the user's text. On reload,
            // a different slice of history can reuse the same prompt numbers.
            for section in self.chat.as_ref().unwrap().populate(doc, lines, edits) {
                self.conversation.lose(section);
            }
        }
        if moved {
            self.status(CONVERSATION_CHANGED, cx);
        }
        self.finish_send(cx);
        self.sync_codex_queue(cx);
    }

    // Direct Claude writes the user record only when it processes the queue.
    // An exact live enqueue already confirms delivery, but does not reserve
    // a prompt number because the user can still edit the queued text. A managed
    // session also logs the submission, which places it in the transcript.
    pub(super) fn confirm_queued(&mut self, queued: &[String], cx: &mut Context<Self>) {
        let direct = self.direct_group().is_some();
        if let Some(chat) = &mut self.chat
            && let Some(text) = chat.confirmed(queued)
        {
            if direct {
                chat.sent.pop_back();
            }
            self.message_sent(&text, cx);
        }
    }

    /// The program has this message, so it is no draft any more.
    fn message_sent(&mut self, text: &str, cx: &mut Context<Self>) {
        self.conversation.clear_sent_draft(text, cx);
        let notice = if self.is_acp_chat() {
            "Sent   ·   F6   Connection log"
        } else {
            "Sent   ·   F6   Original terminal"
        };
        self.status(notice, cx);
    }

    pub(super) fn note_name(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        if let Some(chat) = &mut self.chat
            && chat.named != name
        {
            chat.named = name;
            cx.notify();
        }
    }

    pub(super) fn receive_queue(&mut self, items: Vec<String>, cx: &mut Context<Self>) {
        // An exact entry in Claude's own queue confirms delivery.
        let managed = self.direct_group().is_none();
        if managed {
            self.confirm_queued(&items, cx);
        }
        let items = items.iter().map(|item| notice::written(item)).collect();
        self.conversation.set_queue(items, managed);
        cx.notify();
    }

    fn finish_send(&mut self, cx: &mut Context<Self>) {
        let chat = self.chat.as_mut().unwrap();
        if chat.missed_first_turn() {
            chat.sending = false;
            chat.sent.pop_back();
            return self.status(UNCONFIRMED, cx);
        }
        if chat.sending
            && chat.pending.is_none()
            && let Some(sent) = chat.sent.back()
            && chat.state.took(&sent.text, sent.index, sent.notices)
        {
            chat.sending = false;
            let text = sent.text.clone();
            // The next prompt gets the number that a notice did not use.
            if chat.state.prompts <= sent.index {
                chat.sent.pop_back();
            }
            self.message_sent(&text, cx);
        }
    }

    /// A program can take a message without a report, such as when a hook refuses
    /// it. The draft stays, and only the user decides whether to send it again.
    fn await_report(&mut self, cx: &mut Context<Self>) {
        let chat = self.chat.as_mut().unwrap();
        chat.overdue = chat.sending.then(|| {
            cx.spawn(async move |this, cx| {
                async_io::Timer::after(REPORT).await;
                let _ = this.update(cx, |this, cx| {
                    let chat = this.chat.as_mut().unwrap();
                    if chat.sending && chat.pending.is_none() {
                        chat.leave_pty_chat();
                        this.status(UNCONFIRMED, cx);
                    }
                });
            })
        });
    }

    pub(crate) fn enter_submits(&self, window: &Window, cx: &App) -> bool {
        self.in_chat()
            && self.chat.as_ref().is_some_and(|c| !c.harness.draft_only())
            && self.handoff.is_none()
            && self.ime_check.is_none()
            && self.conversation.editing(window, cx)
            && !self.composing(cx)
    }

    pub(crate) fn send_blocker(&self) -> Option<Blocker> {
        let (
            Some(chat),
            Mode::Chat(Projection::Events {
                target,
                review,
                checking,
                ..
            }),
        ) = (&self.chat, &self.mode)
        else {
            return Some(Blocker::Paused("Open Chat to send a message."));
        };
        let page = Page {
            watching: self.view.watching(),
            form: self.form_visible(),
            checking: checking.is_some(),
            foreground: target.as_ref().is_some_and(|t| {
                if chat.harness.is_acp() {
                    t.acp_helper()
                } else {
                    t.program == chat.harness.program
                }
            }),
            reviewed: review.is_some(),
            composer: self.event_draft() == Some(true),
        };
        chat.blocker(&self.frame, page)
    }

    pub(crate) fn send_message(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.send_chat(false, window, cx);
    }

    pub(crate) fn send_slash_completion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.send_chat(true, window, cx);
    }

    fn send_chat(&mut self, complete: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.active || self.handoff.is_some() || !window.is_window_active() {
            return;
        }
        let draft = match self.conversation.editable_text(cx) {
            Ok(s) if s.trim().is_empty() => return self.status("Write a message first.", cx),
            Ok(s) => s.to_owned(),
            Err(e) => return self.status(e, cx),
        };
        if let Some(reason) = self.send_blocker() {
            return self.status(reason.message(), cx);
        }
        let chat = self.chat.as_ref().unwrap();
        let mut place = chat.state.place();
        let harness = &chat.harness;
        // ACP carries any text. A terminal prompt only accepts printable text.
        let text = if harness.is_acp() {
            draft.clone()
        } else {
            chat_view::clean_paste(&draft)
        };
        if let Err(e) = harness.check_draft(&text) {
            return self.status(e, cx);
        }
        if text != draft && !self.conversation.transformed(&draft, text.clone(), cx) {
            return self.status(PROMPT_CHANGED, cx);
        }
        // OpenCode runs no command from here.
        let native = matches!(harness.detector, Detector::Native(_)) && !harness.is_opencode();
        let intent = if complete {
            if !native || !slash_token(&text) {
                return;
            }
            Intent::Complete
        } else if harness.is_command(&text) {
            Intent::Command
        } else {
            Intent::Message
        };
        // Someone who sends wants to see the message and its reply.
        if intent == Intent::Message {
            self.conversation.sent();
            cx.notify();
        }
        // Without a hook the write itself looks for the thread.
        let hooked = matches!(&self.mode, Mode::Chat(Projection::Events {
            channel: Some(channel), ..
        }) if channel.hooked);
        let thread = hooked.then(|| self.codex_thread(cx)).flatten();
        if let Mode::Chat(Projection::Events {
            channel: Some(channel),
            checking,
            review: Some(_),
            ..
        }) = &mut self.mode
            && channel.hooked
        {
            let rx = match channel.check(text.clone()) {
                Ok(rx) => rx,
                Err(e) => return self.status(e, cx),
            };
            *checking = Some(cx.spawn_in(window, async move |this, cx| {
                if let Some(thread) = thread {
                    place.thread = thread.await;
                }
                let result = rx.recv().await;
                let _ = this.update_in(cx, |this, w, cx| {
                    let Mode::Chat(Projection::Events { checking, .. }) = &mut this.mode else {
                        return;
                    };
                    *checking = None;
                    cx.notify();
                    if this.chat.as_ref().unwrap().state.moved(place) {
                        return this.status(CONVERSATION_CHANGED, cx);
                    }
                    // What the agent reported meanwhile is no reason to refuse.
                    // Every way to send checks the prompt, turn or view again.
                    if this.send_blocker().is_some()
                        || !this.active
                        || !w.is_window_active()
                        || this.handoff.is_some()
                        || this.conversation.editable_text(cx) != Ok(&text)
                    {
                        return this.status(PROMPT_CHANGED, cx);
                    }
                    match result {
                        Err(_) => {
                            this.status("Hook stopped. Reload Chat with F5. Nothing sent.", cx)
                        }
                        Ok(Err(reason)) => this.status(msg("Not sent   ·   {}", &[&reason]), cx),
                        Ok(Ok(new)) if new != text => {
                            if native && new.starts_with(['!', '/']) && new.as_bytes().first() != text.as_bytes().first() {
                                return this.status("A hook changed the command prefix. Nothing sent. Type the command yourself.", cx);
                            }
                            if let Err(e) = this.chat.as_ref().unwrap().harness.check_draft(&new) {
                                return this
                                    .status(msg("Hook result not sent   ·   {}", &[&tr(e)]), cx);
                            }
                            if this.conversation.transformed(&text, new, cx) {
                                this.status(
                                    "Hook edited your draft. Review it and press Send again.",
                                    cx,
                                );
                            }
                        }
                        Ok(Ok(_)) => this.write_message(Outgoing::new(text, intent, place), w, cx),
                    }
                });
            }));
            return self.status("Checking message…", cx);
        }
        self.write_message(Outgoing::new(text, intent, place), window, cx);
    }

    /// The harness of a terminal program that can take a key now.
    pub(crate) fn takes_key(&self) -> Option<Harness> {
        let chat = self.chat.as_ref()?;
        let Detector::Native(harness) = chat.harness.detector else {
            return None;
        };
        let Mode::Chat(Projection::Events {
            target: Some(target),
            ..
        }) = &self.mode
        else {
            return None;
        };
        (matches!(harness, Harness::Claude | Harness::Codex | Harness::Agy)
            && target.program == chat.harness.program
            && !chat.retrying
            && self.active
            && self.handoff.is_none()
            && !self.view.watching()
            && self.frame.exit.is_none()
            && !self.form_visible()
            && !chat.permission_blocks(&self.frame))
        .then_some(harness)
    }

    /// Whether the turn of a terminal program can be stopped from here.
    pub(crate) fn can_stop(&self) -> bool {
        self.live_activity() == Some(crate::overview::State::Working) && self.takes_key().is_some()
    }

    /// The view of OpenCode whose turn can be stopped from here. Its service
    /// takes the command, so the screen does not matter.
    pub(crate) fn service_turn(&self) -> Option<usize> {
        let chat = self.chat.as_ref()?;
        let live = chat.live.as_ref()?;
        (chat.harness.is_opencode()
            && live.running
            && !live.cancelling
            && !live.readonly
            && !self.view.watching()
            && self.frame.exit.is_none()
            && !self.form_visible()
            && !chat.permission_blocks(&self.frame))
        .then_some(chat.state.view)
    }

    /// Escape in the composer. The second of two stops the turn. One alone also
    /// closes lists, and is easily pressed by mistake.
    pub(crate) fn escape_twice(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let chat = self.chat.as_mut().unwrap();
        let first = chat.escaped.take();
        if first.is_some_and(|at| at.elapsed() < TWICE) {
            if self.notice == PRESS_AGAIN {
                self.notice.clear();
                cx.notify();
            }
            match self.service_turn() {
                Some(view) => self.acp_command(acp::Command::Stop { view }, window, cx),
                None => self.press_key(true, window, cx),
            }
            return true;
        }
        chat.escaped = Some(Instant::now());
        self.press_again(cx);
        false
    }

    fn press_again(&mut self, cx: &mut Context<Self>) {
        self.status(PRESS_AGAIN, cx);
        cx.spawn(async |this, cx| {
            async_io::Timer::after(TWICE).await;
            let _ = this.update(cx, |this, cx| {
                // A later Escape shows it again and has its own time.
                let chat = this.chat.as_ref();
                let newer = chat.and_then(|chat| chat.escaped);
                if this.notice == PRESS_AGAIN && newer.is_none_or(|at| at.elapsed() >= TWICE) {
                    this.notice.clear();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Press Shift+Tab, or Escape to stop the turn, in the original program. As
    /// with a message, the write samples the screen first and can be refused.
    pub(crate) fn press_key(&mut self, stop: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(chat) = &self.chat else { return };
        // Stop does not wait for a Shift+Tab that could not be written yet.
        if chat.pressing.as_ref().is_none_or(|(busy, _)| stop && !busy) {
            let seen = chat.state;
            self.write_key(stop, seen, Instant::now() + PATIENCE, window, cx);
        }
    }

    fn write_key(
        &mut self,
        stop: bool,
        seen: Conversation,
        until: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(harness) = self.takes_key() else {
            // A request that opens right now refuses to stop.
            let chat = self.chat.as_ref();
            if stop
                && !self.form_visible()
                && chat.is_some_and(|chat| chat.permission_blocks(&self.frame))
            {
                self.status(REVIEW, cx);
            }
            return;
        };
        let Mode::Chat(Projection::Events {
            target: Some(target),
            review,
            ..
        }) = &self.mode
        else {
            return;
        };
        if !window.is_window_active()
            || self.chat.as_ref().unwrap().state.left(seen.session)
            || stop && !self.can_stop()
        {
            return;
        }
        if stop && self.chat.as_ref().unwrap().state.turn() != seen.turn() {
            return self.press_again(cx);
        }
        // Escape rejects a request that opens right now. Shift+Tab could approve
        // it, so nothing may have been logged since.
        let (data, review) = if stop {
            (self.frame.escape(), Review::Viewport(self.frame.seq))
        } else if let Some(review) = review {
            (self.frame.back_tab(), review.clone())
        } else {
            return self.status("Waiting for the app. Check its status with F6.", cx);
        };
        let target = target.clone();
        let named = self.chat.as_ref().and_then(|chat| chat.state.named());
        let (frame, local) = (&self.frame, self.local());
        let write = self
            .writer(cx)
            .and_then(|view| view.prompt(data, target, harness, frame, review, true, local, named));
        let rx = match write {
            Ok(rx) => rx,
            Err(e) => return self.status(e, cx),
        };
        let task = cx.spawn_in(window, async move |this, cx| {
            let received = rx.recv().await;
            let pause = match &received {
                // Another Escape would clear a draft or open the list of turns.
                Ok(Ok(_)) if stop => 2000,
                Ok(Ok(_)) => 0,
                _ => 60,
            };
            async_io::Timer::after(Duration::from_millis(pause)).await;
            let _ = this.update_in(cx, |this, w, cx| {
                this.chat.as_mut().unwrap().pressing = None;
                match received {
                    Ok(Ok(_)) => {}
                    Ok(Err(reason)) => match refused_before_writing(&reason) {
                        Some(_) if Instant::now() < until => {
                            this.write_key(stop, seen, until, w, cx)
                        }
                        Some(reason) => this.status(reason, cx),
                        None => this.status(reason, cx),
                    },
                    Err(_) => this.status(UNCONFIRMED, cx),
                }
            });
        });
        self.chat.as_mut().unwrap().pressing = Some((stop, task));
    }

    // A busy program repaints between the check and the write. The service then
    // refuses the write before any byte is sent, so checking everything again
    // cannot send a message twice.
    fn send_again(&mut self, message: Outgoing, window: &mut Window, cx: &mut Context<Self>) {
        let pause = async_io::Timer::after(Duration::from_millis(60));
        self.send_after(pause, message, window, cx, |this, message, _, w, cx| {
            this.write_message(message, w, cx)
        });
    }

    /// Continue with a message once this is done, unless anything that the user
    /// saw changed until then.
    fn send_after<T: 'static>(
        &mut self,
        wait: impl Future<Output = T> + 'static,
        message: Outgoing,
        window: &mut Window,
        cx: &mut Context<Self>,
        send: impl FnOnce(&mut Self, Outgoing, T, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let chat = self.chat.as_mut().unwrap();
        chat.sending = true;
        chat.pending = Some(cx.spawn_in(window, async move |this, cx| {
            let result = wait.await;
            let _ = this.update_in(cx, |this, w, cx| {
                let chat = this.chat.as_mut().unwrap();
                chat.pending = None;
                chat.sending = false;
                cx.notify();
                if this.chat.as_ref().unwrap().state.moved(message.place) {
                    this.status(CONVERSATION_CHANGED, cx);
                } else if !this.active
                    || !w.is_window_active()
                    || this.handoff.is_some()
                    || this.conversation.editable_text(cx) != Ok(&message.text)
                {
                    this.status(PROMPT_CHANGED, cx);
                } else if let Some(reason) = this.send_blocker() {
                    this.status(reason.message(), cx);
                } else {
                    send(this, message, result, w, cx);
                }
            });
        }));
    }

    pub(crate) fn acp_command(
        &mut self,
        cmd: acp::Command,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Mode::Chat(Projection::Events {
            target: Some(target),
            ..
        }) = &self.mode
        else {
            return;
        };
        if let Err(reason) = self.writer(cx) {
            return self.status(reason, cx);
        }
        let Some(chat) = self.chat.as_mut() else {
            return;
        };
        if !self.active
            || !window.is_window_active()
            || self.view.watching()
            || self.frame.exit.is_some()
            || chat.pending.is_some()
        {
            return;
        }
        let Some(pid) = chat.harness.helper(target) else {
            return;
        };
        let Some(path) = self.feed.as_ref().and_then(crate::feed::Source::local_path) else {
            return;
        };
        let path = path.to_owned();
        let sending = matches!(cmd, acp::Command::Prompt { .. });
        if let acp::Command::Prompt { after, text } = &cmd {
            chat.sending = true;
            chat.send_as(*after, text.clone());
        }
        let queued = match &cmd {
            acp::Command::Send { text, .. } => Some(text.clone()),
            _ => None,
        };
        chat.sending |= queued.is_some();
        chat.exiting = matches!(cmd, acp::Command::Exit { .. });
        chat.pending = Some(cx.spawn_in(window, async move |this, cx| {
            let result = crate::wire::acp(&path, pid, &cmd).await;
            let _ = this.update_in(cx, |this, _, cx| {
                let Some(chat) = this.chat.as_mut() else {
                    return;
                };
                chat.pending = None;
                chat.sending &= queued.is_none();
                match result {
                    Ok(acp::Reply::Accepted) if queued.is_some() => {
                        // The service has it, now or for the end of the turn.
                        this.message_sent(&queued.unwrap(), cx);
                    }
                    Ok(acp::Reply::Accepted) => {
                        chat.trim_sent();
                        this.finish_send(cx);
                    }
                    other => {
                        chat.exiting = false;
                        let answers = matches!(cmd, acp::Command::Answer { .. });
                        if sending {
                            chat.sending = false;
                            chat.sent.pop_back();
                        }
                        let message = match other {
                            Ok(acp::Reply::Rejected(message) | acp::Reply::Busy(message)) => {
                                message
                            }
                            _ if chat.harness.is_opencode() => UNCONFIRMED.into(),
                            _ => "ACP delivery unknown. Check F6 before trying again.".into(),
                        };
                        if answers {
                            this.thaw_form();
                        }
                        this.status(message, cx);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn import_original(
        &mut self,
        original: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.active
            || !window.is_window_active()
            || self.handoff.is_some()
            || !matches!(self.send_blocker(), Some(Blocker::OriginalDraft(current)) if current == original)
        {
            return self.status("Terminal changed. Check the original draft again.", cx);
        }
        let draft = match self.conversation.editable_text(cx) {
            Ok(text) => text,
            Err(reason) => return self.status(reason, cx),
        };
        if draft.lines().any(|line| line == original) {
            return;
        }
        self.conversation.add_to_draft(original, window, cx);
        // The only write triggered by Add to Chat is one Ctrl+U at the verified
        // end of the original line. Never submit the text or retry a clear.
        let Mode::Chat(Projection::Events {
            target: Some(target),
            review: Some(revision),
            ..
        }) = &self.mode
        else {
            return;
        };
        const KEPT: &str = "Draft kept in Chat. Check Terminal with F6 before continuing.";
        let stale = cx.background_spawn(self.stale(target, revision, None));
        let (target, revision) = (target.clone(), revision.clone());
        let original = original.to_owned();
        if let Mode::Chat(Projection::Events { checking, .. }) = &mut self.mode {
            *checking = Some(cx.spawn(async move |this, cx| {
                let stale = stale.await;
                let written = this.update(cx, |this, cx| {
                    if stale || !this.active || !this.shows_draft(&target, &revision, &original) {
                        return Err(KEPT.to_owned());
                    }
                    this.write_prompt(vec![0x15], &target, &revision, cx)
                });
                let received = match written {
                    Ok(Ok(rx)) => rx.recv().await,
                    Ok(Err(reason)) => Ok(Err(reason)),
                    Err(_) => return,
                };
                let _ = this.update(cx, |this, cx| {
                    let Mode::Chat(Projection::Events { checking, .. }) = &mut this.mode else {
                        return;
                    };
                    *checking = None;
                    if !matches!(received, Ok(Ok(_))) {
                        this.status(KEPT, cx);
                    }
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }

    /// Whether the program went on since this review, by its files. They can be
    /// on a slow disk, so never call the result on the window thread. `asked_in` is
    /// the conversation of a dialog, which looks the same in another one.
    pub(crate) fn stale(
        &self,
        target: &crate::Foreground,
        revision: &Review,
        asked_in: Option<SessionKey>,
    ) -> impl Future<Output = bool> + Send + use<> {
        let log = self.feed.as_ref().and_then(crate::feed::Source::local_path);
        let log = log.map(std::path::Path::to_owned);
        let claude = self.local() && target.program == "claude";
        let group = claude.then_some(target.group);
        let named = self.chat.as_ref().and_then(|chat| chat.state.named());
        // Without hooks only the session file can tell, so it has to be there.
        let named = named.or(asked_in.filter(|_| self.direct_group().is_some()));
        let revision = revision.clone();
        async move {
            group.is_some_and(|group| {
                Claude::strays(group, named)
                    || asked_in.is_some_and(|key| named != asked_in && Claude::left(group, key))
            }) || match revision {
                Review::Log(r) => log.is_some_and(|log| !r.matches(&log)),
                Review::Transcript(t) => !t.current(),
                Review::Viewport(_) | Review::Thread(_) => false,
            }
        }
    }

    /// Whether Chat still shows what was reviewed.
    fn still_shows(&self, seen: &Review) -> bool {
        let Mode::Chat(Projection::Events { review, .. }) = &self.mode else {
            return false;
        };
        review.as_ref() == Some(seen)
            && !matches!(seen, Review::Viewport(seq) if *seq != self.frame.seq)
    }

    fn shows_draft(&self, target: &crate::Foreground, seen: &Review, original: &str) -> bool {
        let Mode::Chat(Projection::Events {
            target: Some(now), ..
        }) = &self.mode
        else {
            return false;
        };
        let blocker = self
            .chat
            .as_ref()
            .and_then(|chat| chat.harness.prompt_blocker(&self.frame));
        now == target
            && self.still_shows(seen)
            && matches!(blocker, Some(Blocker::OriginalDraft(now)) if now == original)
    }

    /// Whether the programs of this pane run on this computer.
    fn local(&self) -> bool {
        self.route.host().is_none()
    }

    fn write_prompt(
        &self,
        data: Vec<u8>,
        target: &crate::Foreground,
        revision: &Review,
        cx: &App,
    ) -> Result<crate::wire::Waiting, String> {
        let view = self.writer(cx)?;
        if let Review::Log(r) = revision
            && self
                .chat
                .as_ref()
                .is_some_and(|c| matches!(c.harness.detector, Detector::Native(_)))
        {
            view.chat_input(data, self.frame.seq, target.clone(), *r)
        } else {
            view.guarded(data, self.frame.seq, Some(target.clone()))
        }
    }

    /// Look for the conversation of a plain Codex on this computer.
    fn codex_thread(&self, cx: &App) -> Option<Task<Option<SessionKey>>> {
        let Mode::Chat(Projection::Events {
            target: Some(target),
            review: Some(Review::Viewport(_)),
            ..
        }) = &self.mode
        else {
            return None;
        };
        let group = target.group;
        (self.local() && target.program == Harness::Codex.program())
            .then(|| cx.background_spawn(async move { crate::feed::codex_key(group) }))
    }

    fn write_message(&mut self, message: Outgoing, window: &mut Window, cx: &mut Context<Self>) {
        let Mode::Chat(Projection::Events {
            target: Some(target),
            review: Some(revision),
            ..
        }) = &self.mode
        else {
            return;
        };
        let chat = self.chat.as_ref().unwrap();
        if let Some(command) = chat
            .harness
            .helper_command(&chat.state, &message.text, &self.frame)
        {
            return self.acp_command(command, window, cx);
        }
        if chat.unsettled() && Instant::now() < message.until {
            return self.send_again(message, window, cx);
        }
        // The write itself samples a native prompt, and the service compares
        // the event log, which announces permission requests.
        if let Detector::Native(harness) = chat.harness.detector {
            let logged = matches!(revision, Review::Log(_))
                && self.feed.as_ref().is_some_and(|f| f.local_path().is_some());
            if logged && message.intent != Intent::Message {
                // A refused command returns to Terminal, so look before.
                let stale = cx.background_spawn(self.stale(target, revision, None));
                return self.send_after(
                    stale,
                    message,
                    window,
                    cx,
                    |this, message, stale, w, cx| this.write_unless(stale, message, w, cx),
                );
            }
            if message.place.thread.is_none()
                && let Some(thread) = self.codex_thread(cx)
            {
                return self.send_after(
                    thread,
                    message,
                    window,
                    cx,
                    |this, mut message, thread, w, cx| {
                        message.place.thread = thread;
                        this.write_checked(message, None, w, cx)
                    },
                );
            }
            if !logged || chat.state.idle || harness != Harness::Claude {
                return self.write_checked(message, None, window, cx);
            }
            let group = target.group;
            let mark = cx.background_spawn(async move { QueueBookmark::capture(group) });
            return self.send_after(mark, message, window, cx, Self::write_checked);
        }
        let stale = cx.background_spawn(self.stale(target, revision, None));
        let seen = revision.clone();
        self.send_after(
            stale,
            message,
            window,
            cx,
            move |this, message, stale, w, cx| {
                // A status can have arrived.
                let stale = stale || !this.still_shows(&seen);
                this.write_unless(stale, message, w, cx)
            },
        );
    }

    /// Nothing was written yet, so a stale review only takes another look.
    fn write_unless(
        &mut self,
        stale: bool,
        message: Outgoing,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !stale {
            self.write_checked(message, None, window, cx)
        } else if Instant::now() < message.until {
            self.send_again(message, window, cx)
        } else {
            self.status(CONVERSATION_CHANGED, cx)
        }
    }

    fn write_checked(
        &mut self,
        message: Outgoing,
        bookmark: Option<QueueBookmark>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Mode::Chat(Projection::Events {
            target: Some(target),
            review: Some(revision),
            ..
        }) = &self.mode
        else {
            return;
        };
        let chat = self.chat.as_ref().unwrap();
        let native = match chat.harness.detector {
            Detector::Native(h) => Some(h),
            _ => None,
        };
        // One guarded write. Never enqueue a delayed Return which could land
        // in a later dialog, and never retry on a lost acknowledgement.
        let data = match message.intent {
            Intent::Complete => format!("\x1b[200~{}\x1b[201~", message.text).into_bytes(),
            _ => submission(&message.text, native),
        };
        let viewport = matches!(revision, Review::Viewport(_));
        let seen = self.frame.seq;
        let write = if let Some(harness) = native {
            let target = target.clone();
            let review = message.place.thread;
            let review = review.map_or(revision.clone(), Review::Thread);
            let (frame, local, named) = (&self.frame, self.local(), chat.state.named());
            self.writer(cx).and_then(|view| {
                view.prompt(data, target, harness, frame, review, false, local, named)
            })
        } else {
            self.write_prompt(data, target, revision, cx)
        };
        let rx = match write {
            Ok(rx) => rx,
            Err(e) => return self.status(e, cx),
        };
        if message.intent != Intent::Message {
            // Commands can open a picker without ever starting a model turn.
            // Freeze the editor through the guarded write and let the CLI own
            // subsequent input. Never associate this text with a future turn.
            let claim = rx.claim.clone();
            let reply = cx.spawn_in(window, async move |this, cx| {
                let received = rx.recv().await;
                let _ = this.update_in(cx, |this, w, cx| match received {
                    Ok(Ok(_)) => {
                        this.conversation.clear_sent_draft(&message.text, cx);
                        this.switch(Mode::Terminal, w, cx);
                        this.status(this.terminal_help(), cx);
                        this.resize(w, cx);
                    }
                    Ok(Err(reason)) => this.pause(&reason, w, cx),
                    Err(_) => {
                        this.unconfirmed = true;
                        this.pause(UNCONFIRMED, w, cx);
                    }
                });
            });
            let sending = Mode::Sending {
                _reply: reply,
                message: Some(claim),
            };
            self.switch(sending, window, cx);
            return;
        }
        let chat = self.chat.as_mut().unwrap();
        let index = chat.next_index(&self.frame);
        let notices = chat.state.notices;
        chat.sending = true;
        chat.write = Some(rx.claim.clone());
        chat.early.clear();
        chat.pending = Some(cx.spawn_in(window, async move |this, cx| {
            let received = rx.recv().await;
            let _ = this.update_in(cx, |this, w, cx| {
                this.unconfirmed |= received.is_err();
                let chat = this.chat.as_mut().unwrap();
                chat.write = None;
                if std::mem::take(&mut chat.left) {
                    chat.pending = None;
                    chat.sending = false;
                    return match received {
                        Ok(Err(reason)) => this.status(reason, cx),
                        _ => this.status(UNCONFIRMED, cx),
                    };
                }
                if let Ok(Err(reason)) = &received
                    && let Some(reason) = refused_before_writing(reason)
                {
                    chat.pending = None;
                    chat.sending = false;
                    if Instant::now() >= message.until {
                        return this.status(reason, cx);
                    }
                    return this.send_again(message, w, cx);
                }
                if viewport && matches!(received, Ok(Ok(_))) {
                    return this.watch_prompt(message.text, seen, w, cx);
                }
                match chat.record_pty_write(received, index, message.text) {
                    Ok(()) => {
                        let sent = chat.sent.back_mut().unwrap();
                        sent.bookmark = bookmark;
                        sent.notices = notices;
                        sent.opens = message.place.session.is_none();
                        let early = std::mem::take(&mut chat.early);
                        this.confirm_queued(&early, cx);
                        this.finish_send(cx);
                        this.sync_codex_queue(cx);
                        this.await_report(cx);
                    }
                    Err(reason) => this.status(reason, cx),
                }
                cx.notify();
            });
        }));
        self.status(
            "Waiting for the original app   ·   F6 to check the original prompt",
            cx,
        );
    }
}

impl Client {
    /// With no event channel nobody reports that the program took a message. Its
    /// prompt tells once it is empty again.
    fn watch_prompt(&mut self, text: String, seen: u64, w: &mut Window, cx: &mut Context<Self>) {
        let watch = cx.spawn_in(w, async move |this, cx| {
            let until = Instant::now() + Duration::from_secs(1);
            let mut waits = true;
            while waits && Instant::now() < until {
                async_io::Timer::after(Duration::from_millis(30)).await;
                let Ok(still) = this.update(cx, |this, _| {
                    let chat = this.chat.as_ref().unwrap();
                    this.frame.seq == seen || chat.harness.prompt_blocker(&this.frame).is_some()
                }) else {
                    return;
                };
                waits = still;
            }
            let _ = this.update(cx, |this, cx| {
                let chat = this.chat.as_mut().unwrap();
                chat.pending = None;
                chat.sending = false;
                if waits {
                    this.status(UNCONFIRMED, cx);
                } else {
                    this.message_sent(&text, cx);
                }
            });
        });
        self.chat.as_mut().unwrap().pending = Some(watch);
    }
}

/// Whether the program opens a list for the last word, which takes the Enter.
/// It completes `@name` or `$skill` instead of sending, and Codex runs `/model`
/// for `/mo`. A shell command has no list.
fn opens_list(text: &str, program: Option<Harness>) -> bool {
    let last = text.rsplit(char::is_whitespace).next().unwrap_or_default();
    match program {
        Some(Harness::Codex) => {
            slash_token(text) || last.starts_with(['$', '@']) && !text.starts_with('!')
        }
        Some(Harness::OpenCode) => last.starts_with('@'),
        _ => false,
    }
}

/// What writes a message into the prompt of a program and sends it. A space
/// keeps its list closed.
fn submission(text: &str, program: Option<Harness>) -> Vec<u8> {
    let space = if opens_list(text, program) { " " } else { "" };
    format!("\x1b[200~{text}{space}\x1b[201~\r").into_bytes()
}

// Presentation only. Sending always requires the separate live input checks.
impl Conversation {
    pub(crate) fn activity(self) -> crate::overview::State {
        use crate::overview::State::*;
        if self.permission {
            return Approval;
        }
        match self.status {
            "" => Unknown,
            "Failed" => Failed,
            "Interrupted" | "Token limit reached" | "Turn limit reached" | "Request declined" => {
                Interrupted
            }
            "Ready" | "Session started" | "Stopped" | "Completed" | "Observer connected" => Ready,
            "Check Terminal" | "Check response" => Unavailable,
            _ => Working,
        }
    }
}

#[cfg(test)]
pub(crate) const CAPTURES: [(Harness, &str); 2] = [
    (
        Harness::Claude,
        include_str!("../tests/chat_samples/claude-2.1.353.json"),
    ),
    (
        Harness::Codex,
        include_str!("../tests/chat_samples/codex-0.179.0.json"),
    ),
];

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::wire::Run;

    #[test]
    fn no_list_of_a_program_takes_the_enter_from_a_message() {
        let write = |text: &str, program| String::from_utf8(submission(text, program)).unwrap();
        for text in [
            "$review",
            "use $rev",
            "ask @review",
            "first line\nthen $review",
            "请用 $review。",
            "/plan use $review",
            "/mo",
        ] {
            let codex = write(text, Some(Harness::Codex));
            assert_eq!(codex, format!("\x1b[200~{text} \x1b[201~\r"));
            for other in [Some(Harness::Claude), None] {
                assert_eq!(write(text, other), format!("\x1b[200~{text}\x1b[201~\r"));
            }
        }
        for text in [
            "$review now",
            "use $review ",
            "say \"$review\"",
            "请用$review",
            "mail me@example",
            "!echo $review",
        ] {
            let codex = write(text, Some(Harness::Codex));
            assert_eq!(codex, format!("\x1b[200~{text}\x1b[201~\r"));
        }
        let opencode = Some(Harness::OpenCode);
        assert_eq!(
            write("see @a.md", opencode),
            "\x1b[200~see @a.md \x1b[201~\r"
        );
        assert_eq!(
            write("costs $50", opencode),
            "\x1b[200~costs $50\x1b[201~\r"
        );
        // Codex folds a paste of more than 1000 characters.
        let codex = Chat::new("codex", None).unwrap().harness;
        let claude = Chat::new("claude", None).unwrap().harness;
        let long = |n: usize| format!("/plan {} $review", "é".repeat(n - 14));
        assert_eq!(long(1000).chars().count(), 1000);
        assert!(codex.message(&long(1000)).is_err() && claude.message(&long(1000)).is_ok());
        assert!(codex.message(&long(999)).is_ok());
        assert!(codex.message(&long(1000)[1..]).is_ok());
        for start in ["!echo ", "/plan "] {
            let command = |n: usize| start.to_owned() + &"x".repeat(n - 6);
            assert!(codex.message(&command(1000)).is_ok());
            assert!(codex.message(&command(1001)).is_err());
        }
    }

    #[test]
    fn our_helper_checks_a_message_itself() {
        let command = |chat: &Chat| chat.harness.helper_command(&chat.state, "Hi", &idle());
        let mut chat = Chat::new("acp:kimi", None).unwrap();
        chat.state.prompts = 2;
        // A reported usage cannot refuse it, because no log is compared.
        assert!(matches!(command(&chat),
            Some(acp::Command::Prompt { after: 2, text }) if text == "Hi"));
        let mut chat = Chat::new("opencode", None).unwrap();
        assert!(command(&chat).is_none(), "home screen");
        chat.state.session = Some(SessionKey::new("ses_a"));
        assert!(matches!(command(&chat), Some(acp::Command::Send { .. })));
        let chat = Chat::new("claude", None).unwrap();
        assert!(command(&chat).is_none());
    }

    #[test]
    fn idle_chat_and_completed_turn_share_a_ready_badge_but_permissions_win() {
        use crate::overview::State;
        for status in ["Ready", "Session started", "Stopped", "Completed"] {
            let mut conversation = Conversation {
                status,
                ..Default::default()
            };
            assert_eq!(conversation.activity(), State::Ready);
            conversation.permission = true;
            assert_eq!(conversation.activity(), State::Approval);
        }
    }

    #[test]
    fn every_agent_with_a_launcher_has_a_chat() {
        for agent in [Harness::Claude, Harness::Codex, Harness::OpenCode] {
            let chat = Chat::new(agent.program(), None).unwrap();
            assert_eq!(chat.harness.detector, Detector::Native(agent));
        }
    }

    #[test]
    fn handing_over_input_cannot_assign_a_draft_to_the_next_terminal_prompt() {
        let mut chat = Chat::new("codex", None).unwrap();
        chat.remember(0, "Previous turn".into());
        chat.sending = true;
        chat.pending = Some(Task::ready(()));
        let write = crate::wire::Claim::default();
        chat.write = Some(write.clone());
        assert!(!chat.leave_pty_chat());
        assert!(!chat.sending && chat.pending.is_none());
        assert!(!write.take(), "the write can still happen");
        assert_eq!(chat.sent.len(), 1);
        // The result of a write that runs decides about the draft.
        let write = crate::wire::Claim::default();
        assert!(write.take());
        (chat.sending, chat.write) = (true, Some(write));
        chat.pending = Some(Task::ready(()));
        assert!(!chat.leave_pty_chat());
        assert!(chat.sending && chat.left && chat.pending.is_some());
        (chat.left, chat.write) = (false, None);
        // It was written, and only the prompt can tell what became of it.
        assert!(chat.leave_pty_chat());
        assert!(!chat.sending && chat.pending.is_none() && chat.sent.len() == 1);
        chat.sending = true;
        chat.record_pty_write(Ok(Ok(Default::default())), 1, "Still editing".into())
            .unwrap();
        // The terminal has it, so a second Send must not find it again.
        assert!(chat.leave_pty_chat());
        assert!(!chat.sending && chat.pending.is_none());
        assert_eq!(chat.sent.len(), 1);
        assert_eq!(chat.sent[0].text, "Previous turn");
        // A session without the typed message must not block OpenCode for good.
        let mut chat = Chat::new("opencode", None).unwrap();
        chat.remember(0, "First".into());
        chat.sending = true;
        chat.state.session = Some(SessionKey::new("ses_a"));
        assert!(chat.leave_pty_chat());
        assert!(!chat.sending);
    }

    #[test]
    fn a_queue_entry_before_the_result_of_the_write_still_confirms() {
        let mut chat = Chat::new("claude", None).unwrap();
        (chat.sending, chat.pending) = (true, Some(Task::ready(())));
        assert_eq!(chat.confirmed(&["Go on".into()]), None);
        chat.record_pty_write(Ok(Ok(Default::default())), 0, "Go on".into())
            .unwrap();
        assert!(chat.sending);
        let early = std::mem::take(&mut chat.early);
        assert_eq!(chat.confirmed(&["Other".into()]), None);
        assert_eq!(chat.confirmed(&early).as_deref(), Some("Go on"));
        assert!(!chat.sending);
        assert_eq!(chat.confirmed(&early), None);
    }

    #[test]
    fn a_late_report_of_the_command_line_keeps_the_next_message() {
        let mut chat = Chat::new("acp:kimi", None).unwrap();
        chat.send_as(1, "typed in Chat".into());
        chat.remember(0, "from the command line".into());
        let sent: Vec<_> = chat.sent.iter().map(|s| (s.index, &*s.text)).collect();
        assert_eq!(sent, [(0, "from the command line"), (1, "typed in Chat")]);
    }

    #[test]
    fn reusing_a_turn_after_replay_shows_the_new_submission() {
        let mut chat = Chat::new("claude", None).unwrap();
        for (index, text) in [
            (0, "first"),
            (1, "old"),
            (2, "stale"),
            (1, "# 新的追问\nsrc/main.rs:2"),
        ] {
            chat.record_pty_write(Ok(Ok(Default::default())), index, text.into())
                .unwrap();
        }
        let (worker, results) = crate::worker::Worker::start("claude", None).unwrap();
        worker
            .enqueue(crate::worker::Request {
                initial: true,
                records: vec![serde_json::json!({"event":"submitted","session_id":"fixture"}); 3],
                details: vec![],
                told: Default::default(),
                pages: 1,
            })
            .unwrap();
        let update = results.recv_blocking().unwrap().unwrap();
        let (mut doc, mut lines) = (update.reply, update.lines);
        // A change below the prompts moves with them.
        let fresh = (doc.clone(), lines.clone());
        let mut edits = HashMap::from([(0, "above".into()), (2, "below".into())]);
        chat.populate(&mut doc, &mut lines, &mut edits);
        let visible: Vec<_> = doc.blocks.iter().map(|b| b.text.as_str()).collect();
        assert_eq!(
            visible,
            [
                "first",
                "# 新的追问",
                "src/main.rs:2",
                tr("Sent from terminal")
            ]
        );
        let spans: Vec<_> = doc.sections.iter().map(|s| (s.start, s.count)).collect();
        assert_eq!(spans, [(0, 1), (1, 2), (3, 1)]);
        assert_eq!(doc.blocks[2].links.len(), 1);
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[1].display.as_ref().unwrap().text, "新的追问");
        assert_eq!(edits, [(0, "above".into()), (3, "below".into())].into());
        // A text that Chat knows already stays.
        chat.sent[0].text = "another".into();
        chat.sent[0].shown = crate::worker::rich::prompt("another");
        chat.populate(&mut doc, &mut lines, &mut edits);
        assert_eq!(doc.blocks[0].text, "first");
        // A message that was taken back says so above its own text.
        chat.sent[1].withdrawn = true;
        (doc, lines) = fresh;
        let text = "# 新的追问\nsrc/main.rs:2";
        chat.populate(&mut doc, &mut lines, &mut edits);
        assert!(doc.sections[1].title.contains(tr("You")) && doc.sections[1].title != "You");
        assert_eq!(doc.blocks[1].text, "# 新的追问");
        assert_eq!(chat.sent_text("user-1", text), Some(text));
        assert_eq!(chat.sent_text("user-0", text), None);
        // So does one whose text came from the transcript.
        doc.sections[1].title = "You".into();
        chat.populate(&mut doc, &mut lines, &mut edits);
        assert_ne!(doc.sections[1].title, "You");
        // Without a text there is nothing to show. The caller learns its number.
        assert_eq!(doc.sections.len(), 3);
        doc.sections[2].title = not_sent();
        assert_eq!(chat.populate(&mut doc, &mut lines, &mut edits), [2]);
        assert_eq!((doc.sections.len(), doc.blocks.len()), (2, 3));
        // Copy has all of a message that the view cuts.
        let long = "x\r\n".repeat(32767);
        chat.remember(3, long.clone());
        let shown = crate::worker::prompt_text(&long);
        assert_eq!(chat.sent_text("user-3", &shown), Some(&*long));
    }

    #[test]
    fn nothing_sent_to_one_codex_conversation_appears_in_the_next() {
        use serde_json::json;
        let (worker, results) = crate::worker::Worker::start("codex", None).unwrap();
        let project = |records| {
            let request = crate::worker::Request {
                initial: false,
                records,
                details: vec![],
                told: Default::default(),
                pages: 1,
            };
            worker.enqueue(request).unwrap();
            results.recv_blocking().unwrap().unwrap()
        };
        let row = |thread: &str, event: &str| {
            json!({"event":event,"threadId":thread,"turnId":thread,"item":"userMessage",
                "itemId":thread,"status":"active"})
        };
        let begin = ["observer/ready", "turn/started", "item/completed"];
        let mut chat = Chat::new("codex", None).unwrap();
        chat.send_as(0, "first of A".into());
        let update = project(begin.map(|event| row("a", event)).into());
        let state = update.conversation.unwrap();
        chat.leaves(&state, false);
        assert_eq!(chat.sent.len(), 1);
        chat.state = state;
        // It waits in the queue of Codex when the user enters `/new`.
        chat.send_as(1, "private to A".into());
        let mut rows = vec![json!({"event":"observer/changed","threadId":"b"})];
        rows.extend(begin.map(|event| row("b", event)));
        let update = project(rows);
        chat.leaves(&update.conversation.unwrap(), false);
        let (mut doc, mut lines) = (update.reply, update.lines);
        assert!(doc.sections.iter().any(|section| section.id == "user-1"));
        chat.populate(&mut doc, &mut lines, &mut HashMap::new());
        assert!(chat.sent.is_empty() && doc.blocks.iter().all(|b| !b.text.contains("of A")));
        assert!(doc.blocks.iter().all(|b| !b.text.contains("private")));
    }

    #[test]
    fn a_message_left_in_the_original_input_is_named() {
        let page = || Page {
            watching: false,
            form: false,
            checking: false,
            foreground: true,
            reviewed: true,
            composer: true,
        };
        let mut chat = Chat::new("claude", None).unwrap();
        chat.sending = true;
        chat.record_pty_write(Ok(Ok(Default::default())), 0, "Fix it\nnow".into())
            .unwrap();
        let mut frame = idle();
        let said = |chat: &Chat, frame: &Frame| chat.blocker(frame, page()).unwrap().message();
        let waits = "Waiting for submission. Check F6 before retrying.";
        assert_eq!(said(&chat, &frame), waits);
        let mut show = |text: &str| {
            let mut row = frame.lines[1].to_vec();
            row.truncate(2);
            row.push(Run(
                2,
                text.into(),
                0xffeeee,
                0x111111,
                0,
                text.len(),
                [None; 2],
            ));
            frame.lines[1] = row.into();
            frame.cursor = Some((2 + text.len(), 1));
            said(&chat, &frame)
        };
        let left = "The text is still in the original input. Check it in Terminal.";
        assert_eq!(show("Fix it"), left);
        assert_eq!(show("[Pasted text #1 +2 lines]"), left);
        assert_eq!(show("Other"), waits);
        // Another dialog than a request has no answer in Chat.
        chat.sending = false;
        chat.state.permission = true;
        chat.state.dialog = Some(Dialog::Approval);
        assert_eq!(said(&chat, &dialog()), REVIEW);
        chat.state.dialog = Some(Dialog::Other);
        assert_eq!(
            said(&chat, &dialog()),
            "Close the open dialog in Terminal first."
        );
    }

    fn dialog() -> Frame {
        Frame {
            cursor: None,
            ..form::tests::frame(60, "  Select model\n\n  ❯ 1. Default\n    2. Other\n")
        }
    }

    #[test]
    fn views_of_codex_and_antigravity_name_why_nothing_can_be_sent() {
        let said = |harness: Harness, text: &str, cursor| {
            let frame = Frame {
                cursor,
                modes: vec!["alt".into(), "bracketed".into()],
                ..form::tests::frame(100, text)
            };
            assert!(!harness.accepts_prompt(&frame));
            harness.prompt_blocker(&frame).unwrap().message()
        };
        let open = "old text\n\n  🔒  This conversation is open in another app … r to retry\n\
            \x20     Close it there and press R to continue here.\n\n\
            \x20  r retry   f fork   ←/esc command center   ^c/q exit   ^t transcript\n";
        let paused = "old text     Resume paused goal?\n\n   Goal: Tidy up\n\
            old      › 1. Resume goal   Mark it active and continue when idle\n\
            \x20          2. Leave paused  Keep it paused\n\n› Ask Codex to do anything\n";
        let codex = |text, cursor| said(Harness::Codex, text, cursor);
        assert!(codex(open, None).starts_with("This conversation is open in another app."));
        assert!(codex(paused, None).starts_with("Codex asks whether to resume"));
        // A conversation can quote both.
        assert_eq!(codex(open, Some((0, 0))), CHECK_PROMPT);
        assert_eq!(codex(&open.replace("r retry", ""), None), CHECK_PROMPT);
        let quota = "Quota limit reached\n[RULE]\n\n  Resets later.\n";
        let agy = |text: &str| said(Harness::Agy, text, None);
        assert_eq!(
            agy(quota),
            "Antigravity has reached its quota. Continue in Terminal."
        );
        assert_eq!(agy(&quota.replace("[RULE]", "")), CHECK_PROMPT);
        assert_eq!(agy(&format!("{quota}\nOther\n[RULE]\n")), CHECK_PROMPT);
    }

    #[test]
    fn lost_pty_reply_releases_the_composer_without_marking_the_draft_sent() {
        let mut chat = Chat::new("claude", None).unwrap();
        chat.sending = true;
        chat.pending = Some(Task::ready(()));
        let (sender, receiver) = async_channel::bounded(1);
        drop(sender);

        let reason = chat
            .record_pty_write(receiver.recv_blocking(), 0, "Review this".into())
            .unwrap_err();
        assert_eq!(
            reason,
            "Delivery unknown. Check the terminal before continuing."
        );
        assert!(chat.pending.is_none());
        assert!(!chat.sending);
        assert!(chat.sent.is_empty());
    }

    pub(crate) fn idle() -> Frame {
        let run = |x, t: &str| {
            Run(
                x,
                t.into(),
                0xffeeee,
                0x111111,
                0,
                t.chars().count(),
                [None; 2],
            )
        };
        Frame {
            terminal: Default::default(),
            pictures: Vec::new(),
            inline: None,
            seq: 5,
            cols: 10,
            rows: 4,
            offset: 0,
            history: 0,
            evicted: 0,
            cursor: Some((2, 1)),
            modes: vec!["bracketed".into()],
            exit: None,
            resumed: false,
            wraps: vec![],
            lines: vec![
                vec![run(0, "──────────")].into(),
                vec![run(0, "❯"), run(1, "\u{a0}")].into(),
                vec![run(0, "──────────")].into(),
                vec![run(0, "   model")].into(),
            ],
        }
    }

    #[derive(serde::Deserialize)]
    pub(crate) struct Strip {
        cols: usize,
        cursor: Option<(usize, usize)>,
        modes: Vec<String>,
        wraps: Vec<usize>,
        lines: Vec<Vec<Run>>,
    }

    impl From<Strip> for Frame {
        fn from(strip: Strip) -> Self {
            Self {
                cols: strip.cols,
                cursor: strip.cursor,
                modes: strip.modes,
                wraps: strip.wraps,
                rows: strip.lines.len(),
                lines: strip.lines.into_iter().map(Into::into).collect(),
                ..idle()
            }
        }
    }

    /// The screens that the capture script recorded from one CLI version.
    #[derive(serde::Deserialize)]
    pub(crate) struct Capture {
        pub version: String,
        pub empty: Strip,
        pub draft: Strip,
        pub home: Strip,
        pub approval: Strip,
    }

    #[test]
    fn recorded_cli_prompts_distinguish_typed_placeholder_text_and_approvals() {
        for (h, sample) in CAPTURES {
            let capture: Capture = serde_json::from_str(sample).unwrap();
            let empty = capture.empty.into();
            let draft = capture.draft.into();
            let home = capture.home.into();
            let approval = capture.approval.into();
            assert_eq!(h.prompt_blocker(&empty), None, "{h:?}");
            assert_eq!(
                h.prompt_blocker(&draft),
                Some(Blocker::OriginalDraft("Ask Codex to do anything".into())),
                "{h:?}"
            );
            // With Home pressed, even the current Codex can produce one
            // merged run. Its text cannot diagnose the daemon version.
            assert_eq!(
                h.prompt_blocker(&home),
                Some(Blocker::Paused(
                    "F6: check the prompt or move to the end of a single line."
                )),
                "{h:?}"
            );
            assert!(
                matches!(h.prompt_blocker(&approval), Some(Blocker::Paused(_))),
                "{h:?}"
            );
            for blocked in [&draft, &home, &approval] {
                assert!(!h.same_surface(&empty, blocked), "{h:?}");
                assert!(Profile::native(h).suggestion(blocked).is_none());
            }
        }
    }

    #[test]
    fn an_answered_request_stops_blocking_once_the_prompt_returns() {
        let mut chat = Chat::new("claude", None).unwrap();
        chat.state.permission = true;
        let prompt = idle();
        let mut dialog = idle();
        dialog.lines[1] = vec![].into();
        assert!(!chat.permission_blocks(&prompt));
        assert!(chat.permission_blocks(&dialog));
        // The plugins above the message box follow this.
        assert!(!chat.asks(&prompt) && chat.asks(&dialog));
        // The log can announce a request before its dialog is painted.
        chat.asking = Some(Task::ready(()));
        assert!(chat.permission_blocks(&prompt));
        // Time alone does not make an old screen new.
        chat.asking = None;
        chat.asked_at = Some(prompt.seq);
        assert!(chat.permission_blocks(&prompt));
        chat.asked_at = Some(prompt.seq + 1);
        assert!(!chat.permission_blocks(&prompt));
        let mut codex = Chat::new("codex", None).unwrap();
        codex.state.permission = true;
        assert!(codex.permission_blocks(&prompt));
    }

    #[test]
    fn a_dialog_without_a_hook_is_open_until_the_prompt_returns() {
        let mut chat = Chat::new("claude", None).unwrap();
        chat.state.status = "Thinking";
        let mut dialog = idle();
        dialog.lines[1] = vec![].into();
        assert!(!chat.other_dialog(&dialog));
        chat.other_dialog = true;
        assert!(chat.other_dialog(&dialog) && !chat.other_dialog(&idle()));
        // A request that the log knows has its own signs.
        chat.state.permission = true;
        assert!(!chat.other_dialog(&dialog));
    }

    #[test]
    fn only_refusals_before_the_write_are_checked_again() {
        assert!(refused_before_writing(PROMPT_CHANGED).is_some());
        for reason in [
            "Delivery unknown. Check the terminal before continuing.",
            "Foreground application changed. Reopen Chat and check the prompt.",
            "Broken pipe (os error 32)",
        ] {
            assert!(refused_before_writing(reason).is_none());
        }
    }

    #[test]
    fn commands_start_the_draft_and_model_control_is_not_an_acp_prompt() {
        for h in [Harness::Claude, Harness::Codex] {
            let native = Profile::native(h);
            for command in ["/model", "!echo hello", "/help 合集", "/plan\nfirst step"] {
                assert!(native.check_draft(command).is_ok());
            }
            for bad in [" /model", "  !echo hello", "/model\n", "/help\r"] {
                assert!(native.check_draft(bad).is_err());
            }
            assert!(native.check_draft("message\n/normal text").is_ok());
        }
        let acp = Chat::new("acp:opencode", None).unwrap().harness;
        assert!(acp.check_draft("/model fast").is_err());
        assert!(acp.check_draft("!pwd").is_err());
        assert!(acp.check_draft("Explain /model").is_ok());
        assert_eq!(acp.offered("One\n二 🙂").as_deref(), Ok("One\n二 🙂"));
        for hidden in ["Hi\u{e0041}\u{e0042}", "a\u{202e}b", "a\u{200b}b"] {
            assert!(acp.message(hidden).is_ok() && acp.offered(hidden).is_err());
        }
    }

    #[test]
    fn exact_prompt_checks_rows_below_cursor_and_rejects_multiline() {
        let h = Profile::custom("Test".into(), "bash".into(), Some("> ".into()));
        let mut f = idle();
        f.lines[1] = vec![Run(0, ">".into(), 1, 0, 0, 1, [None; 2])].into();
        f.lines[2] = vec![].into();
        f.lines[3] = vec![].into();
        assert_eq!(h.prompt_blocker(&f), None);
        assert!(h.check_draft("一行").is_ok());
        assert!(h.check_draft("a\nb").is_err());
        f.lines[2] = vec![Run(0, "old".into(), 1, 0, 0, 3, [None; 2])].into();
        assert!(h.prompt_blocker(&f).is_some());
        assert!(
            Profile::custom("Test".into(), "bash".into(), None)
                .prompt_blocker(&f)
                .is_some()
        );
    }

    #[test]
    fn a_resized_claude_prompt_waits_until_it_is_drawn_again() {
        let h = Harness::Claude;
        let mut f = idle();
        let line = |n: usize| {
            vec![Run(
                0,
                "─".repeat(n).into(),
                0xffeeee,
                0x111111,
                0,
                n,
                [None; 2],
            )]
        };
        // Claude has not drawn the wider or narrower prompt yet.
        f.cols = 12;
        assert!(h.prompt_blocker(&f).is_some());
        f.cols = 8;
        let prompt = f.lines[1].clone();
        let row = |n| line(n).into();
        f.lines = vec![row(8), row(2), prompt.clone(), row(8), row(2)];
        f.rows = 5;
        f.cursor = Some((2, 2));
        f.wraps = vec![0, 3];
        assert!(h.prompt_blocker(&f).is_some());
        f.lines = vec![row(8), prompt, row(8), vec![].into(), vec![].into()];
        f.cursor = Some((2, 1));
        f.wraps.clear();
        assert_eq!(h.prompt_blocker(&f), None);
    }

    #[test]
    fn claude_draft_requires_a_complete_line_and_an_end_caret() {
        let mut f = idle();
        let mut line = f.lines[1].to_vec();
        line.push(Run(2, "你".into(), 0xffeeee, 0x111111, 0, 2, [None; 2]));
        line.push(Run(4, " ok".into(), 0xffeeee, 0x111111, 0, 3, [None; 2]));
        f.cursor = Some((7, 1));
        f.lines[1] = line.clone().into();
        let h = Harness::Claude;
        assert_eq!(
            h.prompt_blocker(&f),
            Some(Blocker::OriginalDraft("你 ok".into()))
        );
        let mut next = f.clone();
        std::sync::Arc::make_mut(&mut next.lines[1])[3].1 = " no".into();
        assert!(!h.same_surface(&f, &next));
        for mutate in [
            |f: &mut Frame| f.cursor = Some((4, 1)),
            |f: &mut Frame| f.cursor = Some((7, 2)),
            |f: &mut Frame| f.wraps.push(1),
            |f: &mut Frame| f.offset = 1,
            |f: &mut Frame| f.modes.clear(),
            |f: &mut Frame| f.lines[2] = vec![].into(),
            |f: &mut Frame| std::sync::Arc::make_mut(&mut f.lines[1])[3].4 = 16,
        ] {
            let mut changed = f.clone();
            mutate(&mut changed);
            assert!(matches!(
                h.prompt_blocker(&changed),
                Some(Blocker::Paused(_))
            ));
        }
        f.cursor = None;
        line.push(Run(7, " ".into(), 0x111111, 0xffeeee, 0, 1, [None; 2]));
        f.lines[1] = line.into();
        assert_eq!(original_draft(&f, h).as_deref(), Some("你 ok"));
    }

    #[test]
    fn codex_copies_text_by_cell_position_without_padding_or_hint() {
        let mut f = idle();
        f.modes.push("alt".into());
        f.cursor = Some((7, 1));
        f.lines[0] = vec![].into();
        f.lines[2] = vec![].into();
        f.lines[1] = vec![
            Run(0, "›".into(), 1, 0x10151e, 1, 1, [None; 2]),
            Run(1, " hello   ".into(), 1, 0x10151e, 0, 9, [None; 2]),
        ]
        .into();
        let h = Harness::Codex;
        assert_eq!(
            h.prompt_blocker(&f),
            Some(Blocker::OriginalDraft("hello".into()))
        );
        f.cursor = Some((4, 1));
        assert!(original_draft(&f, h).is_none());
        f.cursor = Some((7, 1));
        f.lines[2] = f.lines[1].clone();
        assert!(original_draft(&f, h).is_none());
    }

    #[test]
    fn codex_default_background_trims_blanks_but_still_requires_dim() {
        let mut f = idle();
        f.cols = 100;
        f.modes.push("alt".into());
        f.lines[0] = vec![].into();
        f.lines[2] = vec![].into();
        let run = |x, t: &str, style| {
            Run(
                x,
                t.into(),
                0xd9e2ef,
                0x10151e,
                style,
                t.chars().count(),
                [None; 2],
            )
        };
        let arrow = run(0, "›", 1);
        f.lines[1] = vec![
            arrow.clone(),
            run(1, " ", 0),
            run(2, "Ask Codex to do anything", 16),
        ]
        .into();
        assert_eq!(Harness::Codex.prompt_blocker(&f), None);
        let mut merged = f.clone();
        merged.lines[1] = vec![arrow, run(1, " Ask Codex to do anything    ", 0)].into();
        assert!(matches!(
            Harness::Codex.prompt_blocker(&merged),
            Some(Blocker::Paused(_))
        ));
        assert!(!Harness::Codex.same_surface(&f, &merged));
        f.lines[2] = vec![run(0, "another line", 0)].into();
        assert!(Harness::Codex.prompt_blocker(&f).is_some());
        assert!(!Harness::Codex.same_surface(&f, &merged));
    }

    #[test]
    fn only_the_empty_home_screen_of_opencode_with_a_model_takes_text() {
        let mut f = idle();
        let run = |x, text: &str, fg| Run(x, text.into(), fg, 0, 0, text.len(), [None; 2]);
        let row = |runs: Vec<Run>| runs.into();
        f.lines = vec![
            row(vec![
                run(2, "┃", 3),
                run(3, "  ", 1),
                run(5, "Ask anything… \"Fix\"", 2),
            ]),
            row(vec![run(2, "┃", 3)]),
            row(vec![run(2, "┃", 3), run(3, "  Build · Fake", 1)]),
        ];
        f.cursor = Some((5, 0));
        assert!(opencode_prompt(&f));
        let mut typed = f.clone();
        typed.lines[0] = row(vec![run(2, "┃", 3), run(3, "  Ask anything", 1)]);
        assert!(!opencode_prompt(&typed));
        let mut loading = f.clone();
        loading.lines[2] = row(vec![run(2, "┃", 3)]);
        assert!(!opencode_prompt(&loading));
        loading.lines[2] = row(vec![run(3, "Build · No provider selected", 1)]);
        assert!(!opencode_prompt(&loading));
        assert!(Harness::OpenCode.prompt_blocker(&loading).is_some());
    }

    #[test]
    fn the_line_below_the_prompt_of_opencode_names_its_agent() {
        let agent = |rows: &[&str]| {
            let mut f = idle();
            let run = |text: &str| Run(0, text.into(), 1, 0, 0, text.chars().count(), [None; 2]);
            f.lines = rows.iter().map(|text| vec![run(text)].into()).collect();
            opencode_agent(&f)
        };
        let edge = "  ╹▀▀▀▀▀▀▀▀";
        let plan = [
            "  ┃  Build · A reply",
            "  ┃",
            "  ┃  Front Door · Model Provider  ",
            edge,
        ];
        assert_eq!(agent(&plan).as_deref(), Some("Front Door"));
        // A narrow pane without room for the model.
        let narrow = ["  ┃  Front Door ·  ", edge];
        assert_eq!(agent(&narrow).as_deref(), Some("Front Door"));
        // Shell mode, a narrow pane, and a dialog over the prompt.
        for hidden in [
            &["  ┃  Shell", edge][..],
            &["  ┃  Front Do", edge],
            &["  ┃ Model", edge],
            &["    Front Door · Model", edge],
            &["  ┃  Front Door · Model"],
            &[edge],
        ] {
            assert_eq!(agent(hidden), None, "{hidden:?}");
        }
    }

    #[test]
    fn same_codex_text_without_dim_is_a_real_draft() {
        let mut f = idle();
        f.modes.push("alt".into());
        let blank = vec![Run(0, "          ".into(), 1, 0, 0, 10, [None; 2])];
        f.lines[0] = blank.clone().into();
        f.lines[2] = blank.into();
        f.lines[1] = vec![
            Run(0, "›".into(), 1, 0, 1, 1, [None; 2]),
            Run(1, " ".into(), 1, 0, 0, 1, [None; 2]),
            Run(2, "提问".into(), 1, 0, 16, 4, [None; 2]),
        ]
        .into();
        assert!(codex_prompt(&f));
        let mut changed = f.clone();
        std::sync::Arc::make_mut(&mut changed.lines[1])[2].4 = 0;
        assert!(!codex_prompt(&changed));
        assert!(!Harness::Codex.same_surface(&f, &changed));
        let mut edited = f.clone();
        edited.lines[2] = edited.lines[1].clone();
        assert!(!codex_prompt(&edited));
        let mut status = f.clone();
        status.lines[3] = vec![].into();
        assert!(!Harness::Codex.same_surface(&f, &status));
        f.lines.insert(0, vec![].into());
        f.cursor = Some((2, 2));
        let mut transcript = f.clone();
        transcript.lines[0] = status.lines[1].clone();
        assert!(Harness::Codex.same_surface(&f, &transcript));
    }
    #[test]
    fn claude_suggestions_survive_wide_cursors_but_real_drafts_block_sending() {
        let h = Profile::native(Harness::Claude);
        let mut f = idle();
        let mut row = f.lines[1].to_vec();
        row.push(Run(2, "写".into(), 0x111111, 0xffeeee, 0, 2, [None; 2]));
        row.push(Run(4, "测试".into(), 0xffeeee, 0x111111, 16, 4, [None; 2]));
        f.cursor = None;
        f.lines[1] = row.clone().into();
        assert_eq!(h.suggestion(&f).as_deref(), Some("写测试"));
        assert_eq!(h.prompt_blocker(&f), None);
        let mut changed = f.clone();
        std::sync::Arc::make_mut(&mut changed.lines[1])[3].1 = "说明".into();
        assert!(!h.same_surface(&f, &changed));
        for mutate in [
            |f: &mut Frame| std::sync::Arc::make_mut(&mut f.lines[1])[3].4 = 0,
            |f: &mut Frame| std::sync::Arc::make_mut(&mut f.lines[1])[3].0 = 5,
            |f: &mut Frame| f.lines[1] = f.lines[1][..3].to_vec().into(),
            |f: &mut Frame| f.offset = 1,
            |f: &mut Frame| f.cursor = Some((4, 1)),
            |f: &mut Frame| f.modes.clear(),
        ] {
            let mut changed = f.clone();
            mutate(&mut changed);
            assert!(h.suggestion(&changed).is_none());
            assert!(h.prompt_blocker(&changed).is_some());
        }
        f.cursor = Some((2, 1));
        row[2] = Run(2, "写".into(), 0xffeeee, 0x111111, 16, 2, [None; 2]);
        f.lines[1] = row.into();
        assert_eq!(h.suggestion(&f).as_deref(), Some("写测试"));
    }

    #[test]
    fn a_hint_after_an_error_is_no_suggestion() {
        let h = Profile::native(Harness::Claude);
        let mut f = idle();
        let mut row = f.lines[1].to_vec();
        let text = "Send a message to try again";
        row.push(Run(2, text.into(), 0xffeeee, 0x111111, 16, 27, [None; 2]));
        f.cursor = Some((2, 1));
        f.lines[1] = row.into();
        assert_eq!(h.prompt_blocker(&f), None);
        assert_eq!(h.suggestion(&f), None);
    }

    #[test]
    fn claude_status_in_the_upper_border_keeps_a_live_prompt_editable() {
        let mut f = idle();
        let stroke = |x, s: &str| {
            Run(
                x,
                s.into(),
                0x888888,
                0x111111,
                0,
                s.chars().count(),
                [None; 2],
            )
        };
        // Claude Code 2.1.357 draws the first space with the strokes.
        f.lines[0] = vec![stroke(0, "─── "), stroke(4, "busy "), stroke(9, "─")].into();
        assert_eq!(Harness::Claude.prompt_blocker(&f), None);
        f.lines[0] = vec![stroke(0, "───"), stroke(3, " busy "), stroke(9, "─")].into();
        assert_eq!(Harness::Claude.prompt_blocker(&f), None);
        f.cursor = None;
        f.lines[1] = vec![
            Run(0, "❯".into(), 0xa8a8a8, 0x10151e, 0, 1, [None; 2]),
            Run(1, "\u{a0}".into(), 0xa8a8a8, 0x10151e, 0, 1, [None; 2]),
            Run(2, " ".into(), 0x10151e, 0xd9e2ef, 0, 1, [None; 2]),
        ]
        .into();
        assert_eq!(Harness::Claude.prompt_blocker(&f), None);
        f.lines[2] = f.lines[0].clone();
        assert!(claude_prompt(&f).is_none());
        f.lines[2] = idle().lines[2].clone();
        f.lines[0] = vec![stroke(0, "──"), stroke(3, " busy "), stroke(9, "─")].into();
        assert!(claude_prompt(&f).is_none());
    }

    #[test]
    fn retrying_claude_blocks_even_a_live_empty_prompt() {
        let mut chat = Chat::new("claude", None).unwrap();
        chat.state.idle = true;
        let page = Page {
            watching: false,
            form: false,
            checking: false,
            foreground: true,
            reviewed: true,
            composer: true,
        };
        chat.retrying = true;
        assert_eq!(
            chat.blocker(&idle(), page),
            Some(Blocker::Paused(crate::feed::RETRYING))
        );
        chat.retrying = false;
        assert_eq!(chat.blocker(&idle(), page), None);
    }

    #[test]
    fn only_a_live_empty_claude_prompt_can_send() {
        let f = idle();
        assert_eq!(claude_prompt(&f).as_deref(), Some(""));
        assert_eq!(
            status_lines(&f, Harness::Claude).next().unwrap()[0]
                .1
                .trim(),
            "model"
        );
        let mut edited = f.clone();
        let mut line = edited.lines[1].to_vec();
        line.push(Run(2, "text".into(), 0, 1, 0, 4, [None; 2]));
        edited.lines[1] = line.into();
        assert_eq!(claude_prompt(&edited), None);
        for mutate in [
            |f: &mut Frame| f.cursor = None,
            |f: &mut Frame| f.cursor = Some((4, 1)),
            |f: &mut Frame| f.offset = 1,
            |f: &mut Frame| f.modes.clear(),
            |f: &mut Frame| f.exit = Some("Exited".into()),
            |f: &mut Frame| f.lines[2] = vec![].into(),
            |f: &mut Frame| f.wraps.push(1),
        ] {
            let mut changed = f.clone();
            mutate(&mut changed);
            assert!(claude_prompt(&changed).is_none());
        }
    }

    #[test]
    fn a_claude_prompt_without_the_keyboard_can_send() {
        let mut f = idle();
        f.cursor = None;
        f.modes.push("focus".into());
        assert_eq!(claude_prompt(&f).as_deref(), Some(""));
        let run = |text: &str, attributes| {
            let width = text.len();
            Run(2, text.into(), 0xd9e2ef, 1, attributes, width, [None; 2])
        };
        let with = |f: &Frame, row: usize, run: Run| {
            let mut f = f.clone();
            let mut line = f.lines[row].to_vec();
            line.push(run);
            f.lines[row] = line.into();
            f
        };
        let arrow = f.lines[1][0].clone();
        let mut dim = run("Try this", 16);
        dim.3 = arrow.3;
        let suggested = with(&f, 1, dim.clone());
        assert_eq!(claude_prompt(&suggested).as_deref(), Some("Try this"));
        dim.4 = 0;
        assert_eq!(claude_prompt(&with(&f, 1, dim)), None);
        // Enter would open the selected entry of the footer.
        let mut selected = run("1 shell", 0);
        selected.2 = arrow.3;
        assert_eq!(claude_prompt(&with(&f, 3, selected)), None);
    }

    /// The prompt of Antigravity after an answer. `#` starts muted text.
    fn agy(input: &str, below: &str) -> Frame {
        let text = format!("[RULE]\n> Earlier\n\n  Answer\n\n[RULE]\n{input}\n[RULE]\n{below}");
        let mut frame = form::tests::frame(40, &text.replace('#', ""));
        for (row, line) in text.lines().enumerate() {
            let rule = line.contains('[').then_some(0);
            let Some(from) = line.find('#').or(rule) else {
                continue;
            };
            let mut runs = Vec::new();
            for mut run in frame.lines[row].iter().cloned() {
                // The program draws the mark of the prompt on its own.
                if run.0 < from && run.0 + run.5 > from {
                    let width = from - run.0;
                    let mut mark = run.clone();
                    (mark.1, mark.5) = (run.1[..width].to_owned().into(), width);
                    runs.push(mark);
                    run.1 = run.1[width..].to_owned().into();
                    (run.0, run.5) = (from, run.5 - width);
                }
                if run.0 >= from {
                    run.2 = 0x808080;
                }
                runs.push(run);
            }
            frame.lines[row] = runs.into();
        }
        frame.cursor = Some((2, 6));
        frame
    }

    const AGY_IDLE: &str = "#? for shortcuts          Model · low";

    #[test]
    fn only_an_idle_empty_prompt_of_antigravity_takes_a_message() {
        let blocker = |frame: &Frame| Harness::Agy.prompt_blocker(frame);
        for input in [">", "> #Ask anything"] {
            for below in [AGY_IDLE.to_owned(), format!("{AGY_IDLE}\nstatus line")] {
                assert_eq!(blocker(&agy(input, &below)), None, "{input}, {below}");
            }
        }
        // A tray of subagents has a rule of its own.
        let tray = format!("  ● Agent(Look)\n[RULE]\n{AGY_IDLE}");
        assert_eq!(blocker(&agy(">", &tray)), None);
        for input in ["> Draft", "> Two\n  lines"] {
            let draft = agy(input, "#                         Model · low");
            assert_eq!(blocker(&draft), Some(Blocker::Paused(CLEAR_DRAFT)));
        }
        let wait = Some(Blocker::Paused(CHECK_PROMPT));
        assert_eq!(blocker(&agy(">", "#esc to cancel      Model · low")), wait);
        assert_eq!(blocker(&agy("Resume a conversation", AGY_IDLE)), wait);
        for mutate in [
            |f: &mut Frame| f.cursor = None,
            |f: &mut Frame| f.cursor = Some((3, 6)),
            |f: &mut Frame| f.offset = 1,
            |f: &mut Frame| f.modes.clear(),
            |f: &mut Frame| f.exit = Some("Exited".into()),
        ] {
            let mut changed = agy(">", AGY_IDLE);
            mutate(&mut changed);
            assert_eq!(blocker(&changed), wait);
        }
    }

    #[test]
    fn waiting_messages_of_antigravity_are_read_only_from_their_known_layout() {
        // As in the recorded screen of version 1.6.4.
        let edit = "  Press up to edit queued messages      Model · low";
        let listed = |rows: &str, below: &str| {
            let text = format!("[RULE]\n> Earlier\n{rows}\n[RULE]\n>\n[RULE]\n{below}");
            agy_queue(&form::tests::frame(60, &text))
        };
        let one = "⣾ Thinking about it...\n▸ Say two. (alt+m to send immediately)";
        let two = format!("{one}\n▸ 再说(三) (alt+m to send immediately)");
        assert_eq!(listed(one, edit), ["Say two."]);
        assert_eq!(listed(&two, edit), ["Say two.", "再说(三)"]);
        // Without the line below, as in a reply, or with a row nobody knows.
        assert!(listed(one, "? for shortcuts").is_empty());
        assert!(listed(&format!("{one}\n"), edit).is_empty());
        assert!(listed(&format!("{one}\n  goes on"), edit).is_empty());
        assert!(listed("▸ Thought for 2s, 432 tokens", edit).is_empty());
        let other = one.replace("▸", "▸ Thought for 2s\n▸");
        assert!(listed(&other, edit).is_empty());
        let mut back = form::tests::frame(60, "");
        back.offset = 1;
        assert!(agy_queue(&back).is_empty());
    }

    #[test]
    fn a_key_needs_the_prompt_and_never_answers_a_dialog() {
        use form::{agy, claude, codex, tests as page};
        let shown = |h: Harness, text| h.shows_prompt(&page::frame(120, text));
        for text in [
            page::SINGLE,
            page::MULTIPLE,
            page::TABS,
            page::SUBMIT,
            page::PLAN,
            claude::tests::BASH,
        ] {
            assert!(!shown(Harness::Claude, text), "{text}");
        }
        for text in [codex::tests::RUN, codex::tests::ASK] {
            // Codex hides the cursor in a dialog.
            let mut dialog = page::frame(120, text);
            dialog.cursor = None;
            assert!(!Harness::Codex.shows_prompt(&dialog), "{text}");
        }
        for text in [agy::tests::COMMAND, agy::tests::COLORS] {
            assert!(!shown(Harness::Agy, text), "{text}");
        }
        assert!(Harness::Claude.shows_prompt(&idle()));
        assert!(Harness::Agy.shows_prompt(&self::agy(">", AGY_IDLE)));
    }

    /// Antigravity with its empty prompt and this report.
    pub(crate) fn agy_reports(state: crate::overview::State, label: &str) -> Frame {
        let mut frame = agy(">", AGY_IDLE);
        frame.terminal.report = Some(crate::terminal::Report {
            state,
            progress: None,
            label: label.into(),
        });
        frame
    }

    #[test]
    fn a_request_of_antigravity_is_a_dialog_only_without_its_prompt() {
        use crate::overview::State;
        let labeled = |mut frame: Frame, state: State, label: &str| {
            frame.terminal.report = Some(crate::terminal::Report {
                state,
                progress: None,
                label: label.into(),
            });
            agy_phase(&frame)
        };
        let phase = |frame: Frame, state: State| labeled(frame, state, "");
        let prompt = || agy(">", AGY_IDLE);
        let dialog = || form::tests::frame(100, form::agy::tests::COMMAND);
        assert_eq!(agy_phase(&prompt()), Phase::Unknown);
        assert_eq!(phase(prompt(), State::Ready), Phase::Free);
        assert_eq!(phase(prompt(), State::Working), Phase::Working);
        let welcome = |notes: &str| {
            let logo = " ▄▀▀▄   Antigravity CLI 1.6.4\n▄▀  ▀▄  /work";
            let logo = logo.replace("\n▄", "\n ▄");
            let text = format!("{logo}\n{notes}\n[RULE]\n>\n[RULE]\n? for shortcuts");
            phase(form::tests::frame(40, &text), State::Ready)
        };
        assert_eq!(welcome("\n ┃ A new mode"), Phase::New);
        for used in [
            "[RULE]\n> Earlier\n\n  Answer",
            "⚠ Conversation already open",
        ] {
            assert_eq!(welcome(used), Phase::Free, "{used}");
        }
        assert_eq!(phase(prompt(), State::Failed), Phase::Failed);
        // A plan waits for a review, and the prompt takes the answer.
        let approval = |label: &str| labeled(prompt(), State::Approval, label);
        assert_eq!(approval("Approve plan"), Phase::Free);
        assert_eq!(approval("Add a file · Approve plan"), Phase::Free);
        // A subagent waits, and the prompt cannot answer it.
        for label in ["", "Approve plan · Approve subagent action"] {
            assert_eq!(approval(label), Phase::Asks(Dialog::Approval), "{label}");
        }
        // Neither a message nor a key may go to it then.
        for (label, free) in [("Approve plan", true), ("Approve subagent action", false)] {
            let frame = agy_reports(State::Approval, label);
            assert_eq!(Harness::Agy.accepts_prompt(&frame), free, "{label}");
            assert_eq!(Harness::Agy.shows_prompt(&frame), free, "{label}");
        }
        let asks = phase(prompt(), State::Blocked);
        assert_eq!(asks, Phase::Asks(Dialog::Question));
        let asks = phase(dialog(), State::Approval);
        assert_eq!(asks, Phase::Asks(Dialog::Approval));
        let asks = phase(dialog(), State::Blocked);
        assert_eq!(asks, Phase::Asks(Dialog::Question));
    }

    #[test]
    fn commands_for_antigravity_stay_in_its_terminal() {
        let profile = Profile::native(Harness::Agy);
        assert!(profile.check_draft("Explain this").is_ok());
        for text in ["/new", "!ls", "/new\nmore", " /new"] {
            assert!(profile.check_draft(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_path_is_no_command_for_opencode() {
        let path = "/tmp/example.txt explain this";
        let profile = Profile::native(Harness::OpenCode);
        assert!(profile.message(path).is_ok() && !profile.is_command(path));
        for harness in [Harness::Claude, Harness::Codex] {
            let profile = Profile::native(harness);
            assert!(profile.is_command("/clear") && profile.is_command("!ls"));
            assert!(!profile.is_command("Explain /clear"));
        }
    }
}
