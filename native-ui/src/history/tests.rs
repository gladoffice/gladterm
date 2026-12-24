use super::*;
use crate::chat::Harness;
use serde_json::json;
use std::io::Write;

fn log(home: &Path, path: &str, rows: &[Value]) -> PathBuf {
    let path = home.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut file = fs::File::create(&path).unwrap();
    for row in rows {
        writeln!(file, "{row}").unwrap();
    }
    path
}

fn query(text: &str) -> Query {
    Query {
        text: text.into(),
        ..Query::default()
    }
}

fn target<'a>(text: &str, root: Option<&'a Path>) -> Target<'a> {
    Target::text(&query(text), root, false).unwrap()
}

fn find(home: &Path, query: &str, scope: Option<&Path>) -> Vec<Hit> {
    lookup(home, target(query, scope))
}

fn read(hit: &Hit) -> io::Result<String> {
    let (_, page) = Reader::open(hit, None, &AtomicBool::new(false))?;
    Ok(page.entries[page.selected].text.to_string())
}

fn lookup(home: &Path, target: Target) -> Vec<Hit> {
    let (hits, skipped) = same_with_index(home, &target);
    assert_eq!(skipped, 0);
    hits
}

/// Search without an index, while it is made and with it.
fn same_with_index(home: &Path, target: &Target) -> (Vec<Hit>, usize) {
    let search = |index| {
        let mut hits = vec![];
        let report = target.search_roots(
            &AtomicBool::new(false),
            |hit| {
                hits.push(hit);
                true
            },
            Some(&home.join(".claude")),
            Some(&home.join(".codex")),
            index,
        );
        (hits, report.skipped)
    };
    let live = search(None);
    for _ in 0..2 {
        let indexed = search(Some(home.join("index")));
        assert_eq!(format!("{indexed:?}"), format!("{live:?}"));
    }
    live
}

#[test]
fn searches_visible_text_across_agents_and_archived_sessions() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let message = "请修复窗口缩放后的光标偏移，调用resolveTerminalPath 打开src/foo_bar.rs";
    let header =
        json!({"type":"session_meta","payload":{"id":"codex-id","cwd":"/work/project/sub"}});
    log(
        home,
        ".claude/projects/-work-project/c.jsonl",
        &[
            json!({"type":"user","cwd":"/work/project","sessionId":"claude-id","timestamp":"2026-01-03T11:00:00Z","message":{"content":message}}),
            json!({"type":"user","message":{"content":[{"type":"tool_result","content":"hidden"}]}}),
            json!({"type":"assistant","message":{"content":[{"type":"thinking","thinking":"hidden"},{"type":"text","text":"Done"}]}}),
            json!({"type":"user","isMeta":true,"message":{"content":"hidden"}}),
            json!({"type":"user","isSidechain":true,"message":{"content":"hidden"}}),
        ],
    );
    log(
        home,
        ".codex/archived_sessions/rollout-c.jsonl",
        &[
            header,
            json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":message}]}}),
            json!({"type":"event_msg","payload":{"type":"agent_message","message":message}}),
            json!({"type":"response_item","payload":{"type":"message","role":"developer","content":[{"type":"input_text","text":"hidden"}]}}),
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>hidden"}]}}),
            json!({"type":"response_item","payload":{"type":"function_call_output","output":"hidden"}}),
        ],
    );
    log(
        home,
        ".codex/sessions/2026/01/03/rollout-x.jsonl",
        &[
            json!({"type":"session_meta","payload":{"id":"another-id","cwd":"/work/project-2"}}),
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"请修复窗口缩放"}]}}),
        ],
    );
    for query in ["窗口", "口", "光标偏移", "RESOLVE", "bar", "src/foo_bar.rs"] {
        let hits = find(home, query, Some(Path::new("/work/project")));
        assert_eq!(hits.len(), 2, "{query}");
        let claude = hits.iter().find(|h| h.agent == "Claude Code").unwrap();
        assert_eq!(claude.role, Role::User);
        assert_eq!(claude.timestamp, "2026-01-03T11:00:00Z");
        assert_eq!(claude.session, "claude-id");
        assert_eq!(claude.excerpt.text, message);
        assert_eq!(
            claude.excerpt.text[claude.excerpt.matched.clone().unwrap()].to_lowercase(),
            query.to_lowercase()
        );
        let codex = hits.iter().find(|h| h.agent == "Codex").unwrap();
        assert_eq!(codex.role, Role::Assistant);
        assert_eq!(codex.session, "codex-id");
        assert_eq!(codex.cwd.as_deref(), Some(Path::new("/work/project/sub")));
        assert_eq!(read(codex).unwrap(), message);
    }
    assert_eq!(find(home, "窗口", None).len(), 3);
    assert!(find(home, "hidden", None).is_empty());
}

