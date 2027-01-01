//! What a screen reader learns beyond the names and roles of controls. The
//! text of a terminal and of an input field with its caret and selection, new
//! output and finished replies. All of it exists only while assistive
//! technology is active. AccessKit passes one tree to AT-SPI on Linux,
//! NSAccessibility on macOS and UI Automation on Windows.
use crate::{Client, grid::Metrics, i18n::msg, wire::Frame, wire::Run};
use gpui::{
    A11ySubtreeBuilder, App, Context, Div, ElementId, Pixels, Point, Role, SharedString, Stateful,
    Task, Window, WindowId,
    accesskit::{Live, Node, NodeId, Rect, TextDirection, TextPosition, TextSelection},
    div,
    prelude::*,
    px,
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ops::Range,
    panic::Location,
    rc::Rc,
    time::{Duration, Instant},
};
use unicode_segmentation::UnicodeSegmentation;

/// Output is read once it pauses. A program that never pauses is read now and then.
const PAUSE: Duration = Duration::from_millis(100);
const LONGEST: Duration = Duration::from_secs(5);
/// How long the echo of a key can take, also over a network.
const ECHO: Duration = Duration::from_secs(1);
/// Orca reads text that a terminal inserts. Announcing it as well would repeat
/// every line. VoiceOver and NVDA do not know that this text is a terminal.
const ANNOUNCE_OUTPUT: bool = !cfg!(target_os = "linux");
const SPOKEN_LINES: usize = 10;
const SPOKEN_CHARS: usize = 1000;
/// Word starts of a text run are counted in one byte.
const RUN: usize = 250;

type Place = (usize, usize);

/// What became of an announcement. A reader says what any window of a program
/// announces, and gives no hint of which one.
#[derive(Clone, Copy)]
enum Told {
    /// The user was in this window.
    Now,
    /// The user is still in another window.
    NotYet,
    /// The user came back to it.
    Later,
}

/// The announced texts of one window, by the ID of their late announcement.
#[derive(Default)]
struct Announced {
    active: bool,
    before: HashMap<NodeId, (String, Told)>,
    now: HashMap<NodeId, (String, Told)>,
}

thread_local! {
    static WINDOWS: RefCell<HashMap<WindowId, Announced>> = RefCell::default();
    /// The window that draws now.
    static DRAWN: Cell<Option<WindowId>> = const { Cell::new(None) };
}

/// Forget the texts of a window that closed.
pub fn install(cx: &mut App) {
    cx.on_window_closed(|_, window| {
        WINDOWS.with_borrow_mut(|windows| windows.remove(&window));
    })
    .detach();
}

/// Every window calls this before it draws.
pub fn listen(window: &Window) {
    let id = window.window_handle().window_id();
    DRAWN.set(Some(id));
    WINDOWS.with_borrow_mut(|windows| {
        let texts = windows.entry(id).or_default();
        texts.active = window.is_window_active();
        texts.before = std::mem::take(&mut texts.now);
    });
}

/// Make the text of a node live. macOS and Windows announce a text again when
/// only this changes, and Linux never does. So a text that was announced stays
/// live, and one from the user's absence gets a new node on return.
fn announce(tree: &mut A11ySubtreeBuilder, live: Live) {
    let id = tree.synthetic_node_id("later");
    let node = tree.parent_node();
    let text = match node.role() {
        Role::Label => node.value(),
        _ => node.label(),
    };
    let text = text.unwrap_or_default().to_owned();
    let Some(window) = DRAWN.get() else {
        return;
    };
    let told = WINDOWS.with_borrow_mut(|windows| {
        let texts = windows.entry(window).or_default();
        let told = match texts.before.get(&id).filter(|(old, _)| *old == text) {
            Some((_, Told::NotYet)) if texts.active => Told::Later,
            Some((_, told)) => *told,
            None if texts.active => Told::Now,
            None => Told::NotYet,
        };
        texts.now.insert(id, (text.clone(), told));
        told
    });
    match told {
        Told::Now => tree.parent_node().set_live(live),
        Told::NotYet => {}
        Told::Later => {
            let linux = cfg!(target_os = "linux");
            let mut line = Node::new(if linux { Role::Alert } else { Role::Label });
            if linux {
                line.set_label(text);
            } else {
                line.set_value(text);
            }
            line.set_live(live);
            tree.push_child(id, line);
        }
    }
}

