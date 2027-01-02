//! Replay hand-written recordings of Claude Code, Codex and OpenCode. Chat must show what
//! the program showed, and never look free while the program is not.
use super::*;
use crate::{
    chat::{
        CAPTURES, Chat, Page, Profile,
        deliver::log_blocker,
        form::{Records, claude, codex, tests as forms},
        tests::{Capture, idle},
    },
    event_log::Batch,
    overview::State,
    platform::transcript,
    wire::Frame,
};
use serde_json::json;
use std::{fs::File, io::Write, time::Instant};
#[allow(dead_code, clippy::duplicate_mod)]
#[path = "../../../shared/journal.rs"]
mod journal;
#[path = "../../../shared/replay_state.rs"]
mod replay_state;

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

/// Records, and what the program did after them if that is new.
struct Step {
    records: Vec<Value>,
    waits: Option<bool>,
    idle: Option<bool>,
    answered: bool,
    status: State,
}

struct Case {
    source: Source,
    name: String,
    versions: String,
    steps: Vec<Step>,
    rows: Vec<Value>,
    chat: Vec<String>,
    tools: Vec<String>,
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
            .flat_map(|step| step.records.clone())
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
                versions: input["versions"].as_str().unwrap().to_owned(),
                steps: list(&case["steps"])
                    .iter()
                    .zip(&rows)
                    .zip(replay_state::states(&case))
                    .map(|((step, rows), status)| Step {
                        status,
                        records: list(rows),
                        waits: step["waits"].as_bool(),
                        idle: step["idle"].as_bool(),
                        answered: step["answered"] == true,
                    })
                    .collect(),
                rows: list(&case["rows"]),
                chat: lines(&case["chat"]),
                tools: lines(&case["tools"]),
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
        for (n, step) in case.steps.iter().enumerate() {
            waits = step.waits.unwrap_or(waits);
            idle = step.idle.unwrap_or(idle);
            // One record at a time, because Chat can redraw after each.
            let mut screen = live.render().unwrap();
            for row in &step.records {
                screen = match live.update(vec![row.clone()]) {
                    Ok(screen) => screen,
                    Err(e) => panic!("{}, step {n}: {e}", case.name),
                };
            }
            submitted |= step.records.iter().any(|row| row["event"] == "submitted");
            let state = live.conversation;
            // Claude queues a message in any turn, but a dialog blocks it.
            // Codex adds it to the turn that runs.
            let steers = live.turn.is_some() && !live.ended && step.status == State::Working;
            let blocked = (submitted || steers) && !state.permission && screen.readonly;
            let wrong = blocked
                || waits && !(state.permission && screen.readonly)
                || step.waits == Some(false) && state.permission
                || !idle && state.idle
                || step.idle == Some(true) && !state.idle;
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
            for (events, details, _) in transcript::replay(case.rows.chunks(step)) {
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

/// What the CLI did, without inferring it from the journal.
fn status(state: Conversation) -> State {
    match (state.activity(), state.status) {
        (State::Ready, "Completed" | "Stopped") => State::Completed,
        (other, _) => other,
    }
}

/// Chat reads a journal that grows byte by byte, and one that ends anywhere.
#[test]
fn every_record_of_a_growing_or_cut_journal_counts_once() {
    let mut table = std::collections::BTreeMap::new();
    for case in cases().into_iter().filter(|c| c.source != Source::OpenCode) {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        // On Windows a read moves the place of the next write in its own file.
        let log = file.reopen().unwrap();
        let mut live = case.reader();
        let (mut run, mut screens) = (Vec::new(), Vec::new());
        let (mut end, mut last, mut changes) = (0, None, 0);
        for step in &case.steps {
            for row in &step.records {
                run.push(row.clone());
                let label = format!("{}, event {}", case.name, run.len());
                let line = format!("{row}\n");
                for byte in line.as_bytes() {
                    // A part of a record is nothing yet.
                    assert_eq!(Batch::read(&log, end).unwrap().text, "", "{label}");
                    file.write_all(&[*byte]).unwrap();
                }
                let batch = Batch::read(&log, end).unwrap();
                assert_eq!(batch.text, line, "{label}");
                end += line.len() as u64;
                let screen = live.update(decode(&batch.text)).unwrap();
                assert_eq!(kept(&live), said(case.source, &run), "{label}");
                assert_eq!(status(live.conversation), step.status, "{label}");
                changes += usize::from(last.replace(step.status) != Some(step.status));
                screens.push((step.status, screen, end));
            }
        }
        for (n, (state, screen, end)) in screens.iter().enumerate().rev() {
            let label = format!("{}, reopened after event {}", case.name, n + 1);
            // The next record lacks only its line break.
            if n + 1 < run.len() {
                file.as_file().set_len(screens[n + 1].2 - 1).unwrap();
            }
            let batch = Batch::read(&log, 0).unwrap();
            assert_eq!(batch.text.len() as u64, *end, "{label}");
            let mut reader = case.reader();
            let again = reader.update(decode(&batch.text)).unwrap();
            assert_eq!(again.blocks, screen.blocks, "{label}");
            assert_eq!(again.sections, screen.sections, "{label}");
            assert_eq!(again.readonly, screen.readonly, "{label}");
            assert_eq!(status(reader.conversation), *state, "{label}");
        }
        // A summary can be correct although two calls exchanged their details.
        live.describe(case.details());
        let screen = live.render().unwrap();
        let work = screen
            .sections
            .iter()
            .filter(|s| s.id.starts_with(calls::ID));
        let lines = work
            .filter(|s| s.count > 1)
            .flat_map(|s| &screen.blocks[s.start..s.start + s.count])
            .map(|block| block.text.as_str());
        assert_eq!(lines.collect::<Vec<_>>(), case.tools, "{}", case.name);

        let chat = shown(&live, &screen);
        let count = |role: &str| chat.iter().filter(|line| line.starts_with(role)).count();
        let ends = said(case.source, &run).calls;
        let open = ends.iter().filter(|call| call.ends_with("open")).count();
        let row = table.entry(case.versions).or_insert([0; 7]);
        let replies = count("Claude: ") + count("Codex: ");
        let new = [
            1,
            run.len(),
            count(YOU),
            replies,
            ends.len(),
            ends.len() - open,
            changes,
        ];
        for (sum, n) in row.iter_mut().zip(new) {
            *sum += n;
        }
    }
    println!("cases, events, prompts, replies, calls, results, changes of status");
    for (versions, row) in table {
        println!("{versions}: {row:?}");
    }
}

#[test]
fn a_partial_claude_transcript_never_publishes_an_idle_prompt() {
    for case in cases().into_iter().filter(|case| !case.rows.is_empty()) {
        let text: String = case.rows.iter().map(|row| format!("{row}\n")).collect();
        let mut reader = case.reader();
        let batches = transcript::replay_bytes(text.as_bytes().chunks(1));
        assert_eq!(batches.len(), text.len());
        for (byte, (events, details, queued)) in text.bytes().zip(batches) {
            if byte != b'\n' {
                assert!(matches!(events.as_slice(), [Event::Busy]), "{}", case.name);
                assert!(details.is_empty() && queued.is_empty());
            } else {
                let batch = super::super::Direct::Transcript(events, details);
                reader.direct(batch).unwrap();
            }
        }
        let screen = reader.render().unwrap();
        assert_eq!(shown(&reader, &screen), case.direct, "{}", case.name);
    }
}

#[test]
fn seeded_rereads_of_a_growing_transcript_keep_the_same_messages() {
    for case in cases().into_iter().filter(|case| !case.rows.is_empty()) {
        for seed in 1..=4 {
            let mut pick = crate::seeded(seed);
            let step = 1 + pick(case.rows.len());
            eprintln!("seed={seed} step={step} rows={:?}", case.rows);
            let chunks = case.rows.chunks(step).flat_map(|rows| [rows, &rows[..0]]);
            let mut reader = case.reader();
            let mut once = Vec::new();
            for (i, (events, details, _)) in transcript::replay(chunks).into_iter().enumerate() {
                let batch = super::super::Direct::Transcript(events, details);
                let screen = reader.direct(batch).unwrap();
                let chat = shown(&reader, &screen);
                if i % 2 == 0 {
                    once = chat;
                } else {
                    assert_eq!(chat, once);
                }
            }
            assert_eq!(once, case.direct);
        }
    }
}

#[test]
fn seeded_tool_repeats_and_completion_order_keep_the_same_chat() {
    let run = |records: &[Value]| {
        let mut reader = EventLog::default();
        reader.expect(Source::Claude);
        let screen = reader.update(records.to_vec()).unwrap();
        let lines: Vec<_> = screen.blocks.iter().map(|b| b.text.clone()).collect();
        let state = reader.conversation;
        (
            shown(&reader, &screen),
            lines,
            screen.readonly,
            state.idle,
            state.status,
        )
    };
    for seed in 1..=32 {
        let mut pick = crate::seeded(seed);
        let names = ["Read", "Bash", "Grep", "Edit"];
        let tool = |id: &str, name: &str, phase: &str| json!({"event":"tool","session_id":"s","id":id,"name":name,"phase":phase});
        let mut records = vec![json!({"event":"submitted","session_id":"s"})];
        for id in ["a", "b"] {
            records.push(tool(id, names[pick(names.len())], "PreToolUse"));
        }
        for i in 1..=2 {
            let mut done = records[i].clone();
            done["phase"] = json!(["PostToolUse", "PostToolUseFailure"][pick(2)]);
            records.push(done);
        }
        records.push(json!({"event":"message","session_id":"s","message_id":"m",
            "index":0,"final":true,"delta":format!("Done {seed}")}));
        records.push(json!({"event":"hook","session_id":"s","name":"Stop"}));
        let duplicate = 1 + pick(4);
        eprintln!("seed={seed} duplicate={duplicate} records={records:?}");
        let once = run(&records);
        let mut twice = records.clone();
        twice.insert(duplicate, records[duplicate].clone());
        assert_eq!(run(&twice), once);
        records.swap(3, 4);
        assert_eq!(run(&records), once);
    }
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

#[test]
fn a_file_that_antigravity_never_wrote_does_not_count() {
    use transcript::agy_rows::{answer, replay, result, user};
    let args = json!({"Path":"/work/a.txt", "Content":"line\n".repeat(10)});
    let write = || answer("", json!([{"name":"write_file", "args":args}]));
    let read = |rows: &[Value]| {
        let mut reader = EventLog::default();
        reader.expect(Source::Agy);
        let (events, details, _) = replay(rows, rows.len()).remove(0);
        let batch = super::super::Direct::Transcript(events, details);
        let screen = reader.direct(batch).unwrap();
        let SectionKind::Activity { state } = screen.sections[1].kind else {
            panic!("no work");
        };
        (screen.sections[1].title.clone(), state)
    };
    let done = read(&[user("Write"), write(), result("Created file.")]);
    let shown = "File changes · a.txt · +10 −0";
    assert_eq!(done, (shown.into(), ActivityState::Finished));
    // It waits, or the user stopped it there.
    let (title, _) = read(&[user("Write"), write()]);
    assert!(!title.contains("+10"), "{title}");
    let lost = read(&[user("Write"), write(), user("Go on")]);
    let shown = "File changes · a.txt · Status unknown";
    assert_eq!(lost, (shown.into(), ActivityState::Unknown));
    let some = read(&[
        user("Write"),
        write(),
        result("Created file."),
        write(),
        user("Go on"),
    ]);
    let shown = "Edited 2 files, +10 −0, status unknown";
    assert_eq!(some, (shown.into(), ActivityState::Unknown));
}

#[test]
fn tools_and_errors_of_antigravity_have_clear_texts() {
    use transcript::agy_rows::{answer, replay, result, user};
    let call = |(name, args): (&str, Value)| json!({"name": name, "args": args});
    let calls = [
        (
            "grep_search",
            json!({"Query":"fn main", "SearchPath":"/work"}),
        ),
        ("list_dir", json!({"DirectoryPath":"/work/src"})),
        ("read_url_content", json!({"Url":"https://example.org/a"})),
        (
            "call_mcp_tool",
            json!({"ServerName":"github", "ToolName":"get_issue"}),
        ),
        ("new_tool", json!({})),
    ];
    let mut rows = vec![
        user("Look"),
        answer("", calls.map(call).into_iter().collect()),
    ];
    rows.extend((0..4).map(|_| result("PRIVATE")));
    let mut failed = result("");
    failed["status"] = "ERROR".into();
    failed["error"] = "Encountered error in step execution: no server\nStart it first.".into();
    rows.push(failed);
    rows.push(
        json!({"source":"SYSTEM", "type":"ERROR_MESSAGE", "status":"ERROR",
        "error":"The model is overloaded.\n\nTry again later."}),
    );
    let mut reader = EventLog::default();
    reader.expect(Source::Agy);
    let (events, details, _) = replay(&rows, rows.len()).remove(0);
    let batch = super::super::Direct::Transcript(events, details);
    let screen = reader.direct(batch).unwrap();
    let chat = shown(&reader, &screen);
    assert_eq!(
        chat,
        [
            "You: Look",
            "Work: Searched 2 times, used 3 tools, 1 failed",
            "Note: The model is overloaded. Try again later.",
        ]
    );
    let lines: Vec<_> = screen.blocks.iter().map(|b| b.text.as_str()).collect();
    for line in [
        "Search files · fn main",
        "Folder · src",
        "Web page · https://example.org/a",
        "MCP tool · github - get_issue",
        "new_tool · Failed · no server Start it first.",
    ] {
        assert!(lines.contains(&line), "{line}: {lines:?}");
    }
}

fn decode(text: &str) -> Vec<Value> {
    let lines = text.lines();
    lines
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn upgrade_reads_an_alpha_journal_and_ends_one_with_an_incomplete_record() {
    use journal::{Journal, Kind};
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("events.jsonl");
    let alpha = b"{\"event\":\"submitted\",\"session_id\":\"s\"}\n";
    let next = json!({"event":"message","message_id":"m","session_id":"s",
        "delta":"retained","index":0,"final":true,"future":1});
    let batch = || Batch::read(&File::open(&path).unwrap(), 0);
    for bad in [b"".as_slice(), b"\xff\n", b"[]\n", &alpha[..12]] {
        fs::write(&path, bad).unwrap();
        match bad {
            b"" => assert!(batch().unwrap().text.is_empty()),
            b"[]\n" => {
                let mut reader = EventLog::default();
                reader.expect(Source::Claude);
                assert!(reader.update(decode(&batch().unwrap().text)).is_err());
            }
            b"\xff\n" => assert!(batch().is_err()),
            _ => {
                assert!(batch().unwrap().text.is_empty());
                // The reader waits for the end of the line. The next event
                // must reach it as an error, or Chat would stay silent.
                let mut log = Journal::open(&path).unwrap();
                let error = json!({"event":"observer/error"});
                log.append(&error, Kind::Failure).unwrap();
                let text = batch().unwrap().text;
                assert!(serde_json::from_str::<Value>(text.trim_end()).is_err());
            }
        }
    }
    fs::write(&path, alpha).unwrap();
    let mut log = Journal::open(&path).unwrap();
    log.append(&next, Kind::Record).unwrap();
    let mut reader = EventLog::default();
    reader.expect(Source::Claude);
    let screen = reader.update(decode(&batch().unwrap().text)).unwrap();
    assert_eq!(shown(&reader, &screen), ["You", "Claude: retained"]);
}

#[test]
fn a_journal_read_in_pieces_shows_the_same_conversation() {
    for case in cases() {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let log = file.reopen().unwrap();
        let bytes: String = case.records().iter().map(|r| format!("{r}\n")).collect();
        let mut reader = case.reader();
        reader.describe(case.details());
        let mut after = 0;
        // A piece can end inside a record, or inside a Chinese character.
        for piece in bytes.as_bytes().chunks(61) {
            file.write_all(piece).unwrap();
            let batch = Batch::read(&log, after).unwrap();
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

/// The first of these screens takes a message. The others never do.
const PROMPT: &str = "the empty prompt";
const PERMISSION: &str = "a permission request";
const QUESTION: &str = "a question";
const PLAN_REVIEW: &str = "a plan";
const COMMAND: &str = "a request to run a command";
/// Codex asks this after the turn and reports no request.
const PLAN_AFTER: &str = "a plan of an ended turn";
/// Chat answers these itself.
const FORMS: [&str; 3] = [QUESTION, PLAN_REVIEW, COMMAND];

fn codex_plan() -> codex::Pending {
    codex::Pending {
        id: 8.into(),
        method: "plan".into(),
        params: json!({"text":"# Paint"}),
        changes: Value::Null,
        agent: None,
    }
}

/// What each CLI version can show, by name. A dialog that becomes a form in
/// Chat belongs here with all its rows, and in `dialog_of`.
fn screens(source: Source) -> Vec<(String, Vec<(&'static str, Frame)>)> {
    if source == Source::OpenCode {
        // Its service takes the message, whatever the screen shows.
        return vec![("any".into(), vec![(PROMPT, idle()), (PERMISSION, idle())])];
    }
    let captures = CAPTURES.iter().filter(|(h, _)| Source::from(*h) == source);
    captures
        .map(|(_, sample)| {
            let capture: Capture = serde_json::from_str(sample).unwrap();
            let prompt: Frame = capture.empty.into();
            let change = |change: fn(&mut Frame)| {
                let mut frame = prompt.clone();
                change(&mut frame);
                frame
            };
            let mut all = vec![
                (PROMPT, prompt.clone()),
                (PERMISSION, capture.approval.into()),
                ("a draft", capture.draft.into()),
                ("a draft with the cursor at its start", capture.home.into()),
                ("earlier output", change(|f| f.offset = 1)),
                ("an ended program", change(|f| f.exit = Some("0".into()))),
                ("a half drawn prompt", change(|f| f.lines.truncate(2))),
                (
                    "an unknown screen",
                    change(|f| f.lines.fill(forms::frame(9, "Loading").lines.remove(0))),
                ),
            ];
            if source == Source::Claude {
                all.push((QUESTION, forms::frame(100, forms::SINGLE)));
                all.push((PLAN_REVIEW, forms::frame(100, forms::PLAN)));
                all.push((COMMAND, forms::frame(48, claude::tests::BASH)));
            } else {
                all.push((QUESTION, forms::frame(48, codex::tests::ASK)));
                all.push((COMMAND, forms::frame(48, codex::tests::RUN)));
                let plan = "\
• Done
  Implement this plan?

› 1. Yes, implement this plan
  2. Yes, clear context and implement
  3. No, stay in Plan mode

  enter select · esc back
";
                all.push((PLAN_AFTER, forms::frame(48, plan)));
            }
            (capture.version, all)
        })
        .collect()
}

fn asks(row: &Value) -> bool {
    let event = row["event"].as_str().unwrap();
    row["phase"] == "PermissionRequest"
        || event == "permission"
        || event.ends_with("/requestApproval")
}

/// The dialog that the program opens for a request.
fn dialog_of(row: &Value) -> &'static str {
    match row["name"].as_str().or(row["event"].as_str()) {
        Some("AskUserQuestion" | "item/permissions/requestApproval") => QUESTION,
        Some("ExitPlanMode") => PLAN_REVIEW,
        Some("Bash" | "item/commandExecution/requestApproval") => COMMAND,
        _ => PERMISSION,
    }
}

/// Chat with the log and the screen it has seen so far. The rest of the window
/// is ready to send, so only the program can stop a message.
struct Window {
    chat: Chat,
    reviewed: bool,
}

impl Window {
    fn new(source: Source) -> Self {
        let (name, records) = match source {
            Source::Claude => {
                let call = claude::tests::bash("touch new.txt && echo done");
                ("claude", Some(Records::Claude(vec![call])))
            }
            Source::Codex => {
                let run = codex::tests::run(codex::tests::COMMAND);
                let requests = vec![run, codex::tests::ask(), codex_plan()];
                ("codex", Some(Records::Codex(requests)))
            }
            _ => ("codex", None),
        };
        let mut chat = Chat::new(name, None).unwrap();
        chat.lookup.records = records;
        if source == Source::OpenCode {
            chat.harness = Profile::native(Harness::OpenCode);
        }
        Self {
            chat,
            reviewed: false,
        }
    }

    fn receive(&mut self, reader: &EventLog, readonly: bool) {
        let state = reader.conversation;
        let claude = reader.expected == Some(Source::Claude);
        self.chat.live = reader.live.clone();
        // As in the window, only time ends this wait.
        if state.asked {
            self.chat.asking = Some(gpui::Task::ready(()));
        }
        self.chat.state = state;
        self.reviewed = state.reviewable(readonly, claude);
    }

    fn sends(&self, frame: &Frame) -> bool {
        let page = Page {
            watching: false,
            form: false,
            checking: false,
            foreground: true,
            reviewed: self.reviewed,
            composer: true,
        };
        self.chat.blocker(frame, page).is_none()
    }
}

#[test]
fn every_message_of_codex_has_the_number_that_its_sender_expects() {
    for case in cases().into_iter().filter(|c| c.source == Source::Codex) {
        let mut reader = case.reader();
        for row in case.records() {
            reader.update(vec![row]).unwrap();
        }
        let numbers = reader.entries.iter().filter_map(|entry| match entry {
            Entry::User(number, _) => Some(*number),
            _ => None,
        });
        let numbers: Vec<_> = numbers.collect();
        let last = numbers.last().map_or(0, |last| last + 1);
        assert!(numbers.is_sorted_by(|a, b| a < b), "{}", case.name);
        assert!(last <= reader.conversation.prompts, "{}", case.name);
        if case.name == "a message typed while a command runs" {
            assert_eq!((numbers, last), (vec![0, 1], reader.conversation.prompts));
        }
    }
}

#[test]
fn a_review_whose_start_was_missed_still_works() {
    let review = |row: &Value| row["item"] == "enteredReviewMode";
    let mut found = 0;
    for case in cases() {
        let mut run = case.records();
        let Some(start) = run.iter().position(review) else {
            continue;
        };
        found += 1;
        run.remove(start);
        let end = run.iter().position(review).unwrap();
        let mut reader = case.reader();
        let screen = reader.update(run[..=end].to_vec()).unwrap();
        // A message would get the number of the review.
        let started =
            |row: &Value| row["event"] == "turn/started" && row["turnId"] == run[end]["turnId"];
        assert!(screen.readonly || run[..end].iter().any(started));
        assert_eq!(
            reader.conversation.activity(),
            State::Working,
            "{}",
            case.name
        );
        assert!(!reader.conversation.idle);
    }
    assert!(found > 0);
}

/// What was said and done, taken from the records without their order of
/// arrival. Only the conversation that is on screen at the end counts.
#[derive(Default, PartialEq, Debug)]
struct Said {
    /// Prompts and replies.
    turns: Vec<String>,
    calls: Vec<String>,
}

const YOU: &str = "You";

fn said(source: Source, run: &[Value]) -> Said {
    // The parts of a reply by number, and whether each is the last.
    type Parts = std::collections::BTreeMap<u64, (String, bool)>;
    fn reply<'a>(turns: &'a mut Vec<(String, Parts)>, id: &str) -> &'a mut Parts {
        let at = turns.iter().position(|(key, _)| key == id);
        let at = at.unwrap_or_else(|| {
            turns.push((id.to_owned(), Parts::new()));
            turns.len() - 1
        });
        &mut turns[at].1
    }
    let mut turns = Vec::new();
    let mut calls: Vec<(String, &str)> = Vec::new();
    let mut now = None;
    let mut joined = false;
    for (n, row) in run.iter().enumerate() {
        let get = |key: &str| row[key].as_str().unwrap_or_default();
        let (event, item) = (get("event"), get("item"));
        let next = conversation(&run[..=n]);
        if next != now {
            now = next;
            turns.clear();
            calls.clear();
        }
        if row["agent"].is_string() || source == Source::Claude && Some(get("session_id")) != now {
            continue;
        }
        // Nobody was there to report the message of a turn that already ran.
        let first = !joined && row["turnId"].is_string();
        joined |= first;
        if first
            && event != "turn/started"
            && !["userMessage", "enteredReviewMode", "contextCompaction"].contains(&item)
        {
            turns.push((YOU.to_owned(), Parts::new()));
        }
        let (id, name) = match (event, item) {
            ("submitted", _) if !row["notice"].is_string() => {
                turns.push((YOU.to_owned(), Parts::new()));
                continue;
            }
            ("message", _) if !get("message_id").starts_with(notice::ID) => {
                reply(&mut turns, get("message_id")).insert(
                    row["index"].as_u64().unwrap(),
                    (get("delta").to_owned(), row["final"] == true),
                );
                continue;
            }
            (_, "userMessage") if row["automatic"] != true => {
                reply(&mut turns, &format!("{YOU} {}", get("itemId")));
                continue;
            }
            ("item/agentMessage/delta", _) => {
                let parts = reply(&mut turns, get("itemId"));
                parts.insert(parts.len() as u64, (get("text").to_owned(), false));
                continue;
            }
            // The whole reply replaces its parts.
            ("item/completed", "agentMessage") => {
                *reply(&mut turns, get("itemId")) =
                    Parts::from([(0, (get("text").to_owned(), true))]);
                continue;
            }
            ("tool", _) => (get("id"), get("name")),
            ("item/permissions/requestApproval", "question") => (get("itemId"), item),
            ("serverRequest/resolved", _) => {
                for (_, end) in calls
                    .iter_mut()
                    .filter(|(call, _)| call.ends_with(" question: "))
                {
                    *end = "done";
                }
                continue;
            }
            (_, "subAgentActivity") if !row["line"].is_string() => continue,
            (
                _,
                "commandExecution" | "dynamicToolCall" | "fileChange" | "imageGeneration"
                | "imageView" | "mcpToolCall" | "subAgentActivity" | "webSearch",
            ) => (get("itemId"), item),
            _ => continue,
        };
        // Older launchers did not number the calls.
        if id.is_empty() {
            continue;
        }
        let end = match (get("phase"), event) {
            ("PostToolUseFailure" | "PermissionDenied", _) => "failed",
            (_, "item/completed") if row["failed"] == true => "failed",
            ("PostToolUse", _) | (_, "item/completed") => "done",
            _ => "open",
        };
        let call = format!("{id} {name}: ");
        match calls.iter_mut().find(|(key, _)| *key == call) {
            Some((_, now)) => *now = end,
            None => calls.push((call, end)),
        }
    }
    let turns = turns.into_iter().filter_map(|(id, parts)| {
        if id.starts_with(YOU) {
            return Some(YOU.to_owned());
        }
        // A reply stops where a part is missing.
        let mut text = String::new();
        for n in 0.. {
            let Some((part, last)) = parts.get(&n) else {
                break;
            };
            text.push_str(part);
            if *last {
                break;
            }
        }
        (!text.is_empty()).then(|| format!("{id}: {text}"))
    });
    Said {
        turns: turns.collect(),
        calls: calls.into_iter().map(|(call, end)| call + end).collect(),
    }
}

/// The same from what Chat keeps.
fn kept(reader: &EventLog) -> Said {
    let mut kept = Said::default();
    for entry in &reader.entries {
        match entry {
            Entry::User(..) => kept.turns.push(YOU.into()),
            Entry::Message { id, body, .. }
                if !body.is_empty()
                    && ![notice::ID, summary::ID, PLAN, ANSWERS]
                        .iter()
                        .any(|kind| id.starts_with(kind)) =>
            {
                kept.turns.push(format!("{id}: {body}"));
            }
            Entry::Tool { id, name, phase } if !id.is_empty() => {
                let end = match adapters::activity(reader.source, name, phase).0 {
                    ActivityState::Finished => "done",
                    ActivityState::Failed => "failed",
                    _ => "open",
                };
                kept.calls.push(format!("{id} {name}: {end}"));
            }
            _ => {}
        }
    }
    kept
}

/// The conversation that the program shows after these records.
fn conversation(run: &[Value]) -> Option<&str> {
    let codex = run.iter().find_map(|row| row["threadId"].as_str());
    let started = run.iter().rfind(|row| row["event"] == "ready");
    let claude = started.or(run.first()).map(|row| &row["session_id"]);
    codex.or(claude.and_then(Value::as_str))
}

struct End {
    state: (State, bool, bool, usize),
    /// Whether the empty prompt takes a message, a second after the last event.
    free: bool,
    shown: Vec<String>,
}

/// Read the log as Chat does, the first records at once, and compare every
/// point of it with every screen. Together these are all delays between the
/// two. None if Chat gave up on the log, which also ends sending.
fn arrive(
    case: &Case,
    run: &[Value],
    at_once: usize,
    screens: &[(&'static str, Frame)],
) -> Result<Option<End>, (&'static str, String)> {
    let mut reader = case.reader();
    reader.describe(case.details());
    let mut window = Window::new(case.source);
    let mut seen: Vec<(Conversation, Option<&str>)> = Vec::new();
    let mut offers = [None, None];
    let mut free = false;
    for n in at_once.clamp(1, run.len())..=run.len() {
        let first = if seen.is_empty() { 0 } else { n - 1 };
        let Ok(screen) = reader.update(run[first..n].to_vec()) else {
            return Ok(None);
        };
        let state = reader.conversation;
        window.receive(&reader, screen.readonly);
        // The dialog of a new request may not be on screen yet.
        if asks(&run[n - 1]) && window.sends(&screens[0].1) {
            return Err(("Chat can send before a dialog opens", format!("event {n}")));
        }
        // A second later only the log and the screen count.
        window.chat.asking = None;
        let turn = run[..n].iter().rposition(|row| {
            row["event"] == "submitted" && !row["notice"].is_string()
                || ["interrupt", "ready"].contains(&row["event"].as_str().unwrap())
        });
        let asked = run[turn.unwrap_or(0)..n].iter().any(asks);
        for (name, frame) in screens {
            if *name != PROMPT && window.sends(frame) {
                return Err(("Chat can send into", format!("{name} after event {n}")));
            }
        }
        // Reading a dialog takes long and depends only on this state.
        let offered = &mut offers[usize::from(state.permission)];
        if !asked
            && let Some(name) = offered.get_or_insert_with(|| {
                let mut others = screens.iter().filter(|(name, _)| *name != PLAN_AFTER);
                let found = others.find(|(_, frame)| window.chat.dialog(frame).is_some());
                found.map(|(name, _)| *name)
            })
        {
            let text = format!("{name}, event {n}");
            return Err(("Chat offers what nobody asked,", text));
        }
        // The empty prompt of Claude is proof enough, whatever the log misses.
        free = window.sends(&screens[0].1);
        if case.source == Source::Claude && reader.began.is_some() && !free {
            return Err(("Chat keeps a message back", format!("after event {n}")));
        }
        // Someone pressed Send in an earlier conversation.
        let now = conversation(&run[..n]);
        for (then, id) in seen.iter().filter(|(then, _)| then.session.is_some()) {
            if state.left(then.session) != (*id != now) {
                let text = format!("from {id:?} in {now:?}, event {n}");
                return Err(("Chat mixes conversations,", text));
            }
        }
        seen.push((state, now));
    }
    let (said, kept) = (said(case.source, run), kept(&reader));
    if said != kept {
        return Err((
            "Chat lost or repeated something",
            format!("\n{said:?}\n{kept:?}"),
        ));
    }
    let screen = reader.render().unwrap();
    let state = reader.conversation;
    Ok(Some(End {
        state: (
            state.activity(),
            state.permission,
            state.idle,
            state.prompts,
        ),
        free,
        shown: shown(&reader, &screen),
    }))
}

/// Leave out every event that the problem does not need.
fn shorten(mut run: Vec<Value>, fails: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let mut n = run.len();
    while n > 0 {
        n -= 1;
        let mut less = run.clone();
        less.remove(n);
        if !less.is_empty() && fails(&less) {
            run = less;
            n = run.len().min(n + 1);
        }
    }
    run
}

fn listed(run: &[Value]) -> String {
    let rows = run.iter().enumerate();
    rows.map(|(n, row)| format!("\n  {}. {row}", n + 1))
        .collect()
}

#[test]
fn chat_follows_the_status_and_the_dialogs_of_the_program() {
    use State::*;
    let mut problems = Vec::new();
    for case in cases() {
        for (version, screens) in screens(case.source) {
            let mut reader = case.reader();
            let mut window = Window::new(case.source);
            let (mut waits, mut idle) = (false, false);
            let mut dialog = None;
            for (n, step) in case.steps.iter().enumerate() {
                waits = step.waits.unwrap_or(waits);
                idle = step.idle.unwrap_or(idle);
                for row in &step.records {
                    let screen = reader.update(vec![row.clone()]).unwrap();
                    window.receive(&reader, screen.readonly);
                    // The user needs longer than a second.
                    window.chat.asking = None;
                    if asks(row) {
                        dialog = Some(dialog_of(row));
                    }
                }
                if !waits || step.answered {
                    dialog = None;
                }
                let status = match step.status {
                    Completed => Ready,
                    other => other,
                };
                let shows = dialog.unwrap_or(PROMPT);
                let frame = &screens.iter().find(|(name, _)| *name == shows).unwrap().1;
                let begun = match &reader.live {
                    Some(live) => live.running,
                    None if case.source == Source::Codex => {
                        reader.turn.is_some() && !reader.ended && step.status == Working
                    }
                    None => reader.began.is_some(),
                };
                let sends = shows == PROMPT && (idle || begun);
                let offers = FORMS.contains(&shows);
                let found = (
                    window.chat.state.activity(),
                    window.sends(frame),
                    window.chat.dialog(frame).is_some(),
                );
                let mut wrong = found != (status, sends, offers);
                // A command that sends to an agent never overtakes a request.
                let claude = case.source == Source::Claude;
                wrong |= waits && log_blocker(&window.chat.state, claude).is_none();
                // Output that looks like a dialog is none.
                wrong |= !waits
                    && screens
                        .iter()
                        .filter(|(name, _)| *name != PLAN_AFTER)
                        .any(|(_, frame)| window.chat.dialog(frame).is_some());
                if wrong {
                    problems.push(format!(
                        "{} (events {}, screen {version}), step {n}: the program shows {shows}, \
                         expected {status:?}, send {sends}, form {offers}, but Chat has {found:?}",
                        case.name, case.versions
                    ));
                }
            }
        }
    }
    finish(problems);
}

#[test]
fn no_order_of_arrival_allows_more_or_loses_a_turn() {
    let started = Instant::now();
    let mut count = 0;
    let mut problems = Vec::new();
    // Only the helper of OpenCode writes its log, in order and in one piece.
    let native = |case: &Case| case.source != Source::OpenCode;
    for case in cases().into_iter().filter(native) {
        for (version, screens) in screens(case.source) {
            let run = case.records();
            let mut kinds = Vec::new();
            let mut check = |change: String, run: Vec<Value>, at_once: usize, may_stop: bool| {
                count += 1;
                let (kind, text) = match arrive(&case, &run, at_once, &screens) {
                    Ok(Some(end)) => return Some(end),
                    Ok(None) if may_stop => return None,
                    Ok(None) => ("Chat gave up", String::new()),
                    Err(problem) => problem,
                };
                // One example says enough.
                if kinds.contains(&kind) {
                    return None;
                }
                kinds.push(kind);
                let fails = |run: &[Value]| match arrive(&case, run, at_once, &screens) {
                    Ok(end) => end.is_none() && text.is_empty(),
                    Err((other, _)) => other == kind,
                };
                problems.push(format!(
                    "{} (events {}, screen {version}), {change}: {kind} {text}\nShortest:{}",
                    case.name,
                    case.versions,
                    listed(&shorten(run, fails))
                ));
                None
            };
            let Some(whole) = check("as recorded".into(), run.clone(), 0, false) else {
                continue;
            };
            let (mut same, mut stuck) = (Vec::new(), Vec::new());
            for n in 0..run.len() {
                let mut other = run.clone();
                other.remove(n);
                // Later events can make no sense without the start.
                let starts = ["ready", "turn/started"].contains(&run[n]["event"].as_str().unwrap());
                let name = format!("event {} lost", n + 1);
                // Without its answer a request can wait until its turn ends, and
                // without that end Codex can still be at work.
                let ends = |row: &Value| row["event"] == "turn/completed";
                let waits =
                    run[n]["event"] == "serverRequest/resolved" && !run[n..].iter().any(ends);
                if let Some(end) = check(name.clone(), other, 0, starts)
                    && whole.free
                    && !end.free
                    && !ends(&run[n])
                    && !waits
                {
                    stuck.push(format!("{}, {name}: Chat keeps waiting", case.name));
                }
                let mut other = run.clone();
                other.insert(n, run[n].clone());
                check(format!("event {} twice", n + 1), other, 0, true);
                let name = format!("reopened after event {}", n + 1);
                if let Some(end) = check(name.clone(), run.clone(), n + 1, false) {
                    same.push((name, end, true));
                }
                // Claude Code does not wait for these hooks. Codex has an order.
                let phase = run[n]["phase"].as_str().unwrap_or_default();
                if case.source != Source::Claude
                    || run[n]["event"] != "message" && !phase.starts_with("Post")
                {
                    continue;
                }
                for later in [1, 3] {
                    let mut other = run.clone();
                    let row = other.remove(n);
                    other.insert((n + later).min(other.len()), row);
                    let name = format!("event {} late by {later}", n + 1);
                    if let Some(end) = check(name.clone(), other, 0, false) {
                        same.push((name, end, false));
                    }
                }
            }
            problems.append(&mut stuck);
            for (name, end, all) in same {
                if end.state != whole.state || all && end.shown != whole.shown {
                    problems.push(format!(
                        "{}, {name}: ends with {:?} {:#?}\ninstead of {:?} {:#?}",
                        case.name, end.state, end.shown, whole.state, whole.shown
                    ));
                }
            }
        }
    }
    println!("{count} runs in {:?}", started.elapsed());
    finish(problems);
}

#[test]
#[ignore = "run by reader_mutations"]
fn mutate_reader_chat_records() {
    let check = |screen: Result<Screen, String>| {
        if let Ok(screen) = screen {
            super::super::validate(&screen, 1).unwrap();
        }
    };
    let size = |rows: &[Value]| json!(rows).to_string().len();
    let cases = cases();
    for (source, ..) in RECORDINGS {
        let own = cases.iter().filter(|case| case.source == source);
        let case = own.max_by_key(|case| size(&case.records())).unwrap();
        let seed = json!(case.records()).to_string();
        crate::platform::mutations::bytes(seed.as_bytes(), |data| {
            if let Ok(records) = serde_json::from_slice(data) {
                check(case.reader().update(records));
            }
        });
    }
    let case = cases.iter().max_by_key(|case| size(&case.rows)).unwrap();
    let seed: String = case.rows.iter().map(|row| format!("{row}\n")).collect();
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("f00.jsonl");
    crate::platform::mutations::bytes(seed.as_bytes(), |data| {
        std::fs::write(&log, data).unwrap();
        let read = transcript::read_log(&log, &mut None);
        assert!(read.is_ok() || data != seed.as_bytes());
        let Ok((events, details, _)) = read else {
            return;
        };
        let mut reader = case.reader();
        let screen = reader.direct(super::super::Direct::Transcript(events, details));
        if data == seed.as_bytes() {
            assert_eq!(shown(&reader, screen.as_ref().unwrap()), case.direct);
        }
        check(screen);
    });
}
