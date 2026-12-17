//! Optional VT metadata. Coordinates are physical cells relative to the viewport.
use serde::{Deserialize, Serialize};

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
