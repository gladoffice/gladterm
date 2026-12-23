//! Optional VT metadata. Coordinates are physical cells relative to the viewport.
use serde::{Deserialize, Serialize};

/// The size of a cell in pixels that programs learn from the service. Every
/// window draws cells in its own size and converts pixels to this one, so they
/// mean the same after a change of the font, the scale or the computer.
pub const CELL: (u16, u16) = (9, 19);

// Run style bits 5–7 distinguish extended SGR underlines. All forms also
// set bit 2 so plain renderers continue to display an underline.
pub mod underline {
    pub const SINGLE: u8 = 4;
    pub const DOUBLE: u8 = SINGLE | 1 << 5;
    pub const CURLY: u8 = SINGLE | 2 << 5;
    pub const DOTTED: u8 = SINGLE | 3 << 5;
    pub const DASHED: u8 = SINGLE | 4 << 5;
}

#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Terminal {
    pub keyboard: u8,
    pub modify_keys: u8,
    pub directory: Option<String>,
    pub prompts: Vec<i32>,
    pub phase: Option<char>,
    pub command_exit: Option<i32>,
    pub report: Option<Report>,
    pub progress: Option<(u8, u8)>,
    pub message: Option<String>,
    pub links: Vec<Link>,
    pub images: Vec<Placement>,
    /// Counts copy requests. Only the controlling window can read the text.
    pub copies: u64,
    /// A program in this terminal reported how to resume it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub resumable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub state: crate::overview::State,
    pub progress: Option<u8>,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Link {
    pub row: usize,
    pub start: usize,
    pub end: usize,
    pub uri: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub key: u64,
    pub x: usize,
    pub y: i32,
    pub cols: usize,
    pub rows: usize,
    pub z: i32,
    pub format: u32,
    pub width: u32,
    pub height: u32,
}