#[test]
fn finds_human_follow_ups_between_claude_tool_calls_once() {
    let home = tempfile::tempdir().unwrap();
    let prompt = "继续检查进度";
    let queued = |origin: &str, body: Value| {
        json!({"type":"attachment","attachment":{"type":"queued_command",
            "commandMode":"prompt","humanTurn":true,"origin":{"kind":origin},"prompt":body}})
    };
    log(
        home.path(),
        ".claude/projects/demo/session.jsonl",
        &[
            json!({"type":"user","message":{"content":"hi"}}),
            json!({"type":"queue-operation","operation":"enqueue","content":prompt}),
            json!({"type":"queue-operation","operation":"remove","reason":"absorbed_mid_turn","content":prompt}),
            queued("human", json!(prompt)),
            queued("peer", json!("hidden")),
            queued(
                "human",
                json!([{"type":"text","text":"后续问题"},{"type":"tool_result","content":"hidden"}]),
            ),
            json!({"type":"attachment","attachment":{"type":"queued_command","commandMode":"task-notification","prompt":"hidden"}}),
            json!({"type":"api-request-blob","message":{"content":prompt}}),
        ],
    );
    for query in [prompt, "后续问题"] {
        let hits = find(home.path(), query, None);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].role, Role::User);
        assert_eq!(read(&hits[0]).unwrap(), query);
    }
    assert!(find(home.path(), "hidden", None).is_empty());
}

#[test]
fn skips_large_records_and_reports_incomplete_results() {
    let home = tempfile::tempdir().unwrap();
    let path = log(
        home.path(),
        ".claude/projects/demo/session.jsonl",
        &[json!({"type":"user","message":{"content":"first match"}})],
    );
    let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
    writeln!(file, "{}", "x".repeat(RECORD_LIMIT + 10)).unwrap();
    writeln!(
        file,
        "{}",
        json!({"type":"user","message":{"content":"last match"}})
    )
    .unwrap();
    let mut rows = vec![];
    let report = target("match", None).search_roots(
        &AtomicBool::new(false),
        |hit| {
            rows.push(hit.excerpt.text);
            true
        },
        Some(&home.path().join(".claude")),
        None,
        None,
    );
    assert_eq!(same_with_index(home.path(), &target("match", None)).1, 1);
    assert_eq!(rows, ["last match", "first match"]);
    assert_eq!(report.skipped, 1);
}

#[test]
fn reopens_an_exact_message_across_chunks_but_rejects_an_in_place_rewrite() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let large = format!(
        "{}\nexample.针 → {}",
        "中".repeat(80_000),
        "文".repeat(120_000)
    );
    let path = log(
        home,
        ".claude/projects/demo/session.jsonl",
        &[
            json!({"type":"assistant","message":{"content":[{"type":"text","text":"first example.针"}]}}),
            json!({"type":"user","message":{"content":large}}),
        ],
    );
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    write!(file, "{{\"type\":\"user\",\"message\":").unwrap();
    let hits = find(home, "example.针", None);
    assert_eq!(hits.len(), 2);
    assert!(hits[0].excerpt.text.contains("example.针"));
    assert!(hits[0].excerpt.text.chars().count() < 200);
    writeln!(file, "{{\"content\":\"new example.针\"}}}}").unwrap();
    assert_eq!(read(&hits[0]).unwrap(), large);
    assert_eq!(read(&hits[1]).unwrap(), "first example.针");
    let rewritten = fs::read_to_string(&path)
        .unwrap()
        .replace("example.针", "example.线");
    fs::write(&path, rewritten).unwrap();
    assert!(read(&hits[0]).is_err());
    assert_eq!(find(home, "example.线", None).len(), 3);
}

