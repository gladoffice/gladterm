# Code review log

Each entry records which commit a review read, what it covered, which model read it and what it left out. Entries name commits instead of line numbers because lines move with every change.

## Find code written since the last review

Take the commit from the newest full review below.

```sh
# Files changed since that review, most changed first
git diff --numstat 02d5c68 -- '*.rs' '*.py' '*.sh' | sort -rn | head -40

# The new lines in one file
git diff 02d5c68 -- native-ui/src/chat.rs
```

`git blame` shows the commit behind each line. A line from an unreviewed commit has not been reviewed.

## Add an entry

- Commit the reviewed code first so that the entry can name it. Copy the commit from `git log`.
- List what was only sampled or not read. An unread file is more useful to the next reviewer than a general claim of full coverage.
- Count findings by severity: **P0** loses data, sends unintended input or breaks a security boundary. **P1** crashes, hangs or gives a wrong result. **P2** is minor.
- Say whether findings were reproduced or only read from the code, and what happened to them.
- Keep session text, credentials and private paths out of this file.

## Reviews

### 2026-12-23 · Everything for alpha.1 before the new CLI

| | |
|---|---|
| Code read | Changes from `76b17cd` to `01102a4d`. For the Files icon, list and detail views, changes from `8346e056` to `f74e4bce`. |
| Models | Claude Opus 5.6 at medium effort: seven reviewers, one for each area below. Claude Opus 5.6 coordinated. |
| Read in full | See the list below. |
| Not reviewed | Translation quality, artwork, lock files, upstream crates and usvg. The new CLI and the macOS desktop, which were not finished. |
| Findings | No P0, 12 P1 and 52 P2. Reproduced: the crash by the keyboard sequence, the pile-up of combining marks and long titles, the crash by a theme file, three other theme faults and the failed installation from source. All others come from reading the code. |
| Outcome | All P1 and most P2 findings were fixed. Clippy passed for the desktop and the service. Unit tests of the terminal screen, agents, rules, resume and themes passed. The desktop tests had not run when this entry was written. |

Areas and what was read in full:

- **Service:** agent status and rules, activity, resume, sessions, startup, processes and the Codex launcher. The terminal screen was read as a diff.
- **Chat:** resume, saved layout, transcripts, history and agent events. `chat.rs`, `chat_view.rs` and the worker were read as a diff.
- **Search and Sessions:** the search window, Find and the project panel. The palette, the panel, Sessions and the launcher were read as a diff.
- **Pictures:** the picture editor and document handling.
- **Themes, settings and updates:** themes, all import and export formats, file icons, fonts and the update check. Preferences and Settings were read as a diff.
- **Windows, scripts and workflows:** window and dialog handling, installation and packaging scripts, workflows. The remaining desktop code was read as a diff.
- **Files views:** all new files of the icon, list and detail views, previews and file operations.

An eighth reviewer then read the remaining changed files, all changed desktop tests and the fixes from `01102a4d` to `35080d82`. It found one P2, a test that could write to the real home directory, and no fault in the fixes. Chinese documentation and translations remain unread.

The P1 findings:

- A short sequence for the keyboard mode, repeated 4,097 times, ended a terminal session. The fault is older than `76b17cd`.
- A combining mark with a large repeat count could exhaust the memory of the service. Also older than `76b17cd`.
- One damaged row in a transcript stopped Chat for a Claude Code started directly.
- A control character in a task summary stopped Chat.
- Changing the query during a jump could end the desktop process.
- Closing a pane after its title was clicked in Find could do the same.
- A theme file with deeply nested brackets ended the desktop process.
- A failed load of the picture editor dropped unsaved hex edits.
- Installation from a source checkout failed because two licenses had the same file name.
- With a filter in Files, **Select all** and **Delete** also took hidden files inside matching folders.
- Files on an unresponsive server blocked more background threads with every redraw. A second fault let a sort by file facts wait forever.

Known and not fixed:

- An import of a very large theme package runs on the UI thread and can pause the window.
- Printed combining marks have no limit per cell. Filling the memory takes gigabytes of output.
- Saved messages of several megabytes are laid out as one item.
- Two separate GladTerm processes that check at the same instant could both continue one conversation.
- A prompt with several lines is shown as one line in Chat for a Claude Code started directly.
- Picture text with characters that no installed font has can take seconds to lay out.

### 2026-12-22 · Tools menu, screenshots, pane menus and Markdown preview

| | |
|---|---|
| Code read | Changes from `3fba18d` to `76b17cd`, only the features named above |
| Models | Two Claude Opus 5.6 reviewers at medium effort, one for Markdown and one for the rest |
| Read in full | `views/markdown*`, `capture.rs`, `grid/capture.rs`, `views/{capture,dropdown,outline}.rs`, `platform/{portal,screencast,stitch,files}.rs`, `tabs/{tools,notice,scroll_shot}.rs`, `button.rs`, `context_menu.rs` |
| Read as a diff | The callers of this code in `tabs/` and `views/` |
| Not reviewed | The diagram and formula crates, the stitching unit tests and the new desktop tests |
| Findings | 6 P1 and about 13 P2, all from reading the code. A few words of Markdown, such as `www.` alone, ended the desktop process. A screen share could outlive the window that started it. |
| Outcome | Findings were fixed in the same commits, except that quitting during an export can leave a hidden partial file. The parser faults were reproduced before and after the fix. Early release of a screen share by its window, cancellation of parsing and cache pruning were only read. Not tested with real GNOME portals. |

### 2026-12-22 · Everything since the previous review

| | |
|---|---|
| Code read | Changes from `3fba18d` to `76b17cd`, compared with `02d5c68` |
| Models | Claude Opus 5.6 at medium effort: ten reviewers with separate file lists, then two who reviewed the fixes. Claude Opus 5.6 coordinated. |
| Read in full | The daemon, CLI, adapters, desktop, pairing, tests, benchmarks, website code, scripts, workflows and mobile app sources, including the older code around each change. Research experiments, examples and the plugin API, which the previous review had skipped. |
| Read as a diff | GladTerm's changes to the vendored GPUI crates. Mobile build files and translated strings. |
| Not reviewed | Upstream GPUI code, translation quality, lock files and artwork. Theme and website text tables were checked by script. |
| Findings | 4 P0, 16 P1, about 75 P2. The Bash and `settings.json` P0s were reproduced. Most others came from reading the code. The review of the fixes found 11 more minor problems, four of them introduced by the fixes. |
| Outcome | All P0 and P1 findings and most P2 findings were fixed in the same commits. Unit tests, daemon tests and the Linux X11 desktop tests passed afterwards, except `bash_resize.py`, which also fails on `3fba18d` because the system Bash 5.3.9 sends extra backspaces after a resize. SSH, Wayland input method, macOS and Windows tests were not run. |

The P0 findings:

- Changing the terminal folder from Files could run a Bash command still waiting at a continuation prompt.
- Confirming **Discard** could drop unsaved edits from a different document.
- Saving Settings could overwrite a `settings.json` that had changed or become unreadable.
- Automation could move the keyboard from an open dialog to the terminal.

### 2026-12-17 · First full review

| | |
|---|---|
| Code read | `02d5c68` |
| Models | Claude Opus 5.5, with a second pass by Claude Opus at high effort on concurrency, file safety and session state. Claude Fable checked two questions. |
| Read in full | Nearly all daemon, desktop, adapter, mobile and GTK client source. |
| Not reviewed | Most research experiments, `native-ui/examples`, the plugin API and upstream GPUI code. Benchmarks and the bodies of many desktop tests were only sampled. |
| Outcome | Three release blockers and most other findings were fixed the same day. |
