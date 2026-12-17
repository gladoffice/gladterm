# Terminal and keyboard

[Guide](README.md) · [All desktop actions](../actions.md) · [Tabs and panes](workspace.md)

The prompt icon selects **Terminal**, the book selects **Reader** and a speech bubble identifies **Chat** when available. Press **F6** to switch modes. The **Terminal** view is the original character grid. Use it for shells, full-screen programs and prompts that require confirmation. **Reader** and **Chat** reflow content independently. Folding a card or clicking an inline button leaves the running program's grid alone.

## Find a command

Click the GladTerm logo at top left for the application menu. Choose **Command palette**, **Connect to host** or **Settings**. Finish an active confirmation, rename or text composition first. Save or discard pending settings and host edits before switching. Use the arrow keys and **Enter**, or **Esc** to dismiss. Drag the empty part of the title bar to move the window. Double-click that area to toggle maximization. The buttons at the right minimize, maximize or restore, and close the window. Choose **Toggle fullscreen** from the command palette for full screen.

Click **+** to start a shell or hover over it to [launch a tab or split](workspace.md#launch-a-tab-or-split). Click the magnifying glass for **Search**. Hover over the adjacent sidebar button to [choose a view and dock location](workspace.md#docks-and-project-tools). Panels float over the dimmed panes and handle keyboard and mouse input while the programs keep running. Click **×** in a panel’s upper-right corner to dismiss it.

- **Ctrl+Shift+X** opens the command palette. Search by title, action ID or displayed shortcut. Try `pane.balance` in a split tab, select the row and press **Enter**.
- **Ctrl+Alt+K** opens the [shortcut editor](configuration.md#keyboard-shortcuts).
- **Ctrl+Alt+H** opens Help. This guide lists Linux defaults. A desktop environment can intercept a shortcut before GladTerm sees it.

## Select, copy and paste

Drag from one edge of a character to the other to select just that character. Selection snaps to the nearest cell boundary and keeps wide characters intact. Double-click a word or triple-click a visible logical line, including soft wraps. Click once to clear. Scrolling, resizing or changes to the selected rows can clear the selection. Hold **Shift** to select or right-click when a terminal application has captured the mouse.

| In the terminal grid | Action |
|---|---|
| Ctrl+Shift+C or Ctrl+Insert | Copy selection. Plain Ctrl+C goes to the program. |
| Ctrl+Shift+V | Paste the clipboard |
| Shift+Insert or middle-click | Paste the Linux primary selection. A program using the mouse may receive the click itself. |
| Right-click | Open the clipboard menu |
| Ctrl+= or Ctrl++ / Ctrl+- / Ctrl+0 | Enlarge, shrink or reset the grid font in this pane |

Releasing a drag also writes the selection to Linux PRIMARY. Other applications can read it. Both paste paths reject control characters. Newlines and tabs require the program to enable bracketed paste. If blocked, remove any trailing newline or paste one line at a time. GladTerm adds no Enter. An interactive program can still act on a single character.

## Scroll and find

Bind `scroll.line_up` and `scroll.line_down` in Keyboard shortcuts to move one row at a time. On the normal screen, use the wheel, **Shift+PageUp** or **Shift+PageDown**. **Shift+Home** jumps to the oldest retained row and **Shift+End** returns to live output. Typing also returns to live output. Full-screen alternate-screen programs receive the scrolling keys themselves.

Left-click the magnifying glass to open **Search**. Use **Tab** or **Ctrl+Tab** to switch between **Search tabs** and **Search in terminal**. **Ctrl+Shift+G** opens tab search directly.

1. Press **Ctrl+Shift+F** in Terminal for **Search in terminal**. [Choose terminals](quick-select.md#choose-terminals) with **Alt+1** for the current pane, **Alt+2** for all panes in this window or **Alt+3** for selected panes.
2. Start with a literal, case-sensitive query. Toggle **Match case** with **Alt+C** and **Regex** with **Alt+R**. For example, try `error|warning` with Regex on and Match case off.
3. Select a match with **↑** or **↓**. Each nonempty logical line appears once, with the first match highlighted. Soft-wrapped rows are joined.
4. **Ctrl+Shift+C** copies the entire line. **Enter** jumps to the matching pane and line if you control that session. A watcher can search and copy. **Esc** closes Search.
5. Results stay still as output arrives. If the screen has changed or a jump is refused, use **F5** for a fresh snapshot with the same query and options.

Terminal search reads each selected screen and its retained history. The default Alacritty backend keeps up to 1,000 history rows and limits each snapshot to 4 MiB. Overwritten TUI frames and external log files fall outside the search. The experimental Ghostty backend lacks this search. In Chat, **Ctrl+Shift+F** searches [recent replies](../agents.md#long-conversations-and-search) after display hooks run.

To discard earlier rows, return to **Terminal**, press **Ctrl+Shift+X**, search for **Clear scrollback** and press **Enter**. This immediately removes the session’s retained rows for all viewers and returns the viewport to the live screen. The current screen, shell command history, Chat events and any copies already made in Search or the clipboard stay intact. The action sends no keystrokes to the running program. You need control of the session and the normal screen. You can bind `terminal.clear_scrollback` in Keyboard shortcuts.

For a single URL, path or commit ID, press **Alt+Q** in **Search in terminal** or choose [Quick Select](quick-select.md) in the command palette. **Enter** copies just the highlighted item.

## Input methods

Finish choosing a candidate or cancel composition before changing panes, switching views or sending a draft. If a yellow prompt appears, read the footer. A pending view switch may ask for plain **Esc** to confirm or **F6** to cancel. The input method may consume the first Esc. In a live terminal, Esc goes to the running program.

On X11, Fcitx5 can report when the input method is inactive. Hidden candidates or unavailable status may require an extra confirmation. On Wayland, a slow input method can also delay switching. If paste opens a review, inspect the target and text before clicking **Paste once**. Resume typing as indicated in the footer.

## Reader and Chat

Use [draft editing](editing.md) to undo with **Ctrl+Z** and redo with **Ctrl+Shift+Z**. On the terminal grid the program keeps its own bindings.

In a checkout, run `cat tests/guide.txt` or `git diff`. Press **F6** to open [Reader](../images/native-rich-reader.png). Try a link's copy button, fold a card, switch **Source** and **Preview** on Markdown, or toggle **Changes only** on a diff. **F6** returns to the same grid. Use **Shift+F6** in Terminal to send F6 to your program when Reader is enabled.

- Drag and right-click to copy visible text or quote it into an open draft. A card's **Copy** and **Quote** use the whole block. Right-click in an editor to cut, copy, paste or select all.
- In the event view, click **Draft** or press **Ctrl+Shift+E**. **Follow up…** adds a question about a task. In editable Reader drafts, **Ctrl+S** saves to local history, **Ctrl+R** searches it and **Tab** accepts a suggestion. The last 32 entries stay in that tab until detach or close. **Alt+1** through **Alt+3** run actions when the plugin defines them.
- In a regular Reader draft, **Enter** inserts a newline. **Copy draft** puts text on the clipboard. Where offered, **Review paste** returns to the program for inspection. Check the prompt and choose **Paste once**, then decide whether to submit in the program.
- On a local tab, **Ctrl+Shift+A** starts Claude Code and **Ctrl+Shift+D** starts Codex in a new tab. Install and sign in to the original CLI first. A supported empty prompt can open [Chat](../images/native-chat-claude.png) automatically. In a send-enabled Chat, **Enter** sends and **Shift+Enter** inserts a newline. Opening the CLI yourself in a shell may offer fewer events or only reviewed paste.
- The Chat composer grows as lines wrap, then scrolls within the pane so the conversation stays visible. To change the input font or give long messages more room, open [Fonts & layout](../theme.md#fonts--layout).
- Check **Adapter** for the source and send conditions. If sending pauses, save a copy of the draft, switch to Terminal with **F6** and inspect the actual prompt and any pending approval. Check whether a previous send arrived before retrying. In ACP sessions, F6 opens diagnostics.

**Ctrl+Shift+P** opens [Plugins](../images/native-plugins.png). Choose **Match foreground app** for automatic matching or **Rust Lens** for generic reading. Use **Install / update…** for trusted local Lua or JSON files. Review changes, then select and **Apply**. **F5** reloads an active Reader. **Disable** hands F6 back to the program. Managed local agent replies can remain in plaintext until the session is removed.

See the [extension guide](../extensions/README.md) for [Reader plugins](../extensions/reader.md) and [agent adapters](../extensions/chat.md).