#[test]
fn does_not_follow_links_and_stops_immediately_when_cancelled() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let row = json!({"type":"user","message":{"content":"query"}});
    let path = log(
        home,
        ".claude/projects/demo/session.jsonl",
        &[row.clone(), row],
    );
    crate::platform::files::symlink(&path, path.with_file_name("link.jsonl")).unwrap();
    crate::platform::files::symlink(path.parent().unwrap(), home.join(".claude/projects/linked"))
        .unwrap();
    assert_eq!(find(home, "query", None).len(), 2);
    let cancel = AtomicBool::new(false);
    let mut count = 0;
    target("query", None).search_roots(
        &cancel,
        |_| {
            count += 1;
            cancel.store(true, Ordering::Relaxed);
            true
        },
        Some(&home.join(".claude")),
        None,
        None,
    );
    assert_eq!(count, 1);
    let report = target("query", None).search_roots(
        &cancel,
        |_| panic!(),
        Some(&home.join(".claude")),
        None,
        None,
    );
    assert_eq!(report.scanned, 0);
}

#[test]
fn related_files_show_one_prompt_per_edit_turn_without_tool_output_or_filename_mentions() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let edit = json!({"type":"assistant","cwd":"/work","message":{"content":[
        {"type":"tool_use","name":"Edit","input":{"file_path":"src/target.rs","new_string":"private"}}
    ]}});
    log(
        home,
        ".claude/projects/demo/session.jsonl",
        &[
            json!({"type":"user","cwd":"/work","message":{"content":"Implement the selector"}}),
            edit.clone(),
            json!({"type":"user","message":{"content":[{"type":"tool_result","content":"private"}]}}),
            edit,
            json!({"type":"user","cwd":"/work","message":{"content":"Read src/target.rs"}}),
            json!({"type":"assistant","cwd":"/work","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"/work/src/target.rs"}}]}}),
        ],
    );
    log(
        home,
        ".codex/sessions/rollout-c.jsonl",
        &[
            json!({"type":"session_meta","payload":{"cwd":"/work"}}),
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Rename this file"}]}}),
            json!({"type":"response_item","payload":{"type":"custom_tool_call","name":"apply_patch","input":"*** Begin Patch\n*** Update File: src/old.rs\n*** Move to: src/target.rs\n+private\n*** End Patch"}}),
        ],
    );
    let hits = lookup(home, Target::Related(Path::new("/work/src/target.rs")));
    let mut results: Vec<_> = hits.iter().map(|hit| read(hit).unwrap()).collect();
    results.sort();
    assert_eq!(results, ["Implement the selector", "Rename this file"]);
    assert!(lookup(home, Target::Related(Path::new("/another/src/target.rs"))).is_empty());
    assert_eq!(
        lookup(home, Target::Related(Path::new("/work/src/old.rs"))).len(),
        1
    );
}

#[test]
fn escaped_queries_match_every_json_spelling() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join(".claude/projects/p/a.jsonl");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let row = |text: &str| format!(r#"{{"type":"user","message":{{"content":"{text}"}}}}"#);
    let rows = [
        row(r#"open src/Main.rs and say \"hi\" in C:\\dir"#),
        row(r"open src\/main.rs and say \u0022hi\u0022 in C:\u005cdir"),
        row("nothing here"),
        r#"{"type":"user","message":{"content":[{"type":"text","text":"end"},{"type":"text","text":"start"}]}}"#
            .to_owned(),
    ];
    fs::write(&file, rows.join("\n") + "\n").unwrap();
    for query in ["src/main.rs", r#"say "HI""#, r"C:\dir", r#"" in c:\d"#] {
        assert_eq!(find(home.path(), query, None).len(), 2, "{query}");
    }
    assert_eq!(find(home.path(), "end\nstart", None).len(), 1);
}

#[test]
#[ignore = "benchmark: run with --release -- --ignored --nocapture"]
fn benchmark_history_search() {
    let home = tempfile::tempdir().unwrap();
    let output = "    let value = compute(input, 42);\n".repeat(120);
    let rows = (0..40_000)
        .map(|i| match i % 4 {
            0 => json!({"type":"user","message":{"content":format!("question {i} about the parser")}}),
            1 => json!({"type":"assistant","message":{"content":[{"type":"text","text":"Reading the code now."}]}}),
            _ => json!({"type":"user","message":{"content":[{"type":"tool_result","content":output}]}}),
        })
        .collect::<Vec<_>>();
    log(home.path(), ".claude/projects/p/a.jsonl", &rows);
    for query in ["absent-name", "docs/absent.md", "two\nlines"] {
        let mut times = (0..5)
            .map(|_| {
                let start = std::time::Instant::now();
                assert!(find(home.path(), query, None).is_empty());
                start.elapsed()
            })
            .collect::<Vec<_>>();
        times.sort_unstable();
        println!("{query:?}: {:?}", times[2]);
    }
}

#[test]
fn pages_through_a_whole_conversation_from_a_result() {
    let home = tempfile::tempdir().unwrap();
    let mut rows = vec![];
    for n in 0..200 {
        rows.push(
            json!({"type":"user","timestamp":format!("2026-01-03T11:{:02}:{:02}Z", n / 60, n % 60),
            "gitBranch":"main","message":{"content":format!("message {n}.")}}),
        );
        rows.push(json!({"type":"user","message":{"content":[{"type":"tool_result","content":"hidden"}]}}));
    }
    rows.push(json!({"type":"ai-title","aiTitle":"Older title"}));
    rows.push(json!({"type":"ai-title","aiTitle":"Latest title"}));
    rows.push(
        json!({"type":"assistant","timestamp":"2026-01-03T12:00:00Z",
        "message":{"model":"claude-test","content":[{"type":"text","text":"Done"}]}}),
    );
    log(home.path(), ".claude/projects/demo/session.jsonl", &rows);
    let never = AtomicBool::new(false);
    let hit = find(home.path(), "MESSAGE 100.", None).remove(0);
    let needle = query("MESSAGE 100.").pattern().ok();
    let (reader, page) = Reader::open(&hit, needle, &never).unwrap();
    assert_eq!(page.entries[0].matches.len(), 1);
    assert_eq!(page.entries[0].matches[0], 0..12);
    assert_eq!(page.entries.len(), 40);

    let mut texts: Vec<_> = page.entries.iter().map(|e| e.text.to_string()).collect();
    let mut next = page.next;
    while let Some(at) = next {
        let page = reader.newer(at, &never).unwrap();
        texts.extend(page.entries.iter().map(|e| e.text.to_string()));
        next = page.next;
    }
    next = page.before;
    while let Some(at) = next {
        let page = reader.older(Some(at), &never).unwrap();
        texts.splice(0..0, page.entries.iter().map(|e| e.text.to_string()));
        next = page.next;
    }
    let mut expected: Vec<_> = (0..200).map(|n| format!("message {n}.")).collect();
    expected.push("Done".into());
    assert_eq!(texts, expected);
    let last = reader.older(None, &never).unwrap();
    assert_eq!(&*last.entries.last().unwrap().text, "Done");

    let info = reader.info(&never).unwrap();
    assert_eq!(info.title.as_deref(), Some("Latest title"));
    assert_eq!(info.model.as_deref(), Some("claude-test"));
    assert_eq!(info.branch.as_deref(), Some("main"));
    assert_eq!(info.started, Some(local_time("2026-01-03T11:00:00Z")));
    assert_eq!(info.updated, Some(local_time("2026-01-03T12:00:00Z")));
    assert_eq!(local_time("unknown"), "unknown");
}

#[test]
fn finds_the_transcript_of_exactly_this_session() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let claude = |text: &str| json!({"type":"user","cwd":"/work","message":{"content":text}});
    // The other session shares the folder and was written later.
    let mine = ".claude/projects/-work/0a1b.jsonl";
    log(home, mine, &[claude("shared words")]);
    log(
        home,
        ".claude/projects/-work/ffff.jsonl",
        &[claude("shared words")],
    );
    for (name, id) in [("2026-0a1b", "0a1b"), ("copy-of-0a1b", "ffff")] {
        log(
            home,
            &format!(".codex/sessions/2026/01/03/rollout-{name}.jsonl"),
            &[
                json!({"type":"session_meta","payload":{"id":id,"cwd":"/work"}}),
                json!({"type":"response_item","payload":{"type":"message","role":"assistant",
                    "content":[{"type":"output_text","text":"shared words"}]}}),
            ],
        );
    }
    let find = |native, session: &str| {
        let held = Held {
            native,
            session: session.into(),
            ..Held::default()
        };
        let (claude, codex) = (home.join(".claude"), home.join(".codex"));
        Transcript::find_in(held, Some(&claude), Some(&codex))
    };
    for (native, file) in [
        (Harness::Claude, "-work/0a1b.jsonl"),
        (Harness::Codex, "2026/01/03/rollout-2026-0a1b.jsonl"),
    ] {
        let transcript = find(Some(native), "0a1b");
        let Transcript::Saved(source) = &transcript else {
            panic!("{native:?}");
        };
        assert_eq!(source.file, Path::new(file));
        assert_eq!(list(&transcript, &query("shared")).len(), 1);
        for unknown in ["", "0a", "a1b"] {
            assert!(matches!(find(Some(native), unknown), Transcript::Held(_)));
        }
    }
    assert!(matches!(find(None, "0a1b"), Transcript::Held(_)));
}

fn list(transcript: &Transcript, query: &Query) -> Vec<Hit> {
    let folder = tempfile::tempdir().unwrap();
    let search = |index| {
        let mut hits = vec![];
        let never = AtomicBool::new(false);
        let report = transcript.search_with(query, index, &never, |hit| {
            hits.push(hit);
            true
        });
        assert_eq!(report.unwrap().skipped, 0);
        hits
    };
    let live = search(None);
    for _ in 0..2 {
        let indexed = search(Some(folder.path().join("index")));
        assert_eq!(format!("{indexed:?}"), format!("{live:?}"));
    }
    live
}

#[test]
fn lists_every_line_of_a_conversation_newest_first() {
    let message = |prompt, text: &str| Message {
        prompt,
        text: text.into(),
        time: Some("2026-01-03T11:00:00Z".parse().unwrap()),
    };
    let long = format!("{} Target end", "word ".repeat(100));
    let reply = format!("First\n\n{long}\nLast");
    let held = Transcript::Held(Arc::new(Held {
        agent: "Demo".into(),
        messages: vec![message(Some(0), "Find the target"), message(None, &reply)],
        ..Held::default()
    }));
    let home = tempfile::tempdir().unwrap();
    log(
        home.path(),
        ".claude/projects/demo/session.jsonl",
        &[
            json!({"type":"user","timestamp":"2026-01-03T11:00:00Z","message":{"content":"Find the target"}}),
            json!({"type":"assistant","timestamp":"2026-01-03T11:00:00Z","message":{"content":[{"type":"text","text":reply}]}}),
        ],
    );
    let session = Held {
        native: Some(Harness::Claude),
        session: "session".into(),
        ..Held::default()
    };
    let saved = Transcript::find_in(session, Some(&home.path().join(".claude")), None);
    assert!(matches!(saved, Transcript::Saved(_)));
    for transcript in [held, saved] {
        let lines = |query: &Query| -> Vec<_> {
            let hits = list(&transcript, query).into_iter();
            hits.map(|hit| hit.excerpt.line.unwrap()).collect()
        };
        assert_eq!(
            lines(&query("")),
            ["Last", &long, "First", "Find the target"]
        );
        assert_eq!(lines(&query("target")), [&*long, "Find the target"]);
        let exact = Query {
            case_sensitive: true,
            ..query("target")
        };
        assert_eq!(lines(&exact), ["Find the target"]);
        let pattern = Query {
            regex: true,
            ..query("^(First|Last)$")
        };
        assert_eq!(lines(&pattern), ["Last", "First"]);
        assert!(lines(&query("missing")).is_empty());
        let broken = Query {
            regex: true,
            ..query("(")
        };
        let never = AtomicBool::new(false);
        let failed = transcript.search_with(&broken, None, &never, |_| true);
        assert!(failed.is_err());

        let hits = list(&transcript, &query("target"));
        assert_eq!(hits[0].role, Role::Assistant);
        assert_eq!(hits[1].role, Role::User);
        let shown = &hits[0].excerpt;
        assert!(shown.text.len() < 200);
        assert_eq!(&shown.text[shown.matched.clone().unwrap()], "Target");
        assert_eq!(local_time(&hits[0].timestamp).len(), 19);

        let needle = query("target").pattern().ok();
        let (reader, page) = Reader::open(&hits[0], needle, &never).unwrap();
        let opened = &page.entries[page.selected];
        assert_eq!((&*opened.text, opened.matches.len()), (&*reply, 1));
        // The prompt before it is on the page already or one page up.
        let before = match page.before {
            Some(at) => reader.older(Some(at), &never).unwrap().entries,
            None => reader.newer(0, &never).unwrap().entries,
        };
        assert_eq!(&*before[0].text, "Find the target");
        assert_eq!(before[0].matches.len(), 1);
        assert!(reader.info(&never).unwrap().started.is_some());
    }
}

#[test]
fn codex_sessions_have_names_and_leave_subagents_out() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let said = |text: &str| {
        json!({"type":"response_item","timestamp":"2026-01-03T11:00:00Z","payload":{"type":"message",
            "role":"user","content":[{"type":"input_text","text":text}]}})
    };
    let meta = |id: &str, source: Value| {
        json!({"type":"session_meta","payload":{"id":id,"cwd":"/work","source":source,
            "git":{"branch":"topic"}}})
    };
    log(
        home,
        ".codex/sessions/2026/01/03/rollout-parent.jsonl",
        &[
            meta("parent", json!("cli")),
            json!({"type":"turn_context","payload":{"model":"codex-test"}}),
            said("find me"),
        ],
    );
    log(
        home,
        ".codex/sessions/2026/01/03/rollout-child.jsonl",
        &[
            meta(
                "child",
                json!({"subagent":{"thread_spawn":{"parent_thread_id":"parent"}}}),
            ),
            said("find me"),
        ],
    );
    log(
        home,
        ".codex/session_index.jsonl",
        &[
            json!({"id":"parent","thread_name":"Old name"}),
            json!({"id":"child","thread_name":"Child"}),
            json!({"id":"parent","thread_name":"New name"}),
        ],
    );
    let hits = find(home, "find me", None);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].session, "parent");
    let never = AtomicBool::new(false);
    let (reader, page) = Reader::open(&hits[0], None, &never).unwrap();
    assert_eq!(page.entries.len(), 1);
    let info = reader.info(&never).unwrap();
    assert_eq!(info.title.as_deref(), Some("New name"));
    assert_eq!(info.model.as_deref(), Some("codex-test"));
    assert_eq!(info.branch.as_deref(), Some("topic"));

    // The session shown in Chat counts even if another agent started it.
    let held = Held {
        native: Some(Harness::Codex),
        session: "child".into(),
        ..Held::default()
    };
    let child = Transcript::find_in(held, None, Some(&home.join(".codex")));
    assert!(matches!(child, Transcript::Saved(_)));
    let hits = list(&child, &query("find me"));
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].session, "child");
}

