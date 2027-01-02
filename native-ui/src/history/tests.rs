use super::{
    index::{Builder, Index},
    *,
};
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

fn homes(home: &Path) -> Homes {
    let home = |path: &str| Some(home.join(path));
    Homes {
        claude: home(".claude"),
        codex: home(".codex"),
        opencode: home(".local/share/opencode"),
        antigravity: home(".gemini/antigravity-cli"),
    }
}

fn query(text: &str) -> Query {
    Query {
        text: text.into(),
        ..Query::default()
    }
}

fn target(text: &str, root: Option<&Path>) -> Target {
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

fn build(folder: &Path, sources: &[Source]) {
    let mut builder = Builder::open(folder.into()).unwrap();
    for source in sources {
        builder.update(source).unwrap();
    }
}

/// Search without an index, before it is updated and with it.
fn same_with_index(home: &Path, target: &Target) -> (Vec<Hit>, usize) {
    let search = |index| {
        let mut hits = vec![];
        let report = target.search_roots(
            usize::MAX,
            &AtomicBool::new(false),
            |hit| {
                hits.push(hit);
                true
            },
            &homes(home),
            index,
        );
        ((hits, report.skipped), report.unindexed)
    };
    let live = search(None).0;
    for step in 0..2 {
        let (indexed, unindexed) = search(Some(home.join("index")));
        assert_eq!(format!("{indexed:?}"), format!("{live:?}"));
        assert!(step == 0 || unindexed.is_empty());
        build(&home.join("index"), &unindexed);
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
        usize::MAX,
        &AtomicBool::new(false),
        |hit| {
            rows.push(hit.excerpt.text);
            true
        },
        &homes(home.path()),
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
        usize::MAX,
        &cancel,
        |_| {
            count += 1;
            cancel.store(true, Ordering::Relaxed);
            true
        },
        &homes(home),
        None,
    );
    assert_eq!(count, 1);
    let report =
        target("query", None).search_roots(usize::MAX, &cancel, |_| panic!(), &homes(home), None);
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
    let hits = lookup(home, Target::related(Path::new("/work/src/target.rs")));
    let mut results: Vec<_> = hits.iter().map(|hit| read(hit).unwrap()).collect();
    results.sort();
    assert_eq!(results, ["Implement the selector", "Rename this file"]);
    assert!(lookup(home, Target::related(Path::new("/another/src/target.rs"))).is_empty());
    assert_eq!(
        lookup(home, Target::related(Path::new("/work/src/old.rs"))).len(),
        1
    );
}

#[test]
fn a_folder_is_found_through_links_and_parents_and_as_recorded() {
    let home = tempfile::tempdir().unwrap();
    let home = &files::canonicalize(home.path()).unwrap();
    let (real, link) = (home.join("real"), home.join("link"));
    fs::create_dir_all(real.join("sub")).unwrap();
    files::symlink(&real, &link).unwrap();
    let resolved = "11111111-0000-4000-8000-000000000000";
    let typed = "22222222-0000-4000-8000-000000000000";
    let edited = |id: &str, folder: &Path| {
        let path = format!(".claude/projects/demo/{id}.jsonl");
        let edit = json!({"type":"tool_use","name":"Edit","input":{"file_path":"a.rs"}});
        log(
            home,
            &path,
            &[
                json!({"type":"user","cwd":folder,"sessionId":id,"message":{"content":"needle"}}),
                json!({"type":"assistant","cwd":folder,"message":{"content":[edit]}}),
            ],
        );
    };
    edited(resolved, &real.join("sub"));
    edited(typed, &link.join("sub"));
    edited("33333333-0000-4000-8000-000000000000", &home.join("other"));
    let found = |root: &Path| {
        let never = AtomicBool::new(false);
        let sessions =
            |hits: Vec<Hit>| -> Vec<String> { hits.into_iter().map(|hit| hit.session).collect() };
        let searched = sessions(find(home, "needle", Some(root)));
        let related = sessions(lookup(home, Target::related(&root.join("a.rs"))));
        let (listed, _) = saved::list_in(&homes(home), Some(root), &never);
        let listed: Vec<_> = listed.map(|saved| saved.conversation.id).collect();
        [searched, listed, related].map(|mut ids| {
            ids.sort();
            ids
        })
    };
    // The edited file no longer exists.
    assert_eq!(found(&link.join("sub")), [[resolved, typed]; 3]);
    assert_eq!(found(&real.join("sub")), [[resolved]; 3]);
    let parent = real.join("sub").join("..").join("sub");
    assert_eq!(found(&parent), [[resolved]; 3]);
    let [searched, listed, _] = found(&link);
    assert_eq!([searched, listed], [[resolved, typed]; 2]);
    let [searched, listed, _] = found(&real.join("sub").join(".."));
    assert_eq!([searched, listed], [[resolved]; 2]);
}

#[test]
fn a_conversation_that_starts_with_pictures_is_known() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let mode = json!({"type":"permission-mode","permissionMode":"default"});
    let said = |bytes: usize| {
        json!({"type":"user","message":{"content":[
            {"type":"image","source":{"type":"base64","data":"A".repeat(bytes)}},
            {"type":"text","text":"What is this?"}]},"cwd":home})
    };
    let large = 2 * 1024 * 1024;
    for (name, rows) in [
        ("first", vec![said(large)]),
        ("second", vec![mode.clone(), said(large)]),
        // Nobody reads the first row, but the next one has the folder too.
        ("huge", vec![said(RECORD_LIMIT), said(1)]),
        // The folder is too far away to read all this for it.
        (
            "late",
            vec![mode.clone(), json!("A".repeat(large)), mode, said(1)],
        ),
    ] {
        let id = "11111111-0000-4000-8000-000000000000";
        log(home, &format!(".claude/projects/demo/{id}.jsonl"), &rows);
        let never = AtomicBool::new(false);
        let found = saved::find_in(&homes(home), &[id], &never);
        let folders: Vec<_> = found.iter().map(|s| &*s.conversation.directory).collect();
        let known = (name != "late").then_some(home);
        assert_eq!(folders, Vec::from_iter(known), "{name}");
    }
}

#[test]
fn a_history_folder_can_be_a_link() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let id = "11111111-0000-4000-8000-000000000000";
    let brain = format!("brain/{id}/.system_generated/logs/transcript_full.jsonl");
    log(
        home,
        "disk/projects/demo/session.jsonl",
        &[json!({"type":"user","message":{"content":"needle"}})],
    );
    log(
        home,
        "disk/sessions/2026/01/03/rollout-one.jsonl",
        &[
            json!({"type":"session_meta","payload":{"id":"one","cwd":"/work"}}),
            json!({"type":"response_item","payload":{"type":"message","role":"user",
                "content":[{"type":"input_text","text":"needle"}]}}),
        ],
    );
    log(
        home,
        &format!("disk/{brain}"),
        &[json!({"source":"USER_EXPLICIT","type":"USER_INPUT","content":"needle"})],
    );
    // Codex keeps the names beside the link.
    log(
        home,
        ".codex/session_index.jsonl",
        &[json!({"id":"one","thread_name":"A name"})],
    );
    for (folder, name) in [
        (".claude", "projects"),
        (".codex", "sessions"),
        (".gemini/antigravity-cli", "brain"),
    ] {
        fs::create_dir_all(home.join(folder)).unwrap();
        files::symlink(home.join("disk").join(name), home.join(folder).join(name)).unwrap();
    }
    let hits = find(home, "needle", None);
    let mut agents: Vec<_> = hits.iter().map(|hit| &*hit.agent).collect();
    agents.sort();
    assert_eq!(agents, ["Antigravity", "Claude Code", "Codex"]);
    assert!(hits.iter().all(|hit| read(hit).unwrap() == "needle"));
    let codex = hits.iter().find(|hit| hit.agent == "Codex").unwrap();
    let never = AtomicBool::new(false);
    let (reader, _) = Reader::open(codex, None, &never).unwrap();
    let info = reader.info(&never).unwrap();
    assert_eq!(info.title.as_deref(), Some("A name"));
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
        row("<bash-input>git status</bash-input>"),
        row("<command-name>/fix</command-name><command-args>the window</command-args>"),
        row(
            r#"typed\n\n<pasted_content id=\"0a1b\">\npasted\n</pasted_content id=\"0a1b\">"#,
        ),
    ];
    fs::write(&file, rows.join("\n") + "\n").unwrap();
    for query in ["src/main.rs", r#"say "HI""#, r"C:\dir", r#"" in c:\d"#] {
        assert_eq!(find(home.path(), query, None).len(), 2, "{query}");
    }
    for query in ["end\nstart", "! git", "/fix the", "typedpasted"] {
        assert_eq!(find(home.path(), query, None).len(), 1, "{query}");
    }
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
        Transcript::find_in(held, homes(home))
    };
    for (native, file) in [
        (Agent::Claude, "-work/0a1b.jsonl"),
        (Agent::Codex, "2026/01/03/rollout-2026-0a1b.jsonl"),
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
        let report = transcript.search_with(query, usize::MAX, index, &never, |hit| {
            hits.push(hit);
            true
        });
        let report = report.unwrap();
        assert_eq!(report.skipped, 0);
        (hits, report.unindexed)
    };
    let live = search(None).0;
    let index = folder.path().join("index");
    for _ in 0..2 {
        let (indexed, unindexed) = search(Some(index.clone()));
        assert_eq!(format!("{indexed:?}"), format!("{live:?}"));
        build(&index, &unindexed);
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
        native: Some(Agent::Claude),
        session: "session".into(),
        ..Held::default()
    };
    let saved = Transcript::find_in(session, homes(home.path()));
    // A program with a folder of its own names it. The usual one can hold a
    // conversation with the same ID.
    let own = tempfile::tempdir().unwrap();
    let row = json!({"type":"user","message":{"content":"Own"}});
    log(own.path(), "projects/demo/session.jsonl", &[row]);
    let own = Transcript::find_in(
        Held {
            native: Some(Agent::Claude),
            session: "session".into(),
            home: Some(own.path().into()),
            ..Held::default()
        },
        homes(home.path()),
    );
    let page = Reader::whole(own)
        .older(None, &AtomicBool::new(false))
        .unwrap();
    assert_eq!(&*page.entries[0].text, "Own");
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
        let failed = transcript.search_with(&broken, usize::MAX, None, &never, |_| true);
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
        native: Some(Agent::Codex),
        session: "child".into(),
        ..Held::default()
    };
    let child = Transcript::find_in(held, homes(home));
    assert!(matches!(child, Transcript::Saved(_)));
    let hits = list(&child, &query("find me"));
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].session, "child");
}

