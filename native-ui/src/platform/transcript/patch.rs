//! Read a single edit on demand. Only the displayed lines leave the reader.
use super::{Claude, WINDOW, tail};
use crate::worker::rich::diff;
use serde_json::Value;
use std::path::Path;

pub(crate) struct Patch {
    pub lines: Vec<String>,
    pub cut: bool,
}

impl Patch {
    /// The first lines of it.
    pub fn new(all: impl IntoIterator<Item = String>) -> Self {
        let mut patch = Self {
            lines: Vec::new(),
            cut: false,
        };
        let mut left = 32 * 1024;
        for line in all {
            if patch.lines.len() == 120 || line.len() >= left {
                patch.cut = true;
                break;
            }
            left -= line.len();
            patch.lines.push(line);
        }
        patch
    }
}

pub(super) const CUT_SHORT: &str = "Transcript search cut short. Call not found in the last 4 MiB.";
const UNREADABLE: &str = "Cannot read the Claude Code transcript.";
pub(super) const UNKNOWN: &str = "No readable patch for this call.";

pub(crate) fn read(group: Option<u32>, session: &str, id: &str) -> Result<Patch, &'static str> {
    let claude = group
        .and_then(Claude::locate)
        .filter(|c| !c.parked && c.id() == session && c.has_transcript())
        .ok_or(UNREADABLE)?;
    find(&claude.log, id)
}

fn find(log: &Path, id: &str) -> Result<Patch, &'static str> {
    let mut found = None;
    let mut offset = None;
    tail(log, &mut offset, &["tool_result"], |row, _| {
        if row["type"] != "user" || row["isSidechain"] == true || row["isMeta"] == true {
            return;
        }
        let Some(blocks) = row["message"]["content"].as_array() else {
            return;
        };
        let mut results = blocks.iter().filter(|b| b["type"] == "tool_result");
        let Some(block) = results.next().filter(|b| b["tool_use_id"] == id) else {
            return;
        };
        // One result object belongs to the whole row.
        found = Some(
            if found.is_some() || results.next().is_some() || block["is_error"] == true {
                Err(UNKNOWN)
            } else {
                parse(&row["toolUseResult"]).ok_or(UNKNOWN)
            },
        );
    })
    .map_err(|_| UNREADABLE)?;
    found.unwrap_or(Err(if offset > Some(WINDOW) {
        CUT_SHORT
    } else {
        "Call not found in the transcript."
    }))
}

fn parse(result: &Value) -> Option<Patch> {
    let path = result["filePath"].as_str()?;
    let hunks = result["structuredPatch"].as_array()?;
    if path.is_empty() {
        return None;
    }
    let mut patch = Patch {
        lines: Vec::new(),
        cut: false,
    };
    let mut left = 32 * 1024;
    if hunks.is_empty() {
        // A new file has its text instead of a patch.
        let text = result["content"]
            .as_str()
            .filter(|_| result["type"] == "create")?;
        for line in text.lines() {
            if patch.lines.len() == 120 || line.len() >= left {
                patch.cut = true;
                break;
            }
            left -= line.len() + 1;
            patch.lines.push(format!("+{line}"));
        }
        return Some(patch);
    }
    for h in hunks {
        let header = format!(
            "@@ -{},{} +{},{} @@",
            h["oldStart"].as_u64()?,
            h["oldLines"].as_u64()?,
            h["newStart"].as_u64()?,
            h["newLines"].as_u64()?,
        );
        let lines = h["lines"].as_array()?;
        let body = lines.iter().map_while(Value::as_str);
        if diff::hunk(&header, body.clone())?.count != lines.len() {
            return None;
        }
        for line in std::iter::once(header.as_str()).chain(body) {
            if line.contains(['\n', '\r']) {
                return None;
            }
            if patch.cut || patch.lines.len() == 120 || line.len() > left {
                patch.cut = true;
                continue;
            }
            left -= line.len();
            patch.lines.push(line.to_owned());
        }
    }
    Some(patch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn patch_search_reports_a_cut_and_rejects_ambiguous_results() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("abcd.jsonl");
        let row = json!({"type":"user",
            "message":{"content":[{"type":"tool_result","tool_use_id":"a"},
                {"type":"tool_result","tool_use_id":"b"}]},
            "toolUseResult":{"filePath":"file","structuredPatch":[{"oldStart":0,"oldLines":0,
                "newStart":1,"newLines":1,"lines":["+one"]}]}});
        std::fs::write(&log, format!("{}\n{row}\n", " ".repeat(WINDOW as usize))).unwrap();
        assert_eq!(find(&log, "a").err(), Some(UNKNOWN));
        assert!(find(&log, "missing").err().unwrap().contains("cut short"));
    }

    #[test]
    fn claude_chat_opening_an_edit_reads_only_its_exact_result() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("abcd.jsonl");
        let row = |id: &str, text: &str| {
            json!({"type":"user",
            "message":{"content":[{"type":"tool_result","tool_use_id":id}]},
            "toolUseResult":{"filePath":"file","structuredPatch":[{"oldStart":1,"oldLines":2,
                "newStart":2,"newLines":2,"lines":[" same",text,"-old"]}]}} )
        };
        let write =
            |v: Value| std::fs::write(&log, format!("{}\n{v}\n", row("ab", "+other"))).unwrap();
        assert_eq!(find(&log, "a").err(), Some(UNREADABLE));
        write(row("a", "+one"));
        let patch = find(&log, "a").unwrap();
        assert_eq!(patch.lines, ["@@ -1,2 +2,2 @@", " same", "+one", "-old"]);
        assert!(!patch.cut);
        assert!(find(&log, "b").is_err());
        write(row("a", &format!("+{}", "x".repeat(33000))));
        assert!(find(&log, "a").unwrap().cut);
        let mut new = row("a", "+one");
        new["toolUseResult"] =
            json!({"type":"create","filePath":"file","content":"x\ny\n","structuredPatch":[]});
        write(new.clone());
        assert_eq!(find(&log, "a").unwrap().lines, ["+x", "+y"]);
        new["toolUseResult"]["type"] = json!("update");
        write(new);
        assert_eq!(find(&log, "a").err(), Some(UNKNOWN));
        let mut bad = row("a", "+one");
        bad["toolUseResult"]["structuredPatch"][0]["oldLines"] = json!(8);
        write(bad);
        assert_eq!(find(&log, "a").err(), Some(UNKNOWN));
    }
}