#[test]
fn finds_a_message_again_by_its_position() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let said = |text: &str| json!({"type":"user","message":{"content":text}});
    log(
        home,
        ".claude/projects/demo/c.jsonl",
        &[
            said("one needle"),
            json!({"type":"summary"}),
            said("two needle"),
        ],
    );
    let hits = find(home, "needle", None);
    let Transcript::Saved(source) = &hits[0].transcript else {
        panic!("not saved");
    };
    for hit in &hits {
        let again = locate::read(source, "c", Some(hit.at())).unwrap();
        assert_eq!(read(&again).unwrap(), read(hit).unwrap());
    }
    let last = locate::read(source, "c", None).unwrap();
    assert_eq!(read(&last).unwrap(), "two needle");
    assert!(locate::read(source, "c", Some(3)).is_err());
    assert!(locate::read(source, "c", Some(1 << 40)).is_err());
}

/// The files of the index, with their contents.
fn index_files(home: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let entries = fs::read_dir(home.join("index")).unwrap();
    let mut files: Vec<_> = entries
        .map(|entry| entry.unwrap().path())
        .map(|path| (path.clone(), fs::read(path).unwrap()))
        .collect();
    files.sort();
    files
}

#[test]
fn an_index_gives_the_same_results_through_every_change_of_a_transcript() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let said = |n: usize, text: &str| {
        json!({"type":if n.is_multiple_of(3) { "assistant" } else { "user" },"cwd":format!("/work/p{}", n % 2),
            "sessionId":"s","timestamp":format!("t{n}"),"message":{"content":[{"type":"text","text":text}]}})
    };
    let edit = |path: &str| {
        json!({"type":"assistant","cwd":"/work/p1","message":{"content":[
            {"type":"tool_use","name":"Write","input":{"file_path":path,"content":"窗口 private"}}]}})
    };
    let texts = [
        "请修复窗口缩放后的光标偏移",
        "Straße STRASSE ſharp K",
        "say \"hi\" in C:\\dir\tnow",
        "first line\nsecond LINE\r\nthird line 窗",
        "<command-name>/fix</command-name><command-args>the 窗口</command-args>",
        "a",
    ];
    let mut rows: Vec<_> = (0..60).map(|n| said(n, texts[n % 6])).collect();
    rows.insert(10, edit("/work/p1/src/窗.rs"));
    rows.insert(30, edit("src/窗.rs"));
    let mine = log(home, ".claude/projects/a/one.jsonl", &rows);
    let other = log(home, ".claude/projects/b/two.jsonl", &rows[..20]);
    for (name, source) in [("p", json!("cli")), ("c", json!({"subagent":"review"}))] {
        let item = |payload: Value| json!({"type":"response_item","payload":payload});
        let text = |role: &str| {
            item(
                json!({"type":"message","role":role,"content":[{"type":"input_text","text":texts[0]}]}),
            )
        };
        let patch = "*** Begin Patch\n*** Add File: src/窗.rs\n+窗口\n*** End Patch";
        log(
            home,
            &format!(".codex/sessions/2026/01/03/rollout-{name}.jsonl"),
            &[
                json!({"type":"session_meta","payload":{"id":name,"cwd":"/work/p1","source":source}}),
                text("user"),
                item(json!({"type":"function_call","name":"apply_patch",
                    "arguments":json!({"input":patch}).to_string()})),
                text("assistant"),
            ],
        );
    }
    let compare = || {
        // Let the next change have another time.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let mut found = vec![];
        for text in [
            "窗",
            "窗口",
            "a",
            "K",
            "ss",
            "line",
            "LINE",
            "hi\" in c:\\D",
            "/fix the",
            "line\nsecond",
            r"^\w+ line$",
            r"\A(say|a)\z",
            "private",
            "added",
        ] {
            for flags in [0, 1, 2, 4, 7] {
                let query = Query {
                    text: text.into(),
                    case_sensitive: flags & 1 != 0,
                    whole_word: flags & 2 != 0,
                    regex: flags & 4 != 0,
                };
                let root = (flags % 3 == 1).then_some(Path::new("/work/p1"));
                let target = Target::text(&query, root, false).unwrap();
                found.push(same_with_index(home, &target).0.len());
            }
        }
        let file = Path::new("/work/p1/src/窗.rs");
        found.push(same_with_index(home, &Target::Related(file)).0.len());
        found
    };
    let append = |text: &str| {
        let mut file = fs::OpenOptions::new().append(true).open(&mine).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    };
    let found = compare();
    assert!(found[0] > 40 && *found.last().unwrap() == 5, "{found:?}");
    let first = index_files(home);
    assert_eq!(first.len(), 4);
    compare();
    assert_eq!(index_files(home), first, "nothing changed");

    // A little new text is not saved yet, also if its last record is not
    // complete. More of it extends the index.
    append(&format!("{}\n", said(1, "added 窗口")));
    let more = compare();
    assert!(more[0] > found[0]);
    let half = said(2, "added later").to_string();
    append(&half[..40]);
    compare();
    append(&half[40..]);
    compare();
    append("\n\n{broken\n");
    compare();
    assert_eq!(index_files(home), first);
    append(&format!(
        "{}\n{}",
        said(1, &"added ".repeat(400)),
        &half[..40]
    ));
    compare();
    let extended = index_files(home);
    assert_ne!(extended, first);
    append(&format!("{}\n", &half[40..]));
    append(&format!("{}\n", edit("src/窗.rs")));
    compare();
    // More text than an index holds leaves the oldest messages out.
    for n in 0..6 {
        append(&format!("{}\n", said(n, &"added 窗口 ".repeat(1000))));
        compare();
    }

    // The same length, a shorter file, another file and a longer rewrite.
    let text = fs::read_to_string(&mine).unwrap();
    fs::write(&mine, text.replace("added", "ADDEX")).unwrap();
    compare();
    fs::write(&mine, &text[..text.find("added").unwrap()]).unwrap();
    compare();
    let new = mine.with_extension("new");
    fs::write(&new, &text).unwrap();
    fs::rename(&new, &mine).unwrap();
    compare();
    fs::write(&mine, text.replace("窗口", "两个窗口")).unwrap();
    compare();
    fs::write(&mine, "").unwrap();
    compare();
    fs::remove_file(&mine).unwrap();
    compare();
    assert_eq!(index_files(home).len(), 3);

    // Another profile can share the folder. Its transcript still exists.
    let shared = Some(home.join("index"));
    let never = AtomicBool::new(false);
    target("a", None).search_roots(&never, |_| true, None, None, shared.clone());
    assert_eq!(index_files(home).len(), 3);
    fs::remove_file(other).unwrap();
    target("a", None).search_roots(&never, |_| true, None, None, shared);
    assert_eq!(index_files(home).len(), 2);
}

