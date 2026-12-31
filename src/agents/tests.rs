use super::*;
use State::*;

fn identified(program: &str, arguments: &[&str]) -> Option<&'static str> {
    let arguments = arguments.iter().map(|s| s.as_bytes().to_vec()).collect();
    identify(program, || Some(arguments), || None, follow).map(|agent| agent.name)
}

#[test]
fn neither_codex_nor_a_shell_gets_a_token() {
    let may = |argv: &[&str]| may_report(&argv.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    assert!(may(&["pi", "--session", "1"]));
    assert!(may(&["/lib/gladterm", "--internal-agent", "/usr/bin/pi"]));
    for argv in [
        &["codex", "resume"][..],
        &["/lib/gladterm", "--internal-agent", "/usr/bin/codex"],
        &["/bin/bash", "-c", "pi"],
        &[],
    ] {
        assert!(!may(argv), "{argv:?}");
    }
    // npm installs a launcher for cmd.
    #[cfg(windows)]
    for (program, expected) in [
        (r"C:\npm\pi.cmd", true),
        (r"C:\tools\pi.EXE", true),
        (r"C:\npm\codex.cmd", false),
    ] {
        let argv = [r"C:\bin\gladterm.exe", "--internal-agent", program];
        assert_eq!(may(&argv), expected, "{program}");
    }
}

#[test]
fn every_vendored_file_belongs_to_one_agent() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let files = |dir: &str| {
        let mut names: Vec<_> = fs::read_dir(root.join(dir))
            .unwrap()
            .filter_map(|entry| {
                let name = entry.unwrap().file_name().into_string().unwrap();
                name.strip_suffix(".toml").map(str::to_owned)
            })
            .collect();
        names.sort();
        names
    };
    let mut known: Vec<_> = AGENTS.iter().map(|agent| agent.file).collect();
    known.sort();
    // A new upstream file needs a line in the table above.
    assert_eq!(files("vendor/herdr"), known);
    let own: Vec<_> = ADDITIONS.iter().map(|(id, _)| *id).collect();
    assert_eq!(files("src/rules"), own);
    for agent in AGENTS {
        // Panics when a file needs a newer engine or has an unknown field.
        assert!(Loaded::bundled(agent).rules.len() > 1);
        assert_eq!(named(agent.name).unwrap().name, agent.name);
        assert_eq!(identified(agent.name, &[]), Some(agent.name));
        let script = format!("/home/a/.local/bin/{}", agent.name);
        for runtime in ["node", "bun", "python3.14", "bash"] {
            assert_eq!(identified(runtime, &[runtime, &script]), Some(agent.name));
        }
    }
}

const CURSOR_SCRIPT: &str = "/x/share/cursor-agent/versions/2026.12.29-c9d2c23/index.js";

#[test]
fn a_program_that_hides_its_file_is_known_by_its_arguments() {
    for (arguments, expected) in [
        (
            &["/x/bin/cursor-agent", "--use-system-ca", CURSOR_SCRIPT][..],
            Some("cursor-agent"),
        ),
        (
            &["/x/bin/agent", "--use-system-ca", CURSOR_SCRIPT],
            Some("cursor-agent"),
        ),
        (&["/x/bin/agent"], None),
        (&["sudo", "claude"], None),
        (&["-bash"], None),
        (&[], None),
    ] {
        let words: Vec<_> = arguments.iter().map(|s| s.as_bytes().to_vec()).collect();
        assert_eq!(hidden(&words), expected, "{arguments:?}");
    }
}