/// Three sessions that overlap in time. Every file changed after its last
/// message, and the one that changed last does not have the newest one.
fn overlapping(home: &Path) {
    let claude = |id: &str, role: &str, time: &str, text: &str| {
        json!({"type":role,"cwd":"/work","sessionId":id,"timestamp":time,
            "message":{"content":[{"type":"text","text":text}]}})
    };
    let codex = |role: &str, time: &str, text: &str| {
        json!({"type":"response_item","timestamp":time,"payload":{"type":"message","role":role,
            "content":[{"type":"input_text","text":text}]}})
    };
    let day = |path: PathBuf, day: &str| {
        let time: Timestamp = format!("2026-03-{day}T23:00:00Z").parse().unwrap();
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(time.into()).unwrap();
    };
    let id = "2fe4e906-4d6e-4074-9824-da73b5b8eb74";
    let path = log(
        home,
        &format!(".claude/projects/a/{id}.jsonl"),
        &[
            claude(id, "user", "2026-03-01T10:00:00Z", "word one"),
            claude(id, "assistant", "2026-03-05T10:00:00Z", "word five\nmore"),
        ],
    );
    day(path, "09");
    let id = "2fe4ffff-0000-4000-8000-000000000000";
    let path = log(
        home,
        &format!(".claude/projects/b/{id}.jsonl"),
        &[
            claude(id, "user", "2026-03-02T10:00:00Z", "word two"),
            claude(id, "assistant", "2026-03-04T10:00:00Z", "word four"),
        ],
    );
    day(path, "04");
    let id = "0199ABCD-0000-7000-8000-000000000000";
    let path = log(
        home,
        &format!(".codex/sessions/2026/03/03/rollout-2026-03-03T10-00-00-{id}.jsonl"),
        &[
            json!({"type":"session_meta","payload":{"id":id,"cwd":"/work"}}),
            codex("user", "2026-03-03T10:00:00Z", "word three"),
            codex("assistant", "2026-03-06T10:00:00Z", "word six"),
        ],
    );
    day(path, "07");
}

/// The first lines of the newest results, with and without an index.
fn newest(home: &Path, text: &str, filter: Filter, limit: usize) -> (Vec<String>, bool) {
    let query = Query {
        filter,
        ..query(text)
    };
    let target = Target::text(&query, None, false).unwrap();
    let search = |index| {
        let mut hits: Vec<Hit> = vec![];
        let report = target.search_roots(
            limit,
            &AtomicBool::new(false),
            |hit| {
                // The desktop also sorts whatever has arrived.
                hits.push(hit);
                newest_first(&mut hits, limit, |hit| hit.time);
                true
            },
            &homes(home),
            index,
        );
        let texts = hits.into_iter().map(|hit| hit.excerpt.text).collect();
        ((texts, report.limited), report.unindexed)
    };
    let (live, _) = search(None);
    for _ in 0..2 {
        let (indexed, unindexed) = search(Some(home.join("index")));
        assert_eq!(indexed, live);
        build(&home.join("index"), &unindexed);
    }
    live
}

const NEWEST: [&str; 6] = [
    "word six",
    "word five more",
    "word four",
    "word three",
    "word two",
    "word one",
];

#[test]
fn the_newest_messages_of_all_sessions_come_first_and_survive_the_limit() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    overlapping(home);
    for limit in 1..=6 {
        let (texts, limited) = newest(home, "word", Filter::default(), limit);
        assert_eq!(texts, NEWEST[..limit]);
        assert_eq!(limited, limit < 6);
    }
    // A message without a time is as old as the one after it in its session.
    let said = |time: Value, text: &str| json!({"type":"user","timestamp":time,"message":{"content":text}});
    log(
        home,
        ".claude/projects/c/undated.jsonl",
        &[
            said(Value::Null, "word undated"),
            said(json!("2026-03-05T12:00:00Z"), "word dated"),
        ],
    );
    let (texts, _) = newest(home, "word", Filter::default(), 4);
    assert_eq!(
        texts,
        ["word six", "word dated", "word undated", "word five more"]
    );
}

#[test]
fn a_full_list_ends_the_search_at_older_files() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    overlapping(home);
    let read = |limit| {
        let report = target("word", None).search_roots(
            limit,
            &AtomicBool::new(false),
            |_| true,
            &homes(home),
            None,
        );
        report.scanned
    };
    // The third file changed before the two newest messages.
    assert_eq!(read(2), 2);
    assert_eq!(read(3), 3);
}

#[test]
fn filters_leave_out_agents_senders_and_times_before_the_limit() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    overlapping(home);
    let find = |filter: Filter, limit| newest(home, "word", filter, limit).0;
    let agent = |agent| Filter {
        agent: Some(agent),
        ..Filter::default()
    };
    assert_eq!(find(agent(Agent::Codex), 9), ["word six", "word three"]);
    assert_eq!(
        find(agent(Agent::Claude), 2),
        ["word five more", "word four"]
    );
    let role = |role| Filter {
        role: Some(role),
        ..Filter::default()
    };
    assert_eq!(
        find(role(Role::User), 9),
        ["word three", "word two", "word one"]
    );
    assert_eq!(find(role(Role::Assistant), 1), ["word six"]);
    let since = |time: &str| Filter {
        since: Some(time.parse().unwrap()),
        ..Filter::default()
    };
    assert_eq!(
        find(since("2026-03-04T10:00:00Z"), 9),
        ["word six", "word five more", "word four"]
    );
    assert!(find(since("2026-03-20T00:00:00Z"), 9).is_empty());
    let all = Filter {
        agent: Some(Agent::Claude),
        role: Some(Role::User),
        ..since("2026-03-02T00:00:00Z")
    };
    assert_eq!(find(all, 9), ["word two"]);
}

