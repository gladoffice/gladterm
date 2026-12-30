//! Which prompts of Codex get a number. Chat and the journal must count alike,
//! because a journal that was shortened tells Chat only the last number.
use serde_json::Value;

#[derive(Default)]
pub struct Messages {
    // The turn has its message, or began to work without one.
    begun: bool,
    // An item reports its start and its end.
    last: Option<String>,
}

impl Messages {
    pub fn turn(&mut self) {
        self.begun = false;
    }

    /// The first message of a turn has the number of the turn. Every later one
    /// steers it and needs its own, which this says. None if nobody wrote.
    /// `first` marks an item that arrives before any turn is known.
    pub fn read(&mut self, name: &str, row: &Value, first: bool) -> Option<bool> {
        let work = name.starts_with("item/") && !name.ends_with("/requestApproval");
        if !work && name != "turn/completed" {
            return None;
        }
        match row["item"].as_str() {
            Some("userMessage") => {
                let id = row["itemId"].as_str();
                if row["automatic"] == true || self.last.as_deref() == id {
                    return None;
                }
                self.last = id.map(str::to_owned);
            }
            // These start without a message.
            Some("enteredReviewMode") => return None,
            Some("contextCompaction") if first => return None,
            // The message of this turn is lost.
            _ if first => {}
            _ => {
                self.begun |= name == "item/started";
                return None;
            }
        }
        Some(std::mem::replace(&mut self.begun, true))
    }
}
