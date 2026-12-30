//! Read-only host snapshot. No screen text, arguments, prompts or event paths.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Overview {
    pub instance: String,
    pub sessions: Vec<Summary>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Summary {
    pub id: u64,
    pub pid: u32,
    pub controlled: bool,
    pub directory: Option<String>,
    pub workspace: Option<String>,
    pub program: Option<String>,
    pub agent: Option<String>,
    pub state: State,
    /// Offset of the last significant event, so two fast turns are distinct.
    pub notice: Option<(u64, State)>,
    /// The program reported the state. Otherwise it is a guess from the screen
    /// or unknown. An older service does not say.
    #[serde(default)]
    pub certain: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Running,
    Unknown,
    Ready,
    Working,
    Approval,
    Blocked,
    Completed,
    Interrupted,
    Failed,
    Unavailable,
    Exited,
}