#[test]
fn wrappers_and_versioned_programs_are_recognized() {
    for (program, arguments, expected) in [
        ("grok-1.0.34", &[][..], Some("grok")),
        ("muse-bin-0.2.1-R1215.1", &[], Some("muse")),
        ("cursor-agent", &[], Some("cursor-agent")),
        (
            "node",
            &["/opt/bin/cursor-agent", "--use-system-ca", "/opt/index.js"],
            Some("cursor-agent"),
        ),
        (
            "node",
            &[
                "node",
                "--expose-gc",
                "-r",
                "/x/codex",
                "/usr/bin/gemini",
                "claude",
            ],
            Some("gemini"),
        ),
        ("node", &["node", "--", "/usr/bin/qwen"], Some("qwen")),
        (
            "node",
            &["node", "/x/node_modules/@qwen-code/qwen-code/dist/index.js"],
            Some("qwen"),
        ),
        (
            "node",
            &["node", "/x/node_modules/@qwen-code/qwen-code/cli-entry.js"],
            Some("qwen"),
        ),
        (
            "node",
            &["/x/bin/agent", "--use-system-ca", CURSOR_SCRIPT],
            Some("cursor-agent"),
        ),
        (
            "node",
            &[
                "node",
                "/x/node_modules/@qwen-code/qwen-code/dist/postinstall.js",
            ],
            None,
        ),
        (
            "bun",
            &[
                "bun",
                "/x/node_modules/@earendil-works/pi-coding-agent/dist/cli.js",
            ],
            Some("pi"),
        ),
        (
            "node",
            &[
                "node",
                "/x/node_modules/@moonshot-ai/kimi-code/dist/main.mjs",
            ],
            Some("kimi"),
        ),
        (
            "node",
            &["node", "/x/node_modules/@letta-ai/letta-code/letta.js"],
            Some("letta"),
        ),
        (
            "python3.14",
            &[
                "python3",
                "-I",
                "-c",
                "import os\nfrom hermes_cli.main import main\n",
            ],
            Some("hermes"),
        ),
        ("python3", &["python3", "-c", "codex"], None),
        ("bash", &["bash", "-lc", "cd /src/claude"], None),
        ("zsh", &["zsh", "-ic", "ls /src/pi"], None),
        ("node", &["node", "-e", "codex"], None),
        ("node", &["node", "/srv/server.js", "claude"], None),
        ("bash", &["bash", "--rcfile", "/x/claude", "-i"], None),
        ("bash", &["-bash"], None),
        ("vim", &["vim", "claude"], None),
        ("museum", &[], None),
        ("claude-helper", &[], None),
        ("pip", &[], None),
    ] {
        assert_eq!(
            identified(program, arguments),
            expected,
            "{program} {arguments:?}"
        );
    }
    let unread = |program| {
        identify(
            program,
            || panic!("Read the arguments of {program}"),
            || panic!("Read the path of {program}"),
            follow,
        )
    };
    assert!(unread("vim").is_none());
    assert_eq!(unread("claude").unwrap().id, "claude");
}

#[test]
fn agents_without_rules_need_a_clear_name_or_path() {
    for (program, arguments, expected) in [
        ("junie", &[][..], Some("junie")),
        ("sigit", &[], Some("sigit-linux-amd64")),
        ("node", &["node", "/usr/local/bin/auggie"], Some("auggie")),
        (
            "python3.12",
            &["/x/python", "/home/a/.local/bin/fast-agent"],
            Some("fast-agent-acp"),
        ),
        (
            "node",
            &["node", "/x/node_modules/@ibm/bob/dist/bob.js"],
            Some("bob"),
        ),
        (
            "node",
            &["node", "/x/node_modules/@minimax-ai/code/cli.js"],
            Some("code-acp"),
        ),
        (
            "python3.12",
            &["/x/python", "/x/uv/tools/minion-code/bin/mcode"],
            Some("minion-code"),
        ),
        (
            "python3.12",
            &["/x/python", "/x/uv/tools/deepagents-cli/bin/deepagents"],
            None,
        ),
        // Other programs share these names.
        ("goose", &[], None),
        ("cortex", &[], None),
        ("bob", &[], None),
        ("nova", &[], None),
        ("pool", &[], None),
        ("duo", &[], None),
        ("dsh", &[], None),
        ("harn", &[], None),
        ("vibe", &[], None),
        ("python3", &["python3", "/usr/bin/nova", "list"], None),
        ("node", &["node", "/nowhere/bob"], None),
    ] {
        assert_eq!(
            identified(program, arguments),
            expected,
            "{program} {arguments:?}"
        );
    }
    let installed = |program, path: &str| {
        identify(program, || None, || Some(path.into()), follow).map(|agent| agent.name)
    };
    let own = "/home/a/.local/share/cortex/1.0.73/cortex";
    assert_eq!(installed("cortex", own), Some("cortex"));
    assert_eq!(installed("cortex", "/usr/bin/cortex"), None);
    let brew = "/opt/homebrew/Cellar/block-goose-cli/1.9.0/bin/goose";
    assert_eq!(installed("goose", brew), Some("goose"));
    assert_eq!(
        installed("goose", "/opt/homebrew/Cellar/goose/3.1/bin/goose"),
        None
    );

    // A package manager links a command to its script.
    #[cfg(unix)]
    {
        let dir = tempfile::tempdir().unwrap();
        let package = dir.path().join("lib/@compass-ai/nova/scripts");
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("bin-wrapper.mjs"), "").unwrap();
        let command = dir.path().join("nova");
        std::os::unix::fs::symlink(package.join("bin-wrapper.mjs"), &command).unwrap();
        assert_eq!(
            identified("node", &["node", command.to_str().unwrap()]),
            Some("nova")
        );
        // The same command from elsewhere is another program.
        fs::remove_file(&command).unwrap();
        fs::write(&command, "").unwrap();
        assert_eq!(
            identified("node", &["node", command.to_str().unwrap()]),
            None
        );
    }

    // Every table entry leads to one agent.
    for (.., name) in SCRIPTS {
        assert!(agent(name).is_some(), "{name}");
    }
    for (name, _) in FOLDERS {
        assert!(agent(name).is_some(), "{name}");
    }
    for agent in OTHERS {
        assert!(agent.rules.is_none() && without_rules(agent.name));
        assert!(AGENTS.iter().all(|other| other.name != agent.name));
    }
    assert!(!without_rules("claude"));
}

