//! Managed JSONL format. Checkpoints begin with a fixed-width offset so a
//! reader can locate the retained suffix without parsing any previous events.
pub const PREFIX: &[u8] = br#"{"base":""#;
pub const DIGITS: usize = 20;
pub const LINE: usize = 1024 * 1024;
pub const LIMIT: usize = 16 * LINE;
