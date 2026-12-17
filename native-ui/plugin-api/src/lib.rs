//! Chat event and display types shared by the adapter and desktop.
pub mod harness;
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Link {
    Copy(usize, usize),
}
impl Link {
    pub fn bounds(&self) -> (usize, usize) {
        let Self::Copy(a, b) = self;
        (*a, *b)
    }
    pub fn copies(&self) -> bool {
        true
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
}
