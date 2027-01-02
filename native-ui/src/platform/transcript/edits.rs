//! What an edit changed, as each program wrote it down itself.
use super::{
    Agy, Harness, Phase, WINDOW,
    patch::{self, MISSING, Patch},
    tail,
};
use crate::{Foreground, history};
use serde_json::Value;
use std::{path::Path, time::Duration};

type Found = Result<Patch, &'static str>;

/// The program whose history holds the edits.
#[derive(Clone, Copy)]
pub(crate) struct Origin {
    program: Harness,
    group: u32,
}

impl Origin {
    pub fn new(target: &Foreground) -> Option<Self> {
        Some(Self {
            program: Harness::find(&target.program)?,
            group: target.group,
        })
    }
}

/// The changes of these calls of one conversation, in the same order.
pub(crate) async fn read(origin: Option<Origin>, session: &str, ids: &[String]) -> Vec<Found> {
    settled(|| look(origin, session, ids)).await
}

/// A program can report the end of a call before its history has it, so look
/// again for about a second.
async fn settled(look: impl Fn() -> Vec<Found>) -> Vec<Found> {
    let late = |found: &Found| matches!(found, Err(MISSING | patch::CUT_SHORT));
    let mut found = look();
    for _ in 0..5 {
        if !found.iter().any(late) {
            break;
        }
        async_io::Timer::after(Duration::from_millis(200)).await;
        found = look();
    }
    found
}

fn look(origin: Option<Origin>, session: &str, ids: &[String]) -> Vec<Found> {
    let found = origin.and_then(|Origin { program, group }| match program {
        Harness::Claude => Some(patch::read(Some(group), session, ids)),
        Harness::Codex => codex(&history::codex_log(session)?, ids),
        Harness::OpenCode => {
            let calls = history::opencode_calls(session, ids)?.into_iter();
            Some(calls.map(opencode_call).collect())
        }
        Harness::Agy => {
            let agy = Agy::locate(group, Phase::Unknown).filter(|agy| agy.id() == Some(session))?;
            agy_calls(agy.log(), ids)
        }
    });
    found.unwrap_or_else(|| ids.iter().map(|_| Err(patch::UNKNOWN)).collect())
}

/// Look for these calls in the rows that contain some text.
fn search(
    log: &Path,
    text: &str,
    ids: &[String],
    calls: impl Fn(&Value, u64) -> Vec<(String, Option<Patch>)>,
) -> Option<Vec<Found>> {
    let mut found: Vec<Option<Found>> = ids.iter().map(|_| None).collect();
    let mut offset = None;
    tail(log, &mut offset, &[text], |row, place| {
        for (id, patch) in calls(&row, place.end) {
            if let Some(i) = ids.iter().position(|wanted| *wanted == id) {
                found[i] = Some(patch.ok_or(patch::UNKNOWN));
            }
        }
    })
    .ok()?;
    let missing = if offset > Some(WINDOW) {
        patch::CUT_SHORT
    } else {
        MISSING
    };
    let found = found.into_iter();
    Some(found.map(|found| found.unwrap_or(Err(missing))).collect())
}

fn codex(log: &Path, ids: &[String]) -> Option<Vec<Found>> {
    search(log, "\"FileChange\"", ids, |row, _| {
        let item = &row["payload"]["item"];
        // The row of its end can follow later.
        let over = item["type"] == "FileChange" && item["status"] != "inProgress";
        let id = item["id"].as_str().filter(|_| over);
        id.map(|id| (id.to_owned(), file_changes(item)))
            .into_iter()
            .collect()
    })
}

fn file_changes(item: &Value) -> Option<Patch> {
    let files = item["changes"].as_object()?;
    if item["status"] != "completed" || files.is_empty() {
        return None;
    }
    let mut lines = Vec::new();
    for (path, change) in files {
        let moved = change["move_path"].as_str();
        if files.len() > 1 || moved.is_some() {
            let moved = moved.map(|to| format!(" → {to}")).unwrap_or_default();
            lines.push(format!("{path}{moved}"));
        }
        let (sign, text) = match change["type"].as_str()? {
            "add" => ("+", change["content"].as_str()?),
            "delete" => ("-", change["content"].as_str()?),
            "update" => ("", change["unified_diff"].as_str()?),
            _ => return None,
        };
        lines.extend(text.lines().map(|line| format!("{sign}{line}")));
    }
    Some(Patch::new(lines))
}