#[test]
fn a_session_is_found_by_its_id_or_the_beginning_of_it() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    overlapping(home);
    let session = |id: &str| Filter {
        session: id.into(),
        ..Filter::default()
    };
    let find = |id: &str, text: &str| newest(home, text, session(id), 9).0;
    for id in [
        "2fe4e906-4d6e-4074-9824-da73b5b8eb74",
        " 2FE4E906 ",
        "2fe4e",
    ] {
        assert_eq!(find(id, "word"), ["word five more", "word one"], "{id}");
        // Without a query every line counts, as in the current conversation.
        assert_eq!(find(id, ""), ["more", "word five", "word one"]);
    }
    assert_eq!(find("0199abcd", "word"), ["word six", "word three"]);
    // Two sessions begin like this.
    assert_eq!(find("2fe4", "word").len(), 4);
    for id in [
        "4d6e",
        "rollout",
        "[",
        "会话",
        "2fe4e906-4d6e-4074-9824-da73b5b8eb74x",
    ] {
        assert!(find(id, "word").is_empty(), "{id}");
        assert!(find(id, "").is_empty(), "{id}");
    }
    // An unusual file name leaves the ID to the first record.
    log(
        home,
        ".codex/archived_sessions/rollout-old.jsonl",
        &[
            json!({"type":"session_meta","payload":{"id":"archived","cwd":"/work"}}),
            json!({"type":"response_item","payload":{"type":"message","role":"user",
                "content":[{"type":"input_text","text":"word old"}]}}),
        ],
    );
    assert_eq!(find("ARCH", "word"), ["word old"]);

    let never = AtomicBool::new(false);
    let mut nothing = 0;
    for text in ["", " "] {
        search(&query(text), None, 9, &never, |_| {
            nothing += 1;
            true
        })
        .unwrap();
    }
    assert_eq!(nothing, 0);
}

#[test]
fn a_conversation_filters_its_senders_and_times() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    overlapping(home);
    let saved = Transcript::find_in(
        Held {
            native: Some(Agent::Claude),
            session: "2fe4e906-4d6e-4074-9824-da73b5b8eb74".into(),
            ..Held::default()
        },
        homes(home),
    );
    let message = |prompt, text: &str, time: Option<&str>| Message {
        prompt,
        text: text.into(),
        time: time.map(|time| time.parse().unwrap()),
    };
    let held = Transcript::Held(Arc::new(Held {
        messages: vec![
            message(Some(0), "word one", Some("2026-03-01T10:00:00Z")),
            message(None, "word five\nmore", Some("2026-03-05T10:00:00Z")),
        ],
        ..Held::default()
    }));
    let lines = |transcript: &Transcript, filter| {
        let query = Query {
            filter,
            ..Query::default()
        };
        let hits = list(transcript, &query).into_iter();
        hits.map(|hit| hit.excerpt.text).collect::<Vec<_>>()
    };
    for transcript in [saved, held] {
        let user = Filter {
            role: Some(Role::User),
            ..Filter::default()
        };
        assert_eq!(lines(&transcript, user), ["word one"]);
        let since = Filter {
            since: Some("2026-03-02T00:00:00Z".parse().unwrap()),
            ..Filter::default()
        };
        assert_eq!(lines(&transcript, since), ["more", "word five"]);
        let mut first = vec![];
        let never = AtomicBool::new(false);
        let report = transcript.search_with(&query(""), 2, None, &never, |hit| {
            first.push(hit.excerpt.text);
            true
        });
        assert!(report.unwrap().limited);
        assert_eq!(first, ["more", "word five"]);
    }
}

#[test]
fn periods_follow_the_calendar_of_the_user() {
    let zone = jiff::tz::TimeZone::fixed(jiff::tz::offset(9));
    let now: Timestamp = "2026-03-09T20:30:00Z".parse().unwrap();
    let start = |period: Period| {
        let start = period.start(&now.to_zoned(zone.clone()));
        start.map(|start| start.to_string())
    };
    assert_eq!(start(Period::Any), None);
    // It is already the next day there.
    assert_eq!(
        start(Period::Today).as_deref(),
        Some("2026-03-09T15:00:00Z")
    );
    assert_eq!(start(Period::Week).as_deref(), Some("2026-03-02T20:30:00Z"));
    assert_eq!(
        start(Period::Month).as_deref(),
        Some("2026-02-07T20:30:00Z")
    );
    assert_eq!(start(Period::Year).as_deref(), Some("2025-03-09T20:30:00Z"));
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
    let entries = fs::read_dir(home.join("index").join(index::VERSION)).unwrap();
    let mut files: Vec<_> = entries
        .map(|entry| entry.unwrap().path())
        // Another search can still write, and its temporary file goes away.
        .filter_map(|path| Some((path.clone(), fs::read(path).ok()?)))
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
                    ..Query::default()
                };
                let root = (flags % 3 == 1).then_some(Path::new("/work/p1"));
                let target = Target::text(&query, root, false).unwrap();
                found.push(same_with_index(home, &target).0.len());
            }
        }
        let file = Path::new("/work/p1/src/窗.rs");
        found.push(same_with_index(home, &Target::related(file)).0.len());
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

    // An edit in the middle with new text after it.
    let text = fs::read_to_string(&mine).unwrap();
    let edited =
        text.replacen("ſharp", "ſHARP", 40) + &format!("{}\n", said(1, &"x ".repeat(2000)));
    fs::write(&mine, edited).unwrap();
    compare();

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
    target("a", None).search_roots(
        usize::MAX,
        &never,
        |_| true,
        &Homes::default(),
        shared.clone(),
    );
    assert_eq!(index_files(home).len(), 3);
    fs::remove_file(other).unwrap();
    target("a", None).search_roots(usize::MAX, &never, |_| true, &Homes::default(), shared);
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
        target("针", None).search_roots(
            usize::MAX,
            cancelled,
            |_| {
                count += 1;
                true
            },
            &homes(home),
            Some(index),
        );
        count
    };
    // A file where the folder should be.
    let blocked = home.join("blocked");
    fs::write(&blocked, "").unwrap();
    assert_eq!(search(blocked, &never), 2);

    // Several windows at the same time.
    let sources = sources(&homes(home), &never, &mut Report::default());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..50 {
                    let _ = fs::remove_file(path);
                    assert_eq!(search(home.join("index"), &never), 2);
                    // Windows refuses to replace a file that another one uses.
                    if let Some(mut builder) = Builder::open(home.join("index")) {
                        let _ = builder.update(&sources[0]);
                    }
                }
            });
        }
    });
    assert_eq!(find(home, "针", None).len(), 2);
    assert_eq!(&fs::read(path).unwrap(), good);
}

#[test]
fn an_edit_of_the_indexed_part_is_found_when_the_transcript_grows() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let said = |text: &str| json!({"type":"user","message":{"content":text}});
    let mut rows = vec![said(&"start ".repeat(1000)), said("secret word")];
    rows.push(said(&"end ".repeat(2000)));
    let path = log(home, ".claude/projects/demo/s.jsonl", &rows);
    assert_eq!(find(home, "secret", None).len(), 1);
    let mut text = fs::read_to_string(&path).unwrap();
    text = text.replace("secret", "public");
    text.push_str(&format!("{}\n", said(&"more ".repeat(1000))));
    fs::write(&path, text).unwrap();
    let search = |text: &str| {
        let mut count = 0;
        let report = target(text, None).search_roots(
            usize::MAX,
            &AtomicBool::new(false),
            |_| {
                count += 1;
                true
            },
            &homes(home),
            Some(home.join("index")),
        );
        (count, report.unindexed)
    };
    let (secret, unindexed) = search("secret");
    assert_eq!((secret, unindexed.len()), (0, 1));
    build(&home.join("index"), &unindexed);
    assert_eq!(search("public").0, 1);
    for (_, index) in index_files(home) {
        assert!(!index.windows(6).any(|part| part == b"secret"));
    }
}

#[test]
fn an_edit_after_the_indexed_part_leads_to_its_prompt() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let mut rows = vec![
        json!({"type":"user","cwd":"/work","message":{"content":"Change the file"}}),
        json!({"type":"assistant","cwd":"/work","message":{"content":"I start now"}}),
    ];
    let name = ".claude/projects/demo/s.jsonl";
    log(home, name, &rows);
    let target = Target::related(Path::new("/work/a.rs"));
    assert_eq!(same_with_index(home, &target).0.len(), 0);
    rows.push(
        json!({"type":"assistant","cwd":"/work","message":{"content":[
        {"type":"tool_use","name":"Write","input":{"file_path":"/work/a.rs"}}]}}),
    );
    log(home, name, &rows);
    assert_eq!(same_with_index(home, &target).0.len(), 1);
}

#[test]
fn a_transcript_without_room_gets_its_whole_index_later() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let said = |text: &str| json!({"type":"user","message":{"content":text}});
    let mut rows = vec![said(&"early ".repeat(1000))];
    let name = ".claude/projects/demo/s.jsonl";
    log(home, name, &rows);
    let source = || {
        let never = AtomicBool::new(false);
        sources(&homes(home), &never, &mut Report::default()).remove(0)
    };
    let mut full = Builder::open(home.join("index")).unwrap();
    full.limit = 10;
    full.update(&source()).unwrap();
    assert!(index_files(home)[0].1.len() < 4096);
    rows.push(said(&"later ".repeat(1000)));
    log(home, name, &rows);
    build(&home.join("index"), &[source()]);
    let index = &index_files(home)[0].1;
    assert!(index.windows(5).any(|part| part == b"early"));
}