/// These screens repeat the texts that the rule files document. They were
/// written for this test. No agent produced them.
#[test]
fn documented_screens_of_every_agent() {
    // Agent, screen, title, progress, state and rule.
    let cases = [
        (
            "agy",
            "⠧ Thinking\n───\n> \n─── esc to cancel",
            "",
            "",
            Working,
            "esc_cancel_footer_working",
        ),
        (
            "agy",
            "Run ls?\n↑/↓ Navigate · tab Amend · f full diff\nesc to cancel",
            "",
            "",
            Blocked,
            "permission_prompt",
        ),
        (
            "agy",
            "Done\n───\n> \n───\n? for shortcuts",
            "",
            "",
            Ready,
            "shortcuts_footer_idle",
        ),
        (
            "amp",
            "",
            "⠋ project - amp - x",
            "",
            Working,
            "osc_title_working",
        ),
        (
            "amp",
            "Run this command?\n  Approve",
            "",
            "",
            Blocked,
            "approval_footer",
        ),
        ("amp", "", "project - amp - x", "", Ready, "osc_title_idle"),
        (
            "claude",
            "",
            "⠂ Fix a test",
            "",
            Working,
            "osc_title_working",
        ),
        (
            "claude",
            "✻ Pondering…\n───\n❯ \n───",
            "",
            "",
            Working,
            "live_turn_working",
        ),
        (
            "claude",
            "Bash command\n  ls\nDo you want to proceed?\n❯ 1. Yes\n  2. No\nEsc to cancel · Tab to amend",
            "",
            "",
            Blocked,
            "bash_permission_prompt",
        ),
        (
            "claude",
            "Done\n───\n❯ \n───\n? for shortcuts",
            "",
            "",
            Ready,
            "live_prompt_box",
        ),
        ("cline", "⠙ Reading a file", "", "", Working, "active_turn"),
        (
            "cline",
            "Cline needs permission\nApprove tool call?\n[y] Approve  [n] Deny",
            "",
            "",
            Blocked,
            "inline_tool_permission",
        ),
        (
            "cline",
            "───\n❯ \n───\nPlan (Tab) Act  Shift+Tab",
            "",
            "",
            Ready,
            "composer_idle",
        ),
        (
            // Captured from 3.0.77.
            "cline",
            "│  folder, and can read, edit, and run its files. Only continue if you
│  trust where it came from.
│
◆  Do you trust the files in this folder?
│  ● Yes, I trust this folder
│  ○ No, exit
│  ↑/↓ to navigate • Enter: confirm
└",
            "",
            "",
            Blocked,
            "folder_trust",
        ),
        ("cline", "Welcome", "", "", Unknown, "default_cline_working"),
        (
            "codex",
            "• Working (12s • esc to interrupt)\n\n› Ask",
            "",
            "",
            Working,
            "screen_working_fallback",
        ),
        ("codex", "", "⠹ project", "", Working, "osc_title_working"),
        (
            "codex",
            "Allow command?\nls",
            "",
            "",
            Blocked,
            "live_strong_blocker",
        ),
        ("codex", "› Ask", "project", "", Ready, "osc_title_idle"),
        (
            "copilot",
            "● Running a tool  esc esc interrupt",
            "",
            "",
            Working,
            "working_interrupt_footer",
        ),
        (
            "copilot",
            "Allow?\n↑↓ to navigate · Enter to select · Esc to cancel",
            "",
            "",
            Blocked,
            "selection_blocker",
        ),
        (
            "cursor-agent",
            "⬢ Reading files\n→ Add a follow-up  ctrl+c to stop",
            "",
            "",
            Working,
            "stop_hint_working",
        ),
        (
            "cursor-agent",
            "Run this command?\n → Run (once) (y) (enter)\n   Skip (esc or n)",
            "",
            "",
            Blocked,
            "approval_prompt",
        ),
        (
            "devin",
            "Running tools  esc to interrupt",
            "",
            "",
            Working,
            "running_tools_footer",
        ),
        (
            "devin",
            "Approve once\n↑↓ select · enter confirm · esc cancel",
            "",
            "",
            Blocked,
            "permission_prompt",
        ),
        (
            "devin",
            "❭ \nContext: 3%",
            "",
            "",
            Ready,
            "live_prompt_footer",
        ),
        (
            "droid",
            "⠼ Thinking  (press ESC to stop)",
            "",
            "",
            Working,
            "spinner_stop_working",
        ),
        (
            "droid",
            "> Yes, allow\n  No, cancel\n↑↓ to navigate, Enter to select, Esc to cancel",
            "",
            "",
            Blocked,
            "execute_selection_blocker",
        ),
        (
            "gemini",
            "⠏ Thinking (esc to cancel, 4s)\n > Type your message or @path/to/file",
            "",
            "",
            Working,
            "esc_cancel_working",
        ),
        (
            "gemini",
            "│ Allow execution of: 'ls'?\n● 1. Yes, allow once",
            "",
            "",
            Blocked,
            "apply_or_allow_change",
        ),
        (
            // Captured from 0.74.1.
            "gemini",
            "│ Do you trust the files in this folder?
│
│ Trusting a folder allows Gemini CLI to load its local configurations
│
│ ● 1. Trust folder (project)
│   2. Trust parent folder (demo)
│   3. Don't trust",
            "",
            "",
            Blocked,
            "folder_trust",
        ),
        (
            "gemini",
            "✦ Done\n > Type your message or @path/to/file",
            "",
            "",
            Ready,
            "composer_idle",
        ),
        (
            "grok",
            "⠧ Waiting… 2.8s   13s ⇣29.7k [stop]",
            "",
            "",
            Working,
            "spinner_status_working",
        ),
        (
            "grok",
            "",
            "grok",
            "4;1;-1",
            Working,
            "osc_progress_working",
        ),
        (
            "grok",
            "┃  2 (○) Yes, proceed",
            "",
            "",
            Blocked,
            "option_dialog_blocked",
        ),
        ("grok", "", "fix - grok", "", Ready, "osc_title_idle"),
        ("hermes", "", "⏳ project", "", Working, "osc_title_working"),
        (
            "hermes",
            "Dangerous command\n1. Allow once\nenter to confirm",
            "",
            "",
            Blocked,
            "dangerous_command_approval",
        ),
        ("hermes", "", "✓ project", "", Ready, "osc_title_idle"),
        (
            // Captured from 7.11.3, like the next one.
            "kilo",
            "     The demo is over.
     ▣  Code · Demo · 15.2s
  ┃
  ┃  Code  · Demo Demo
  ╹▀▀▀▀▀▀
      18  ctrl+p commands",
            "",
            "",
            Ready,
            "composer_idle",
        ),
        (
            "kilo",
            "  ┃  Code  · Demo Demo
  ╹▀▀▀▀▀▀
   ⬝⬝⬝■■■■■  esc interrupt      18  ctrl+p commands",
            "",
            "",
            Working,
            "esc_interrupt_working",
        ),
        (
            "kilo",
            "■■⬝⬝ esc interrupt",
            "",
            "",
            Working,
            "esc_interrupt_working",
        ),
        (
            "kilo",
            "△ Permission required\nAllow once",
            "",
            "",
            Blocked,
            "opencode_permission",
        ),
        ("kimi", " 🌖 ", "", "", Working, "moon_spinner_working"),
        (
            "kimi",
            "Run this command?\n▶ Approve once\n  Reject\n↑↓ choose  ↵ confirm",
            "",
            "",
            Blocked,
            "current_approval_panel",
        ),
        (
            "kiro-cli",
            "Kiro is working · type to steer · ctrl+s to queue",
            "",
            "",
            Working,
            "live_working_footer",
        ),
        (
            "kiro-cli",
            "Which one?\n↑↓ to navigate · enter to submit · esc to cancel",
            "",
            "",
            Blocked,
            "question_panel",
        ),
        (
            "kiro-cli",
            "> ask a question or describe a task ↵",
            "",
            "",
            Ready,
            "live_prompt_idle",
        ),
        (
            "letta",
            "Letta is thinking… (esc to interrupt)",
            "",
            "",
            Working,
            "active_status",
        ),
        (
            "letta",
            "Run this command?\nEnter to select · Esc to cancel",
            "",
            "",
            Blocked,
            "command_approval",
        ),
        ("letta", "› ", "", "", Ready, "composer_empty"),
        (
            "letta",
            "› Try \"debug this error\"",
            "",
            "",
            Ready,
            "composer_idle",
        ),
        (
            // Captured from 0.34.130.
            "letta",
            "› run the demo command
• Run rm -rf ./gladterm-demo-folder
  └  (Command completed with no output)
• The demo is over.
──────
›
──────
      Tutor · demo",
            "",
            "",
            Ready,
            "composer_empty",
        ),
        ("letta", "› a draft", "", "", Unknown, "composer_input"),
        (
            "letta",
            "Something else",
            "",
            "",
            Unknown,
            "no_live_state_evidence",
        ),
        (
            "maki",
            " ⠋ [BUILD] main",
            "",
            "",
            Working,
            "status_bar_spinner_working",
        ),
        (
            "maki",
            "Permission required\ny allow  n deny\n [BUILD]",
            "",
            "",
            Blocked,
            "permission_prompt",
        ),
        (
            "maki",
            "❯ \n [BUILD] main",
            "",
            "",
            Ready,
            "status_bar_idle",
        ),
        (
            "muse",
            "◆ Working (3s · esc to interrupt)",
            "",
            "",
            Working,
            "working_esc_interrupt",
        ),
        (
            "muse",
            "Allow this stage once\nAlways allow in this workspace",
            "",
            "",
            Blocked,
            "blocked_approval",
        ),
        (
            "muse",
            "⟩ \nmuse · high · ~/x",
            "",
            "",
            Ready,
            "idle_prompt",
        ),
        (
            "opencode",
            "■■⬝⬝⬝⬝  esc interrupt",
            "",
            "",
            Working,
            "progress_bar_working",
        ),
        (
            "opencode",
            "△ Permission required\n Allow once",
            "",
            "",
            Blocked,
            "permission_required",
        ),
        ("pi", "⠋ Working\n", "", "", Working, "working_literal"),
        (
            "qodercli",
            "⠋ Reading (esc to cancel, 3s)",
            "",
            "",
            Working,
            "cancel_hint_working",
        ),
        (
            "qodercli",
            "Permission required\nAllow  Reject",
            "",
            "",
            Blocked,
            "confirmation_or_input_blocker",
        ),
        ("qwen", "", "◐ project", "", Working, "osc_title_working"),
        (
            "qwen",
            "⠏ 等待用户确认...",
            "",
            "",
            Blocked,
            "waiting_for_confirmation",
        ),
        (
            "qwen",
            "> Type your message or @path/to/file",
            "",
            "",
            Ready,
            "composer_idle",
        ),
    ];
    for agent in AGENTS {
        let rules = Loaded::bundled(agent);
        let blank = Look {
            text: "$ ls\nfile".into(),
            ..Look::default()
        };
        let unmatched = rules.find(&blank).map_or(Unknown, |rule| rule.state);
        assert_eq!(unmatched, Unknown, "{}", agent.name);
        let own = cases.iter().filter(|case| case.0 == agent.name);
        assert!(own.clone().any(|case| case.4 == Working), "{}", agent.name);
        for (name, text, title, progress, state, id) in own {
            let look = Look {
                seq: 1,
                text: text.to_string(),
                title: title.to_string(),
                progress: progress.to_string(),
            };
            let rule = rules.find(&look);
            let rule = rule.map(|rule| (rule.id.as_str(), rule.state));
            assert_eq!(rule, Some((*id, *state)), "{name} {text:?} {title:?}");
        }
    }
}