/// Two nodes with one ID stop a debug build, and a release build drops the second.
/// The line that draws a text keeps equal texts apart. A loop also needs an ID
/// around each text, and a helper that calls this has to track its caller.
#[track_caller]
fn place() -> ElementId {
    ElementId::CodeLocation(*Location::caller())
}

/// Text that a reader can reach. A plain string is only painted.
#[track_caller]
pub fn text(text: impl Into<SharedString>) -> gpui::Text {
    let text = text.into();
    gpui::Text::new((place(), text.clone()).into(), text)
}

/// A sentence for readers only, read when it appears or changes. Orca drops an
/// event that follows another of its kind within 0.1 s, such as the row where a
/// held arrow key stops, but never one of an alert.
pub fn said(text: impl Into<SharedString>, live: Live) -> Stateful<Div> {
    let line = div().id("said").absolute().size(px(1.));
    let line = if cfg!(target_os = "linux") {
        line.role(Role::Alert).aria_label(text)
    } else {
        line.spoken(text)
    };
    line.announced(live)
}

/// Text that is also read once when it appears or changes, such as an error.
/// Leave out what changes all the time, such as a progress.
#[track_caller]
pub fn news(text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div()
        .id((place(), text.clone()))
        .min_w_0()
        .spoken(text.clone())
        .announced(Live::Polite)
        .child(text)
}

/// A container that tells readers the length of its list. `aria_size_of_set` does
/// nothing on a row, which only says its position.
#[track_caller]
pub fn list(name: &'static str, count: usize, rows: impl IntoElement) -> Stateful<Div> {
    div()
        .id(place())
        .role(Role::List)
        .aria_label(name)
        .aria_size_of_set(count)
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .child(rows)
}

/// Give an element text that is read in place, like a paragraph.
pub trait Spoken: StatefulInteractiveElement + Sized {
    fn spoken(self, text: impl Into<SharedString>) -> Self {
        self.role(Role::Label).aria_value(text)
    }

    /// Announce the text of this element when it appears or changes, or when the
    /// user comes back to this window. Children inherit this, so it belongs on
    /// an element without controls.
    fn announced(self, live: Live) -> Self {
        self.a11y_synthetic_children(move |tree| announce(tree, live))
    }

    /// Nothing behind this dialog answers while it is open.
    fn modal(self) -> Self {
        self.a11y_synthetic_children(|node| node.parent_node().set_modal())
    }

    /// Say the name of a row once it is `current`, or once its name changes.
    /// This is for a list whose keys go to something else, such as the text
    /// field above it. Where the list itself has the focus, a reader follows
    /// `aria_active_descendant`, which would take the focus from that field and
    /// does nothing in a deferred popup.
    fn said_when(self, current: bool, name: impl Into<SharedString>) -> Self
    where
        Self: ParentElement,
    {
        if !current {
            return self;
        }
        self.child(said(name, Live::Polite))
    }
}

impl Spoken for Stateful<Div> {}

/// One line of text. Each character is a grapheme with its bytes and cells.
#[derive(Clone, Debug, Default, PartialEq)]
struct Line {
    text: String,
    chars: Vec<(u8, u16, u8)>,
    wraps: bool,
}

impl Line {
    fn push(&mut self, text: &str, column: usize, width: usize) {
        // No real grapheme is this long. Keep the start of a forged one.
        let text = &text[..text.floor_char_boundary(u8::MAX.into())];
        if !text.is_empty() {
            self.text.push_str(text);
            self.chars
                .push((text.len() as u8, column as u16, width.min(255) as u8));
        }
    }

    fn end(&self) -> usize {
        self.chars
            .last()
            .map_or(0, |&(_, x, width)| x as usize + width as usize)
    }

    fn pad(&mut self, column: usize) {
        for x in self.end()..column {
            self.push(" ", x, 1);
        }
    }

    /// Drop spaces after the text, except before a caret at `keep`.
    fn cells(runs: &[Run], keep: usize, wraps: bool) -> Self {
        let mut line = Self {
            wraps,
            ..Self::default()
        };
        for Run(x, text, _, _, _, width, _) in runs {
            line.pad(*x);
            if text.is_ascii() && text.len() == *width {
                for i in 0..text.len() {
                    line.push(&text[i..=i], x + i, 1);
                }
            } else {
                line.push(text, *x, *width);
            }
        }
        if !wraps {
            while line.text.ends_with(' ') && line.end() > keep {
                line.text.pop();
                line.chars.pop();
            }
        }
        line.pad(keep);
        line
    }