#[test]
fn the_indexes_of_two_versions_live_side_by_side() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let row = json!({"type":"user","message":{"content":"early ".repeat(1000)}});
    log(home, ".claude/projects/demo/s.jsonl", &[row]);
    let source = sources(
        &homes(home),
        &AtomicBool::new(false),
        &mut Report::default(),
    )
    .remove(0);
    let root = home.join("index");
    build(&root, std::slice::from_ref(&source));
    let own = index_files(home);
    let name = own[0].0.file_name().unwrap();
    // 1.0.0-alpha.1 and another version, each with an index of the same file.
    let other = root.join("4-later");
    fs::create_dir(&other).unwrap();
    let theirs = [root.join(name), other.join(name)];
    for path in &theirs {
        fs::write(path, vec![0; 20_000]).unwrap();
    }
    build(&root, std::slice::from_ref(&source));
    let index = Index::open(root.clone()).unwrap();
    index.clean(std::slice::from_ref(&source), None);
    assert!(theirs.iter().all(|path| path.exists()));
    assert_eq!(index_files(home), own);
    // They count, and make room first.
    fs::remove_file(&own[0].0).unwrap();
    let mut builder = Builder::open(root.clone()).unwrap();
    builder.limit = 30_000;
    builder.update(&source).unwrap();
    assert_eq!(index_files(home), own);
    assert_eq!(theirs.iter().filter(|path| path.exists()).count(), 1);
    // A deleted transcript leaves no copy in any of them. Files of the user stay.
    for path in &theirs {
        fs::write(path, "copy").unwrap();
    }
    let notes = [&root, &root.join(index::VERSION), &root.join("backup")].map(|dir| {
        fs::create_dir_all(dir).unwrap();
        dir.join("notes")
    });
    for path in &notes {
        fs::write(path, "mine").unwrap();
    }
    index.clean(&[], None);
    Builder::open(root.clone()).unwrap();
    assert!(notes.iter().all(|path| path.exists()));
    assert!(theirs.iter().all(|path| !path.exists()));
    // The folder of a version that nobody uses goes away.
    fs::write(&theirs[1], "copy").unwrap();
    #[cfg(unix)]
    {
        let old = SystemTime::now() - std::time::Duration::from_secs(8 * 24 * 3600);
        fs::File::open(&other).unwrap().set_modified(old).unwrap();
        Builder::open(root).unwrap();
        assert!(!other.exists());
    }
}

#[test]
fn broken_and_large_records_do_not_make_an_index_grow() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let said = |text: &str| json!({"type":"user","message":{"content":text}});
    let path = log(home, ".claude/projects/demo/s.jsonl", &[said("first 针")]);
    let mut file = fs::OpenOptions::new().append(true).open(&path).unwrap();
    file.write_all("x\n".repeat(200_000).as_bytes()).unwrap();
    writeln!(file, "{}", said("last 针")).unwrap();
    assert_eq!(find(home, "针", None).len(), 2);
    let size = index_files(home)[0].1.len();
    assert!(size < 1024, "{size}");
    // Each edit makes the broken record before it matter.
    let edit = json!({"type":"assistant","message":{"content":[
        {"type":"tool_use","name":"Write","input":{"file_path":"/a"}}]}});
    file.write_all(format!("x\n{edit}\n").repeat(5000).as_bytes())
        .unwrap();
    assert_eq!(find(home, "针", None).len(), 2);
    let size = index_files(home)[0].1.len();
    assert!((60_000..70_000).contains(&size), "{size}");
}

#[test]
fn a_full_index_keeps_the_most_recent_transcripts() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let text = "word ".repeat(2000);
    let row = json!({"type":"user","message":{"content":text}});
    let day = |n: u64| SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(n * 86_400);
    let write = |n: u64, count: usize| {
        let path = format!(".claude/projects/demo/{n}.jsonl");
        let path = log(home, &path, &vec![row.clone(); count]);
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_modified(day(n)).unwrap();
    };
    let list = || {
        let never = AtomicBool::new(false);
        sources(&homes(home), &never, &mut Report::default())
    };
    // Which transcripts have their text in the index, by day.
    let indexed = || {
        let mut days = vec![];
        for (path, data) in index_files(home) {
            if data.len() > 4096 {
                let time = path.metadata().unwrap().modified().unwrap();
                days.push(time.duration_since(day(0)).unwrap().as_secs() / 86_400);
            }
        }
        days.sort();
        days
    };
    let builder = || {
        let mut builder = Builder::open(home.join("index")).unwrap();
        builder.limit = 35_000;
        builder
    };
    for n in 1..=4 {
        write(n, 1);
    }
    // The oldest one does not fit, and the others are not affected.
    let mut first = builder();
    for source in list() {
        first.update(&source).unwrap();
    }
    assert_eq!(indexed(), [2, 3, 4]);
    // A new one takes the place of the oldest. A large one does not fit, which
    // costs no other its index.
    write(5, 1);
    write(6, 5);
    let mut second = builder();
    for source in &list()[..2] {
        second.update(source).unwrap();
    }
    assert_eq!(indexed(), [3, 4, 5]);
    let hits = || {
        let mut hits = 0;
        let report = target("word", None).search_roots(
            usize::MAX,
            &AtomicBool::new(false),
            |_| {
                hits += 1;
                true
            },
            &homes(home),
            Some(home.join("index")),
        );
        (hits, report.unindexed.len())
    };
    // Only the one that had to go is tried once more.
    assert_eq!(hits(), (10, 1));
    let mut third = builder();
    for source in list() {
        third.update(&source).unwrap();
    }
    assert_eq!(indexed(), [3, 4, 5]);
    assert_eq!(hits(), (10, 0));

    // Files of another version do not take up room.
    let old = index_files(home);
    for (path, data) in &old {
        fs::write(path, [b"GladTerm messages 0\n", data.as_slice()].concat()).unwrap();
    }
    drop(builder());
    assert_eq!(index_files(home).len(), 0);
}

#[test]
fn a_search_never_waits_for_the_index_and_typing_does_not_stop_it() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let row = json!({"type":"user","message":{"content":"some words"}});
    log(home, ".claude/projects/demo/s.jsonl", &vec![row; 3000]);
    let folder = home.join("index");
    let search = |cancel_after: usize| {
        let cancelled = AtomicBool::new(false);
        let mut hits = 0;
        let report = target("words", None).search_roots(
            usize::MAX,
            &cancelled,
            |_| {
                hits += 1;
                assert_eq!(index_files(home).len(), 0);
                cancelled.store(hits == cancel_after, Ordering::Relaxed);
                true
            },
            &homes(home),
            Some(folder.clone()),
        );
        (hits, report.unindexed)
    };
    // The next letter cancels the search, and its transcript still gets an index.
    for _ in 0..5 {
        let (hits, unindexed) = search(1);
        assert_eq!((hits, unindexed.len()), (1, 1));
    }
    // Closing the window cancels it, too, but leaves nothing to do.
    let stops = index::stops();
    let (_, unindexed) = search(1);
    index::stop_indexing();
    index::build_later(folder.clone(), unindexed, stops);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(index_files(home).len(), 0);
    let stops = index::stops();
    let (_, unindexed) = search(1);
    index::build_later(folder.clone(), unindexed, stops);
    let start = std::time::Instant::now();
    while !index_files(home)
        .iter()
        .any(|(path, _)| path.extension().is_some_and(|ext| ext == "messages"))
    {
        assert!(start.elapsed().as_secs() < 30);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(find(home, "words", None).len(), 3000);
}

#[test]
fn an_empty_query_in_a_conversation_needs_no_index() {
    assert!(transcript::index_folder(&query("")).is_none());
    assert!(transcript::index_folder(&query(" ")).is_some());
}

/// A database like the one of OpenCode, with neutral contents.
struct OpenCode(rusqlite::Connection);

/// 2026-01-03T11:00:00Z in milliseconds.
const START: i64 = 1_767_438_000_000;