/// Rows recorded from Claude Code 2.1.353 and Codex 0.179.0.
#[test]
fn recorded_prompts_of_claude_and_codex() {
    let claude = include_str!("../../native-ui/tests/chat_samples/claude-2.1.353.json");
    let codex = include_str!("../../native-ui/tests/chat_samples/codex-0.179.0.json");
    for (agent, sample, screen, title, state) in [
        ("claude", claude, "empty", "", Ready),
        ("claude", claude, "draft", "", Ready),
        ("claude", claude, "approval", "", Blocked),
        // Without its title, a Codex prompt does not tell the state.
        ("codex", codex, "empty", "", Unknown),
        ("codex", codex, "empty", "project", Ready),
        ("codex", codex, "empty", "user@host: ~/project", Unknown),
        ("codex", codex, "empty", "⠹ project", Working),
        ("codex", codex, "approval", "[ ! ] Action Required", Blocked),
    ] {
        let sample: serde_json::Value = serde_json::from_str(sample).unwrap();
        let mut text = String::new();
        for row in sample[screen]["lines"].as_array().unwrap() {
            for run in row.as_array().unwrap() {
                text += run[1].as_str().unwrap();
            }
            text.truncate(text.trim_end_matches(' ').len());
            text.push('\n');
        }
        let look = Look {
            text,
            title: title.into(),
            ..Look::default()
        };
        let rules = Loaded::bundled(named(agent).unwrap());
        let found = rules.find(&look).map_or(Unknown, |rule| rule.state);
        assert_eq!(found, state, "{agent} {screen} {title:?}");
    }
}

