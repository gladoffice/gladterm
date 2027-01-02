//! What the observer of the OpenCode TUI records for Chat. The names that it
//! shares with `acp::Event` mean the same there.
use super::acp::Status;
use serde::{Deserialize, Serialize};

// The event file is in the private folder of one session. Other than Claude
// Code and Codex, OpenCode has no transcript that Chat could read, so this one
// holds the user's messages too. It never holds the contents of a permission
// request, tool results, reasoning or the password of the service.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum Event {
    /// The TUI shows this conversation now, or none yet. Everything before
    /// belongs to the previous view.
    View {
        view: usize,
        session: Option<String>,
        /// A subagent, or another conversation that takes no message.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        readonly: bool,
        /// Where the conversation works. The program itself stays where it
        /// started.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        directory: Option<String>,
    },
    /// The conversation started before the messages that follow.
    Earlier,
    /// A message of the user from before this view.
    Said(String),
    /// A new message. The view is repeated for a log that starts here.
    Submitted {
        view: usize,
        session: String,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        directory: Option<String>,
    },
    /// Messages that wait for the end of the turn.
    Queue(Vec<String>),
    /// Everything recorded so far is history, and the prompt is free.
    Ready,
    Working,
    Status(Status),
    /// The next part of a reply.
    Text {
        id: String,
        text: String,
    },
    /// The whole part of a reply, which replaces all pieces.
    Reply {
        id: String,
        text: String,
    },
    Tool(Tool),
    /// The result of a background task arrived.
    Note(String),
    /// The conversation went on in another folder. What is above this was
    /// written in `from`.
    Moved {
        from: Option<String>,
        to: String,
    },
    Compacted,
    /// An earlier turn ended this way.
    Interrupted,
    /// An error that the TUI shows in the conversation.
    Notice(String),
    Permission(u64),
    Resolved(u64),
    /// `end_turn`, `cancelled` or `failed`.
    Finished(String),
    /// Chat cannot follow the TUI now. The next view ends this.
    Issue(String),
}

/// The most lines counted for one call, so that the sum of many calls fits.
pub const MOST: usize = u32::MAX as usize;

/// A call with the line that the TUI shows for it.
#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Tool {
    pub id: String,
    pub name: String,
    /// `pending`, `in_progress`, `completed` or `failed`, like in ACP.
    pub status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub line: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub error: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub added: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub removed: usize,
    /// Each question with its answers.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub answers: String,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}