impl OpenCode {
    fn new(home: &Path) -> Self {
        let folder = home.join(".local/share/opencode");
        fs::create_dir_all(&folder).unwrap();
        let database = rusqlite::Connection::open(folder.join("opencode.db")).unwrap();
        database
            .execute_batch(
                "PRAGMA journal_mode = WAL;
                CREATE TABLE session_v2 (id TEXT PRIMARY KEY, parent_id TEXT,
                    directory TEXT NOT NULL, title TEXT, time_updated INTEGER NOT NULL);
                CREATE TABLE session_message (id TEXT PRIMARY KEY, session_id TEXT NOT NULL,
                    type TEXT NOT NULL, seq INTEGER NOT NULL, time_created INTEGER NOT NULL,
                    time_updated INTEGER NOT NULL, data TEXT NOT NULL);
                CREATE UNIQUE INDEX a ON session_message (session_id, seq);
                CREATE INDEX b ON session_message (session_id, time_created, id);
                CREATE TABLE session_part (message_id TEXT NOT NULL, ordinal INTEGER NOT NULL,
                    type TEXT NOT NULL, time_updated INTEGER NOT NULL, data TEXT NOT NULL,
                    PRIMARY KEY (message_id, ordinal));",
            )
            .unwrap();
        Self(database)
    }

    fn session(&self, id: &str, folder: &str, parent: Option<&str>) {
        self.0
            .execute(
                "INSERT INTO session_v2 VALUES (?1, ?2, ?3, 'Title of ' || ?1, ?4)",
                rusqlite::params![id, parent, folder, START],
            )
            .unwrap();
    }

    /// Each message is one second newer than the one before it.
    fn add(&self, session: &str, number: i64, kind: &str, mut data: Value) {
        let time = START + 1000 * number;
        data["time"]["created"] = time.into();
        self.0
            .execute(
                "INSERT INTO session_message VALUES (?1 || ?2, ?1, ?3, ?2, ?4, ?4, ?5)",
                rusqlite::params![session, number, kind, time, data.to_string()],
            )
            .unwrap();
    }

    fn part(&self, session: &str, number: i64, ordinal: i64, data: Value) {
        self.0
            .execute(
                "INSERT INTO session_part VALUES (?1 || ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![
                    session,
                    number,
                    ordinal,
                    data["type"].as_str(),
                    START,
                    data.to_string()
                ],
            )
            .unwrap();
    }

    fn user(&self, session: &str, number: i64, text: &str) {
        self.add(session, number, "user", json!({"text":text}));
    }

    fn reply(&self, session: &str, number: i64, text: &str) {
        let content = json!([{"type":"reasoning","text":"hidden"},{"type":"text","text":text}]);
        let data = json!({"content":content,"model":{"id":"model-test"},"time":{"completed":1}});
        self.add(session, number, "assistant", data);
    }
}

fn opencode_files(home: &Path) -> Vec<(String, u64)> {
    let entries = fs::read_dir(home.join(".local/share/opencode")).unwrap();
    let mut files = entries
        .map(|entry| entry.unwrap())
        .map(|entry| {
            let name = entry.file_name().into_string().unwrap();
            (name, entry.metadata().unwrap().len())
        })
        .collect::<Vec<_>>();
    files.sort();
    files
}

fn only(agent: Agent) -> Filter {
    Filter {
        agent: Some(agent),
        ..Filter::default()
    }
}

#[test]
fn finds_prompts_and_replies_of_opencode() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let database = OpenCode::new(home);
    database.session("ses_one", "/work/project", None);
    database.user("ses_one", 1, "修复窗口 word");
    let tool = |name: &str, input: Value| json!({"type":"tool","name":name,"state":{"input":input,"output":"hidden word"}});
    let edits = json!([
        tool("write", json!({"filePath":"src/a.rs"})),
        tool("edit", json!({"path":"/work/project/src/b.rs"})),
        tool("read", json!({"path":"/work/project/src/c.rs"}))
    ]);
    let done = json!({"completed":1});
    database.add(
        "ses_one",
        3,
        "assistant",
        json!({"content":edits,"time":done}),
    );
    database.add("ses_one", 4, "synthetic", json!({"text":"hidden word"}));
    database.reply("ses_one", 5, "first word\nlast");
    // Newer versions keep the parts in rows of their own.
    database.user("ses_one", 7, "next word");
    let data = json!({"content":[],"model":{"id":"newer-model"},"time":done});
    database.add("ses_one", 8, "assistant", data);
    database.part("ses_one", 8, 1, json!({"type":"text","text":"second word"}));
    database.part(
        "ses_one",
        8,
        0,
        json!({"type":"reasoning","text":"hidden word"}),
    );
    database.part("ses_one", 8, 2, json!({"type":"text","text":"third word"}));
    database.session("ses_two", "/work/project", Some("ses_one"));
    database.user("ses_two", 1, "word for a subagent");
    database.session("ses_six", "/other", None);
    database.user("ses_six", 9, "word elsewhere");

    let texts = |hits: Vec<Hit>| {
        let texts = hits.iter().map(|hit| hit.excerpt.text.clone());
        texts.collect::<Vec<_>>()
    };
    let project = [
        "second word third word",
        "next word",
        "first word last",
        "修复窗口 word",
    ];
    let hits = find(home, "WORD", Some(Path::new("/work")));
    assert_eq!(texts(hits.clone()), project);
    assert!(find(home, "hidden", None).is_empty());
    assert_eq!(find(home, "word", None).len(), 5);
    let hit = &hits[3];
    assert_eq!((&*hit.agent, hit.role), ("OpenCode", Role::User));
    assert_eq!(hit.session, "ses_one");
    assert_eq!(hit.timestamp, "2026-01-03T11:00:01Z");
    assert_eq!(hit.cwd.as_deref(), Some(Path::new("/work/project")));
    assert_eq!(hit.saved_by().unwrap().program(), "opencode");
    for hit in &hits {
        let Transcript::Saved(source) = &hit.transcript else {
            panic!("not saved");
        };
        let again = locate::read(source, "ses_one", Some(hit.at())).unwrap();
        assert_eq!(read(&again).unwrap(), read(hit).unwrap());
        assert!(locate::read(source, "ses_one", Some(4)).is_err());
    }

    // The filters, without a query also every line.
    let session = |id: &str| Filter {
        session: id.into(),
        ..only(Agent::OpenCode)
    };
    assert_eq!(newest(home, "word", session("SES_O"), 9).0, project);
    assert_eq!(
        newest(home, "", session("ses_six"), 9).0,
        ["word elsewhere"]
    );
    let since = Filter {
        since: Some("2026-01-03T11:00:07Z".parse().unwrap()),
        role: Some(Role::User),
        ..Filter::default()
    };
    let recent = ["word elsewhere", "next word"];
    assert_eq!(newest(home, "word", since, 9).0, recent);
    assert!(newest(home, "word", only(Agent::Codex), 9).0.is_empty());

    // An edit leads to the prompt before it.
    let related = |path: &str| texts(lookup(home, Target::related(Path::new(path))));
    assert_eq!(related("/work/project/src/a.rs"), ["修复窗口 word"]);
    assert_eq!(related("/work/project/src/b.rs"), ["修复窗口 word"]);
    assert!(related("/work/project/src/c.rs").is_empty());

    let never = AtomicBool::new(false);
    let (reader, page) = Reader::open(&hits[1], None, &never).unwrap();
    assert_eq!(page.entries.len(), 2);
    let before = reader.older(page.before, &never).unwrap();
    assert_eq!(before.entries.len(), 2);
    let info = reader.info(&never).unwrap();
    assert_eq!(info.title.as_deref(), Some("Title of ses_one"));
    assert_eq!(info.model.as_deref(), Some("newer-model"));
    assert_eq!(info.started, Some(local_time("2026-01-03T11:00:01Z")));
    assert_eq!(info.updated, Some(local_time("2026-01-03T11:00:08Z")));

    // Chat finds its session by the exact ID, also one of a subagent.
    let held = |id: &str| Held {
        native: Agent::over_acp("opencode"),
        session: id.into(),
        ..Held::default()
    };
    let child = Transcript::find_in(held("ses_two"), homes(home));
    assert_eq!(list(&child, &query("")).len(), 1);
    let unknown = Transcript::find_in(held("ses_"), homes(home));
    assert!(matches!(unknown, Transcript::Held(_)));

    // Over ACP only the note of the helper has the ID.
    let events = tempfile::tempdir().unwrap();
    let note = gladterm_control::Note {
        id: Some("ses_two".into()),
        directory: "/work".into(),
        home: None,
    };
    note.write(events.path()).unwrap();
    let mut noted = held("");
    noted.identify(None, Some(events.path().into()));
    let child = Transcript::find_in(noted, homes(home));
    assert!(matches!(child, Transcript::Saved(_)));
    // An agent that saves nothing we know stays without one.
    let mut other = Held::default();
    other.identify(None, Some(events.path().into()));
    assert_eq!(other.session, "");
    // What the messages were read from counts, not what runs there now.
    let mut shown = held("ses_two");
    shown.identify(
        Some(Shown {
            agent: Agent::Claude,
            id: "0a1b".into(),
            home: Some("/own".into()),
        }),
        None,
    );
    assert_eq!(shown.home.as_deref(), Some(Path::new("/own")));
    assert_eq!(shown.native, Some(Agent::Claude));
    assert_eq!(shown.session, "0a1b");
}

