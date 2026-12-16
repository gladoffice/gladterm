# Tabs, panes and workspaces

[Guide](README.md) · [Action reference](../actions.md) · [Remote access](remote.md)

A **session** is a program and its terminal on a host. A **pane** shows one session. A **tab** groups panes in a layout. A named **workspace** groups sessions even across windows and launch directories on the same host. The last saved window layout is separate from those groups.

## Arrange terminals

| Goal | Default control |
|---|---|
| New shell on the current host | **Ctrl+Shift+T** or **+** |
| Next or previous tab | **Ctrl+Tab** / **Ctrl+Shift+Tab** or **Ctrl+PageDown** / **Ctrl+PageUp** |
| Go to a tab by position | **Ctrl+Alt+1** through **Ctrl+Alt+9** |
| Reorder tabs | Drag a tab and release at the highlighted line. Hold near either edge of the strip to scroll. **Esc** cancels the drag. |
| [Search tabs](../images/native-tab-search.png) by label, session number or SSH destination | **Ctrl+Shift+G** or the magnifying glass beside **+**, then **↑** or **↓** and **Enter** |
| Rename a tab and its split group | **Ctrl+Shift+R** or right-click the tab and choose **Rename tab**. Clear the name to restore the default. |
| Split the pane to the right or below | **Ctrl+Shift+Right** / **Ctrl+Shift+Down** |
| Move focus | **Ctrl+Alt+arrow** for direction or **Ctrl+Shift+Space** to cycle, including visible Yazi |
| Expand a pane temporarily | **Ctrl+Shift+Z**. Repeat or switch to another pane or tab to restore proportions. |
| Detach one pane | **Ctrl+Shift+W** for the focused pane, or click **×** in a split pane’s footer |
| Detach every pane in a tab | Middle-click the tab or click **×** on the tab |

Drag the empty part of the title bar to move the window. Dragging a maximized window restores its normal size. Double-click empty space to toggle maximization.

Dragging a tab moves its name and all its panes together. You can move a background tab while keeping the current pane focused.

### Launch a tab or split

Left-click **+** for a shell in a new tab. To choose another destination or program, hover over **+** until the [launcher](../images/native-launch-menu.png) opens.

1. Choose a destination in the bottom row. **Main · New tab** is selected by default. Choose **Split left**, **Split right**, **Split above** or **Split below** to place a pane beside the focused terminal. If a direction is unavailable, enlarge the pane or hide a dock.
2. Click a program in the top row. **New tab** starts the default shell in the selected location. Local windows with agent launchers also offer **New Claude Code**, **New Codex** and **New OpenCode**. Hover over an icon to read its name.

Choosing a destination alone starts nothing. Press **Esc** to cancel. For example, to keep a build visible and start an agent beneath it, hover over **+**, choose **Split below**, then click **New Codex**.

New tabs and splits inherit the host's recorded launch directory and workspace when available. Running `cd` later in the shell does not change those defaults. A new shell starts in Terminal with automatic plugin selection. Hidden tabs keep their sessions and drafts. Reader plugins can restart when you return.

Click a pane to focus it, or use the keyboard to avoid sending a click to a TUI. The focused pane has a colored outline. Check the session number in its footer. Drag a divider to resize adjacent panes or double-click it to halve that split. Try more commands in **Ctrl+Shift+X**.

- **Split left** and **Split above** create a shell before the current pane. **Previous pane** cycles backward through the layout. Use **Ctrl+Alt+K** to bind these commands.
- **Balance splits** halves every divider. **Rotate panes** moves terminals around the existing layout. **Move pane to new tab** takes the selected session out of a split without restarting it.
- **Widen pane**, **Narrow pane**, **Increase pane height** and **Reduce pane height** move the nearest matching divider in five percentage point steps.
- **Last active tab** switches back. **Move tab left** and **Move tab right** reorder the tab strip.

## Close panes and tabs

