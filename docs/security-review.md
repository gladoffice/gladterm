# Guide for an outside security review

This page helps an independent reviewer to start quickly. It describes the current checkout: what GladTerm trusts, where data from others enters, how to test without touching a daily installation, and which tests exist. It is not an assessment. Report problems through the [private channel](../SECURITY.md#reporting-privately), never in a public issue.

## What to know first

- [How GladTerm works](architecture.md) explains the processes and the local protocol.
- The [security policy](../SECURITY.md#trust-boundaries) tells users what they can rely on. A gap between that text and the code is a finding.
- The [review log](reviews.md) lists earlier reviews, most by AI models. Do not rely on their conclusions.

GladTerm has no accounts, no telemetry and no crash reporter. Errors go to standard error of the process. The desktop contacts GitHub for the [update check](guide/README.md#update-notices), and every other connection starts with an action of the user.

## Trust boundaries

| Side | Trusted with | Must not be able to |
|---|---|---|
| Another user of the computer | Nothing | Reach the sockets, read journals, settings or temporary files, or replace them through a shared directory |
| Bytes that a terminal prints, local or over SSH | Drawing its own pane, and the clipboard if the preference allows it | Type into a shell, read the clipboard, open anything without a click, end the session or affect other panes |
| Files, archives and Git repositories that a person opens | Being shown. A Markdown preview also draws the local pictures that the document names, wherever they are. | Run a program, pass the content of other files on, use the network, or write outside the chosen target |
| Imported themes and icons | Colors and drawings | Everything else |
| A paired device or phone | What the invitation says: read only, or control | Get more access than the invitation, connect twice, or stay after **Stop sharing** |
| An SSH host with GladTerm | Its own sessions | Run something on the desktop's computer, choose local files to read, or crash the desktop |
| A recognized coding agent in a terminal | The levels the user allowed | Answer its own permission question, or raise its level by accident or through a simple prompt injection |
| GitHub releases for the update check | A version number and notes shown as plain text | Install or start anything |

A hostile program that runs as the same user is **not** a boundary. It can read the socket, imitate the desktop and change the settings. The [permissions of agents](cli.md#permissions-of-agents) say the same. Installed plugins, startup scripts and custom agents run with the rights of the user by design, although Lua hooks for Chat and docked views run with a small set of functions.

## Entry points

Paths in the third column are relative to the repository root.

| Input | From | Code |
|---|---|---|
| Control socket, JSON lines | Same user, forwarded SSH | `src/main.rs`, `src/session.rs`, `src/commands/` |
| Window sockets | Same user | `control/src/client.rs`, `native-ui/src/tabs/control.rs`, `native-ui/src/tabs/control/` |
| Permission decisions and questions | Agents | `control/src/permission.rs`, `control/src/commands/mod.rs`, `src/commands/ask.rs`, `native-ui/src/tabs/control/call.rs`, `native-ui/src/tabs/control/ask.rs` |
| Escape sequences and replies | Any printed text | `src/screen.rs`, `src/screen/protocol.rs`, `src/screen/graphics.rs`, `src/screen/reports.rs` |
| Paste and dropped text | Clipboard, other applications | `shared/input.rs`, `native-ui/src/grid.rs` |
| Links and `file:line` hints | Printed text | `native-ui/src/grid/hints.rs`, `native-ui/src/worker/links.rs` |
| Frames and events of a remote service | SSH host | `native-ui/src/wire.rs`, `native-ui/src/grid/pictures.rs`, `native-ui/src/tabs/remote.rs`, `native-ui/src/platform/ssh.rs` |
| Pairing | Network | `pair/src/lib.rs`, `src/bin/gladterm/share.rs`, `src/bin/gladterm/mobile.rs`, `mobile/core/src/lib.rs` |
| Text, Markdown, formulas and diagrams | Opened files | `native-ui/src/views/data.rs`, `native-ui/src/views/markdown/` |
| Pictures, PDF, office documents, video, archives | Opened files | `native-ui/src/views/image.rs`, `native-ui/src/views/image/heif.rs`, `native-ui/src/views/thumbnails.rs`, `native-ui/src/views/media.rs`, `native-ui/src/views/facts.rs`, `native-ui/src/platform/preview.rs`, `native-ui/src/platform/office.rs` |
| Playing videos and sounds | Opened files | `native-ui/src/video.rs`, `native-ui/src/sound/`, `native-ui/src/platform/video.rs`, `scripts/build_ffmpeg.py` |
| Listing, extracting and making archives | Opened files | `native-ui/src/views/archive.rs`, `native-ui/src/views/archive/`, `native-ui/src/platform/archive.rs`, `native-ui/src/platform/archive/`, `scripts/fetch_7zip.py` |
| Git repositories | Opened folders | `native-ui/src/views/data/git.rs`, `native-ui/src/views/data/git/` |
| Copy, move, rename, trash | File names, links | `native-ui/src/views/transfer.rs`, `native-ui/src/platform/files.rs` |
| Themes and icon packages | Downloaded files | `native-ui/src/theme/exchange/`, `native-ui/src/theme/file_icons.rs`, `native-ui/src/theme/library.rs` |
| Lua | Installed scripts | `shared/lua_script.rs`, `src/lua_command.rs`, `native-ui/src/lua.rs`, `native-ui/src/dock_plugin.rs`, `src/bin/gladterm/automation.rs` |
| Agent journals and hooks | Agents, tools | `shared/journal.rs`, `src/bin/gladterm-acp/`, `src/bin/gladterm-codex/`, `src/bin/gladterm-claude.rs`, `shared/opencode_config.rs`, `native-ui/src/feed.rs` |
| Commands to continue an agent | OSC 7577 with a token | `src/resume.rs`, `control/src/conversation.rs`, `native-ui/src/tabs/resume.rs` |
| Release information | GitHub | `native-ui/src/update.rs` |
| Installation | Downloads | `scripts/install-web.sh`, `scripts/install.sh`, `scripts/appimage-run.sh` |
| Pull requests | Anyone on GitHub | `.github/workflows/` |

## Run a private instance

Use a disposable account or virtual machine for hostile input. Build as described in [Contributing](../CONTRIBUTING.md#run-a-local-build), or use the programs of a published package. Then follow [Isolate a development build](guide/README.md#isolate-a-development-build), with every private directory in one place.

```bash
export HOME=$(mktemp -d)
export XDG_CONFIG_HOME=$HOME/config XDG_STATE_HOME=$HOME/state XDG_CACHE_HOME=$HOME/cache
export XDG_RUNTIME_DIR=$HOME/run
mkdir -m 700 "$XDG_RUNTIME_DIR"
./gladterm serve &
./gladterm open --detach -- cat -v
./gladterm list --details
```

With its own `XDG_RUNTIME_DIR` this service cannot meet the one of a daily installation. To open a window from this shell on Wayland, first set `WAYLAND_DISPLAY` to the absolute path of the compositor's socket. The scripts `tests/run.sh` and `native-ui/tests/run.sh` do the same for every test and add a private X11 display. For tests of the protocol, the [sample client](../ui/wire.py) sends any request.

## Tests that exist

Run a daemon test with `tests/run.sh tests.NAME` and a desktop test with `native-ui/tests/run.sh native-ui/tests/NAME.py`. The [desktop test guide](../native-ui/README.md#checks) lists the packages they need.

| Area | Tests |
|---|---|
| Sessions, control, replies, screen limits | `tests.test_daemon`, `tests.test_grid` |
| Window sockets and permissions | `tests.test_window`, `cli_permission.py`, unit tests in `control/` |
| Terminal protocols, clipboard, paste | `protocols.py`, `ime_paste.py`, `selection.py`, unit tests in `src/screen/` |
| Links | `terminal_locations.py`, `chat_links.py` |
| Pairing | `cargo test --locked --manifest-path pair/Cargo.toml`, [pairing tests](remote.md#pairing) |
| SSH | [SSH tests](remote.md#ssh), `remote_files.py`, unit tests in `native-ui/src/wire.rs` |
| Previews and archives | `file_previews.py`, `archives.py`, `markdown_preview.py`, `view_pictures.py`, `image_view.py` |
| Git | `git_source.py`, `builtin_views.py`, unit tests in `native-ui/src/views/data/` |
| File operations | `file_moves.py`, `file_edit.py` |
| Themes and icons | `cli_theme.py`, `cli_icons.py`, unit tests in `native-ui/src/theme/` |
| Plugins | `dock_plugin.py`, `cli_plugin.py`, `plugin_packages.py` |
| Updates and installation | `updates.py`, `tests/install-web.sh`, `tests/linux-packages.sh` |

[src/screen/fuzz.rs](../src/screen/fuzz.rs) feeds broken escape sequences to the terminal state with a fixed seed. No other parser is fuzzed. The pairing and SSH desktop tests run on every push to GitHub. [tests/ci.txt](../tests/ci.txt) lists all of them, and [tests/ci-agents.txt](../tests/ci-agents.txt) those with real agent programs.

## Where to look

These places carry the most risk or have the least independent attention.

1. **The parser and its replies.** `src/screen/fuzz.rs` only tries a small number of short random streams. Use a coverage-guided fuzzer on `src/screen/` with long OSC strings, pictures and synchronized updates. Every reply enters the input queue of a program. Check that no reply contains text that the output chose.
2. **Observer and controller.** Look for a request that changes a session without control, and for races between `claim`, `watch`, a disconnect and a paste review.
3. **Read-only pairing and the restricted SSH line.** Compare the requests that the bridge in `src/bin/gladterm/mobile.rs` lets through with everything the service accepts.
4. **A hostile SSH host.** Send the desktop malformed frames, pictures, transcripts and events. Check the memory a host can make it use.
5. **Git.** Compare the settings that Git can run programs from with the ones `native-ui/src/views/data/git.rs` turns off or refuses. Repeat this for each new Git version.
6. **Helpers for previews.** `native-ui/src/platform/preview.rs` limits time, memory, environment and formats of external programs. It does not use a system sandbox. Check whether the limits hold on macOS.
7. **Native parsers inside the desktop.** Pictures, SVG, fonts, Markdown, formulas and diagrams run in its process, so a crash there closes all windows. Sessions survive.
8. **Permission levels.** Check that each handler asks for everything its arguments can touch, also through `gladterm lua`, `gladterm cli` and MCP.
9. **Release workflows.** Check which jobs see signing secrets or can write, and whether files of a pull request can reach them through a cache or an artifact.
10. **Dependencies.** Run `cargo audit` for `Cargo.lock`, `control/`, `pair/`, `mobile/core/` and `native-ui/`, and `bun audit` in `site/`. The copies in `vendor/` do not appear in advisories, so compare them with their upstream projects.