#[test]
fn a_damaged_old_or_missing_index_is_replaced_and_never_needed() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let said = |text: &str| json!({"type":"user","message":{"content":text}});
    let rows = [said("one 针"), said("two 针")];
    log(home, ".claude/projects/demo/s.jsonl", &rows);
    assert_eq!(find(home, "针", None).len(), 2);
    let files = index_files(home);
    let [(path, good)] = files.as_slice() else {
        panic!("{}", files.len());
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&home.join("index")), mode(path)), (0o700, 0o600));
    }
    for at in 0..good.len() {
        let mut bad = good.clone();
        bad[at] ^= 1;
        fs::write(path, &bad).unwrap();
        assert_eq!(find(home, "针", None).len(), 2, "byte {at}");
        fs::write(path, &good[..at]).unwrap();
        assert_eq!(find(home, "针", None).len(), 2, "length {at}");
        assert_eq!(&fs::read(path).unwrap(), good);
    }

    let never = AtomicBool::new(false);
    let search = |index: PathBuf, cancelled: &AtomicBool| {
        let mut count = 0;
        let claude = home.join(".claude");
        target("针", None).search_roots(
            cancelled,
            |_| {
                count += 1;
                true
            },
            Some(&claude),
            None,
            Some(index),
        );
        count
    };
    // A file where the folder should be, and no space for one more index.
    let blocked = home.join("blocked");
    fs::write(&blocked, "").unwrap();
    assert_eq!(search(blocked, &never), 2);
    let full = Index::open(home.join("full"), None).unwrap();
    full.room.set(10);
    let source = &sources(
        Some(&home.join(".claude")),
        None,
        &never,
        &mut Report::default(),
    )[0];
    let mut file = source.open().unwrap();
    assert!(full.update(source, &mut file, None, &never).is_some());
    assert!(full.update(source, &mut file, None, &never).is_none());
    assert_eq!(fs::read_dir(home.join("full")).unwrap().count(), 0);
    // A canceled search saves nothing.
    let fresh = Index::open(home.join("fresh"), None).unwrap();
    let stop = AtomicBool::new(true);
    assert!(fresh.update(source, &mut file, None, &stop).is_none());
    assert_eq!(fs::read_dir(home.join("fresh")).unwrap().count(), 0);

    // Several windows at the same time.
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..50 {
                    let _ = fs::remove_file(path);
                    assert_eq!(search(home.join("index"), &never), 2);
                }
            });
        }
    });
    assert_eq!(find(home, "针", None).len(), 2);
    assert_eq!(&fs::read(path).unwrap(), good);
}
