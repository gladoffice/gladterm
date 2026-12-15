//! Private boundary between one managed ACP process and the local Chat.
//! Only the helper speaks JSON-RPC. A transcript cannot answer an approval.
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Prompt { after: usize, text: String },
    Cancel { turn: usize },
    Inspect { key: u64 },
    Decide { key: u64, allow: bool },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Reply {
    Accepted,
    Review(Review),
    Rejected(String),
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Review {
    pub key: u64,
    pub detail: String,
    pub can_allow: bool,
}

// The event file belongs to one session. Store neither permission arguments
// nor RPC ids, raw tool results, private reasoning or the user's prompt.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum Event {
    Ready,
    Submitted,
    Text {
        id: String,
        text: String,
    },
    Tool {
        id: String,
        title: Option<String>,
        status: Option<String>,
    },
    Permission(u64),
    Resolved(u64),
    Cancelling,
    Finished(String),
    Failed(String),
}
