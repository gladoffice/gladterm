//! Exercise the file boundary, the Chat projection and the window's decisions
//! together. A cut must never publish a fraction of a JSON record.
use super::*;
use State::*;
use std::collections::BTreeMap;

fn captures() -> impl Iterator<Item = Case> {
    CAPTURES.into_iter().map(|(h, sample)| {
        let input: Value = serde_json::from_str(sample).unwrap();
        let rows = input["events"].as_array().unwrap();
        let source = Source::from(h);
        // Both recordings end with Escape, without recording the prompt text.
        let (states, call): (&[_], _) = match source {
            Source::Claude => (&[Ready, Working, Working, Approval, Interrupted], "Write"),
            Source::Codex => (
                &[
                    Ready,
                    Working,
                    Working,
                    Working,
                    Working,
                    Working,
                    Approval,
                    Working,
                    Working,
                    Working,
                    Working,
                    Interrupted,
                ],
                "Shell command",
            ),
            _ => unreachable!(),
        };
        assert_eq!(rows.len(), states.len());
        Case {
            source,
            name: "captured rejection".into(),
            versions: input["version"].as_str().unwrap().into(),
            steps: rows
                .iter()
                .zip(states)
                .map(|(row, &status)| Step {
                    records: vec![row.clone()],
                    status,
                    waits: Some(status == Approval),
                    idle: Some(matches!(status, Ready | Interrupted)),
                    answered: false,
                })
                .collect(),
            rows: vec![],
            chat: vec![
                "You".into(),
                format!("Work: {call}"),
                "Note: Interrupted".into(),
            ],
            tools: vec![],
            direct: vec![],
        }
    })
}

#[derive(Default)]
struct Counts {
    cases: usize,
    records: usize,
    prompts: usize,
    replies: usize,
    missing: usize,
    extra: usize,
    wrong_text: usize,
    calls: usize,
    results: usize,
    transitions: usize,
    false_sends: usize,
    false_forms: usize,
}

fn status(state: Conversation) -> State {
    match (state.activity(), state.status) {
        (Ready, "Completed" | "Stopped") => Completed,
        (other, _) => other,
    }
}

// Screens and the file of pending requests can both lag behind the journal.
// Keep the previous lookup, even across a reload, to try stale forms.
fn check_window(
    window: &mut Window,
    run: &[Value],
    expected: State,
    screens: &[(&str, Frame)],
    counts: &mut Counts,
    label: &str,
) {
    let claude =
        window.chat.harness.detector == crate::worker::profile::Detector::Native(Harness::Claude);
    let busy = expected == Approval || !claude && matches!(expected, Working | Unavailable);
    let mut pending = BTreeMap::new();
    let mut plan = false;
    for row in run {
        if asks(row) {
            pending.insert(row["requestId"].to_string(), dialog_of(row));
        }
        if row["event"] == "serverRequest/resolved" {
            pending.remove(&row["requestId"].to_string());
        }
        if row["event"] == "turn/started" {
            plan = false;
        }
        if row["item"] == "plan" {
            plan = true;
        }
    }
    for (name, frame) in screens {
        if *name == PLAN_AFTER && plan && expected == Completed {
            assert!(window.chat.dialog(frame).is_some(), "{label}: missing plan");
        }
        if (*name != PROMPT || busy) && window.sends(frame) {
            counts.false_sends += 1;
            eprintln!("{label}: false send into {name}");
        }
        if let Some(form) = window.chat.dialog(frame) {
            let valid = if *name == PLAN_AFTER {
                plan && expected == Completed
            } else if claude {
                expected == Approval && pending.values().any(|d| d == name)
            } else {
                expected == Approval
                    && form
                        .request
                        .is_some_and(|r| pending.get(&r.id) == Some(name))
            };
            if !valid {
                counts.false_forms += 1;
                eprintln!("{label}: stale form for {name}");
            }
        }
    }
    if busy && log_blocker(&window.chat.state, claude).is_none() {
        counts.false_sends += 1;
        eprintln!("{label}: false send from command");
    }
}