    fn written(text: &str) -> Self {
        let mut line = Self::default();
        for (i, part) in text.graphemes(true).enumerate() {
            line.push(part, i, 1);
        }
        line
    }

    fn at(&self, column: usize) -> usize {
        self.chars
            .partition_point(|&(_, x, width)| x as usize + width as usize <= column)
    }

    fn parts(&self) -> impl DoubleEndedIterator<Item = &str> {
        let mut at = 0;
        let ends = self.chars.iter().map(move |&(len, ..)| {
            at += len as usize;
            at - len as usize..at
        });
        ends.collect::<Vec<_>>()
            .into_iter()
            .map(|range| &self.text[range])
    }

    /// How many characters differ between the shared start and end.
    fn changed(&self, other: &Self) -> usize {
        let (a, b) = (self.parts(), other.parts());
        let start = a.zip(b).take_while(|(a, b)| a == b).count();
        let (a, b) = (self.parts(), other.parts());
        let end = a.rev().zip(b.rev()).take_while(|(a, b)| a == b).count();
        let (a, b) = (self.chars.len(), other.chars.len());
        a.max(b) - start - end.min(a.min(b) - start)
    }
}

/// Cells in pixels, for tools that follow the caret or the pointer.
#[derive(Clone, Copy, Debug, Default)]
struct Cells {
    origin: Point<Pixels>,
    width: f32,
    height: f32,
    scale: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Text {
    lines: Vec<Line>,
    caret: Option<Place>,
    selection: Option<(Place, Place)>,
}

impl Text {
    /// The text of an input field. Offsets count bytes.
    pub fn field(text: &str, caret: Option<usize>, selection: Range<usize>) -> Self {
        let mut starts = Vec::new();
        let mut start = 0;
        let lines = text
            .split('\n')
            .map(|line| {
                starts.push(start);
                start += line.len() + 1;
                Line::written(line)
            })
            .collect::<Vec<_>>();
        let place = |offset: usize| {
            let row = starts.partition_point(|start| *start <= offset) - 1;
            let mut left = offset - starts[row];
            let chars = lines[row].chars.iter().take_while(|(len, ..)| {
                let fits = left >= *len as usize;
                left = left.saturating_sub(*len as usize);
                fits
            });
            (row, chars.count())
        };
        Self {
            caret: caret.map(place),
            selection: (!selection.is_empty())
                .then(|| (place(selection.start), place(selection.end))),
            lines,
        }
    }

    /// Put the text below the current accessibility node.
    pub fn expose(&self, tree: &mut A11ySubtreeBuilder) {
        self.place(None, tree);
    }

