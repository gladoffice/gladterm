# Guide for an outside security review

This page helps an independent reviewer to start quickly. It describes the current checkout: what GladTerm trusts, where data from others enters, how to test without touching a daily installation, and which tests exist. It is not an assessment. Report problems through the [private channel](../SECURITY.md#reporting-privately), never in a public issue.

## What to know first

- [How GladTerm works](architecture.md) explains the processes and the local protocol.
- The [security policy](../SECURITY.md#trust-boundaries) tells users what they can rely on. A gap between that text and the code is a finding.
- The [review log](reviews.md) lists earlier reviews, most by AI models. Do not rely on their conclusions.

GladTerm has no accounts, no telemetry and no crash reporter. Errors go to standard error of the process. The desktop contacts GitHub for the [update check](guide/README.md#update-notices), and every other connection starts with an action of the user.

## Scope

The review for 1.0.0 covers what the [release checklist](../TODO.md#before-the-first-stable-release) names: control of sessions, remote and mobile access, automation, the clipboard, plugins, logs and permissions. Both programs of a normal installation belong to it, the service `gladtermd` and the desktop `gladterm-ui`, with the launcher `gladterm`, its helpers for agents and the phone apps. Linux comes first. macOS and Windows use the same code above `src/pty/`, `src/process/`, `control/src/platform/` and `native-ui/src/platform/`.

The following is outside: the agents and shells that run in a terminal, OpenSSH, Cloudflare, the system's own services, and the experiments in `research/` and `bench/`. Bundled programs such as 7-Zip and FFmpeg matter for how GladTerm starts and limits them.

## How the boundaries are built

- **One service per user.** `gladtermd` owns every PTY and listens only on a Unix socket in a folder that must be private. It never opens a network port. Whoever reaches the socket is the user. The operating system decides that, and there is no password.
- **One controller per session.** Each connection is a client. Control belongs to the connection and ends with it. Only a `claim` with the random `secret` of the claim before replaces a connection, so that a desktop view can take over from its own lost one. No reply or log contains the secret. Others can watch. After `watch`, the requests `input`, `scroll` and `resize` fail until the client asks for control. The commands of `gladterm`, the answers to permission questions and `close` do not depend on control.
- **Remote access uses the same socket or a smaller protocol.** A desktop reaches another computer through OpenSSH, which forwards the whole socket. A phone or paired desktop gets the few requests of `src/bin/gladterm/mobile.rs`, which never passes a request on as it came. A foreground helper listens for a pairing and ends with the panel.
- **Permissions of agents are judged in one place.** `authorize` in `src/commands.rs` finds the caller by its processes. Only a caller outside the process tree of every terminal is placed by the session variable it sends. For older commands such as `gladterm open`, the launcher asks first, in `src/bin/gladterm/commands.rs`. The service checks that the command of a question exists and raises the level to what that command needs at least. The desktop shows the question. Only a process with the name of the desktop can answer. This stops mistakes, not a [program of the same user](#accepted-limits) that goes around it.
- **Output is data.** The service parses it and sends finished cells to the windows. A reply to the program goes into its input queue, which has a limit. Copying, links and notifications are requests that the desktop checks again.

## Trust boundaries

| Side | Trusted with | Must not be able to |
|---|---|---|
| Another user of the computer | Nothing | Reach the sockets, except for [SSH on Windows](#accepted-limits), read journals, settings or temporary files, or replace them through a shared directory |
| Bytes that a terminal prints, local or over SSH | Drawing its own pane, and the clipboard if the preference allows it | Type into a shell, read the clipboard, open anything without a click, end the session or affect other panes |
| Files, archives and Git repositories that a person opens | Being shown. A Markdown preview also draws the local pictures that the document names, wherever they are. | Run a program, pass the content of other files on, or write outside the chosen target |
| Imported themes and icons | Colors and drawings | Everything else |
| A paired device or phone | What the invitation says: read only, or control | Get more access than the invitation, connect twice, or stay after **Stop sharing** |
| An SSH host with GladTerm | Its own sessions | Run something on the desktop's computer, choose local files to read, or crash the desktop |
| A recognized coding agent in a terminal | The levels the user allowed for the `gladterm` command | Answer its own permission question with that command, or get a question shown for a command that does not exist or with a level below what the command needs |
| GitHub releases for the update check | A version number and notes shown as plain text | Install or start anything |

A hostile program that runs as the same user is **not** a boundary, and neither is an agent that was told to go around the levels. [Accepted limits](#accepted-limits) lists the ways. Installed plugins, startup scripts and custom agents run with the rights of the user by design, although Lua hooks for Chat and docked views run with a small set of functions.

## Promises to test

Each line is a promise of the user documentation, with the code that keeps it. Python tests without a folder are in `native-ui/tests/`.

| Promise | Kept by | Checked by |
|---|---|---|
| The service refuses a folder that others can enter | `serve` in `src/main.rs`, `is_private` in `control/src/platform/` | `tests.test_hostile` |
| Only one client has control, and nobody takes it from another. `gladterm terminal send`, `key` and `run` also type beside a window on this computer. Beside a client on another device they need `--shared`. | `claim`, `control`, `owns_control` and `controlled_elsewhere` in `src/session.rs`, `admit` and `write` in `src/commands/terminal.rs` | `tests.test_daemon`, `tests.test_hostile` |
| A review of the screen counts only for that screen and program | `input` in `src/session.rs` | `tests.test_daemon` |
| A read-only device reads. A device in control sends one reviewed line or a named key. | `src/bin/gladterm/mobile.rs` | `tests.test_hostile`, `mobile/tests/connection.py` |
| An invitation holds for two minutes, sleep of the computer included, serves the first device with the key and ends with **Stop sharing** | `src/bin/gladterm/share.rs`, `src/bin/gladterm/alarm.rs`, `pair/src/lib.rs` | `tests.test_hostile`, `pair/tests/share.rs`, `pair.py`, unit tests in `src/bin/gladterm/` |
| The commands connect to the default folder only if it is private | `check_own_folder` in `control/src/client.rs` | `tests.test_hostile` |
| A recognized agent that uses the `gladterm` command needs an answer of the user for another terminal and cannot give it with that command. Requests that a program writes to the socket itself have no levels. | `authorize` in `src/commands.rs`, `src/commands/ask.rs`, `src/bin/gladterm/commands.rs`, `control/src/permission.rs` | `tests.test_hostile`, `cli_permission.py` |
| A question can be allowed only after its end was visible at the current size of the window. It shows invisible characters and long blanks as escapes, and the number of the terminal before its name. | `native-ui/src/tabs/control/ask.rs`, `control/src/readable.rs` | `cli_permission.py`, unit tests in `control/` |
| No command of `gladterm` types into a terminal whose agent is known to wait for an approval. A report of the program does not hide a question that a screen rule sees. Agents without rules, events or reports have no such guard, and `input` on the socket has none either. | `unasked` in `src/commands/terminal.rs`, `src/activity.rs`, `permit_older` in `native-ui/src/tabs/control/call.rs` | `cli_agent.py`, `tests.test_agents`, unit tests in `control/` |
| MCP reads no text or titles, and changes only the layout of the chosen window | `src/bin/gladterm/mcp.rs` | `automation.py` |
| No program reads the clipboard. Only the focused pane replaces it, if the setting allows it. | `copy_request` in `src/screen/protocol.rs`, `accept_copy` in `native-ui/src/grid/selection.rs` | `tests.test_hostile`, `tests.test_daemon`, `primary.py` |
| Output cannot press a key or read a file through a picture | `src/screen/protocol.rs`, `src/screen/graphics.rs` | `tests.test_hostile`, `src/screen/fuzz.rs` |
| Links open only after a click. The browser gets only web addresses without a user name or password. | `native-ui/src/grid/hints.rs`, `native-ui/src/views/markdown.rs` | `terminal_locations.py`, `chat_links.py`, `markdown_preview.py`, unit tests in `native-ui/src/grid/hints.rs` |
| Only a report with the token of its own terminal can offer a command to resume. It runs without a click only for a known agent, by its plain name or the path with which the session started, with arguments from that start and a short list of options for the conversation and the model. | `src/resume.rs`, `continues` in `native-ui/src/tabs/resume.rs` | `tests.test_hostile`, `resume_agents.py` |
| Journals of Chat and the search index are private to the user | `Events` in `src/session.rs`, `native-ui/src/history/index.rs` | `tests.test_hostile`, unit tests in `native-ui/src/history/` |
| Installing or updating a plugin writes only what the user reviewed | `native-ui/src/packages/` | `plugin_packages.py` |
| Only a press of the user runs the command of a plugin, and input to an existing terminal asks each time. The one exception is a draft for the empty message box of the same Chat, if the box can show all of it without scrolling. A longer one needs an answer to a question that showed its end. GladTerm sends neither. | `draft_here` in `native-ui/src/tabs/control/call/plugin.rs`, `shows_whole` in `native-ui/src/editor.rs`, `put_draft` in `native-ui/src/tabs/control/agent/view.rs` | `plugin_parts.py`, unit tests in `native-ui/src/editor.rs` |
| An archive writes only inside its target | `native-ui/src/platform/archive/staging.rs` | `archives.py` |
| The update check installs and starts nothing | `native-ui/src/update.rs` | `updates.py` |

## Accepted limits

These are known and documented. A report about one of them is useful if it shows more harm than this list.

- **Programs of the same user, agents included.** The levels cover an agent that uses the `gladterm` command as it is offered. They are no wall against one that was told to go around them, and none of these ways needs more than normal rights of the user:
  - Requests on the socket such as `input`, `poll`, `capture`, `transcript`, `spawn`, `close` and `chat_events` check no level.
  - A process that leaves its terminal and drops the session variable counts as the user.
  - A program whose file name starts with `gladterm-ui` counts as a window. It can show and answer questions.
  - For older commands such as `gladterm open`, only the launcher asks.
  - The settings, the rules for the levels, the folders of plugins and the journals are files of the user. An edited plugin stays enabled, so that its developer can work on it.
- **SSH on Windows.** The preview for Windows forwards a remote service to a random port of the local computer. Another user who is signed in to the same computer can find that port and use the remote service as you while the connection is open. The [Windows guide](windows.md#desktop) advises against remote hosts on such a computer.
- **Ending a session.** The `close` request of the service works while another client has control, so that a person can always clean up. A paired device has no such request.
- **SSH.** A forwarded socket gives the whole service, not a part of it.
- **Pairing.** The first device with the invitation gets in. A picture of the QR code is enough. The code is the only proof of identity, so somebody who has it and is on the network path can also sit between both devices. With a tunnel, Cloudflare sees addresses and times, but no content. The service is reachable for attempts, so others can disturb a pairing.
- **Clipboard.** Programs in the focused pane may replace it by default. Remote programs can too.
- **Replies.** Terminal protocols ask for some echoes. An identifier in OSC 99 comes back, limited to 128 letters, digits and `_-+.`, and so do the numbers of pictures. None of them contains a line break.
- **Logs.** The journals of Chat contain prompts and replies as plain text while the session exists.
- **Lua.** Hooks have limits for memory and instructions. A single call of a built-in function cannot be interrupted.
- **Archives.** The unpacked size has no limit. An archive can fill the disk.
- **Previews.** Helpers run with limits for time and memory, without a sandbox of the system. Parsers for pictures, fonts and Markdown run inside the desktop.
- **Packages.** The Windows programs are not signed yet.

## Entry points

Paths in the third column are relative to the repository root.

| Input | From | Code |
|---|---|---|
| Control socket, JSON lines | Same user, forwarded SSH | `src/main.rs`, `src/session.rs`, `src/commands/` |
| Window sockets | Same user | `control/src/client.rs`, `native-ui/src/tabs/control.rs`, `native-ui/src/tabs/control/` |
| Permission decisions and questions | Agents | `control/src/permission.rs`, `control/src/readable.rs`, `control/src/commands/mod.rs`, `src/commands/ask.rs`, `src/bin/gladterm/commands.rs`, `native-ui/src/tabs/control/call.rs`, `native-ui/src/tabs/control/ask.rs` |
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

Use a disposable account or virtual machine for hostile input. Build as described in [Contributing](../CONTRIBUTING.md#run-a-local-build) with `cargo build --release --locked` and `./native-ui/build.sh`, or use the programs of a published package. The tests of the service need only the first of the two. Then follow [Isolate a development build](guide/README.md#isolate-a-development-build), with every private directory in one place.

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
| Hostile clients, devices, agents and output against a private service | `tests.test_hostile` |
| Sessions, control, replies, screen limits | `tests.test_daemon`, `tests.test_grid` |
| Status of agents and the guard before input | `tests.test_agents`, `cli_agent.py` |
| Window sockets and permissions | `tests.test_window`, `cli_permission.py`, unit tests in `control/` |
| Terminal protocols, clipboard, paste | `protocols.py`, `ime_paste.py`, `selection.py`, unit tests in `src/screen/` |
| Links | `terminal_locations.py`, `chat_links.py` |
| Pairing | `cargo test --locked --manifest-path pair/Cargo.toml`, [pairing tests](remote.md#pairing) |
| SSH | [SSH tests](remote.md#ssh), `remote_files.py`, unit tests in `native-ui/src/wire.rs` |
| Previews and archives | `file_previews.py`, `archives.py`, `markdown_preview.py`, `view_pictures.py`, `image_view.py` |
| Git | `git_source.py`, `builtin_views.py`, unit tests in `native-ui/src/views/data/` |
| File operations | `file_moves.py`, `file_edit.py` |
| Themes and icons | `cli_theme.py`, `cli_icons.py`, unit tests in `native-ui/src/theme/` |
| Plugins | `dock_plugin.py`, `cli_plugin.py`, `plugin_packages.py`, `plugin_parts.py` |
| Updates and installation | `updates.py`, `tests/install-web.sh`, `tests/linux-packages.sh` |

[src/screen/fuzz.rs](../src/screen/fuzz.rs) feeds broken escape sequences to the terminal state with a fixed seed. No other parser is fuzzed. The pairing and SSH desktop tests run on every push to GitHub. [tests/ci.txt](../tests/ci.txt) lists all of them, and [tests/ci-agents.txt](../tests/ci-agents.txt) those with real agent programs.

## Where to look

These places carry the most risk or have the least independent attention.

1. **The parser and its replies.** `src/screen/fuzz.rs` only tries a small number of short random streams. Use a coverage-guided fuzzer on `src/screen/` with long OSC strings, pictures and synchronized updates. Every reply enters the input queue of a program. Check that no reply contains text that the output chose, except for the [identifiers](#accepted-limits) of the protocols.
2. **Observer and controller.** Look for a request that changes a session without control, and for races between `claim`, `watch`, a disconnect and a paste review.
3. **Read-only pairing and the restricted SSH line.** Compare the requests that the bridge in `src/bin/gladterm/mobile.rs` lets through with everything the service accepts.
4. **A hostile SSH host.** Send the desktop malformed frames, pictures, transcripts and events. Check the memory a host can make it use.
5. **Git.** Compare the settings that Git can run programs from with the ones `native-ui/src/views/data/git.rs` turns off or refuses. Repeat this for each new Git version.
6. **Helpers for previews.** `native-ui/src/platform/preview.rs` limits time, memory, environment and formats of external programs. It does not use a system sandbox. Check whether the limits hold on macOS.
7. **Native parsers inside the desktop.** Pictures, SVG, fonts, Markdown, formulas and diagrams run in its process, so a crash there closes all windows. Sessions survive.
8. **Permission levels.** Check that each handler asks for everything its arguments can touch, also through `gladterm lua`, `gladterm cli` and MCP.
9. **Release workflows.** Check which jobs see signing secrets or can write, and whether files of a pull request can reach them through a cache or an artifact.
10. **Dependencies.** Run `cargo audit` for `Cargo.lock`, `control/`, `pair/`, `mobile/core/` and `native-ui/`, and `bun audit` in `site/`. The copies in `vendor/` do not appear in advisories, so compare them with their upstream projects.