#[test]
fn a_database_of_opencode_is_read_without_a_trace() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let database = OpenCode::new(home);
    database.session("ses_one", "/work", None);
    database.user("ses_one", 1, "first word");
    // OpenCode is in the middle of a change.
    database.0.execute_batch("BEGIN IMMEDIATE").unwrap();
    database.user("ses_one", 2, "second word");
    let files = opencode_files(home);
    assert_eq!(files.len(), 3);
    assert_eq!(find(home, "word", None).len(), 1);
    assert_eq!(opencode_files(home), files);
    database.0.execute_batch("COMMIT").unwrap();
    assert_eq!(find(home, "word", None).len(), 2);
    // Its log can be empty while it runs.
    database
        .0
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .unwrap();
    assert_eq!(find(home, "word", None).len(), 2);
    database.user("ses_one", 3, "third word");
    assert_eq!(find(home, "word", None).len(), 3);

    // It removes its log at the end, and no search creates one.
    drop(database);
    let path = home.join(".local/share/opencode/opencode.db");
    let before = fs::read(&path).unwrap();
    assert_eq!(opencode_files(home).len(), 1);
    assert_eq!(find(home, "word", None).len(), 3);
    assert_eq!(opencode_files(home).len(), 1);
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn an_unknown_or_busy_database_is_named_and_hides_no_other_agent() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let row = json!({"type":"user","message":{"content":"some word"}});
    log(home, ".claude/projects/demo/s.jsonl", &[row]);
    let search = |filter: Filter| {
        let query = Query {
            filter,
            ..query("word")
        };
        let mut hits = 0;
        let report = Target::text(&query, None, false).unwrap().search_roots(
            usize::MAX,
            &AtomicBool::new(false),
            |_| {
                hits += 1;
                true
            },
            &homes(home),
            None,
        );
        assert_eq!(report.skipped, 0);
        (hits, report.problem.map(|problem| problem.to_string()))
    };
    let database = OpenCode::new(home);
    assert_eq!(search(Filter::default()), (1, None));
    let rename = "ALTER TABLE session_v2 RENAME TO session_v3";
    database.0.execute_batch(rename).unwrap();
    let unknown = "GladTerm does not know the format of the OpenCode history.";
    assert_eq!(search(Filter::default()), (1, Some(unknown.into())));
    assert_eq!(search(only(Agent::OpenCode)), (0, Some(unknown.into())));
    assert_eq!(search(only(Agent::Claude)), (1, None));

    let exclusive = "PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE;
        CREATE TABLE other (id); COMMIT;";
    drop(database);
    let database = OpenCode(
        rusqlite::Connection::open(home.join(".local/share/opencode/opencode.db")).unwrap(),
    );
    database.0.execute_batch(exclusive).unwrap();
    let start = std::time::Instant::now();
    let busy = "The OpenCode history cannot be read right now. Try again.";
    assert_eq!(search(Filter::default()), (1, Some(busy.into())));
    assert!(start.elapsed().as_secs() < 10);
    drop(database);

    fs::write(
        home.join(".local/share/opencode/opencode.db"),
        "text ".repeat(1000),
    )
    .unwrap();
    assert_eq!(search(Filter::default()), (1, Some(unknown.into())));
}

#[test]
fn an_index_follows_every_change_in_a_database() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let database = OpenCode::new(home);
    for session in ["ses_a", "ses_b"] {
        database.session(session, "/work", None);
        for number in 1..=40 {
            database.user(session, 2 * number, "窗口 word");
            database.reply(session, 2 * number + 1, "answer word");
        }
    }
    let count = |text: &str| find(home, text, None).len();
    assert_eq!(count("word"), 160);
    let first = index_files(home);
    assert_eq!(first.len(), 2);
    assert_eq!(count("answer"), 80);
    assert_eq!(index_files(home), first, "nothing changed");

    // A small addition is read from the database, a larger one is indexed.
    database.user("ses_a", 100, "added word");
    assert_eq!(count("added"), 1);
    assert_eq!(index_files(home), first);
    database.user("ses_a", 101, &"added ".repeat(400));
    assert_eq!(count("added"), 2);
    let second = index_files(home);
    assert_ne!(second, first);

    // A reply grows in place until it is complete.
    let part = |text: &str| json!({"type":"text","text":text});
    database.add("ses_a", 102, "assistant", json!({"content":[]}));
    database.part("ses_a", 102, 0, part("partial"));
    assert_eq!(count("partial"), 1);
    let change = |sql: &str| assert!(database.0.execute(sql, []).unwrap() > 0);
    change(
        "UPDATE session_part SET time_updated = time_updated + 1,
        data = replace(data, 'partial', 'finished')",
    );
    assert_eq!((count("partial"), count("finished")), (0, 1));

    // A change in the indexed part, also one of the same length.
    change(
        "UPDATE session_message SET time_updated = time_updated + 1,
        data = replace(data, 'answer', 'result') WHERE id = 'ses_b5'",
    );
    assert_eq!((count("answer"), count("result")), (79, 1));
    change("DELETE FROM session_message WHERE id = 'ses_b5'");
    assert_eq!((count("answer"), count("result")), (79, 0));
    for (_, index) in index_files(home) {
        assert!(!index.windows(6).any(|part| part == b"result"));
    }

    // A deleted session loses its index, but not if nobody can tell.
    change("DELETE FROM session_message WHERE session_id = 'ses_b'");
    change("DELETE FROM session_v2 WHERE id = 'ses_b'");
    let never = AtomicBool::new(false);
    let index = || Some(home.join("index"));
    target("a", None).search_roots(9, &never, |_| true, &Homes::default(), index());
    assert_eq!(index_files(home).len(), 2);
    count("word");
    assert_eq!(index_files(home).len(), 1);
}

#[test]
fn a_large_database_is_read_in_small_steps() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let database = OpenCode::new(home);
    database.0.execute_batch("BEGIN").unwrap();
    let output = "output ".repeat(500);
    for session in 0..200 {
        let id = format!("ses_{session:03}");
        database.session(&id, "/work", None);
        for number in 0..40 {
            // The sessions follow each other in time.
            let place = 1000 * session + number;
            if number % 2 == 0 {
                database.user(&id, place, "some word");
            } else {
                let tool = json!([{"type":"tool","name":"read","state":{"output":output}}]);
                let data = json!({"content":tool,"time":{"completed":1}});
                database.add(&id, place, "assistant", data);
            }
        }
    }
    database.0.execute_batch("COMMIT").unwrap();
    let cancelled = AtomicBool::new(false);
    let search = |limit, cancel_after| {
        let mut hits = 0;
        let report = target("word", None).search_roots(
            limit,
            &cancelled,
            |_| {
                hits += 1;
                cancelled.store(hits == cancel_after, Ordering::Relaxed);
                true
            },
            &homes(home),
            None,
        );
        (hits, report.scanned)
    };
    // A full list needs no older session.
    assert_eq!(search(25, 0), (25, 2));
    assert_eq!(search(usize::MAX, 0), (4000, 200));
    // The next letter ends the search at once.
    assert_eq!(search(usize::MAX, 1).0, 1);
}

#[test]
fn a_new_conversation_of_antigravity_reads_as_empty() {
    let home = tempfile::tempdir().unwrap();
    let logs = home.path().join("brain/id/.system_generated/logs");
    let log = logs.join("transcript_full.jsonl");
    let messages = || {
        let reader = Reader::whole(saved::antigravity(&log).unwrap());
        let page = reader.newer(0, &AtomicBool::new(false));
        page.unwrap().entries.len()
    };
    assert_eq!(messages(), 0);
    fs::create_dir_all(&logs).unwrap();
    let row = json!({"source":"USER_EXPLICIT", "type":"USER_INPUT", "content":"Hello"});
    fs::write(&log, format!("{row}\n")).unwrap();
    assert_eq!(messages(), 1);
}

#[cfg(unix)]
#[test]
fn a_conversation_of_antigravity_that_cannot_be_read_is_not_empty() {
    use std::os::unix::fs::symlink;
    let home = tempfile::tempdir().unwrap();
    let logs = home.path().join("brain/id/.system_generated/logs");
    fs::create_dir_all(logs.parent().unwrap()).unwrap();
    // Access fails for the administrator too, unlike with closed permissions.
    symlink(&logs, &logs).unwrap();
    let transcript = saved::antigravity(&logs.join("transcript_full.jsonl")).unwrap();
    let page = Reader::whole(transcript).newer(0, &AtomicBool::new(false));
    assert!(page.is_err_and(|e| e.kind() != io::ErrorKind::NotFound));
}