    fn place(&self, cells: Option<Cells>, tree: &mut A11ySubtreeBuilder) {
        for (row, line) in self.lines.iter().enumerate() {
            let last = row + 1 == self.lines.len();
            let mut at = 0;
            let count = line.chars.len().div_ceil(RUN).max(1);
            for part in 0..count {
                let chars = &line.chars[part * RUN..line.chars.len().min((part + 1) * RUN)];
                let bytes: usize = chars.iter().map(|&(len, ..)| len as usize).sum();
                let mut text = line.text[at..at + bytes].to_owned();
                at += bytes;
                let mut lengths: Vec<_> = chars.iter().map(|&(len, ..)| len).collect();
                let mut words = Vec::new();
                let mut space = part == 0;
                let mut byte = 0;
                for (i, len) in lengths.iter().enumerate() {
                    let next = text[byte..].starts_with(char::is_whitespace);
                    if space && !next {
                        words.push(i as u8);
                    }
                    space = next;
                    byte += *len as usize;
                }
                let mut node = Node::new(Role::TextRun);
                node.set_text_direction(TextDirection::LeftToRight);
                let hard = part + 1 == count && !line.wraps && !last;
                if hard {
                    text.push('\n');
                    lengths.push(1);
                }
                if let Some(c) = cells {
                    let start = chars.first().map_or(0, |&(_, x, _)| x);
                    let end = chars.last().map_or(0, |&(_, x, w)| x + u16::from(w));
                    let width = c.width * c.scale;
                    let x = f64::from(f32::from(c.origin.x) * c.scale);
                    let y = f64::from((f32::from(c.origin.y) + row as f32 * c.height) * c.scale);
                    node.set_bounds(Rect {
                        x0: x + f64::from(f32::from(start) * width),
                        y0: y,
                        x1: x + f64::from(f32::from(end) * width),
                        y1: y + f64::from(c.height * c.scale),
                    });
                    let mut places: Vec<_> = chars
                        .iter()
                        .map(|&(_, x, _)| f32::from(x - start) * width)
                        .collect();
                    let mut widths: Vec<_> = chars
                        .iter()
                        .map(|&(_, _, w)| f32::from(w) * width)
                        .collect();
                    if hard {
                        places.push(f32::from(end - start) * width);
                        widths.push(0.);
                    }
                    node.set_character_positions(places);
                    node.set_character_widths(widths);
                }
                node.set_value(text);
                node.set_character_lengths(lengths);
                node.set_word_starts(words);
                if part > 0 {
                    node.set_previous_on_line(tree.synthetic_node_id((row, part - 1)));
                }
                if part + 1 < count {
                    node.set_next_on_line(tree.synthetic_node_id((row, part + 1)));
                }
                let id = tree.synthetic_node_id((row, part));
                tree.push_child(id, node);
            }
        }
        let caret = self.caret.map(|caret| (caret, caret));
        if let Some((anchor, focus)) = self.selection.or(caret) {
            let position = |(row, index): Place| {
                let index = index.min(self.lines[row].chars.len());
                // The end of a full run is a place in that run.
                let part = index.saturating_sub(1) / RUN;
                TextPosition {
                    node: tree.synthetic_node_id((row, part)),
                    character_index: index - part * RUN,
                }
            };
            let selection = TextSelection {
                anchor: position(anchor),
                focus: position(focus),
            };
            tree.parent_node().set_text_selection(selection);
        }
    }
}

/// The visible text of a terminal, without the empty rows below.
#[derive(Clone, Debug, Default, PartialEq)]
struct Screen {
    /// The first row, counted from the start of the output.
    top: usize,
    text: Text,
    /// Line by line output, not an old page or a full-screen program.
    flows: bool,
}

impl Screen {
    fn new(frame: &Frame, selected: impl Fn(usize) -> Range<usize>) -> Self {
        let filled = frame
            .lines
            .iter()
            .rposition(|row| row.iter().any(|run| !run.1.trim().is_empty()))
            .map_or(1, |row| row + 1);
        let cursor = frame.cursor.filter(|(_, y)| *y < frame.rows);
        let rows = cursor.map_or(filled, |(_, y)| filled.max(y + 1));
        let lines = (frame.lines.iter().take(rows).enumerate())
            .map(|(row, runs)| {
                let keep = cursor.filter(|(_, y)| *y == row).map_or(0, |(x, _)| x);
                Line::cells(runs, keep, frame.wraps.contains(&row))
            })
            .collect::<Vec<_>>();
        let mut chosen =
            (0..rows).filter_map(|row| Some((row, selected(row))).filter(|(_, r)| !r.is_empty()));
        let selection = chosen.next().map(|first| {
            let last = chosen.last().unwrap_or_else(|| first.clone());
            let place = |row: usize, column| (row, lines[row].at(column));
            (place(first.0, first.1.start), place(last.0, last.1.end))
        });
        Self {
            top: frame.top(),
            flows: frame.offset == 0 && !frame.mode("alt"),
            text: Text {
                caret: cursor.map(|(x, y)| (y, lines[y].at(x))),
                selection,
                lines,
            },
        }
    }

    fn caret_row(&self) -> usize {
        self.text
            .caret
            .map_or(self.text.lines.len() - 1, |(row, _)| row)
    }

    /// Whether `next` only has a typed or deleted character at its caret.
    fn typed(&self, next: &Self) -> bool {
        let row = next.caret_row();
        self.top == next.top
            && self.text.lines.len() == next.text.lines.len()
            && self
                .text
                .lines
                .iter()
                .zip(&next.text.lines)
                .enumerate()
                .all(|(i, (old, new))| old == new || i == row && old.changed(new) <= 2)
    }

