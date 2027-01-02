//! Private boundary between one managed ACP process and the local Chat.
//! Only the helper speaks JSON-RPC. A transcript cannot answer an approval.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Prompt {
        after: usize,
        text: String,
    },
    Cancel {
        turn: usize,
    },
    Exit {
        turn: usize,
    },
    Inspect {
        key: u64,
    },
    Decide {
        key: u64,
        allow: bool,
    },
    /// Only for the TUI of OpenCode, where others can change the conversation.
    /// `view` is the number of the view that the user saw, and `agent` the one
    /// that the TUI has selected, if its screen shows it.
    Send {
        view: usize,
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<String>,
    },
    Stop {
        view: usize,
    },
    /// The user reloaded Chat, so look for the service of OpenCode again.
    Refresh,
    /// Without answers the question is dismissed.
    Answer {
        key: u64,
        answers: Option<Map<String, Value>>,
    },
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Reply {
    Accepted,
    Review(Review),
    Question(Question),
    /// Nothing happened, and a repetition makes no sense.
    Rejected(String),
    /// Nothing happened, because the helper had no time.
    Busy(String),
    /// It may have happened. Never repeat it.
    Unknown,
}

/// Questions that the agent asks together. One answer settles them all.
#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Question {
    pub key: u64,
    pub fields: Vec<Field>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Field {
    pub key: String,
    pub title: String,
    pub text: String,
    pub options: Vec<Choice>,
    pub several: bool,
    /// The user can type another answer.
    pub custom: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub struct Choice {
    pub value: Value,
    pub label: String,
    pub detail: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Review {
    pub key: u64,
    /// What to know besides the fields.
    pub detail: String,
    /// Labels and values. Only the label column can name a field.
    /// Older helpers put everything into the detail.
    #[serde(default)]
    pub fields: Vec<(String, String)>,
    /// Older windows know only the detail. The new name makes them refuse a
    /// request that they would show without its command.
    #[serde(rename = "allowed", alias = "can_allow")]
    pub can_allow: bool,
}

/// One complete snapshot. Context and cost describe the session; token counts
/// describe the last reported turn. Plans include counts only.
#[derive(Debug, Default, PartialEq, Clone, Serialize, Deserialize)]
pub struct Status {
    pub model: Option<String>,
    pub mode: Option<String>,
    pub effort: Option<String>,
    pub used: Option<u64>,
    pub size: Option<u64>,
    pub input: Option<u64>,
    pub output: Option<u64>,
    pub total: Option<u64>,
    pub cost: Option<String>,
    /// In progress, completed, total.
    pub plan: Option<[usize; 3]>,
    /// Distinct child sessions seen this turn, including background activity.
    pub children: Option<usize>,
    /// Only known when the peer explicitly reports child lifecycles.
    pub running_children: Option<usize>,
    /// Running and pending tool calls, including any forwarded from children.
    pub tools: Option<[usize; 2]>,
}

// The event file belongs to one session. A call keeps one shortened line that
// can hold a command, paths or the agent's title. Store neither permission
// arguments nor RPC ids, other tool input, tool results, private reasoning or
// the user's prompt.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum Event {
    Ready,
    Status(Status),
    Submitted,
    Text {
        id: String,
        text: String,
    },
    Tool {
        id: String,
        /// The kind of the call.
        title: Option<String>,
        status: Option<String>,
        /// Only when it changed. Older helpers never send it, and older
        /// windows ignore it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        line: Option<String>,
        /// This starts a call. In a later turn it is another one, even with
        /// the same ID. Older helpers never say it, and older windows ignore it.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        started: bool,
    },
    Permission(u64),
    Resolved(u64),
    Cancelling,
    /// The reason is `failed` if the agent refused the prompt or could not
    /// answer it. Next to `data`, `error` then says why. Older windows ignore it.
    Finished(String),
    /// The connection to the agent ended.
    Failed(String),
}
