//! Typed Reader interface shared by the host and local Rust plugins.
//! Run a standalone executable with [serve]. Reserve stdout for the protocol.
//! A plugin sees visible text and explicitly requested draft transformations.
//! Screen requests may be coalesced or repeated, including on scroll and reload.
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, Write};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Request {
    /// Visible logical lines after terminal parsing and soft-wrap joining.
    Screen { lines: Vec<String> },
    /// A user clicked Transform (None) or a plugin-defined draft action.
    Draft {
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        action: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Block {
    /// body, title, label, code, accent, added or removed.
    pub style: String,
    pub text: String,
    /// Copy ranges in Unicode scalar offsets, end exclusive, on grapheme boundaries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<(usize, usize)>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DraftAction {
    /// Stable ASCII identifier returned in [Request::Draft].
    pub id: String,
    /// Short button caption. Actions can only transform the local draft.
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Reply {
    Screen {
        blocks: Vec<Block>,
        readonly: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        actions: Vec<DraftAction>,
    },
    Draft {
        text: String,
    },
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