    /// The rows that `next` still shows after it scrolled.
    fn scrolled(&self, next: &Self) -> Option<Self> {
        let gone = next.top.checked_sub(self.top).filter(|gone| *gone > 0)?;
        let kept = self.text.lines.get(gone..)?;
        // An unfinished last row can still grow.
        if kept.len() < 2 || kept[0] != next.text.lines[0] {
            return None;
        }
        let end = (kept.len() - 1, kept[kept.len() - 1].chars.len());
        let caret = self.text.caret.map(|(row, x)| match row.checked_sub(gone) {
            Some(row) => (row, x),
            None => end,
        });
        Some(Self {
            top: next.top,
            flows: self.flows,
            text: Text {
                lines: kept.to_vec(),
                caret,
                selection: None,
            },
        })
    }
}

#[derive(Default)]
struct Reader {
    shown: Screen,
    /// When the screen first differed from what is shown.
    changed: Option<Instant>,
    latest: Option<Instant>,
    /// Rows before this one have been announced.
    spoken: usize,
    news: Option<String>,
}

impl Reader {
    /// Follow the terminal. `typing` shortly after a key, when a small change
    /// is its echo and not a spinner. Returns when to look again.
    fn follow(
        &mut self,
        next: Screen,
        fresh: bool,
        typing: bool,
        now: Instant,
    ) -> Option<Duration> {
        if self.latest.is_none() {
            if self.spoken == 0 {
                self.spoken = next.top + next.caret_row() + 1;
            } else {
                self.news = self.unread(&next);
            }
        } else if self.shown.top != next.top || self.shown.text.lines != next.text.lines {
            if fresh {
                self.latest = Some(now);
            }
            let quiet = now - self.latest.unwrap();
            let waited = now - *self.changed.get_or_insert(now);
            if quiet < PAUSE && waited < LONGEST && !(typing && self.shown.typed(&next)) {
                return Some((PAUSE - quiet).min(LONGEST - waited));
            }
            // AT-SPI reports the difference between two texts by their shared
            // start and end. Remove the rows that scrolled away first, so that
            // the next difference holds the new rows alone.
            if cfg!(target_os = "linux")
                && let Some(rest) = self.shown.scrolled(&next)
            {
                self.shown = rest;
                return Some(Duration::from_millis(16));
            }
            self.news = self.unread(&next);
        }
        self.latest.get_or_insert(now);
        self.changed = None;
        self.shown = next;
        None
    }

    /// Output since the last call, limited to its last lines.
    fn unread(&mut self, next: &Screen) -> Option<String> {
        if !next.flows {
            return None;
        }
        let row = next.caret_row();
        let end = next.top + row + 1;
        let lines = &next.text.lines;
        let old = &self.shown.text.lines;
        let first = if end > self.spoken {
            self.spoken
        } else if self.shown.typed(next) {
            return None;
        } else if end == self.spoken && self.shown.top == next.top {
            // A completion or an earlier command on the same row.
            row + next.top
        } else {
            // The screen was cleared.
            let same = lines[..=row].iter().zip(old);
            let same = same.take_while(|(a, b)| a == b).count();
            if same > row {
                return None; // Only the cursor moved up.
            }
            next.top + same
        };
        self.spoken = end;
        let hidden = next.top.saturating_sub(first);
        let rows = &lines[first.saturating_sub(next.top).min(row + 1)..=row];
        let mut spoken: Vec<_> = rows
            .iter()
            .map(|line| line.text.trim())
            .filter(|text| !text.is_empty())
            .collect();
        let count = hidden + spoken.len();
        spoken.drain(..spoken.len().saturating_sub(SPOKEN_LINES));
        let mut text = spoken.join("\n");
        let cut = text.chars().count().saturating_sub(SPOKEN_CHARS);
        text = text.chars().skip(cut).collect();
        if count > SPOKEN_LINES {
            text = format!("{}\n{text}", msg("{} lines", &[&count]));
        }
        (!text.is_empty()).then_some(text)
    }
}

/// The state of one pane for assistive technology.
#[derive(Default)]
pub struct Speech {
    reader: Reader,
    frame: Option<Rc<Frame>>,
    /// When the user last sent something to the terminal.
    pub typed: Option<Instant>,
    /// The terminal reads a line that it does not show.
    secret: bool,
    cells: Rc<Cell<Cells>>,
    timer: Option<Task<()>>,
    notice: Option<String>,
    /// The selected answer of a paste review.
    answer: Option<&'static str>,
    /// The last Chat section that was read or was there before.
    section: Option<Option<String>>,
    /// The conversation that it belongs to.
    session: Option<crate::worker::SessionKey>,
    /// The view of OpenCode that it belongs to.
    view: usize,
    said: Option<(u64, String)>,
    count: u64,
}

impl Speech {
    pub(super) fn say(&mut self, text: String) {
        self.count += 1;
        self.said = Some((self.count, text));
    }