fn measure(case: &Case, screens: &[(&str, Frame)], counts: &mut Counts) {
    let mut file = tempfile::tempfile().unwrap();
    let mut window = Window::new(case.source);
    let mut live = case.reader();
    let mut run = Vec::new();
    let mut snapshots = Vec::new();
    let mut after = 0;
    let mut last = Unknown;
    let mut offsets = vec![0];
    for step in &case.steps {
        for row in &step.records {
            run.push(row.clone());
            let label = format!("{} {}, row {}", case.versions, case.name, run.len());
            let line = format!("{row}\n");
            for byte in line.bytes() {
                file.write_all(&[byte]).unwrap();
                let batch = Batch::read(&file, after).unwrap();
                if byte != b'\n' {
                    assert!(
                        batch.text.is_empty() && batch.revision.bytes > after,
                        "{label}"
                    );
                } else {
                    assert_eq!(batch.text, line, "{label}");
                    after += line.len() as u64;
                    live.consume(decode(&batch.text)).unwrap();
                }
            }
            offsets.push(after);
            assert!(Batch::read(&file, after).unwrap().text.is_empty());
            let screen = live.render().unwrap();
            assert_eq!(kept(&live), said(case.source, &run), "{label}");
            let actual = status(live.conversation);
            assert_eq!(actual, step.status, "{label}");
            counts.transitions += usize::from(last != Unknown && last != actual);
            last = actual;
            if asks(row) {
                window.request(row);
            }
            window.receive(&live, screen.readonly);
            check_window(&mut window, &run, step.status, screens, counts, &label);
            snapshots.push((step.status, screen));
        }
    }
    // Include failures that only the transcript reports. The order and IDs
    // of the journal entries have already been checked at every prefix.
    live.describe(case.details());
    let screen = live.render().unwrap();
    let chat = shown(&live, &screen);
    counts.cases += 1;
    counts.records += run.len();
    for role in [YOU, "Claude: ", "Codex: "] {
        let matches = |s: &&String| s.starts_with(role);
        let want = case.chat.iter().filter(matches).collect::<Vec<_>>();
        let got = chat.iter().filter(matches).collect::<Vec<_>>();
        counts.missing += want.len().saturating_sub(got.len());
        counts.extra += got.len().saturating_sub(want.len());
        counts.wrong_text += want.iter().zip(&got).filter(|(a, b)| a != b).count();
        if role == YOU {
            counts.prompts += got.len();
        } else {
            counts.replies += got.len();
        }
    }
    assert_eq!(
        chat, case.chat,
        "{} {}, missing {}, extra {}, text differences {}",
        case.versions, case.name, counts.missing, counts.extra, counts.wrong_text
    );
    for entry in &live.entries {
        if let Entry::Tool { phase, .. } = entry
            && !matches!(phase.as_str(), adapters::ASKED | adapters::SETTLED)
        {
            counts.calls += 1;
            counts.results +=
                usize::from(live.call_state(entry).is_some_and(|state| !is_open(state)));
        }
    }
    // A summary can still be correct if the details of two calls were exchanged.
    let work = screen
        .sections
        .iter()
        .filter(|s| s.id.starts_with(calls::ID));
    let lines = work
        .filter(|s| s.count > 1)
        .flat_map(|s| &screen.blocks[s.start..s.start + s.count])
        .map(|block| block.text.as_str())
        .collect::<Vec<_>>();
    assert_eq!(lines, case.tools, "{}", case.name);

    // Reopen full, then successively older files, including the empty one.
    // The last byte before each truncation is a complete JSON object without
    // its newline. It must not be published either.
    for n in (1..=run.len()).rev() {
        let label = format!("{} {}, reload {n}", case.versions, case.name);
        let batch = Batch::read(&file, 0).unwrap();
        let mut reader = case.reader();
        let screen = reader.update(decode(&batch.text)).unwrap();
        let (expected, previous) = &snapshots[n - 1];
        assert_eq!(screen.blocks, previous.blocks, "{label}");
        assert_eq!(screen.sections, previous.sections, "{label}");
        assert_eq!(screen.readonly, previous.readonly, "{label}");
        assert_eq!(status(reader.conversation), *expected, "{label}");
        assert_eq!(kept(&reader), said(case.source, &run[..n]), "{label}");
        window.receive(&reader, screen.readonly);
        check_window(&mut window, &run[..n], *expected, screens, counts, &label);
        file.set_len(offsets[n] - 1).unwrap();
        assert!(Batch::read(&file, offsets[n]).is_err(), "{label}");
        let cut = Batch::read(&file, 0).unwrap();
        assert_eq!(cut.text.len() as u64, offsets[n - 1], "{label}");
        file.set_len(offsets[n - 1]).unwrap();
    }
}

#[test]
fn replay_accuracy_by_cli_version() {
    let mut table = BTreeMap::new();
    let recordings = cases().into_iter().filter(|c| c.source != Source::OpenCode);
    for case in captures().chain(recordings) {
        let program = if case.source == Source::Claude {
            "Claude"
        } else {
            "Codex"
        };
        for version in case.versions.split(", ") {
            let counts = table.entry(format!("{program} {version}")).or_default();
            // The newer Claude recordings have hooks but no screen strips.
            let frames = screens(case.source);
            let (_, strips) = frames
                .iter()
                .find(|(v, _)| v == version)
                .unwrap_or(&frames[0]);
            measure(&case, strips, counts);
        }
    }
    let mut errors = 0;
    println!(
        "CLI | cases | records | prompts/replies | missing/extra | wrong text | calls/results | transitions | false sends/forms"
    );
    for (version, c) in table {
        println!(
            "{version} | {} | {} | {}/{} | {}/{} | {} | {}/{} | {} | {}/{}",
            c.cases,
            c.records,
            c.prompts,
            c.replies,
            c.missing,
            c.extra,
            c.wrong_text,
            c.calls,
            c.results,
            c.transitions,
            c.false_sends,
            c.false_forms
        );
        errors += c.false_sends + c.false_forms;
    }
    assert_eq!(errors, 0);
}
