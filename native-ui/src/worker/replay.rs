//! Replay hand-written recordings of Claude Code, Codex and OpenCode. Chat must show what
//! the program showed, and never look free while the program is not.
use super::*;
use crate::{event_log::Batch, platform::transcript};
use serde_json::json;
use std::{fs::File, io::Write, time::Instant};
#[allow(dead_code, clippy::duplicate_mod)]
#[path = "../../../shared/journal.rs"]
mod journal;

const RECORDINGS: [(Source, &str, &str); 3] = [
    (
        Source::Claude,
        include_str!("../../tests/chat_replay/claude.json"),
        include_str!("../../tests/chat_replay/claude-journal.json"),
    ),
    (
        Source::Codex,
        include_str!("../../tests/chat_replay/codex.json"),
        include_str!("../../tests/chat_replay/codex-journal.json"),
    ),
    (
        Source::OpenCode,
        include_str!("../../tests/chat_replay/opencode.json"),
        include_str!("../../tests/chat_replay/opencode-journal.json"),
    ),
];

struct Case {
    source: Source,
    name: String,
    /// Records, and what the program did after them if that is new.
    steps: Vec<(Vec<Value>, Option<bool>, Option<bool>)>,
    rows: Vec<Value>,
    chat: Vec<String>,
    direct: Vec<String>,
}

impl Case {
    fn reader(&self) -> EventLog {
        let mut reader = EventLog::default();
        reader.expect(self.source);
        if self.source == Source::OpenCode {
            reader.live = Some(Live::default());
        }
        reader
    }

    fn details(&self) -> Vec<(String, calls::Detail)> {
        let calls = self.rows.iter().flat_map(calls::claude);
        calls
            .filter_map(|(event, detail)| match event {
                Event::Tool { id, .. } => Some((id, detail)),
                _ => None,
            })
            .collect()
    }

    fn records(&self) -> Vec<Value> {
        self.steps
            .iter()
            .flat_map(|(rows, ..)| rows.clone())
            .collect()
    }
}

fn cases() -> Vec<Case> {
    let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
    let lines = |value: &Value| {
        let lines = list(value).into_iter();
        lines.map(|v| v.as_str().unwrap().to_owned()).collect()
    };
    let mut cases = Vec::new();
    for (source, input, journals) in RECORDINGS {
        let input: Value = serde_json::from_str(input).unwrap();
        let journals: Value = serde_json::from_str(journals).unwrap();
        for case in list(&input["cases"]) {
            let name = case["name"].as_str().unwrap().to_owned();
            let rows = list(&journals[&name]);
            assert_eq!(rows.len(), list(&case["steps"]).len(), "{name}");
            cases.push(Case {
                source,
                steps: list(&case["steps"])
                    .iter()
                    .zip(&rows)
                    .map(|(step, rows)| {
                        (list(rows), step["waits"].as_bool(), step["idle"].as_bool())
                    })
                    .collect(),
                rows: list(&case["rows"]),
                chat: lines(&case["chat"]),
                direct: lines(&case["direct"]),
                name,
            });
        }
    }
    cases
}

/// One line for each piece of Chat, as its heading and text.
fn shown(reader: &EventLog, screen: &Screen) -> Vec<String> {
    super::super::validate(screen, 1).unwrap();
    let text = |s: &Section| {
        let blocks = &screen.blocks[s.start..s.start + s.count];
        let lines: Vec<_> = blocks.iter().map(|b| b.text.as_str()).collect();
        lines.join("\n")
    };
    let sections = screen.sections.iter();
    sections
        .map(|s| {
            let kind = s.id.split('-').next().unwrap();
            match kind {
                "user" if text(s) == tr("Sent from terminal") => "You".into(),
                "user" => format!("You: {}", text(s)),
                "work" => format!("Work: {}", s.title),
                "notice" => format!("Note: {}", s.title),
                "plan" => format!("Plan: {}", text(s)),
                "answers" => format!("Answers: {}", text(s)),
                "message" if reader.source == Some(Source::Codex) => format!("Codex: {}", text(s)),
                "message" if reader.source == Some(Source::OpenCode) => {
                    format!("OpenCode: {}", text(s))
                }
                "message" if reader.expected == Some(Source::Agy) => format!("Agy: {}", text(s)),
                "message" => format!("Claude: {}", text(s)),
                _ => panic!("{}", s.id),
            }
        })
        .collect()
}

