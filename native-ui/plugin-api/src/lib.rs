//! Typed Reader interface shared by the host and local Rust plugins.
//! Run a standalone executable with [serve]. Reserve stdout for the protocol.
//! Choose a viewport with explicit draft transformations or a read-only event log.
//! Screen requests may be coalesced or repeated, including on scroll and reload.
pub mod harness;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Request {
    /// Visible logical lines after terminal parsing and soft-wrap joining.
    Screen { lines: Vec<String> },
    /// Only for an explicit --events binding. First batch after opening a
    /// Reader includes existing records. Reload may replay the whole file.
    /// No terminal lines, draft requests, or input authority on this path.
    Events {
        initial: bool,
        records: Vec<serde_json::Value>,
    },
    /// Transform is None. A named action receives the draft, a section's
    /// body, or just the matching text of an inline button.
    Draft {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        action: Option<String>,
        /// Present only on explicit form submission, never on a screen refresh.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        fields: FormValues,
    },
}

pub type FormValues = BTreeMap<String, FieldValue>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FieldValue {
    Text(String),
    Checked(bool),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub id: String,
    pub label: String,
    #[serde(flatten)]
    pub control: Control,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Control {
    /// First value selected initially. Submit the selected string.
    Choice { options: Vec<String> },
    Toggle {
        #[serde(default)]
        checked: bool,
    },
    Text {
        #[serde(default)]
        placeholder: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SectionAction {
    #[serde(flatten)]
    pub button: DraftAction,
    /// No fields means a single-click action. Otherwise the host opens a form.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Field>,
}

/// One range of text, addressed by Unicode scalar offsets, end exclusive.
/// Copy uses a pair on the wire. An action can optionally keep Copy beside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Link {
    Copy(usize, usize),
    Action {
        start: usize,
        stop: usize,
        #[serde(default)]
        copy: bool,
        #[serde(flatten)]
        action: Box<SectionAction>,
    },
}

impl Link {
    pub fn bounds(&self) -> (usize, usize) {
        match self {
            Self::Copy(start, stop) | Self::Action { start, stop, .. } => (*start, *stop),
        }
    }

    pub fn copies(&self) -> bool {
        matches!(self, Self::Copy(..) | Self::Action { copy: true, .. })
    }

    pub fn action(&self) -> Option<&SectionAction> {
        match self {
            Self::Copy(..) => None,
            Self::Action { action, .. } => Some(action),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Block {
    /// body, markdown, title, label, code, accent, added or removed.
    pub style: String,
    pub text: String,
    /// Ordered, disjoint ranges on grapheme boundaries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DraftAction {
    /// Stable ASCII identifier returned in [Request::Draft].
    pub id: String,
    /// Short button caption. Actions can only transform the local draft.
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityState {
    Pending,
    Started,
    Running,
    /// An end event was observed. It need not imply success.
    Finished,
    Failed,
    Attention,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SectionKind {
    Card,
    Code,
    Diff,
    /// Display only. The host never derives input or approval from a state.
    Activity {
        state: ActivityState,
        /// A measured percentage (0..=100). Omit when unknown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        progress: Option<u8>,
    },
}

/// A copyable summary value. The source remains in the section's blocks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    pub label: String,
    pub value: String,
    /// Start a full-width row instead of sharing space with other facts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wide: bool,
}

/// Group consecutive blocks. Sections are sorted, nonempty and never overlap.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    /// Stable within the projection. A change to the contents reopens a fold.
    pub id: String,
    pub title: String,
    #[serde(flatten)]
    pub kind: SectionKind,
    /// Zero-based index in Screen::blocks, independent of PTY coordinates.
    pub start: usize,
    pub count: usize,
    /// Responsive columns between the header and the source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<Fact>,
    /// Screen plugins only. Each button can open its own form.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<SectionAction>,
}

/// The application owns the editor buffer, IME, clipboard and paste confirmation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Composer {
    pub label: String,
    pub placeholder: String,
    /// Requested number of text rows, from 1 to 8. Clamped to available space.
    pub rows: u8,
    #[serde(default)]
    pub monospace: bool,
    /// Prefer a side-by-side editor when the window is wide enough.
    #[serde(default)]
    pub side: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub blocks: Vec<Block>,
    pub readonly: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sections: Vec<Section>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<DraftAction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composer: Option<Composer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Reply {
    Screen(Screen),
    Draft { text: String },
}

/// Serve requests in order until the Reader closes. No GUI or async runtime needed.
pub fn serve(mut handle: impl FnMut(Request) -> Result<Reply, String>) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let request = serde_json::from_str(&line?)?;
        let response = match handle(request) {
            Ok(reply) => (None, Some(reply)),
            Err(reason) => (Some(reason), None),
        };
        serde_json::to_writer(&mut out, &response)?;
        writeln!(out)?;
        out.flush()?;
    }
    Ok(())
}
