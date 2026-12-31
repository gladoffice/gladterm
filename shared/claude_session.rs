//! Claude can change its conversation in the same process. Its hooks go on
//! reporting to the same journal. The Chat reader and the journal must agree on
//! which rows belong to the conversation on screen.
use serde_json::Value;

const LEFT: usize = 64;

#[derive(Debug, PartialEq)]
pub enum Row {
    Own,
    /// The first row after `/resume`, `/clear` or `/branch`.
    Switched,
    /// A late hook of a conversation that is no longer on screen.
    Late,
    /// `/fork` or `/background` started a copy in the background. Terminal may
    /// show it now, or a list of agents. Only a Chat that notices this in
    /// another way can go on. An older one stops at this row.
    Copy,
}

#[derive(Clone, Default)]
pub struct Sessions {
    now: Option<String>,
    pub left: Vec<String>,
}

impl Sessions {
    /// Go on after a checkpoint, which names the conversations left before it.
    pub fn with_left(left: Vec<String>) -> Self {
        Self { now: None, left }
    }

    /// None for a conversation that did not follow from the one on screen, such
    /// as that of a second program, whose start has no source.
    pub fn follow(&mut self, row: &Value) -> Option<Row> {
        if row["copy"] == true {
            return Some(Row::Copy);
        }
        let id = row["session_id"].as_str().filter(|id| !id.is_empty())?;
        let Some(now) = &mut self.now else {
            self.now = Some(id.into());
            return Some(Row::Own);
        };
        if now == id {
            return Some(Row::Own);
        }
        if row["event"] == "ready" && row["source"].as_str().is_some_and(switches) {
            let old = std::mem::replace(now, id.into());
            self.left.retain(|other| other != id);
            self.left.push(old);
            self.left.drain(..self.left.len().saturating_sub(LEFT));
            return Some(Row::Switched);
        }
        self.left.iter().any(|old| old == id).then_some(Row::Late)
    }
}

/// Whether a session with this source can follow another one in one process.
/// A copy in the background also reports `fork`. The launcher marks it instead.
pub fn switches(source: &str) -> bool {
    matches!(source, "resume" | "clear" | "fork")
}