// Report every difference at once.
fn finish(problems: Vec<String>) {
    assert!(problems.is_empty(), "\n{}", problems.join("\n"));
}

#[test]
fn chat_shows_what_the_program_showed_and_never_allows_more() {
    let mut problems = Vec::new();
    for case in cases() {
        let mut live = case.reader();
        live.describe(case.details());
        let (mut waits, mut idle, mut submitted) = (false, false, false);
        for (n, (rows, asks, free)) in case.steps.iter().enumerate() {
            waits = asks.unwrap_or(waits);
            idle = free.unwrap_or(idle);
            // One record at a time, because Chat can redraw after each.
            let mut screen = live.render().unwrap();
            for row in rows {
                screen = match live.update(vec![row.clone()]) {
                    Ok(screen) => screen,
                    Err(e) => panic!("{}, step {n}: {e}", case.name),
                };
            }
            submitted |= rows.iter().any(|row| row["event"] == "submitted");
            let state = live.conversation;
            // Claude queues a message in any turn, but a dialog blocks it.
            let blocked = submitted && !state.permission && screen.readonly;
            let wrong = blocked
                || waits && !(state.permission && screen.readonly)
                || *asks == Some(false) && state.permission
                || !idle && state.idle
                || *free == Some(true) && !state.idle
                || case.source == Source::Codex && !idle && !screen.readonly;
            if wrong {
                problems.push(format!(
                    "{}, step {n}: waits {waits}, idle {idle}, but {state:?}, read-only {}",
                    case.name, screen.readonly
                ));
            }
        }
        let screen = live.render().unwrap();
        let chat = shown(&live, &screen);
        if chat != case.chat {
            problems.push(format!("{}\n{:#?}\n{chat:#?}", case.name, case.chat));
        }
        // Reopening Chat reads everything at once and may learn what the calls
        // did only later.
        let mut again = case.reader();
        again.consume(case.records()).unwrap();
        again.describe(case.details());
        let screen = again.render().unwrap();
        let reopened = shown(&again, &screen);
        if reopened != chat {
            problems.push(format!("{} reopened\n{reopened:#?}", case.name));
        }
        let (a, b) = (live.conversation, again.conversation);
        if (a.status, a.prompts, a.permission, a.idle)
            != (b.status, b.prompts, b.permission, b.idle)
        {
            problems.push(format!("{} reopened: {a:?}, {b:?}", case.name));
        }
        let mut ids: Vec<_> = screen.sections.iter().map(|s| &s.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), screen.sections.len(), "{}", case.name);
        assert!(!format!("{:?}", screen.blocks).contains("PRIVATE"));
    }
    finish(problems);
}

#[test]
fn chat_shows_the_transcript_of_a_claude_that_runs_in_a_shell() {
    let mut problems = Vec::new();
    for case in cases().into_iter().filter(|case| !case.rows.is_empty()) {
        // Read it at once, and as it grows.
        for step in [case.rows.len(), 1] {
            let mut reader = case.reader();
            let mut screen = None;
            for (events, details, _) in transcript::replay(&case.rows, step) {
                let batch = super::super::Direct::Transcript(events, details);
                screen = Some(reader.direct(batch).unwrap());
            }
            let screen = screen.unwrap();
            let chat = shown(&reader, &screen);
            if chat != case.direct {
                problems.push(format!("{}\n{:#?}\n{chat:#?}", case.name, case.direct));
            }
            assert!(reader.conversation.idle, "{}", case.name);
            assert!(!format!("{:?}", screen.blocks).contains("PRIVATE"));
        }
    }
    finish(problems);
}

