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
| Split the focused pane | Hover over **+**, [choose a direction](#launch-a-tab-or-split), then click a program |
| Move focus | **Ctrl+Alt+arrow** for direction or **Ctrl+Shift+Space** to cycle |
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

- **Split left**, **Split right**, **Split above** and **Split below** each start a new shell in the chosen direction. **Previous pane** cycles backward through the layout. Use **Ctrl+Alt+K** to bind these commands.
- **Balance splits** halves every divider. **Rotate panes** moves terminals around the existing layout. **Move pane to new tab** takes the selected session out of a split without restarting it.
- **Widen pane**, **Narrow pane**, **Increase pane height** and **Reduce pane height** move the nearest matching divider in five percentage point steps.
- **Last active tab** switches back. **Move tab left** and **Move tab right** reorder the tab strip.

## Close panes and tabs

Right-click a tab to act on it, even when another tab is active. **Close tab**, **Close other tabs** and **Close tabs to the right** detach the affected panes and leave the sessions running. Bind `tab.close`, `tab.close_others` or `tab.close_right` to act on the current tab. GladTerm asks before closing several tabs at once or discarding a draft. Press **Esc** to cancel. To return to a detached session, open [Sessions](#reattach-and-restore).

**Close tab and session** stops the programs in the tab and deletes their terminal history for everyone. In a split tab this includes every pane. Reconnect any offline panes and take control of each session first. Save your work and copy any drafts. Review the listed sessions, then click **End session** or **End sessions**, or press **Y** to confirm. **Esc** cancels. If a connection fails, check **Sessions** to see which programs are still running.

When closing a local managed Chat tab with an unsent message, choose **Keep draft & detach** or press **K**. The window keeps just the text in memory. Reattach to the same running session **with control in this window** to continue editing. Another window or a read-only viewer cannot retrieve it. Reattaching sends nothing. This option applies only when every affected draft can be kept and no send is pending. Closing the window or ending the session discards the retained text.

Closing the last tab opens **Sessions** for the host the window started on. Select a session and press **Enter** to reattach. Click **×** in the Sessions pane to leave an empty window with **New tab** (**Ctrl+Shift+T**) and **Sessions** (**Ctrl+Shift+O**). With or without the pane, the GladTerm logo opens a menu with **Sessions**, **Connect to host** and **Settings**. To close the whole window, click **×** at the far right of the title bar.

## Docks and project tools

Press **Ctrl+Shift+L** for **Layout**, then press one letter. **Esc** dismisses the menu.

| Key | View or command |
|---|---|
| N | Focus the next pane |
| F / T / X | [Files, Code and Hex](#edit-a-local-file) |
| H / D | [Git History and Diff](../images/native-builtin-diff.png) |
| 1 through 9 | Open a local Lua view by its number in the menu |

**Ctrl+Shift+B**, **Ctrl+Shift+K** and **Ctrl+Shift+J** toggle left, right and bottom docks. On first use they open Files, Code and Diff respectively. Docks persist across tabs in a window.

- Drag the inner edge to resize a dock. Double-click the grip to restore its default size.
- Use the square icons to move the selected view to another edge. Hover over a control to see its action.
- Click **−** to hide the whole dock or **×** to close the selected view. Middle-click a view tab to close it directly.
- You can also add [custom dock views](../extensions/README.md#dock-views).

### Browse local folders

Open **Files** with **Ctrl+Shift+B**. The address, editors and Git views use the desktop computer's filesystem. Choose a starting directory with `gladterm open --cd "$PWD"`. Changing the address does not run a shell command.

- Click the address or press **Ctrl+L** inside Files. Type an absolute path, a path relative to the displayed folder, `~` or `~/src`. Press **Enter** to open it. A file path opens its parent and previews the file. **Esc** restores the current address. While the terminal has focus, **Ctrl+L** stays with the running program.
- Use the arrows for **Back**, **Forward** and **Parent folder**. Click the circular arrow above the address to refresh the tree. The address field also accepts **Alt+Left**, **Alt+Right** and **Alt+Up**. History holds the last 128 locations for this window. A failed navigation leaves the current tree intact.
- Right-click an entry to copy its path, relative path or name, or open it with your desktop's default app through GIO. Choose **Open in Code** or **Open in Hex** for a file. Click a folder to expand it or choose **Open folder** to make it the root.
- To move a local Bash or Zsh shell to a folder, start with an empty prompt. Right-click the folder and choose **Change terminal directory**. Check the command and destination in the paste review. Confirm the paste and press **Enter** in the shell to run it.

The menu above the address controls the relationship to the terminal.

| Mode | Behavior |
|---|---|
| **Fixed folder** | Default. Switching tabs and running `cd` leave the tree alone. Manual navigation returns to this mode. |
| **Active terminal** | Follow the foreground process of the selected local pane. |
| **Session** | Keep following one local pane when you switch to another. Select a different source if you close that pane. |

On Linux, follow mode checks the foreground process group's working directory once a second while Files is visible. This can follow Claude Code or Codex when the process itself changes directories. A command in a tool subprocess may use a different directory without changing the agent's own working directory. Terminal output never sets a local path. SSH and custom sockets cannot supply a local directory. Use the remote shell to browse remote files. Follow only trusted projects, particularly with Git views open. Unsaved edits block switching folders.

### Edit a local file

1. Open **Files** with **Ctrl+Shift+L**, then **F**. Choose a file. Hover over the file name for the full path. **Collapse all folders** collapses the tree without closing the file.
2. UTF-8 files open in **Code**. A NUL byte or invalid UTF-8 opens **Hex** instead. Start typing in the editor immediately. Use **Hex** to inspect the bytes of a text file.
3. In Code, **Tab** indents and **Enter** carries the current indentation to the next line.
4. In Hex, click a byte or move with the arrow keys. Type two hex digits to overwrite it and advance. For example, type `41` for ASCII `A`. **Shift+arrow** extends the selection and **Ctrl+C** copies hex. **Ctrl+Z** undoes an edit and **Ctrl+Shift+Z** redoes it. Hex preserves the file length.
5. Press **Ctrl+S** or click **Save** and continue editing. To abandon changes, choose **Discard** and confirm. Only one file can be edited per window. Nothing is saved automatically.

**Syntax colors** update as you type throughout the editable file. Code uses Tree-sitter for Rust, Python, JavaScript and JSON. Lightweight token rules cover TypeScript and TSX, C and C++, Go, Java, Kotlin, C#, Swift, PHP, shells, Makefiles, Dockerfiles, Ruby, Lua, SQL, HTML, XML, CSS, YAML, TOML, Markdown and related formats. The token rules can miss language-specific syntax and embedded code. For scripts, a recognized interpreter in the first line can supply the language. Unrecognized files stay plain text.

**If the file changed on disk**, copy your edits somewhere safe before discarding them. Discard reloads the file from disk. Compare the new version and reapply the changes you want. Save checks the original file and content before replacing the file. Avoid simultaneous writers. Another program can still write between the check and replacement.

[Code screenshot](../images/native-edit-code.png) · [Hex screenshot](../images/native-edit-hex.png)

**Limits.** Code edits complete files up to 256 KiB and Hex up to 32 KiB. Larger files have a limited preview. Code previews and patches show at most 4,096 lines and 4,096 bytes per line. Files skips `.git`, symlinks and special files and lists up to 2,048 entries per directory. Save needs a writable project directory and a writable file you own, with matching group ownership, no hard links and no special permission bits. Replacement preserves ordinary permissions. GladTerm refuses to replace files with extended attributes or custom access control lists. Use an editor that preserves that metadata.

### Inspect Git changes

- In **History**, switch between **Project** and **File** for the most recent 200 commits. Project scope follows the Files root even inside a larger repository. Click a commit for its patch. Merge commits compare against the first parent.
- In **Diff**, **Worktree** compares tracked files with HEAD, combining staged and unstaged changes. Untracked files are excluded. You need local Git and an initial commit.
- Use trusted projects. Git queries time out after five seconds. Working comparisons can be refused for repositories with clean or process filters.

## Sessions and Inbox

Press **Ctrl+Shift+O** to open or focus **Sessions** beside your terminal. It includes detached sessions on the displayed host. **Esc** in the list hides the pane. **Ctrl+Shift+M** opens **Inbox** in its own dock view.

### Filter and sort

Sessions starts as a flat list ordered by session ID. For example, to find a detached agent in a project, choose **Agents** in the type filter, **Available** in status and the project's launch directory in the directory filter. Press **Enter** on a matching session to reconnect.

| Key in the list | Control |
|---|---|
| **Ctrl+F** | Search names, session numbers, programs, agents, workspace names and launch directories. **Esc** returns to the list without clearing the search. |
| **T** | Filter by type. **Terminals** includes shells other than Bash and other sessions without a recognized agent. |
| **S** | Filter by status. **Available** means running without a controller. **All running** includes every live session, even an agent waiting for approval. |
| **D** | Filter by launch directory. |
| **O** | Sort by session ID, name, category, directory, status or workspace. |
| **I** | Reverse the sort order. |
| **G** | Choose a grouping or return to a flat list. |

In a filter menu, use **↑** and **↓** to move. Click an option or press **Space** to toggle it. **Enter** selects and closes the menu. Choose **All types** to include both agents and terminals. You can select multiple statuses and directories. For example, choose **Needs approval** and **Failed** to see either state, then select two directories to restrict the results to those projects.

### How groups work

Press **G** and choose a field. Click a group heading to collapse or expand it. See [Sessions grouped by category](../images/native-sessions.png). Sorting applies within each group. Choose **No grouping** for the flat list.

- **Directory** uses the full launch path. For example, `/home/sam` identifies where the session started. It tells you nothing about who owns the process. Running `cd` later does not change it. An agent launched through shell integration can report its own launch directory. **Directory unknown** means the host did not record a path.
- **Workspace** uses the explicit name assigned at launch. For example, `gladterm open --workspace Web --cd "$PWD"` puts the new session in Web. Use the same name in another directory to group the two. Sessions without a name appear under **No workspace**.
- **Category** separates recognized agents from other terminal sessions.
- **Status** groups by reported activity, such as **Working** or **Needs approval**. A session can move to another group as its state changes.

With a connected tab on the same host, highlight a session with **↑** or **↓** and choose **+** on that row to start a shell in the same workspace and launch directory. Hover over **+** to check the destination.

### Start or find an agent

Press **T** in the list and choose **Agents**. Linux checks the foreground executable. A wrapper may show its interpreter. A recognized CLI started in a regular shell can have **Unknown** status. Managed event sources supply turn status. After a successful turn, **Ready** is the current state in Sessions and Chat. **Completed** in Inbox refers to the previous turn. Check the result in the program. Chat can additionally show local conditions such as a paused input or a pending draft. A status never grants permission to send.

With a local tab active, highlight a session and choose **Chat** on that row. Check the directory and select **Claude**, **Codex** or **OpenCode**. Claude Code and Codex use their original interactive programs. OpenCode uses [ACP](../agents.md#two-way-acp).

Click for an empty Chat. **Shift-click** to copy the active Chat draft into a new tab. Edit each draft independently and send only after checking the project and destination. Opening a tab does not submit a message or approve an action. Tabs in the same folder can change the same files. Use separate worktrees to isolate parallel changes.

### Read notifications

Open **Inbox** to mark alerts read. Click an alert to inspect the session or choose **Clear** to empty the list. A yellow dot indicates new activity. Check each request against the live session before acting.

Monitoring starts when Sessions is visible or Inbox is open. The first snapshot establishes a starting point. Only later changes trigger alerts. Updates pause about two seconds between polls. Quick changes can collapse into one alert per session. A window retains up to 64 alerts. Keep Inbox open or minimized to monitor in the background. Switching hosts rebuilds the list. Notifications stop when the application closes.

## Reattach and restore

Open [Sessions](#sessions-and-inbox) with **Ctrl+Shift+O**, or run `gladterm` after closing the window. Choose a row with **↑** or **↓** and press **Enter**. **F5** refreshes the list. The session number matches `gladterm list` on that host. Managed agents keep their names after you close a tab. For plain shells, the list checks which program is in the foreground when you open or refresh it. Wrappers can hide the actual program.

| Row | What happens |
|---|---|
| Switch | Focus an already open pane |
| Attach | Connect to the running session |
| Watch | View a session controlled elsewhere. Press **W** on an unopened row to choose read-only access yourself. |
| View | Inspect the final screen of an exited program |

One client controls a session. Others can watch. To [hand off control](../remote.md#hand-off-control-between-machines), choose **Release** in Sessions on the controlling client, then **Take control** on the other. The **A** shortcut affects the active pane. Check the session number on the control button first. From a shell, `gladterm attach ID --watch` starts read-only. Replace `ID` with a number from `gladterm list` on that same service.

### Find and organize sessions

- Use [filters and sorting](#filter-and-sort) to find matching sessions. With the list focused, **Tab** cycles through **All states**, **Available**, **All running** and **Finished sessions**. **Shift+Tab** goes back.
- **F2** renames the highlighted session. Enter a single line of up to 128 UTF-8 bytes or leave the name blank to reset it. Press **Enter** to save. The name belongs to the host session and survives detaching. A tab title belongs to a window. Take control before renaming a session that someone else controls.
- **Space** marks or unmarks a row. **Ctrl+A** in the list toggles all visible rows. With marks, batch actions apply only to marked rows that still match the filter. When you unmark the last row, batch actions apply to all matches again. If another client removes the last marked session, select rows again to enable batch actions. Rows in collapsed groups are excluded from selection and batch actions. Check the counts before confirming. **F5** refreshes the list without clearing your search, filters, sort order or marks. Renaming a session keeps collapsed groups closed.

### Attach available sessions

Choose **Attach available** or press **Alt+A** to open each matching detached running session in its own tab. The count excludes finished sessions, sessions already in this window and sessions controlled elsewhere. GladTerm asks before opening **five or more** tabs. Review the number of new tabs and the total, then click **Open tabs** or press **Y**. Press **Esc** to cancel. GladTerm focuses the first new tab and preserves the existing tabs and drafts.

### End a session

In Sessions, choose **End** to stop a running program or **Remove** to delete a finished session. You can also highlight a row with the arrow keys and press **Delete**. These actions are available for sessions you control and detached sessions. If you are watching, take control first.

**Both actions delete terminal history for everyone and discard any local draft in that pane.** Check the host and session number, then press **Y** to confirm or **Esc** to return to the list.

**End all** or **Alt+Delete** opens a confirmation for the eligible sessions on the displayed host. Check the host and count. This stops running programs and removes finished sessions and their history. Sessions with a draft in this window, read-only tabs and sessions controlled elsewhere are skipped. To include a draft, copy or clear it first. To stop just that session, use its individual **End** button. Confirm with **End all** or **Y**. **Enter** does not confirm.

The batch buttons change to **Attach selected** and **End selected** when you mark rows. **End filtered** applies when you filter without marking rows. Both batch actions use the displayed list. Sessions created afterward are excluded. If someone else takes control in the meantime, the affected session stays with them and the other changes still apply. Press **F5** to refresh before choosing another action.

### Restore a window

**To save a layout**, close the whole window normally with at least two sessions from the service it started on. Closing one pane at a time skips this step. If asked to discard local drafts, **Esc** or **Keep editing** cancels the close so you can copy them out. Drafts and their history live in window memory.

**To restore**, run `gladterm` on the same desktop against the same running service. Check the [restore preview](../images/native-restore.png), then click **Restore** or press **R**. **Esc** cancels. The latest qualifying close replaces the saved layout. Closing a single-session window leaves it intact.

- Restoration keeps tab order and names, split ratios, focused pane, grid sizes and access modes. Missing sessions are skipped. Watched sessions and sessions controlled elsewhere open read-only.
- Panes start on their original grids. Files, Git and custom views start collapsed. Window dimensions, drafts, output, plugin arguments and tabs on additional SSH hosts are outside this saved layout.
- The desktop saves `$XDG_STATE_HOME/gladterm/last-window.json`, normally `~/.local/state/gladterm/last-window.json`. A replacement service can reuse session numbers. Restore requires the original service instance. It cannot restart a program.
