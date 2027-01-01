# How GladTerm works

This page describes the current checkout. The [phase one study](architecture-study.md) and the [project scope](conclusions.md) keep the original experiments and measurements. Use the [source and test map](../CONTRIBUTING.md#find-the-code-and-a-test) to find the code for a change.

## Processes

```text
Shell or TUI ⇄ PTY ⇄ gladtermd ⇄ Unix socket ⇄ gladterm-ui (tabs, panes, Chat)
                                             ⇄ gladterm (CLI, phone and sharing bridges)
```

- **`gladtermd`** owns every PTY, its parser, scrollback and exit status. Sessions keep running when a window closes or crashes. The code is in [src/main.rs](../src/main.rs), [src/session.rs](../src/session.rs) and [src/screen.rs](../src/screen.rs).
- **`gladterm-ui`** is the GPUI desktop in [native-ui/src](../native-ui/src). It keeps layout, drafts, selection and preferences. It has its own Cargo project.
- **`gladterm`** starts the service, opens and lists sessions, and sends [desktop commands](automation.md). The code is in [src/bin/gladterm.rs](../src/bin/gladterm.rs).
- **Launch helpers** such as `gladterm-claude`, `gladterm-codex` and `gladterm-acp` start an agent inside a session and record its events for [Chat](agents.md).

Replacing the installed files does not update a running service or window. A new desktop can therefore talk to an older service. When a request is missing there, the desktop reports it and leaves the session alone.

## Rules the code relies on

1. One task per session reads the PTY and feeds one parser, in order. Clients can skip frames. The parser never does.
2. Parsing and replies to terminal queries continue without a window.
3. Many connections can watch a session. One controls it. Input, resizing and scrolling need control.
4. A session number is only valid together with the service instance that issued it.
5. The grid owns the cursor, selection and mouse coordinates. Chat has a separate layout built from events, never from screen text.
6. The original program decides about sign-in, approvals and submission. After a lost reply, GladTerm never repeats a write.
7. The status of an agent in Sessions comes from its events, then its own OSC 7501 report, then [screen rules](agents.md#status-of-agents-without-events), or it is unknown. It serves display and notifications, and keeps commands from typing into a terminal whose agent waits for an approval. For that guard a question that a screen rule sees counts even if the report of the program says otherwise. Chat decides about sending from its own events. Only for Antigravity, whose transcript has no state, it also reads the OSC 7501 report, and the empty prompt on the screen must agree.
8. The host that runs a session resolves its paths and programs, also over [SSH](remote.md).

## A key press and its frame

1. The desktop sends `input` on the controlling connection. The service queues the bytes in the same first-in, first-out queue as terminal replies.
2. The program writes output. The session task parses it and raises the sequence number.
3. The desktop's pending `poll` returns the changed rows. Hidden tabs stop polling, and the service then drops their delta base.

## Status from the screen

An `overview` request identifies the foreground program of each session. The service does this only when somebody asks: each window every two seconds while Sessions or the list of notifications is visible and otherwise every five seconds, and for `gladterm list --details`, `wait` or a phone. For an agent without events, the service copies the live screen if it changed since the last look and at least one second passed. A separate thread then [matches the rules](../src/agents.rs). No timer runs and nothing is added to the path of PTY output apart from storing the window title. The rules of an agent are compiled when a session first runs it and freed after the last one ends.

## Local protocol

In the [sample client](../ui/wire.py), `Connection(path).call("poll", id=1, after=0, wait=0)` returns a full viewport. Each connection handles one request and response at a time in order, using newline-delimited UTF-8 JSON. A request can be at most 1 MiB including the newline. A last line without its newline is no request. Failures return `error`. For ordinary input, `ok` means the service queued the input. The application may still be waiting to read it.

The `spawn` command requires an `argv` array, `cols` and `rows`. It returns `id` and `pid`. Other commands include `list`, `close`, `resize`, `scroll` and `input`. See [the request enum and handler](../src/main.rs) for the full internal protocol and [the CLI](cli.md) for user-facing automation. For `scroll`, a positive `delta` moves into scrollback. For `input`, `data` is a byte array and `expected` is an optional screen sequence number. The service refuses a bracketed paste with line breaks unless the program has bracketed paste on. Use two connections for concurrent input and long polling from one client. The service disconnects a client that reads nothing for five seconds while a reply is waiting.

For `poll`, set `after` to the previous `seq` and specify `wait` in milliseconds, capped at 1000. An unchanged screen returns only `seq`. Each run is an array containing, in order, the starting column, text, foreground and background colors in `#rrggbb` format, style bits and the number of columns occupied. Style bits are 1 for bold, 2 for italic, 4 for underline and 8 for strikethrough. The `cursor` field holds a zero-based column and row or `null`. The `wraps` field lists the zero-based indices of rows that continue onto the next line. The `modes` field exports only the subset the current client handles. The `history` field stops growing at its limit. From then on, the optional `evicted` field counts the oldest rows dropped to make room, so `evicted + history - offset` keeps numbering the same top row while output continues. Clearing scrollback does not change `evicted`.

A `files` request hands its connection to a helper, `gladterm --internal-files`, which [lists folders, searches them, reads files up to 8 MiB and saves texts up to 4 MiB](../control/src/files.rs) for [Files on the host](guide/remote.md#look-at-files-on-the-host). Wait for its `ok` before sending more. The service itself never touches these files, so a disk that hangs stops only the helper. The helper opens one folder and follows no link below it. It also [answers questions about Git](../src/bin/gladterm/host_git.rs): the status, the history, and the patch of a file or a commit. A request names the question and never an argument. The commands and their protection are [the same as on the desktop](../control/src/git.rs), and the desktop parses the output. Git starts in the open folder by its descriptor, shows nothing above it, and has five seconds and 256 KiB for an answer. The helper has a process group of its own, so that Git ends with it. It ends with the connection, after a minute of silence or within a second of the service, also if that is killed. At most 16 run at once. A worker thread starts them, because the disk with the program can hang too. The helper names the device and inode of its folder, so that the next one for the same view notices another folder at that path. A search is the [same walk and matching](../control/src/search.rs) as in the local search, behind the `search` feature of the control library. It walks by path, but opens each file below the pinned folder without following a link. It runs once in a connection, at low priority, and the window asks for its matches in pages no larger than about a part of a file. The window opens a connection for each action, so none runs while a view is only visible. A text of the host never enters Editor. The view shows it in the same widget. If it cannot be saved, the widget is read-only, and `Draft::changed` is the one place that takes every edit back.

Only `write` can change a file. Git only reads. It names the version that the window has read, by device, inode and SHA-256, and the text follows in parts. The helper keeps the parts in memory until all are there. Then it stages a file beside the old one and compares the contents again, with the [rules that Editor uses](../control/src/save.rs). Right before the rename it opens the displayed path once more: root and folder must be the same, and nothing about the file may have changed. It does not end in the middle of that. So a connection that ends earlier changes nothing. One that ends after the last part leaves the result unknown to the window, which then reads the file and compares. The helper keeps the file locked until it has saved or ended, and such a read is refused as long, so that it never reports the old text too early. It sends a text only when the user saves.

Two read paths serve different consumers. `transcript` returns logical text and wrap offsets for search and selection. For [scrollback screenshots](guide/terminal.md#save-a-screenshot), `capture` takes `instance`, `id`, `seq` and a physical row index `start` counted from the oldest retained row. The service returns up to 128 styled rows, including palette slots and visible image data. Advance by the returned row count until reaching the original viewport’s `history + rows`. If the revision changes, discard the partial export. Neither request moves the controller’s viewport.

The final screen remains readable after exit. The sequence number changes with output batches, scrolling, resizing, exit and accepted nonempty user input. It cannot identify application events. [The engine report](vt.md) describes the optional row delta protocol.

## Where to read next

[Agent sessions and Chat](agents.md) · [Remote access](remote.md) · [Extensions](extensions/README.md) · [Terminal engines](vt.md) · [Desktop client](client.md)