#[test]
fn chat_shows_the_transcript_of_antigravity() {
    use transcript::agy_rows::{answer, replay, result, user};
    let call = |name: &str, args: Value| json!([{"name": name, "args": args}]);
    let plan = json!({"Path":"/x/plan.md", "Content":"1. Look",
        "ArtifactMetadata":{"RequestFeedback":true}});
    let ask = json!({"questions":[
        {"question":"Which fruit?", "options":["Apple", "Pear"], "is_multi_select":false},
        {"question":"Which colors?", "options":["Red", "Dark, blue"], "is_multi_select":true}]});
    let mut stopped = answer("Half", json!(null));
    stopped["status"] = "CANCELED".into();
    let rows = [
        user("Look at it"),
        answer("Looking", call("run_command", json!({"CommandLine":"ls"}))),
        result("Command exited with code 0.\n\nCommand output:\nPRIVATE"),
        answer("", call("write_file", plan)),
        result("Created file."),
        answer("", call("ask_question", ask)),
        result("A1: Pear\nA2: Red, Dark, blue"),
        answer("Done", json!(null)),
        user("More"),
        stopped,
    ];
    let mut screens = Vec::new();
    for step in [rows.len(), 1] {
        let mut reader = EventLog::default();
        reader.expect(Source::Agy);
        let mut last = None;
        for (events, details, _) in replay(&rows, step) {
            let batch = super::super::Direct::Transcript(events, details);
            last = Some(reader.direct(batch).unwrap());
        }
        let chat = shown(&reader, &last.unwrap());
        assert_eq!(reader.conversation.prompts, 2);
        assert!(reader.conversation.idle);
        assert!(!format!("{chat:?}").contains("PRIVATE"));
        screens.push(chat);
    }
    assert_eq!(screens[0], screens[1]);
    let rest: Vec<_> = screens[0]
        .iter()
        .filter(|line| !line.starts_with("Work: "))
        .collect();
    assert_eq!(
        rest,
        [
            "You: Look at it",
            "Agy: Looking",
            "Plan: 1. Look",
            "Answers: Which fruit?\n→ Pear\nWhich colors?\n→ Red\n→ Dark, blue",
            "Agy: Done",
            "You: More",
            "Agy: Half",
            "Note: Interrupted",
        ]
    );
}

