# Developing GladTerm

Build a fast general-purpose terminal people can use every day. Prioritize Linux and keep platform-specific work separate for macOS, Windows and remote control. Design for dozens of concurrent PTYs, busy TUIs and quiet background tabs. The terminal must work with every enhancement disabled. Keep standalone experiments in `research/` or `bench/`.

Start with the [source and test map](CONTRIBUTING.md#find-the-code-and-a-test). The [user guide](docs/guide/README.md) describes the checkout. The [release checklist](TODO.md) tracks milestones. Phase reports and tagged release notes describe earlier builds.

## Engineering and experience

- Keep it simple. Solve real workflows. Give shared rules one definition and introduce an abstraction when its callers need it. Delete unused state, indirection and redundant checks.
- Use Rust types and ownership to express internal invariants. Validate external input, permissions, concurrent handoffs and resource lifetimes at their boundaries. Give users actionable errors.
- Make the interface attractive, consistent and welcoming. Keep common actions discoverable and occasional ones searchable. Check visual hierarchy, spacing, colors, keyboard and mouse operation, Chinese composition and compact layouts in a real window.
- Use American English for documentation (including Markdown files and these instructions), code comments, commit messages and the English interface. Keep the corresponding Simplified Chinese translation in `README.zh.md`. In Chinese and Japanese, leave no spaces between CJK characters (including full-width punctuation) and Latin letters or numbers. Keep literal program output and test inputs exact.
- Use SVG icons for interface symbols, including checks, arrows, status dots and close buttons. Prefer Lucide and the shared icon renderer. Never use text glyphs as icons. Preserve literal program output and clipboard content.
- Localize desktop text at the presentation boundary. Use Sol for local bulk translation. Dot supports only Sol and GPT-6.2 Astra. Default to GPT-6.2 Astra max for Dot translations and use at least xhigh. Generate Traditional Chinese exclusively from Simplified Chinese with upstream OpenCC and the Taiwan phrase dictionary. Run `python3 scripts/localize.py` after editing the source catalogs. Never translate terminal output, protocol identifiers or user data as interface text.

## Boundaries

- `src/main.rs` and `src/session.rs` own the daemon, PTYs and control. Sessions can outlive the GUI. A session number is scoped to a daemon instance. Many observers share one controller. The remote host resolves its own paths and programs.
- `native-ui/src/` contains the Rust and GPUI desktop. Keep OS integration in `platform/`. The original grid owns cursor, selection and mouse coordinates. Chat has an independent layout. Preserve a route back to the original program on failure. Watch IME composition, wide characters and focus transfers.
- Keep web pages in the system browser. Do not add web page previews or embed a browser in GladTerm. Open local HTML files as source in the text editor.
- Leave authentication, communication, context and execution with the original CLI or TUI. Adapt using exposed events and capabilities. When uncertain, show the uncertainty, keep the draft and let the user review. Never submit, approve or retry writes automatically based on screen text, replay or notifications.
- For each built-in ACP launcher, share a local logo across the launcher, tab and Chat. Check redistribution rights and record the source in NOTICE.md.
- Prefer the public Lua, Rust and declarative extension interfaces. Keep harness rules out of the PTY hot path. Keep user sessions, tokens and private paths out of logs, fixtures and screenshots.

## Work and verification

- Change the version, create a release tag or publish a new version only when explicitly requested.
- For an authorized milestone, continue through every locally actionable checklist item. A progress report or a blocked external check is not a stopping point. Review changes since the last pass and distinguish local verification from external sign-off.
- From the root, run `cargo build --release --locked` and `./native-ui/build.sh`. For manual testing use [a private service](docs/guide/README.md#isolate-a-development-build) when an existing installation shares the default socket. Replacing files leaves running windows and daemons on their original code. Keep live sessions intact. The daemon and desktop have separate Cargo projects. See the [desktop guide](native-ui/README.md) for the toolchain and dependencies.
- Deliver one user-visible feature at a time. During development check only affected code. Before committing run the affected package tests, lint and relevant end-to-end cases. For the root run `cargo test --release --locked` and `cargo clippy --release --locked --all-targets -- -D warnings`. Use Rust 1.100.1 in `native-ui/` and scripts such as `native-ui/tests/run.sh native-ui/tests/flow.py` for GPUI. Assert what users see after an action.
- Use private sockets, temporary home directories and test programs. Leave daemons hosting user sessions running. Write every commit subject and body in English. Use three to six lines in the commit body to explain changes, checks and numerical results. Distinguish measurements from assumptions.
- After changing an action, update the [control catalog](control/src/lib.rs) and regenerate `docs/actions.md` with the rebuilt `./gladterm actions --markdown`. The desktop embeds `native-ui/settings.json` as its form layout. User preferences belong in the profile directory.

## Further reading

[Daily use](README.md) · [Daemon and grid](docs/architecture.md) · [Remote access](docs/remote.md) · [Startup](docs/startup.md) · [Automation](docs/automation.md) · [Plugins](docs/worker.md) · [Chat adapters](docs/chat-adapters.md) · [Agent sessions](docs/agents.md) · [Website](site/README.md) · [Code reviews](docs/reviews.md)

Keep lasting constraints here. Update the appropriate guide alongside feature changes. Omit session progress and temporary decisions.