    /// The pane is hidden. Keep only the last notice that the user heard.
    pub fn rest(&mut self) {
        *self = Self {
            notice: self.notice.take(),
            ..Self::default()
        };
    }

    /// Read a new notice once the user is there to hear it. Without one before,
    /// this pane has just begun to speak. Nothing interrupts a password, except
    /// the end of the connection.
    fn notify(&mut self, notice: &str, heard: bool, offline: bool) {
        if self.notice.as_deref() == Some(notice) || !heard && self.notice.is_some() {
            return;
        }
        let first = self.notice.replace(notice.to_owned()).is_none();
        if !first && (offline || !self.secret) && !notice.is_empty() {
            self.say(crate::i18n::tr(notice).to_owned());
        }
    }

    /// Keep the position of the terminal for the next tree.
    pub fn locate(&self) -> impl Fn(Point<Pixels>) + 'static + use<> {
        let cells = self.cells.clone();
        move |origin| {
            cells.set(Cells {
                origin,
                ..cells.get()
            })
        }
    }

    fn terminal(&self) -> Stateful<Div> {
        // Give out no text at all here. A node of its own makes a screen reader
        // say when the hidden line starts and ends.
        if self.secret {
            return div()
                .id("password")
                .role(Role::PasswordInput)
                .aria_label(crate::i18n::tr("Password"));
        }
        let text = self.reader.shown.text.clone();
        let cells = self.cells.clone();
        div()
            .id("terminal")
            .role(Role::Terminal)
            .a11y_synthetic_children(move |tree| text.place(Some(cells.get()), tree))
    }

    /// A line that is announced and otherwise takes no room.
    pub fn announcement(&self) -> Option<impl IntoElement + use<>> {
        let (id, text) = self.said.as_ref()?;
        Some(said(text.clone(), Live::Polite).id(("announcement", *id)))
    }
}

/// A reply with the name of its author, which does not count for the limit.
pub(crate) fn reply(speaker: &str, text: &str) -> String {
    format!("{speaker}: {}", excerpt(text))
}