fn decode(text: &str) -> Vec<Value> {
    let lines = text.lines();
    lines
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn a_journal_read_in_pieces_shows_the_same_conversation() {
    for case in cases() {
        let mut file = tempfile::tempfile().unwrap();
        let bytes: String = case.records().iter().map(|r| format!("{r}\n")).collect();
        let mut reader = case.reader();
        reader.describe(case.details());
        let mut after = 0;
        // A piece can end inside a record, or inside a Chinese character.
        for piece in bytes.as_bytes().chunks(61) {
            file.write_all(piece).unwrap();
            let batch = Batch::read(&file, after).unwrap();
            reader.update(decode(&batch.text)).unwrap();
            after += batch.text.len() as u64;
        }
        assert_eq!(after, bytes.len() as u64);
        let screen = reader.render().unwrap();
        assert_eq!(shown(&reader, &screen), case.chat, "{}", case.name);
    }
}

/// Repeat a recording as one conversation with new IDs in each round.
fn round(case: &Case, n: usize) -> Vec<Value> {
    let mut rows = case.records();
    rows.retain(|row| {
        !["observer/listening", "observer/ready"].contains(&row["event"].as_str().unwrap())
    });
    for row in &mut rows {
        for key in ["message_id", "id", "turnId", "itemId"] {
            if let Some(id) = row[key].as_str().filter(|id| !id.starts_with("notice-")) {
                row[key] = format!("{id}/{n}").into();
            }
        }
    }
    rows
}

fn turns(case: &Case) -> bool {
    // These end with a pending turn or start in the middle of one.
    let part = ["two requests at once", "joining after the first message"];
    // Every view of OpenCode starts afresh. The helper has a test for that.
    case.source != Source::OpenCode && !part.contains(&case.name.as_str())
}

#[test]
fn a_reader_that_starts_from_a_rolled_journal_shows_the_same_end() {
    use journal::{Journal, Kind};
    for case in cases().into_iter().filter(turns) {
        let file = tempfile::NamedTempFile::new().unwrap();
        let mut log = Journal::open(file.path()).unwrap();
        let mut live = case.reader();
        for n in 0..12 {
            let mut rows = round(&case, n);
            // Long output of the program itself makes the journal roll.
            let i = rows.iter().rposition(|row| {
                row["message_id"]
                    .as_str()
                    .is_some_and(|id| !id.starts_with("notice-"))
                    && row["final"] == true
                    || row["event"] == "item/completed" && row["text"].is_string()
            });
            if let Some(i) = i {
                let key = if rows[i]["event"] == "message" {
                    "delta"
                } else {
                    "text"
                };
                rows[i][key] = format!("{}\nround {n}", "长".repeat(100 * 1024)).into();
            }
            for row in rows {
                let submit =
                    ["submitted", "turn/started"].contains(&row["event"].as_str().unwrap());
                let kind = if submit { Kind::Submit } else { Kind::Record };
                log.append(&row, kind).unwrap();
                live.consume(vec![row]).unwrap();
            }
        }
        let live_screen = live.render().unwrap();
        let mut late = case.reader();
        let mut after = 0;
        let mut rolled = false;
        loop {
            let batch = Batch::read(&File::open(file.path()).unwrap(), after).unwrap();
            let mut rows = decode(&batch.text);
            if rows.first().is_some_and(|row| row["event"] == "checkpoint") {
                late.resume(&rows.remove(0)).unwrap();
                rolled = true;
            }
            late.consume(rows).unwrap();
            after = batch.start() + batch.text.len() as u64;
            if !batch.more {
                break;
            }
        }
        // Rejecting and compacting say nothing long.
        if file.as_file().metadata().unwrap().len() > 700 * 1024 {
            assert!(rolled, "{}", case.name);
        }
        let screen = late.render().unwrap();
        let (a, b) = (shown(&live, &live_screen), shown(&late, &screen));
        let n = a.len().min(b.len()).min(case.chat.len());
        assert!(n > 0, "{}", case.name);
        assert_eq!(a[a.len() - n..], b[b.len() - n..], "{}", case.name);
        let (a, b) = (live.conversation, late.conversation);
        assert_eq!(a.prompts, b.prompts, "{}", case.name);
        assert_eq!(
            (a.status, a.permission, a.idle),
            (b.status, b.permission, b.idle)
        );
    }
}

#[test]
fn a_very_long_conversation_stays_fast() {
    for (source, name) in [
        (
            Source::Claude,
            "text and calls whose hooks finish out of order",
        ),
        (Source::Codex, "replies, commands and edits"),
    ] {
        let mut cases = cases().into_iter();
        let case = cases
            .find(|case| case.source == source && case.name == name)
            .unwrap();
        let mut reader = case.reader();
        for n in 0..3000 {
            reader.consume(round(&case, n)).unwrap();
        }
        // Chat draws again after each of these.
        let rows: Vec<_> = (3000..3100).flat_map(|n| round(&case, n)).collect();
        let count = rows.len() as u32;
        let started = Instant::now();
        for row in rows {
            reader.update(vec![row]).unwrap();
        }
        let average = started.elapsed() / count;
        println!("{name}: {average:?} per record after 3000 turns");
        assert_eq!(reader.conversation.prompts, 3100);
        assert!(reader.entries.len() <= MAX_ENTRIES);
        // Far above what an optimized build needs, to pass on a busy computer.
        assert!(
            cfg!(debug_assertions) || average.as_millis() < 10,
            "{average:?}"
        );
    }
}