#[test]
fn finds_prompts_and_replies_of_antigravity() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let write = |id: &str, rows: &[Value]| {
        let folder = ".gemini/antigravity-cli/brain";
        let file = format!("{folder}/{id}/.system_generated/logs/transcript_full.jsonl");
        log(home, &file, rows)
    };
    let time = |second: u8| format!("2026-01-03T11:00:{second:02}Z");
    let user = |second: u8, text: &str| {
        let text = format!(
            "<USER_REQUEST>\n{text}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nhidden word\n</ADDITIONAL_METADATA>"
        );
        json!({"source":"USER_EXPLICIT","type":"USER_INPUT","created_at":time(second),"content":text})
    };
    let reply = |second: u8, text: &str| {
        json!({"source":"MODEL","type":"PLANNER_RESPONSE","created_at":time(second),
            "model":"model-test","content":text,"thinking":"hidden word"})
    };
    let system = json!({"source":"SYSTEM","type":"SYSTEM_MESSAGE","content":"hidden word"});
    let call = json!({"source":"MODEL","type":"PLANNER_RESPONSE","created_at":time(2),
        "thinking":"hidden word","tool_calls":[
            {"name":"write_file","args":{"Path":"/work/two/a.rs","Content":"hidden word"}},
            {"name":"read_file","args":{"Path":"/work/two/b.rs"}}]});
    let result = json!({"source":"MODEL","type":"GENERIC","content":"hidden word"});
    let one = "11111111-0000-4000-8000-000000000000";
    write(
        one,
        &[
            user(1, "修复窗口 word"),
            call,
            result,
            reply(3, "done word"),
            system.clone(),
        ],
    );
    write("child", &[system.clone(), reply(4, "word of a subagent")]);
    write("listed-child", &[user(5, "word for a subagent")]);
    write(
        "unlisted-child",
        &[system, reply(6, "word of another subagent")],
    );

    // Without the database there is no folder.
    let hits = find(home, "word", None);
    assert_eq!(hits.len(), 3);
    assert!(hits.iter().all(|hit| hit.cwd.is_none()));
    let summaries = home.join(".gemini/antigravity-cli/conversation_summaries.db");
    let database = rusqlite::Connection::open(summaries).unwrap();
    database
        .execute_batch(
            r#"PRAGMA journal_mode = WAL;
            CREATE TABLE conversation_summaries (conversation_id TEXT PRIMARY KEY,
                title TEXT NOT NULL, workspace_uris TEXT NOT NULL,
                parent_conversation_id TEXT NOT NULL, nesting_depth INTEGER NOT NULL);
            INSERT INTO conversation_summaries VALUES
                ('11111111-0000-4000-8000-000000000000', 'A title',
                    '["file:///work/one%20place","file:///work/two"]', '', 0),
                ('child', '', '["file:///work/two"]', 'parent', 1),
                ('listed-child', '', '["file:///work/two"]', 'parent', 1);"#,
        )
        .unwrap();
    // The folders are paths of this system.
    #[cfg(unix)]
    {
        for folder in ["/work/one place", "/work/two"] {
            let hits = find(home, "word", Some(Path::new(folder)));
            assert_eq!(hits.len(), 2);
            assert_eq!(hits[0].cwd.as_deref(), Some(Path::new("/work/one place")));
        }
        assert!(find(home, "word", Some(Path::new("/work/three"))).is_empty());
        let related = |path: &str| lookup(home, Target::related(Path::new(path)));
        let prompt = read(&related("/work/two/a.rs")[0]).unwrap();
        assert_eq!(prompt, "修复窗口 word");
        assert!(related("/work/two/b.rs").is_empty());
    }
    let hits = find(home, "word", None);
    let texts = hits
        .iter()
        .map(|hit| read(hit).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(texts, ["done word", "修复窗口 word"]);
    assert_eq!(&*hits[0].agent, "Antigravity");
    assert_eq!((hits[0].role, hits[1].role), (Role::Assistant, Role::User));
    assert_eq!((&*hits[1].session, &*hits[1].timestamp), (one, &*time(1)));
    assert_eq!(hits[1].saved_by().unwrap().program(), "agy");
    assert!(find(home, "hidden", None).is_empty());
    let beginning = Filter {
        session: "11111111".into(),
        ..only(Agent::Antigravity)
    };
    assert_eq!(newest(home, "word", beginning, 9).0, texts);

    let never = AtomicBool::new(false);
    let held = Held {
        native: Agent::over_acp("agy"),
        session: one.into(),
        ..Held::default()
    };
    let transcript = Transcript::find_in(held, homes(home));
    assert_eq!(list(&transcript, &query("")).len(), 2);
    let info = Reader::whole(transcript).info(&never).unwrap();
    assert_eq!(info.title.as_deref(), Some("A title"));
    assert_eq!(info.model.as_deref(), Some("model-test"));
    assert_eq!(info.updated, Some(time(3)));
}

/// A Zstandard file without any compression.
fn pack(text: &[u8]) -> Vec<u8> {
    let mut out = vec![0x28, 0xb5, 0x2f, 0xfd, 0xe0];
    out.extend((text.len() as u64).to_le_bytes());
    let blocks = text.chunks(100_000);
    let last = blocks.len() - 1;
    for (n, block) in blocks.enumerate() {
        let header = (block.len() as u32) << 3 | u32::from(n == last);
        out.extend(&header.to_le_bytes()[..3]);
        out.extend(block);
    }
    out
}

#[test]
fn compressed_codex_conversations_are_found_and_read() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let id = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f07";
    let said = |text: &str| {
        json!({"timestamp":"2026-01-02T03:04:05Z","type":"response_item",
            "payload":{"type":"message","role":"user",
                "content":[{"type":"input_text","text":text}]}})
    };
    let mut rows = vec![json!({"type":"session_meta","payload":{"id":id,"cwd":"/work"}})];
    rows.extend((0..3000).map(|n| said(&format!("Question {n} about a needle"))));
    let name = format!(".codex/sessions/2026/01/02/rollout-2026-01-02T03-04-05-{id}.jsonl");
    let plain = log(home, &name, &rows);
    let packed = plain.with_extension("jsonl.zst");
    fs::write(&packed, pack(&fs::read(&plain).unwrap())).unwrap();
    // Both exist while Codex compresses a conversation.
    assert_eq!(find(home, "Question 2999 ", None).len(), 1);
    fs::remove_file(&plain).unwrap();
    let hits = find(home, "Question 2999 ", None);
    assert_eq!(hits.len(), 1);
    assert_eq!(read(&hits[0]).unwrap(), "Question 2999 about a needle");
    assert_eq!(find(home, "needle", Some(Path::new("/work"))).len(), 3000);
    assert!(find(home, "needle", Some(Path::new("/other"))).is_empty());
    let held = Held {
        session: id.into(),
        native: Some(Agent::Codex),
        ..Held::default()
    };
    let found = Transcript::find_in(held, homes(home));
    let Transcript::Saved(source) = found else {
        panic!("not found")
    };
    assert_eq!(source.session().unwrap(), id);
    // The index answers without unpacking the file.
    let index = Index::open(home.join("index")).unwrap();
    let mut opened = source.open().unwrap();
    assert!(index.load(&source, &mut opened).is_some());
    assert!(matches!(&opened, Log::Packed(_, text) if text.get().is_none()));
    // A record without a newline is found with and without the index. This one
    // cannot grow.
    let whole = fs::read(&packed).unwrap();
    let text = rows
        .iter()
        .map(|row| format!("{row}\n"))
        .collect::<String>();
    fs::write(&packed, pack(text.trim_end().as_bytes())).unwrap();
    let (hits, _) = same_with_index(home, &target("Question 2999 ", None));
    assert_eq!(hits.len(), 1);
    fs::write(&packed, whole).unwrap();
    // One reader unpacks the file once, however many pages it reads.
    let running = AtomicBool::new(false);
    let reader = Reader::whole(Transcript::Saved(source.clone()));
    log::UNPACKED.set(0);
    let (mut pages, mut at) = (0, Some(0));
    while let Some(offset) = at {
        at = reader.newer(offset, &running).unwrap().next;
        pages += 1;
    }
    assert_eq!((pages, log::UNPACKED.get()), (76, 1));
    let reader = Reader::whole(Transcript::Saved(source.clone()));
    let last = reader.older(None, &running).unwrap();
    let whole = fs::read(&packed).unwrap();
    fs::write(&packed, b"\x28\xb5\x2f\xfd").unwrap();
    let before = reader.older(last.next, &running).unwrap();
    assert!(!before.entries.is_empty());
    assert!(reader.newer(0, &running).unwrap().next.is_some());
    fs::write(&packed, whole).unwrap();
    // A damaged one is reported and hides nothing else.
    fs::write(&packed, b"\x28\xb5\x2f\xfd").unwrap();
    log::UNPACKED.set(0);
    let (hits, skipped) = same_with_index(home, &target("needle", None));
    assert_eq!((hits.len(), skipped), (0, 1));
    // Later searches count it too, but only a changed file is tried again.
    assert_eq!(same_with_index(home, &target("other", None)).1, 1);
    assert_eq!(log::UNPACKED.get(), 1);
    fs::write(&packed, pack(text.as_bytes())).unwrap();
    assert_eq!(find(home, "Question 2999 ", None).len(), 1);
}