Right-click a tab to act on it, even when another tab is active. **Close tab**, **Close other tabs** and **Close tabs to the right** detach the affected panes and leave the sessions running. Bind `tab.close`, `tab.close_others` or `tab.close_right` to act on the current tab. GladTerm asks before closing several tabs at once or discarding a draft. Press **Esc** to cancel. To return to a detached session, open [Sessions](#reattach-and-restore).

**Close tab and session** stops the programs in the tab and deletes their terminal history for everyone. In a split tab this includes every pane. Reconnect any offline panes and take control of each session first. Save your work and copy any drafts. Review the listed sessions, then click **End session** or **End sessions**, or press **Y** to confirm. **Esc** cancels. If a connection fails, check **Sessions** to see which programs are still running.

When closing a local managed Chat tab with an unsent message, choose **Keep draft & detach** or press **K**. The window keeps just the text in memory. Reattach to the same running session **with control in this window** to continue editing. Another window or a read-only viewer cannot retrieve it. Reattaching sends nothing. This option applies only when every affected draft can be kept and no send is pending. Closing the window or ending the session discards the retained text.

Closing the last tab opens **Sessions** for the host the window started on. Select a session and press **Enter** to reattach. Click the picker's **×** to leave an empty window with **New tab** (**Ctrl+Shift+T**) and **Sessions** (**Ctrl+Shift+O**). In both the picker and an empty window, the GladTerm logo opens a menu with **Sessions**, **Connect to host** and **Settings**. To close the whole window, click **×** at the far right of the title bar.

## Docks and project tools

Press **Ctrl+Shift+L** for [Layout](../images/native-workspace.png), then press one letter. **Esc** dismisses the menu.

| Key | View or command |
|---|---|
| R / B / N | Split right, split below, cycle focus |
| Y | [Yazi](../images/native-yazi-dock.png) on the session host |
| F / T / X | [Files and Text](../images/native-builtin-code.png), [Hex](../images/native-builtin-hex.png) |
| H / D | [Git History and Diff](../images/native-builtin-diff.png) |
| 1 through 9 | Open a local Lua view by its number in the menu |

**Ctrl+Shift+B**, **Ctrl+Shift+K** and **Ctrl+Shift+J** toggle left, right and bottom docks. On first use they open Files, Text and Diff respectively. Docks persist across tabs in a window.

- Drag the inner edge to resize a dock. Double-click the grip to restore its default size.
- Use the square icons to move the selected view to another edge. Hover over a control to see its action.
- Click **−** to hide the whole dock or **×** to close the selected view. Middle-click a view tab to close it directly.
- You can also add [custom dock views](../extensions/README.md#dock-views).

**Yazi** needs `yazi` on the service's `PATH`. It runs in its own terminal using the current main pane's launch directory. Hiding it keeps it running. Closing its view with **×** moves it to a regular tab. Quitting with Yazi's **q** leaves the final screen. Opening it again from Layout normally replaces the exited session. A draft or read-only access can preserve it.

**Files and Git always read the desktop computer's project**, including when the active shell is remote. Open a local window with `gladterm open --cd "$PWD"` to choose the project root. It stays fixed as you switch sessions or change directories. Use Yazi to browse on the remote host.

1. Expand folders in Files and select a file. Hover over an entry for its project-relative path or over the preview title for its full path. **⊟** collapses the tree and keeps the preview open. UTF-8 previews highlight Rust, Python, JavaScript and JSON by extension. NUL bytes or invalid UTF-8 open Hex. Click a line to copy. Click **Refresh** after editing elsewhere.
2. In History, switch between **Project** and **File** for the most recent 200 commits. The Project scope follows the launch folder even inside a larger repository. Click a commit for its patch. Merge commits compare against the first parent.
3. In Diff, **Worktree** compares tracked files with HEAD, combining staged and unstaged changes. Untracked files are excluded. You need local Git and an initial commit.

These are read-only previews for trusted local projects. Files skips `.git`, symlinks and special files and lists up to 2,048 entries per directory. Text and patches show up to 256 KiB, 4,096 lines and 4,096 bytes per line. Highlighting and Hex cover the first 32 KiB. Git queries time out after five seconds. Working comparisons can be refused for repositories with clean or process filters.

## Workspaces and Inbox

Press **Ctrl+Shift+M** for [Workspaces](../images/native-board-codex.png). The panel follows the active host and includes sessions outside the window.

- **Projects** groups sessions by launch directory, falling back to Default. Start sessions with `gladterm open --workspace Web --cd "$PWD"` to group different directories under one name. Click a header to collapse the group. **+** beside the group starts a shell using the earliest retained member's launch directory and group name.
- **Agents** brings approval requests and errors forward. Click to switch, attach or watch. Linux identifies the foreground executable. A wrapper may show its interpreter. A recognized CLI started directly in a shell may show **Unknown**. Supported event sources supply turn status. **Completed** means a turn ended. Check the result in the program.
- **Inbox** begins with a snapshot when you open the panel. Later changes can light a yellow dot on the app icon. Open Inbox to mark items read, click an item to inspect the session or choose **Clear**. Check any request against the live session before acting.

To start another agent on this computer, choose **Chat** beside a project and select **Claude**, **Codex** or **OpenCode**. The project launcher inherits the same launch directory and workspace as the group’s **+** button. Check the directory on the launcher before starting. On the **Agents** page the launcher follows the active session. Claude Code and Codex use their original interactive programs. OpenCode uses [ACP](../agents.md#two-way-acp).

Click for an empty Chat. **Shift-click** to copy the active Chat draft into a new tab. Edit each draft independently and send only after checking the project and destination. Opening a tab does not submit a message or approve an action. Tabs in the same folder can change the same files. Use separate worktrees to isolate parallel changes.

Updates pause about two seconds between polls. Quick changes can collapse into one alert per session. A window retains up to 64 alerts. Hiding the dock keeps monitoring active. Closing the view with **×** stops tracking and clears the list. Switching hosts rebuilds it. There are no system push notifications after closing the application.

## Reattach and restore

Open [Sessions](../images/native-sessions.png) with **Ctrl+Shift+O**, or run `gladterm` after closing the window. Choose a row with **↑** or **↓** and press **Enter**. **F5** refreshes the list. The session number matches `gladterm list` on that host. Managed agents keep their names after you close a tab. For plain shells, the list checks which program is in the foreground when you open or refresh it. Wrappers can hide the actual program.

| Row | What happens |
|---|---|
| Switch | Focus an already open pane |
| Attach | Connect to the running session |
| Watch | View a session controlled elsewhere. Press **W** on an unopened row to choose read-only access yourself. |
| View | Inspect the final screen of an exited program |

One client controls a session. Others can watch. To [hand off control](../images/native-release.png), choose **Release** in Sessions on the controlling client, then **Take control** on the other. From a shell, `gladterm attach ID --watch` starts read-only. Replace `ID` with a number from `gladterm list` on that same service.

### Find and organize sessions

[See the grouped session list](../images/native-session-picker.png).

- **Ctrl+F** searches session names, numbers, programs, agents, workspace names and launch directories on the displayed host. Press **Esc** in the field to return to the list without clearing the search.
- **Tab** cycles through All, Available, Running and Finished. **Shift+Tab** goes back. Available means running without a controller. Choose **Projects** or press **G** in the list to group by workspace or launch directory.
- **F2** renames the highlighted session. Enter a single line of up to 128 UTF-8 bytes or leave the name blank to reset it. Press **Enter** to save. The name belongs to the host session and survives detaching. A tab title belongs to a window. Take control before renaming a session that someone else controls.
- **Space** marks or unmarks a row. **Ctrl+A** in the list toggles all visible rows. With marks, batch actions apply only to marked rows that still match the filter. With no marks, they apply to all matches. Hidden marks stay checked but never participate. Check the counts before confirming. **F5** reloads the list and clears the search and marks.

### Attach available sessions

Choose **Attach available** or press **Alt+A** to open each matching detached running session in its own tab. The count excludes finished sessions, sessions already in this window and sessions controlled elsewhere. GladTerm [asks before opening **five or more** tabs](../images/native-attach-available.png). Review the number of new tabs and the total, then click **Open tabs** or press **Y**. Press **Esc** to cancel. GladTerm focuses the first new tab and preserves the existing tabs and drafts.

### End a session

In Sessions, choose **End** to stop a running program or **Remove** to delete a finished session. You can also highlight a row with the arrow keys and press **Delete**. These actions are available for sessions you control and detached sessions. If you are watching, take control first.

**Both actions delete terminal history for everyone and discard any local draft in that pane.** Check the host and session number, then press **Y** to confirm or **Esc** to return to the list.

**End all** or **Alt+Delete** opens a [confirmation for the eligible sessions](../images/native-end-all.png) on the displayed host. Check the host and count. This stops running programs and removes finished sessions and their history. Sessions with a draft in this window, read-only tabs and sessions controlled elsewhere are skipped. To include a draft, copy or clear it first. To stop just that session, use its individual **End** button. Confirm with **End all** or **Y**. **Enter** does not confirm.

The batch buttons change to **Attach selected** and **End selected** when you mark rows. **End filtered** applies when you filter without marking rows. Both batch actions use the displayed list. Sessions created afterward are excluded. If someone else takes control in the meantime, the affected session stays with them and the other changes still apply. Press **F5** to refresh before choosing another action.

### Restore a window

**To save a layout**, close the whole window normally with at least two sessions from the service it started on. Closing one pane at a time skips this step. If asked to discard local drafts, **Esc** or **Keep editing** cancels the close so you can copy them out. Drafts and their history live in window memory.

**To restore**, run `gladterm` on the same desktop against the same running service. Check the [restore preview](../images/native-restore.png), then click **Restore** or press **R**. **Esc** cancels. The latest qualifying close replaces the saved layout. Closing a single-session window leaves it intact.

- Restoration keeps tab order and names, split ratios, focused pane, grid sizes, access modes and docked Yazi position, size and visibility. Missing sessions are skipped. Watched sessions and sessions controlled elsewhere open read-only.
- Panes start on their original grids. Files, Git and custom views start collapsed. Window dimensions, drafts, output, plugin arguments and tabs on additional SSH hosts are outside this saved layout.
- The desktop saves `$XDG_STATE_HOME/gladterm/last-window.json`, normally `~/.local/state/gladterm/last-window.json`. A replacement service can reuse session numbers. Restore requires the original service instance. It cannot restart a program.