fn opencode_call(call: Option<Value>) -> Found {
    let state = &call.ok_or(MISSING)?["state"];
    if !matches!(state["status"].as_str(), Some("completed" | "error")) {
        return Err(MISSING);
    }
    opencode(state).ok_or(patch::UNKNOWN)
}

fn opencode(state: &Value) -> Option<Patch> {
    if state["status"] != "completed" {
        return None;
    }
    let Some(files) = state["metadata"]["files"].as_array() else {
        // Nothing tells what a file held before that it replaced.
        let created = state["content"][0]["text"].as_str()?;
        let text = state["input"]["content"].as_str()?;
        return created.starts_with("Created file").then(|| added(text));
    };
    let mut lines = Vec::new();
    for file in files {
        if files.len() > 1 {
            lines.push(file["file"].as_str()?.to_owned());
        }
        // The names of the file stand above its first change.
        let patch = file["patch"].as_str()?.lines();
        lines.extend(
            patch
                .skip_while(|line| !line.starts_with("@@"))
                .map(Into::into),
        );
    }
    (!lines.is_empty()).then(|| Patch::new(lines))
}

fn added(text: &str) -> Patch {
    Patch::new(text.lines().map(|line| format!("+{line}")))
}

/// The ID of a call is the end of its row and its number there.
fn agy_calls(log: &Path, ids: &[String]) -> Option<Vec<Found>> {
    search(log, "\"tool_calls\"", ids, |row, end| {
        let calls = row["tool_calls"].as_array().into_iter().flatten();
        let patch = |(i, call)| (format!("{end}-{i}"), agy(call));
        calls.enumerate().map(patch).collect()
    })
}

/// What the call asked for. Its result repeats none of it.
fn agy(call: &Value) -> Option<Patch> {
    let input = &call["args"];
    if call["name"] == "write_file" {
        // Nothing tells what a file held before that it replaced.
        let text = input["Content"].as_str()?;
        return (input["Overwrite"] != true).then(|| added(text));
    }
    let edits = match &input["Edits"] {
        Value::Null => std::slice::from_ref(input),
        edits => edits.as_array()?,
    };
    let mut lines = Vec::new();
    for edit in edits {
        for (sign, key) in [('-', "TargetContent"), ('+', "ReplacementContent")] {
            let text = edit[key].as_str()?;
            lines.extend(text.lines().map(|line| format!("{sign}{line}")));
        }
    }
    (!lines.is_empty()).then(|| Patch::new(lines))
}

#[cfg(test)]
mod tests {
    use super::{
        super::{Batch, Event},
        *,
    };
    use serde_json::json;

    fn lines(found: Option<Patch>) -> Vec<String> {
        found.unwrap().lines
    }

    #[test]
    fn codex_keeps_the_changes_of_each_file() {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("rollout.jsonl");
        let row = |id: &str, status: &str, changes: Value| {
            let item = json!({"type":"FileChange","id":id,"status":status,"changes":changes});
            json!({"type":"event_msg","payload":{"type":"item_completed","item":item}}).to_string()
        };
        let update =
            json!({"type":"update","unified_diff":"@@ -1 +1 @@\n-a\n+b\n","move_path":null});
        let moved =
            json!({"type":"update","unified_diff":"@@ -1 +1 @@\n-a\n+b\n","move_path":"/n"});
        let rows = [
            row("one", "completed", json!({"/a":update})),
            row(
                "more",
                "completed",
                json!({"/a":{"type":"add","content":"x\ny\n"},"/b":{"type":"delete","content":"z\n"}}),
            ),
            row("moved", "completed", json!({"/a":moved})),
            row("no", "declined", json!({"/a":update})),
        ];
        std::fs::write(&log, rows.join("\n") + "\n").unwrap();
        let ids = ["moved", "one", "no", "missing", "more"].map(String::from);
        let mut found = codex(&log, &ids).unwrap().into_iter();
        let mut next = || found.next().unwrap();
        let hunk = ["@@ -1 +1 @@", "-a", "+b"];
        let shown = next().unwrap().lines;
        assert_eq!(shown[0], "/a → /n");
        assert_eq!(shown[1..], hunk);
        assert_eq!(next().unwrap().lines, hunk);
        assert_eq!(next().err(), Some(patch::UNKNOWN));
        assert_eq!(next().err(), Some(MISSING));
        let both = ["/a", "+x", "+y", "/b", "-z"];
        assert_eq!(next().unwrap().lines, both);
    }