fn excerpt(text: &str) -> String {
    match text.char_indices().nth(SPOKEN_CHARS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

impl Client {
    /// Bring the text for assistive technology up to date before a paint.
    pub fn update_speech(&mut self, window: &Window, cx: &mut Context<Self>) {
        if !window.is_a11y_active() {
            self.speech = None;
            return;
        }
        let mut speech = self.speech.take().unwrap_or_default();
        let heard = self.active && window.is_window_active();
        speech.timer = None;
        let secret = self.frame.mode("hidden_input");
        if secret {
            // Start again after this row, without the text from before.
            let row = self.frame.cursor.map_or(0, |(_, y)| y);
            speech.reader = Reader {
                spoken: self.frame.top() + row + 1,
                ..Reader::default()
            };
            speech.frame = None;
            speech.said = None;
        } else {
            let fresh = !speech
                .frame
                .as_ref()
                .is_some_and(|frame| Rc::ptr_eq(frame, &self.frame));
            speech.frame = Some(self.frame.clone());
            let now = Instant::now();
            let typing = speech.typed.is_some_and(|at| now - at < ECHO);
            let screen = Screen::new(&self.frame, |row| self.grid.range(&self.frame, row));
            if let Some(wait) = speech.reader.follow(screen, fresh, typing, now) {
                speech.timer = Some(cx.spawn(async move |page, cx| {
                    async_io::Timer::after(wait).await;
                    let _ = page.update(cx, |_, cx| cx.notify());
                }));
            }
            if let Some(news) = speech.reader.news.take()
                && ANNOUNCE_OUTPUT
                && heard
                && !self.in_chat()
            {
                speech.say(news);
            }
        }
        speech.secret = secret;
        let Metrics { cw, ch, .. } = self.grid.metrics;
        speech.cells.set(Cells {
            width: cw,
            height: ch,
            scale: window.scale_factor(),
            ..speech.cells.get()
        });
        if self.in_chat() {
            let chat = self.chat.as_ref().unwrap();
            // OpenCode can show the same conversation again, with new numbers.
            if chat.state.left(speech.session) || chat.state.view != speech.view {
                speech.section = None;
            }
            speech.session = chat.state.session;
            speech.view = chat.state.view;
            // Only OpenCode has numbered views and says when one is loaded.
            let loading =
                chat.state.view != 0 && chat.live.as_ref().is_some_and(|live| !live.ready);
            let last = speech.section.take();
            let first = last.is_none();
            let (end, reply) = self.conversation.unread_reply(
                last.flatten().as_deref(),
                chat.state.idle,
                &chat.harness.title,
            );
            // Messages that still load are not new either.
            speech.section = (!loading).then_some(end);
            if let Some(reply) = reply.filter(|_| !first && heard) {
                speech.say(reply);
            }
        } else {
            speech.section = None;
        }
        let offline = matches!(self.mode, crate::Mode::Disconnected);
        speech.notify(&self.notice, heard, offline);
        // The answers are in the title bar, outside of the terminal with the focus.
        let answer = match self.mode {
            crate::Mode::Review { paste: true, .. } => Some("Paste once"),
            crate::Mode::Review { .. } => Some("Cancel"),
            _ => None,
        };
        let before = speech.answer;
        if heard {
            speech.answer = answer;
        }
        if let Some(answer) = answer.filter(|_| heard && before != answer) {
            let answer = crate::i18n::tr(answer).to_owned();
            speech.say(match before {
                Some(_) => answer,
                None => format!("{} {answer}", crate::i18n::tr(&self.notice)),
            });
        }
        if !heard {
            // Do not announce an old line again when this pane comes back.
            speech.said = None;
        }
        self.speech = Some(speech);
    }

    /// Give the terminal a node with its text while one is wanted.
    pub fn speaking_grid(&self, grid: Div) -> Div {
        // In a preview beside the draft the pane would no longer contain the draft.
        let keys = self.menu.is_none() && (!self.in_chat() || self.original_active());
        let Some(speech) = &self.speech else {
            return grid;
        };
        div().flex().flex_col().flex_1().min_h_0().child(
            speech
                .terminal()
                .when(!speech.secret, |s| {
                    s.aria_label(format!("PTY {}", self.view.id))
                })
                .when(keys, |s| s.track_focus(&self.focus))
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .child(grid),
        )
    }
}

#[cfg(test)]
mod coverage;

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(top: usize, rows: &[&str]) -> Screen {
        let lines: Vec<_> = rows.iter().map(|row| Line::written(row)).collect();
        let row = lines.len() - 1;
        Screen {
            top,
            flows: true,
            text: Text {
                caret: Some((row, lines[row].chars.len())),
                selection: None,
                lines,
            },
        }
    }

    fn texts(screen: &Screen) -> Vec<&str> {
        screen.text.lines.iter().map(|l| l.text.as_str()).collect()
    }

    fn run(x: usize, text: &str, width: usize) -> Run {
        Run(
            x,
            text.into(),
            Default::default(),
            Default::default(),
            0,
            width,
            Default::default(),
        )
    }

    #[test]
    fn a_notice_waits_for_the_user() {
        let mut speech = Speech::default();
        speech.notify("Old", false, false);
        speech.notify("Old", true, false);
        speech.notify("Offline", false, false);
        assert!(speech.said.is_none());
        speech.notify("Offline", true, false);
        assert_eq!(speech.said, Some((1, "Offline".into())));
        speech.notify("Offline", true, false);
        assert_eq!(speech.count, 1);
        // The same after the tab was hidden.
        speech.rest();
        speech.notify("Offline", true, false);
        assert!(speech.said.is_none());
        speech.rest();
        speech.notify("Connected", true, false);
        assert_eq!(speech.said, Some((1, "Connected".into())));
        // At a hidden password prompt.
        speech.secret = true;
        speech.notify("Old", true, false);
        assert_eq!(speech.count, 1);
        speech.notify("Offline", true, true);
        assert_eq!(speech.said, Some((2, "Offline".into())));
    }

    #[test]
    fn a_reply_is_cut_after_characters() {
        let text = "字".repeat(SPOKEN_CHARS);
        assert_eq!(reply("Claude", &text), format!("Claude: {text}"));
        let long = format!("{text}字");
        assert_eq!(reply("Claude", &long), format!("Claude: {text}…"));
    }

    #[test]
    fn cells_become_characters_with_gaps_wide_glyphs_and_the_caret() {
        let line = Line::cells(
            &[run(2, "ab", 2), run(6, "中", 2), run(8, "  ", 2)],
            0,
            false,
        );
        assert_eq!(line.text, "  ab  中");
        assert_eq!(
            (line.at(2), line.at(6), line.at(7), line.at(40)),
            (2, 6, 6, 7)
        );
        // The space after a prompt stays while the caret is behind it.
        let line = Line::cells(&[run(0, "$         ", 10)], 2, false);
        assert_eq!((line.text.as_str(), line.at(2)), ("$ ", 2));
    }

    #[test]
    fn offsets_of_a_field_count_whole_graphemes_in_lines() {
        let text = "a👩‍💻\n\n中文";
        let field = Text::field(text, Some(text.len()), 1..text.find('文').unwrap());
        assert_eq!(field.lines.len(), 3);
        assert_eq!(field.caret, Some((2, 2)));
        assert_eq!(field.selection, Some(((0, 1), (2, 1))));
        assert_eq!(Text::field("", Some(0), 0..0).caret, Some((0, 0)));
    }

    #[test]
    fn typing_is_shown_at_once_and_output_when_it_pauses() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut reader = Reader::default();
        assert!(
            reader
                .follow(screen(0, &["$ "]), true, true, at(0))
                .is_none()
        );
        assert!(
            reader
                .follow(screen(0, &["$ l"]), true, true, at(1))
                .is_none()
        );
        assert_eq!(
            (texts(&reader.shown), reader.news.take()),
            (vec!["$ l"], None)
        );
        let done = screen(0, &["$ ls", "one", "two", "$ "]);
        assert_eq!(reader.follow(done.clone(), true, true, at(2)), Some(PAUSE));
        assert_eq!(texts(&reader.shown), ["$ l"]);
        assert!(reader.follow(done, false, true, at(102)).is_none());
        assert_eq!(reader.news.take().unwrap(), "one\ntwo\n$");
    }

    #[test]
    fn a_spinner_does_not_count_as_typing() {
        let start = Instant::now();
        let mut reader = Reader::default();
        reader.follow(screen(0, &["10%"]), true, false, start);
        let mut shown = 0;
        for step in 1..=60 {
            let row = format!("{}%", 10 + step);
            let now = start + Duration::from_millis(80 * step);
            let wait = reader.follow(screen(0, &[&row]), true, false, now);
            shown += usize::from(wait.is_none());
        }
        assert_eq!(shown, 0);
    }

    #[test]
    fn a_flood_is_read_now_and_then_and_never_whole() {
        let start = Instant::now();
        let mut reader = Reader::default();
        reader.follow(screen(0, &["$ "]), true, false, start);
        let mut shown = 0;
        for step in 1..=1200 {
            let rows: Vec<_> = (0..40).map(|i| format!("line {}", step * 40 + i)).collect();
            let rows: Vec<_> = rows.iter().map(String::as_str).collect();
            let now = start + Duration::from_millis(10 * step as u64);
            reader.follow(screen(step * 40, &rows), true, false, now);
            if let Some(news) = reader.news.take() {
                shown += 1;
                assert_eq!(news.lines().count(), SPOKEN_LINES + 1, "{news}");
                assert!(news.starts_with(char::is_numeric), "{news}");
            }
        }
        assert_eq!(shown, 2);
    }

    #[test]
    fn scrolling_first_drops_the_old_rows_for_at_spi() {
        let old = screen(5, &["a", "b", "c"]);
        let new = screen(6, &["b", "c", "d"]);
        let rest = old.scrolled(&new).unwrap();
        assert_eq!((rest.top, texts(&rest)), (6, vec!["b", "c"]));
        assert_eq!(rest.text.caret, Some((1, 1)));
        assert!(old.scrolled(&screen(9, &["x"])).is_none());
        assert!(new.scrolled(&old).is_none());
    }

    #[test]
    fn a_cleared_screen_reads_its_new_text_and_full_screen_programs_stay_quiet() {
        let mut reader = Reader {
            shown: screen(0, &["$ x", "one", "$ "]),
            spoken: 3,
            ..Default::default()
        };
        assert_eq!(reader.unread(&screen(0, &["new"])).unwrap(), "new");
        let mut full = screen(0, &["menu", "row"]);
        full.flows = false;
        assert!(reader.unread(&full).is_none());
    }

    #[test]
    fn equal_texts_have_different_ids() {
        let id = |element: &dyn Fn() -> Option<ElementId>| element();
        let name = id(&|| gpui::Element::id(&text("Import")));
        let button = id(&|| gpui::Element::id(&text("Import")));
        assert!(name.is_some() && name != button);
        // A button is named after its text too.
        assert_ne!(name, Some("Import".into()));
    }
}
