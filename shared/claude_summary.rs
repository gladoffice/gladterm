//! Claude shows a short progress update while it works. No hook carries it.
//! The transcript stores the update as thinking text with display "updates".
use serde_json::Value;

pub const ID: &str = "summary-";

/// Return only text that Claude itself displays, never private reasoning.
pub fn text(row: &Value) -> Option<String> {
    if row["type"] != "assistant"
        || row["isSidechain"] == true
        || row["thinkingDisplay"] != "updates"
    {
        return None;
    }
    let text = row["message"]["content"]
        .as_array()?
        .iter()
        .filter(|block| block["type"] == "thinking")
        .filter_map(|block| block["thinking"].as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    (!text.is_empty()).then_some(text)
}