#[test]
fn changes_raise_one_notice_and_hidden_states_stay() {
    let agent = named("claude").unwrap();
    let rules = Loaded::bundled(agent);
    let mut verdict = Verdict::default();
    let mut seq = 0;
    let mut show = |verdict: &mut Verdict, text: &str| {
        seq += 1;
        let look = Look {
            seq,
            text: text.into(),
            ..Look::default()
        };
        verdict.apply(seq, rules.find(&look));
        verdict.status()
    };
    let working = "✻ Pondering…\n───\n❯ \n───";
    let ready = "Done\n───\n❯ \n───\n? for shortcuts";
    let question = "Do you want to do it?\n❯ 1. Yes\n  2. No";
    // The first prompt ends no turn.
    assert_eq!(show(&mut verdict, ready), (Ready, None));
    assert_eq!(show(&mut verdict, working), (Working, None));
    assert_eq!(show(&mut verdict, question), (Blocked, Some((3, Blocked))));
    assert_eq!(show(&mut verdict, question), (Blocked, Some((3, Blocked))));
    let transcript = "text\nShowing detailed transcript · ctrl+o to toggle";
    assert_eq!(
        show(&mut verdict, transcript),
        (Blocked, Some((3, Blocked)))
    );
    // An answered question is no longer news.
    assert_eq!(show(&mut verdict, working), (Working, None));
    assert_eq!(show(&mut verdict, "something new"), (Unknown, None));
    assert_eq!(show(&mut verdict, ready), (Ready, Some((8, Ready))));
    // A message from the program replaces it, and only once.
    verdict.report(Some((1, Unknown)));
    assert_eq!(verdict.status(), (Ready, Some((1, Unknown))));
    show(&mut verdict, working);
    verdict.report(Some((1, Unknown)));
    assert_eq!(show(&mut verdict, ready), (Ready, Some((10, Ready))));
    // An older look that finishes late changes nothing.
    verdict.apply(4, None);
    assert_eq!(verdict.status().0, Ready);
}
