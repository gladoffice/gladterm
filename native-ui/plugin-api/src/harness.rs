//! Semantic events for a single managed Chat. An external Rust launcher can
//! append these as JSONL and use an identity Lua handler. No event writes input.
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Record {
    pub session: String,
    #[serde(flatten)]
    pub event: Event,
}

/// IDs are scoped to one session. Message is a final snapshot (replaces any
/// deltas), MessageEnd closes a delta stream without replacing its text.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    Idle,
    Busy,
    Interrupted,
    Failed,
    Submitted {
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    #[serde(rename = "message.delta")]
    MessageDelta {
        id: String,
        text: String,
    },
    #[serde(rename = "message.end")]
    MessageEnd {
        id: String,
    },
    Message {
        id: String,
        text: String,
    },
    Tool {
        id: String,
        name: String,
        phase: String,
    },
    Permission {
        id: String,
    },
    Resolved {
        id: String,
    },
}
