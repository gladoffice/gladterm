# Contributing to GladTerm

We welcome bug reports, feature requests, documentation fixes and code. Start with the task you want to complete and where you get stuck.

Use sample data in reports, screenshots and tests. Remove private paths, hostnames, tokens, pairing codes and conversation history. Follow the [security policy](SECURITY.md) to report a possible vulnerability privately.

## Run a local build

Install the [Linux prerequisites](docs/guide/README.md#build-and-install), including Rust 1.100.1 for GPUI. Build the daemon and desktop separately from the repository root.

```bash
cargo build --release --locked
./native-ui/build.sh
```

Run `./gladterm open` for a first launch. If you already use GladTerm, [try the build on a private socket](docs/guide/README.md#isolate-a-development-build) to keep your daily sessions running on their current service.

For Android and iOS, see the [mobile build and test guide](mobile/README.md#build).

## Find the code and a test

Start with the [user guide](docs/guide/README.md) for the behavior in this checkout. Check [AGENTS.md](AGENTS.md) for engineering conventions and [TODO.md](TODO.md) for release decisions. A packaged release, a Daily installation and a checkout may all run different builds.

For a first desktop check after building, install the [Linux CI prerequisites](.github/actions/linux-tools/action.yml) and run these commands from the repository root.

```bash
./gladterm --version
tests/run.sh tests.test_daemon
native-ui/tests/run.sh native-ui/tests/grid.py
native-ui/tests/run.sh native-ui/tests/chat_table.py
```

The wrappers create a private home and X11 display. The table test uses a local ACP fixture. It checks the rendered links, copies the rows into tab-separated text and copies one address. Set `GLADTERM_CAPTURE=1` for the table test to save `native-ui/target/chat-table-acp.png` locally. Keep test images out of Git.

The desktop paths below are relative to [native-ui/src/](native-ui/src/). Run a named desktop test with `native-ui/tests/run.sh native-ui/tests/NAME.py`. Check the [desktop test guide](native-ui/README.md#checks) for extra dependencies.

| Change | Source entry points | Focused checks |
|---|---|---|
| PTY lifetime, input ordering, working directory | [CLI](src/bin/gladterm.rs), [request dispatch](src/main.rs), [sessions](src/session.rs), desktop `wire.rs` | `tests/run.sh tests.test_daemon`, `launch_menu.py` |
| Agent status in Sessions | [precedence](src/activity.rs), [agents](src/agents.rs), [rule engine](src/rules.rs), [own rules](src/rules/), [upstream rules](vendor/herdr) | `cargo test --release --locked`, `tests/run.sh tests.test_agents` |
| Linux, macOS and Windows differences of the service | [processes](src/process/), [terminals](src/pty/), [bound helpers](src/bound_child/), [sockets and paths](control/src/platform/) | `tests/run.sh tests.test_daemon tests.test_acp` on Linux and macOS, `python tests/windows/test_service.py` on Windows, guides for [macOS](docs/macos.md) and [Windows](docs/windows.md) |
| Windows packages | [script](scripts/package_windows.py), [installer, icon and manifest](packaging/windows/) | [`tests/windows_package.py`](docs/packaging.md#build-the-packages) on a disposable computer |
| Linux and macOS packages | [Linux](scripts/package-linux.sh), [other formats](scripts/package-formats.sh), [macOS](scripts/package-macos.sh) | [Build and publish packages](docs/packaging.md) |
| WinGet, Scoop, AUR, Snap, Homebrew, apt and dnf | [templates](packaging/), [channel files](scripts/channels.py), [repositories](scripts/linux_repository.sh) | Workflow [Package channels](.github/workflows/channels.yml), [guide](docs/packaging.md#package-channels) |
| Terminal rendering, selection, screenshots | [screen model](src/screen.rs), `grid.rs`, `grid/{layout,selection,capture}.rs`, `context_menu.rs` | `grid.py`, `selection.py`, `ime_paste.py`, `tools.py` |
| Windows, tabs, docks and restore | `tabs.rs`, `tabs/{docks,cross_window,workspace,close}.rs` | `panes.py`, `dock_splits.py`, `tool_shortcuts.py`, `last_window.py` |
| Chat launch, live events and display | `tabs/launcher.rs`, `agent.rs`, `chat.rs`, `worker/rich/markdown.rs`, `worker/links.rs`, `chat_view.rs` | `chat_table.py`, `chat_links.py`, `chat_recovery.py`, [CLI fixtures](native-ui/README.md#agent-sessions) |
| Terminal, file and conversation search | `tabs/find.rs`, `tabs/project.rs`, `project_search.rs`, [walk and matching](control/src/search.rs), `file_index/manager.rs`, `history.rs`, `history/index.rs`, `history/opencode.rs`, `history/antigravity.rs` | `search_scope.py`, `search_memory.py`, `project_location.py`, `file_index.py`, `history_search.py` |
| Files, Editor and Git | `views/{directory,edit,git}.rs`, `views/follow.rs` and `views/git/follow.rs` for changes on disk, `views/edit/segment.rs`, `editor/fold.rs`, `editor/fold/rules.rs` | `file_edit.py`, `file_moves.py`, `file_drag_out.py`, `file_segments.py`, `file_folds.py`, `git_source.py`, `cli_git.py`, `markdown_preview.py` |
| Commands `gladterm GROUP COMMAND` and permissions of agents | [definitions](control/src/commands/), [rules](control/src/permission.rs), [service](src/commands/), [window](native-ui/src/tabs/control/), [reference](docs/commands.md) | `cargo test --manifest-path control/Cargo.toml`, `cli_*.py` |
| Trust boundaries | [promises with their code and tests](docs/security-review.md#promises-to-test) | `tests/run.sh tests.test_hostile`, `cli_permission.py`, `resume_agents.py` |
| Screen readers | `speech.rs` | `screen_reader.py`, also with `--chat`, and `orca_speech.py` with a real Orca |
| Pairing and phone apps | [sharing](src/bin/gladterm/share.rs), [requests of a device](src/bin/gladterm/mobile.rs), [transport](pair/), [apps](mobile/) | `pair.py`, [phone tests](mobile/README.md#run-the-tests) |
| Speed, memory and long runs | [drivers and results](bench/) | [A day of use](bench/day.md), [100 GB of conversations](bench/conversations.md) |
| Settings, keyboard actions and translations | [form layout](native-ui/settings.json), `theme.rs`, `tabs/preferences/catalog.rs`, [actions](control/src/lib.rs), [catalogs](native-ui/locales/) | `preferences.py`, `settings_search.py`, `language.py` |
| Update notices | `update.rs`, `tabs/updates.rs`, `platform/install.rs` | `updates.py`, [all package formats](.github/workflows/updates.yml) |
| Website and published guides | [site development](site/README.md), [guide sources](docs/guide/), [Chromium tests](site/tests/) | From `site/`, run `bun run build` then `bun run test` |

### Reproduce a report

1. Identify the entry point. The checkout launcher and the standard installation normally connect to the same daemon. [Daily](docs/daily.md) has its own files, socket and layout. A version printed by a launcher identifies that executable. An already running daemon or window may still use earlier code.
2. Reproduce in a test profile with synthetic input. For layout issues distinguish a normal launch from `open`, and closing a window from ending a session. For Chat record the launcher, whether the program started inside a shell and what F6 showed. For search record the section, scope, folder source and whether an index was enabled.
3. Exercise the reported action and check the visible result. For input changes also check the bytes received by a test PTY. When testing protocol changes, build both ends and start a fresh private service. Never stop someone’s running sessions to pick up a new binary.
4. In a handoff, name the affected code, the smallest reproducer, what passed and what still needs a device, account or decision. Keep private data and test artifacts out of reports.

## Make a focused change

- Solve one user problem. Keep the terminal usable with enhancements disabled. Prefer an existing [extension interface](docs/extensions/README.md) for program-specific behavior.
- Keep desktop OS integration in `native-ui/src/platform/`. Try interface changes in a compact window with the keyboard and mouse. For input changes, check focus, Chinese composition and wide characters.
- Test a user action and its visible result. For example, set a shell variable, detach, reattach and print its value. Use temporary home directories, private sockets and test programs.
- Update the relevant guide in American English. Keep [README.zh.md](README.zh.md) in sync with [README.md](README.md). After editing source translations, run `python3 scripts/localize.py` with upstream OpenCC to generate Traditional Chinese from Simplified Chinese.

## Prepare a version

Only prepare or publish a new version on an explicit release request. Run `python3 scripts/version.py --next-dev` from the repository root to advance the current development series. Use `python3 scripts/version.py --set 1.0.0-alpha.1` for a specific milestone. Neither command creates a tag or publishes anything. Review the changes, update the [release notes](docs/alpha-notes.md), and run `python3 scripts/version.py --check` before committing. [Build and publish packages](docs/packaging.md) explains how to build, test and publish them.

The root Cargo package owns the version and mobile build number. The script advances the build number once per version change and synchronizes the Rust manifests, lockfiles, mobile metadata, README headers and current Linux examples. It leaves historical notes and rollback commands alone. The website and release workflow use the generated phase. Alpha sequence zero is Pre-alpha. Higher alpha sequences, beta, rc and unsuffixed versions map to Alpha, Beta, RC and Stable. The release workflow still requires a matching Git tag, and the website waits for public packages.

The release page repeats the list below **New in this version:** in the release notes and links to **Before you upgrade**. The workflow fails and publishes nothing without them or without a section **What changed in beta.1**, named after the part of the version behind the dash. For a stable version, name it after the whole version.

A manual packaging run tests artifacts without creating a release. After Linux CI passes on the release commit on `main`, pushing the matching version tag builds the Linux, macOS and Windows packages, verifies them and publishes a GitHub Release. Every release becomes Latest, including Pre-alpha, Alpha, Beta and RC builds, and its title is `GladTerm` followed by the tag. Every version tag needs a GitHub Release. If the workflow fails after a tag is pushed for a reason outside the code, rerun it until the release exists. A rerun builds the tagged commit again, so a fault in the code needs a decision by the maintainer about the tag or a new version.

After publication, the workflow updates [the Linux installer pins](packaging/linux.json) on `main` from the two verified archives. The Nix flake and [website script](scripts/install-web.sh) follow those pins. Leave them at the published version when preparing the next release. Website deployment waits for the pins and every download link on the homepage.

## Check and submit

Keep checks focused while developing. Before committing code, run the affected package’s tests and lint, then the relevant interaction tests.

For the daemon and CLI, run these checks from the root. The session tests use the release build, Xvfb and xauth.

```bash
cargo test --release --locked
cargo clippy --release --locked --all-targets -- -D warnings
tests/run.sh tests.test_daemon
```

For the desktop, follow the [GPUI test and Clippy instructions](native-ui/README.md#checks). For example, `native-ui/tests/run.sh native-ui/tests/grid.py` checks keyboard, mouse and clipboard behavior on a private display.

The [Linux workflow](.github/workflows/ci.yml) runs rustfmt, Clippy, Ruff, ShellCheck, translation and dependency checks, unit tests and isolated desktop tests. The end-to-end tests are listed in [tests/ci.txt](tests/ci.txt), one command per line after its usual seconds. To run a new test on every push, add a line there. [tests/ci.py](tests/ci.py) spreads them over four runners. A failed run keeps the pictures of its tests for three days.

Tests with the real Codex, Claude Code, OpenCode and ACP bridges are listed in [tests/ci-agents.txt](tests/ci-agents.txt) and run in a job of their own. [tests/agents/install.sh](tests/agents/install.sh) downloads the pinned versions to `target/agents`. A failure in that step comes from the download, not from GladTerm. The tests use temporary home directories and model servers inside the test, without an account, a secret or a network. To run one yourself on Linux x64, build GladTerm, run the script once and copy a line from the list. When you move a pin, change [package.json](tests/agents/package.json) with its lock file, or the version and checksum of OpenCode in the script. Claude Code is not open source. Each run downloads it from its publisher, so never upload these programs as an artifact or keep them in a shared cache.

The workflow **Agents trial** installs sixteen more agents from their official sources, starts each one in GladTerm without an account and lets those that accept it take a turn with a model on loopback. Start it by hand, for all or for the names that you enter, before you change their [rules](src/rules/), names or [options](native-ui/src/agents/options.rs). It checks nothing by itself: read the screens in its artifact **agent-screens**. The versions are pinned in [tests/agents/trial.py](tests/agents/trial.py), which is only for a disposable machine.

Some checks still need a person or a special machine:

- [macos.sh](native-ui/tests/macos.sh) and the other Mac tests run in the [macOS workflow](.github/workflows/macos.yml), and [appimage.py](native-ui/tests/appimage.py) runs with the [packages](.github/workflows/preview.yml).
- [remote_agents.py](native-ui/tests/remote_agents.py) runs only with Codex, as Claude Code calls its service before the menu that this test needs.
- [opencode_children.py](tests/opencode_children.py) was written for OpenCode 2.0.32 and fails with the pinned 2.6.7, where the parent finishes before its subagent asks for permission.
- [bash_resize.py](native-ui/tests/bash_resize.py) fails with the Bash 5.3.9 of Ubuntu 26.04, which sends extra backspaces after a resize.
- [work_day.py](native-ui/tests/work_day.py) compares files on disk through a day with Files, Editor and Git, and takes too much time and space for every push. [chat_sessions.py](native-ui/tests/chat_sessions.py) uses Chat of the real Claude Code or Codex in a random order that a seed repeats. [orca_speech.py](native-ui/tests/orca_speech.py) needs Orca. Run them by hand after larger changes to these parts.
- [chat_capture.py](native-ui/tests/chat_capture.py) records new prompt samples and checks nothing.
- Alacritty runs only in the unit tests of the service and once in the [Linux packages](tests/linux-preview.sh). For the other tests set `GLADTERM_ENGINE=alacritty`. A `terminal_engine` in the settings of a test takes precedence, and windows always send one. A build without `--features ghostty` has only Alacritty. The `--scale` and `--measure` modes measure time and memory, which vary too much on shared runners.
- Real accounts, cloud models, a real graphics card and a daily desktop session stay manual.

The [mobile workflow](.github/workflows/ios.yml) builds both phone apps and tests them in an emulator and a simulator, for pull requests that change them or pairing, and when you start it by hand.

The [website workflow](.github/workflows/site.yml) builds the site and runs its Chromium tests after a push that changes the site, the documentation or a README file.

Run `ruff check .` for Python changes. GitHub also fails on unused Rust dependencies (`cargo machete`) and on translations that no code uses (`python3 scripts/unused_texts.py`). Check feature-specific and build-script use before removing a dependency, and list a wrong report in the `Cargo.toml` of the package. After changing built-in palettes or their credits, run `python3 scripts/color_study.py` to refresh the [theme comparison](docs/color-study.html). With `--check` it only looks for stale data. Update the [inventory](NOTICE.md#updating-notices) after changing a lockfile. New assets need an origin, rights holder, applicable terms and redistribution review.

Write commits in English. Use three to six lines in the body to explain the change, checks and numerical results. In the pull request, tell reviewers how to try the change and mention any checks you could not run.

Contributions to GladTerm are licensed under the [Apache License 2.0](LICENSE).
