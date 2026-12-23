use super::*;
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

fn find(home: &Path, query: &str, scope: Option<&Path>) -> Vec<Hit> {
    Target::text(query, scope).map_or_else(Vec::new, |target| lookup(home, target))
}

fn lookup(home: &Path, target: Target) -> Vec<Hit> {
    let mut hits = vec![];
    let report = target.search_roots(
        &AtomicBool::new(false),
        |hit| {
            hits.push(hit);
            true
        },
        Some(&home.join(".claude")),
        Some(&home.join(".codex")),
    );
    assert_eq!(report.skipped, 0);
    hits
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
        assert_eq!(claude.preview, message);
        assert_eq!(
            claude.preview[claude.matched.clone().unwrap()].to_lowercase(),
            query.to_lowercase()
        );
        let codex = hits.iter().find(|h| h.agent == "Codex").unwrap();
        assert_eq!(codex.role, Role::Assistant);
        assert_eq!(codex.session, "codex-id");
        assert_eq!(codex.cwd.as_deref(), Some(Path::new("/work/project/sub")));
        assert_eq!(read_message(codex).unwrap(), message);
    }
    assert_eq!(find(home, "窗口", None).len(), 3);
    assert!(find(home, "hidden", None).is_empty());
    assert!(find(home, " ", None).is_empty());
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
        assert_eq!(read_message(&hits[0]).unwrap(), query);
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
    let report = Target::text("match", None).unwrap().search_roots(
        &AtomicBool::new(false),
        |hit| {
            rows.push(hit.preview);
            true
        },
        Some(&home.path().join(".claude")),
        None,
    );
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
    assert!(hits[0].preview.contains("example.针"));
    assert!(hits[0].preview.chars().count() < 200);
    writeln!(file, "{{\"content\":\"new example.针\"}}}}").unwrap();
    assert_eq!(read_message(&hits[0]).unwrap(), large);
    assert_eq!(read_message(&hits[1]).unwrap(), "first example.针");
    let rewritten = fs::read_to_string(&path)
        .unwrap()
        .replace("example.针", "example.线");
    fs::write(&path, rewritten).unwrap();
    assert!(read_message(&hits[0]).is_err());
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
    std::os::unix::fs::symlink(&path, path.with_file_name("link.jsonl")).unwrap();
    std::os::unix::fs::symlink(path.parent().unwrap(), home.join(".claude/projects/linked"))
        .unwrap();
    assert_eq!(find(home, "query", None).len(), 2);
    let cancel = AtomicBool::new(false);
    let mut count = 0;
    Target::text("query", None).unwrap().search_roots(
        &cancel,
        |_| {
            count += 1;
            cancel.store(true, Ordering::Relaxed);
            true
        },
        Some(&home.join(".claude")),
        None,
    );
    assert_eq!(count, 1);
    let report = Target::text("query", None).unwrap().search_roots(
        &cancel,
        |_| panic!(),
        Some(&home.join(".claude")),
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
    let mut results: Vec<_> = hits.iter().map(|hit| read_message(hit).unwrap()).collect();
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
    let (reader, page) = Reader::open(&hit, "MESSAGE 100.", &never).unwrap();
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
    next = Some(hit.offset());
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
    let (reader, page) = Reader::open(&hits[0], "find me", &never).unwrap();
    assert_eq!(page.entries.len(), 1);
    let info = reader.info(&never).unwrap();
    assert_eq!(info.title.as_deref(), Some("New name"));
    assert_eq!(info.model.as_deref(), Some("codex-test"));
    assert_eq!(info.branch.as_deref(), Some("topic"));
}