    #[test]
    fn a_row_that_comes_late_is_found() {
        use std::{cell::Cell, io::Write};
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("rollout.jsonl");
        let row = |status: &str| {
            let item = json!({"type":"FileChange","id":"a","status":status,
                "changes":{"/a":{"type":"add","content":"x\n"}}});
            json!({"payload":{"item":item}}).to_string() + "\n"
        };
        // More than one look reads, with the start of the call before or after.
        let much = format!("{{\"a\":\"{}\"}}\n", "x".repeat(1 << 20)).repeat(5);
        for before in [row("inProgress") + &much, much.clone() + &row("inProgress")] {
            std::fs::write(&log, before).unwrap();
            let looks = Cell::new(0);
            let found = async_io::block_on(settled(|| {
                looks.set(looks.get() + 1);
                if looks.get() == 3 {
                    let mut file = std::fs::File::options().append(true).open(&log).unwrap();
                    file.write_all(row("completed").as_bytes()).unwrap();
                }
                codex(&log, &["a".into()]).unwrap()
            }));
            assert_eq!(looks.get(), 3);
            assert_eq!(found[0].as_ref().ok().unwrap().lines, ["+x"]);
        }
        let running = Some(json!({"state":{"status":"running"}}));
        assert_eq!(opencode_call(running).err(), Some(MISSING));
    }

    #[test]
    fn opencode_keeps_a_patch_or_the_text_of_a_new_file() {
        // As OpenCode 2.6.6 wrote them.
        let text = "Index: b.txt\n=====\n--- b.txt\n+++ b.txt\n@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n";
        let mut edit = json!({"status":"completed","input":{},"metadata":
            {"files":[{"file":"b.txt","patch":text}],"truncated":false}});
        let hunk = ["@@ -1,3 +1,3 @@", " one", "-two", "+TWO"];
        assert_eq!(lines(opencode(&edit)), hunk);
        edit["status"] = "error".into();
        assert!(opencode(&edit).is_none());
        let write = |said: &str| {
            opencode(&json!({"status":"completed","input":{"content":"a\nb\n"},
                "content":[{"type":"text","text":said}],"metadata":{"truncated":false}}))
        };
        assert_eq!(lines(write("Created file successfully: a")), ["+a", "+b"]);
        assert!(write("Wrote file successfully: a").is_none());
    }

    #[test]
    fn agy_keeps_what_a_call_asked_for() {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("transcript.jsonl");
        let edit = json!({"TargetContent":"a\nb","ReplacementContent":"c"});
        let call = |name: &str, args: Value| json!({"name":name,"args":args});
        let calls = json!([
            call("write_file", json!({"Path":"/a","Content":"x\n"})),
            call(
                "write_file",
                json!({"Path":"/a","Content":"x\n","Overwrite":true})
            ),
            call("edit_file", edit.clone()),
            call("edit_file", json!({"Edits":[edit, edit]})),
            call("edit_file", json!({"Other":"a"})),
        ]);
        let row = json!({"type":"PLANNER_RESPONSE","tool_calls":calls});
        std::fs::write(&log, format!("{{}}\n{row}\n{{}}\n")).unwrap();
        // The IDs that Chat knows.
        let (mut calls, mut batch) = (super::super::agy::Calls::default(), Default::default());
        tail(&log, &mut None, &["tool_calls"], |row, place| {
            calls.read(&row, place.end, "/", &mut batch);
        })
        .unwrap();
        let mut ids: Vec<String> = batch
            .0
            .into_iter()
            .filter_map(|event| match event {
                Event::Tool { id, .. } => Some(id),
                _ => None,
            })
            .collect();
        // Without their results nothing tells what the calls did.
        let (next, mut end) = (json!({"type":"PLANNER_RESPONSE"}), Batch::default());
        calls.read(&next, 0, "/", &mut end);
        assert_eq!(end.1.len(), ids.len());
        assert!(end.1.iter().all(|(_, detail)| detail.lost));
        ids.push("3-0".into());
        let found = agy_calls(&log, &ids).unwrap();
        let shown = |i: usize| match &found[i] {
            Ok(patch) => patch.lines.join(" "),
            Err(reason) => (*reason).to_owned(),
        };
        let wanted = [
            "+x",
            patch::UNKNOWN,
            "-a -b +c",
            "-a -b +c -a -b +c",
            patch::UNKNOWN,
            MISSING,
        ];
        assert_eq!(std::array::from_fn(shown), wanted);
    }
}
