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

### 2026-12-22 · Tools menu, screenshots, pane menus and Markdown preview

| | |
|---|---|
| Code read | Working tree on top of `3fba18d`, only the features named above |
| Models | Two Claude Opus 5.6 reviewers at medium effort, one for Markdown and one for the rest |
| Read in full | `views/markdown*`, `capture.rs`, `grid/capture.rs`, `views/{capture,dropdown,outline}.rs`, `platform/{portal,screencast,stitch,files}.rs`, `tabs/{tools,notice,scroll_shot}.rs`, `button.rs`, `context_menu.rs` |
| Read as a diff | The callers of this code in `tabs/` and `views/` |
| Not reviewed | The diagram and formula crates, the stitching unit tests and the new desktop tests |
| Findings | 6 P1 and about 13 P2, all from reading the code. A few words of Markdown, such as `www.` alone, ended the desktop process. A screen share could outlive the window that started it. |
| Outcome | Findings were fixed in the working tree on the same day, except that quitting during an export can leave a hidden partial file. The parser faults were reproduced before and after the fix. Early release of a screen share by its window, cancellation of parsing and cache pruning were only read. Not tested with real GNOME portals. |

### 2026-12-22 · Everything since the previous review

| | |
|---|---|
| Code read | Working tree on top of `3fba18d`, compared with `02d5c68` |
| Models | Claude Opus 5.6 at medium effort: ten reviewers with separate file lists, then two who reviewed the fixes. Claude Opus 5.6 coordinated. |
| Read in full | The daemon, CLI, adapters, desktop, pairing, tests, benchmarks, website code, scripts, workflows and mobile app sources, including the older code around each change. Research experiments, examples and the plugin API, which the previous review had skipped. |
| Read as a diff | GladTerm's changes to the vendored GPUI crates. Mobile build files and translated strings. |
| Not reviewed | Upstream GPUI code, translation quality, lock files and artwork. Theme and website text tables were checked by script. |
| Findings | 4 P0, 16 P1, about 75 P2. The Bash and `settings.json` P0s were reproduced. Most others came from reading the code. The review of the fixes found 11 more minor problems, four of them introduced by the fixes. |
| Outcome | All P0 and P1 findings and most P2 findings were fixed in the working tree on the same day. Unit tests, daemon tests and the Linux X11 desktop tests passed afterwards, except `bash_resize.py`, which also fails on `3fba18d` because the system Bash 5.3.9 sends extra backspaces after a resize. SSH, Wayland input method, macOS and Windows tests were not run. |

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