#[test]
fn compressed_conversations_of_other_folders_are_unpacked_only_once() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    for (n, source) in [json!("cli"), json!({"subagent":"review"})]
        .iter()
        .enumerate()
    {
        let rows = [
            json!({"type":"session_meta","payload":{"id":format!("s{n}"),"cwd":"/work","source":source}}),
            json!({"type":"response_item","payload":{"type":"message","role":"user",
                "content":[{"type":"input_text","text":"a needle"}]}}),
        ];
        let plain = log(home, &format!(".codex/sessions/rollout-{n}.jsonl"), &rows);
        fs::write(
            plain.with_extension("jsonl.zst"),
            pack(&fs::read(&plain).unwrap()),
        )
        .unwrap();
        fs::remove_file(&plain).unwrap();
    }
    log::UNPACKED.set(0);
    assert!(find(home, "missing", Some(Path::new("/other"))).is_empty());
    let first = log::UNPACKED.get();
    assert!(first > 0);
    // Each comparison without an index unpacks both again. The index also knows
    // whose words match, so only a result is unpacked, here twice.
    assert!(find(home, "missing", Some(Path::new("/other"))).is_empty());
    assert_eq!(log::UNPACKED.get(), first + 2);
    assert!(find(home, "needle", Some(Path::new("/other"))).is_empty());
    assert_eq!(log::UNPACKED.get(), first + 4);
    let hits = find(home, "needle", None);
    assert_eq!((hits.len(), hits[0].session.as_str()), (1, "s0"));
    assert_eq!(hits[0].cwd.as_deref(), Some(Path::new("/work")));
    assert_eq!(log::UNPACKED.get(), first + 8);
}

#[test]
fn an_oversized_record_does_not_unpack_a_conversation_again() {
    let home = tempfile::tempdir().unwrap();
    let home = home.path();
    let rows = [
        json!({"type":"session_meta","payload":{"id":"s","cwd":"/work"}}),
        json!({"type":"response_item","payload":"x".repeat(RECORD_LIMIT + 10)}),
    ];
    let plain = log(home, ".codex/sessions/rollout-s.jsonl", &rows);
    let packed = pack(&fs::read(&plain).unwrap());
    fs::write(plain.with_extension("jsonl.zst"), packed).unwrap();
    fs::remove_file(&plain).unwrap();
    let missing = target("missing", None);
    assert_eq!(same_with_index(home, &missing).1, 1);
    log::UNPACKED.set(0);
    // Only the comparison without an index unpacks it.
    assert_eq!(same_with_index(home, &missing).1, 1);
    assert_eq!(log::UNPACKED.get(), 1);
}

#[test]
#[ignore = "run by reader_mutations"]
fn mutate_reader_transcripts_and_index() {
    let target = target("口", None);
    let mut claude = Value::Null;
    for agent in Agent::ALL {
        let row = match agent {
            Agent::Claude => json!({"type":"user","message":{"content":"窗口"}}),
            Agent::Codex => {
                json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"窗口"}]}})
            }
            Agent::OpenCode => {
                json!({"type":"assistant","data":{"time":{"created":42}},"parts":[{"type":"text","text":"窗口"}]})
            }
            Agent::Antigravity => {
                json!({"type":"USER_INPUT","source":"USER_EXPLICIT","content":"<USER_REQUEST>窗口</USER_REQUEST>"})
            }
        };
        let seed = serde_json::to_vec(&row).unwrap();
        crate::platform::mutations::bytes(&seed, |data| {
            let Ok(value) = serde_json::from_slice::<Value>(data) else {
                return;
            };
            let _ = local_time(&timestamp(agent, &value));
            let _ = edits::references(agent, &value, None, &["x.rs".into()]);
            let found = message(agent, &value);
            if data == seed {
                assert_eq!(found.as_ref().unwrap().1, "窗口");
            }
            if let Some((_, text)) = found {
                for part in target.excerpts(&text) {
                    assert_eq!(&part.text[part.matched.unwrap()], "口");
                }
            }
        });
        if agent == Agent::Claude {
            claude = row;
        }
    }

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    log(home, ".claude/projects/work/c.jsonl", &[claude]);
    let never = AtomicBool::new(false);
    let sources = sources(&homes(home), &never, &mut Report::default());
    let folder = home.join("index");
    build(&folder, &sources);
    let path = fs::read_dir(folder.join(index::VERSION))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let index = Index::open(folder).unwrap();
    let mut log = sources[0].open().unwrap();
    let seed = fs::read(&path).unwrap();
    crate::platform::mutations::bytes(&seed, |data| {
        fs::write(&path, data).unwrap();
        let rows = index.load(&sources[0], &mut log);
        assert_eq!(rows.is_some(), data == seed);
        if let Some(rows) = rows {
            assert_eq!(rows.wanted(&target, log.end().unwrap(), &never).len(), 1);
        }
    });
}

#[test]
fn a_folder_that_does_not_answer_holds_few_threads_and_no_search() {
    let (answer, hang) = mpsc::channel::<()>();
    let hang = Arc::new(Mutex::new(hang));
    let since = std::time::Instant::now();
    for _ in 0..40 {
        let hang = hang.clone();
        let asked = in_time(move || hang.lock().unwrap().recv().err());
        assert!(asked.is_none());
    }
    let waited = since.elapsed();
    assert!(waited < Duration::from_secs(20), "{waited:?}");
    // It answers again.
    drop(answer);
    while in_time(|| Some(1)) != Some(1) {
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_running_codex_is_found_by_the_time_in_its_id() {
    let home = tempfile::tempdir().unwrap();
    let find = |id: &str| super::transcript::codex_log_in(home.path(), id);
    // Made on 2027-01-02 at 14:08 UTC.
    let id = "01a2d6ba-fe39-7573-8f4d-59ce224b448b";
    let write = |day: &str, name: &str| {
        let day = home.path().join(day);
        std::fs::create_dir_all(&day).unwrap();
        std::fs::write(day.join(name), "").unwrap();
        day.join(name)
    };
    // Codex unpacks an old one before it goes on.
    write("2027/01/02", &format!("rollout-a-{id}.jsonl.zst"));
    write("2027/01/05", &format!("rollout-a-{id}.jsonl"));
    assert_eq!(find(id), None);
    let log = write("2027/01/03", &format!("rollout-a-{id}.jsonl"));
    assert_eq!(find(id), Some(log));
    for other in ["", "é", "01a2d6ba-fe39-4573-8f4d-59ce224b448b"] {
        assert_eq!(find(other), None);
    }
}

#[test]
fn chat_finds_the_edits_of_opencode_by_their_ids() {
    let home = tempfile::tempdir().unwrap();
    let data = OpenCode::new(home.path());
    data.session("ses_a", "/work", None);
    data.session("ses_b", "/work", None);
    let call = |id: &str| json!({"type":"tool","id":id,"name":"edit","state":{"input":id}});
    data.add("ses_a", 1, "assistant", json!({}));
    data.part("ses_a", 1, 0, call("one"));
    data.part("ses_a", 1, 1, call("two"));
    data.add("ses_a", 2, "assistant", json!({}));
    data.part("ses_a", 2, 0, call("three"));
    data.add("ses_b", 1, "assistant", json!({}));
    data.part("ses_b", 1, 0, call("other"));
    let path = home.path().join(".local/share/opencode/opencode.db");
    let ids = ["three", "other", "one"].map(String::from);
    let found = super::opencode::tools_in(&path, "ses_a", &ids).unwrap();
    assert_eq!(found, [Some(call("three")), None, Some(call("one"))]);
}
