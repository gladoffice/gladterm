# Quick Select

[Guide](README.md) · [Terminal and keyboard](terminal.md#scroll-and-find)

Use Quick Select to copy a URL, path or commit ID from terminal output. If a build prints `ab37d12 src/main.rs:23:5`, you can copy `src/main.rs` without the line and column numbers.

1. Press **Ctrl+Shift+F** in Terminal, then **Alt+Q** or click **Quick Select**. To open it directly, choose `terminal.quick_select` in the command palette or bind it with **Ctrl+Alt+K**.
2. Leave the search empty to see all candidates, or type part of the item you want. **Match case** and **Regex** apply to each item. For example, turn on Regex with **Alt+R** and enter `^https://` to see HTTPS links.
3. Use **↑** and **↓** or click a row. Check the highlighted text, then press **Enter**, press **Ctrl+Shift+C** or click **Copy match**. The panel stays open so you can copy another item.
4. Press **Alt+Q** again to return to **Search in terminal** for whole-line copying or jumping to a result. Press **Esc** to close the panel and return to the program.

Quick Select scans the same [snapshot as terminal search](terminal.md#scroll-and-find). Multiple items on a line get separate rows. Within each terminal, repeated items appear once, with their most recent context. Press **F5** to include new output while keeping your filter.

GladTerm recognizes HTTP and HTTPS links, paths with a slash such as `~/work/log.txt` and hexadecimal strings of 7–40 or 64 characters. It matches text without checking the filesystem or Git repository. For a path containing spaces, select the exact text on the terminal grid.

Copying works in read-only sessions too. It leaves the terminal position unchanged and sends no text to the program.

## Choose terminals

Hover over the magnifying glass to pick **Tab search**, **Terminal search**, **Commands** or **Help**. In the panel, **Ctrl+Tab** cycles through available sections. **Tab** switches between the two searches. Use **Ctrl+Alt+P** for tab search or **Ctrl+Shift+F** in Terminal for terminal search.

| Shortcut in Search in terminal | Where to search |
|---|---|
| **Alt+1** | The current terminal |
| **Alt+2** | All terminals in this window, including split panes and SSH tabs |
| **Alt+3** | Selected terminals. Move with **↑** and **↓**, toggle each pane with **Space**, then press **Enter** to apply. |

When searching multiple panes, each result identifies its source. With Quick Select off, **Ctrl+Shift+C** copies the full line and **Enter** jumps to that pane in Terminal if you control it. If some panes are unavailable, hover over the count for details. Use **F5** to retry or refresh changed output.

Terminal search reads the original grid and retained output. Chat display hooks only affect [reply search](../agents.md#long-conversations-and-search), which opens with **Ctrl+Shift+F** in Chat. Text hidden by a Chat hook may still appear in terminal search.
