# Tabs, panes and workspaces

[Guide](README.md) · [Action reference](../actions.md) · [Remote access](remote.md)

A **session** is a program and its terminal on a host. A **tab** holds one or more **panes**. Each pane can show a terminal session, a tool or a stack of views that share the same space. A tab can contain just tools. A named **workspace** groups sessions even across windows and launch directories on the same host. The last saved window layout is separate from those groups.

## Arrange tabs and panes

| Goal | Default control |
|---|---|
| New shell on the current host | **Ctrl+Shift+T** or **+** |
| New window with a shell | **Ctrl+Shift+N**, except in Files, where it creates a folder |
| Next or previous tab | **Ctrl+Tab** / **Ctrl+Shift+Tab** or **Ctrl+PageDown** / **Ctrl+PageUp** |
| Go to a tab by position | **Ctrl+Alt+1** through **Ctrl+Alt+9** |
| Reorder tabs | **Ctrl+Shift+Page Up** or **Ctrl+Shift+Page Down** moves the active tab left or right. Or drag a tab and release at the highlighted line. Hold near either edge of the strip to scroll. **Esc** cancels the drag. |
| Find tabs and panes by label, session number or SSH destination, or search their output | **Ctrl+Alt+P** or the magnifying glass beside **New pane**, then **Alt+A** for all sessions, **↑** or **↓** and **Enter** |
| Rename a tab and its split group | **Ctrl+Shift+R** or right-click the tab and choose **Rename tab**. Clear the name to restore the default. |
| Mark a tab with a color | Right-click the tab and choose **Tab color** |
| Open a copy of a tab | Right-click the tab and choose [**Duplicate tab**](#duplicate-a-tab) |
| Bring back the last closed tab, pane or view | [**Ctrl+Alt+Shift+T**](#reopen-a-closed-tab) |
| Split the focused pane | Hover over **+** or **New pane**, [choose a direction](#launch-a-tab-or-split), then click a program or tool |
| Give a pane its own tab | Drag its header or terminal grip to **New tab** in the title bar |
| Move a tab or pane to a separate window | Drag it to [**New window**](#move-work-to-another-window) in the title bar |
| Move focus | **Ctrl+Alt+arrow** for direction or **Ctrl+Shift+Space** to cycle |
| [Press buttons with the keyboard](#press-buttons-with-the-keyboard) | **Ctrl+Alt+J** |
| Expand a pane temporarily | **Ctrl+Shift+Z**. Repeat or switch to another pane or tab to restore proportions. |
| Close the selected view | **Ctrl+Shift+W** closes the terminal view or tool with the keyboard focus. Choose **Keep running** to detach. You can also click **×** on a pane tab. |
| Close a whole tab | Middle-click the tab or click **×** on the tab |

Drag the empty part of the title bar to move the window. Dragging a maximized window restores its normal size. Double-click empty space to toggle maximization.

Dragging a tab moves its name and all its panes together. You can move a background tab while keeping the current pane focused. In a narrow window, tabs hide the close button and then the title as space runs out. Hover for the full name or press **Ctrl+Alt+P** to find a tab.

A tab color is a light tint with a line along the bottom of the tab. It suits light and dark themes, moves with the tab to other windows and returns with the saved layout. Choose **None** to remove it. In a script, use `gladterm tab color blue`.

### Press buttons with the keyboard

**Ctrl+Alt+J** moves the keyboard to the bar at the top of the window: the logo, tabs, **+**, **New pane**, search, tools, Notifications and the switch between Chat and Terminal. A ring marks the button with the keyboard. Press the shortcut again for the buttons of the pane you left, such as Files, Git, Editor, Chat or Sessions, and once more to return to the top. A pane without buttons is skipped.

- **Tab**, **Shift+Tab** and the arrow keys move between the buttons.
- **Enter** or **Space** presses the button. A held key presses only once.
- Lists of files, commits and sessions keep their own arrow keys. The buttons inside their rows are left out. The messages of a Chat are one stop. **Enter** goes to [the buttons in them](../agents.md#read-and-write-in-chat).
- **Esc** returns to where you were. Shortcuts of the window also work.

While a button has the ring, a terminal receives nothing you type. The shortcut does nothing during an unfinished composition of an input method. If the terminal that you left ends, the keyboard stays at the top until you choose a tab. To use another key, change **Go to the buttons** in [Keyboard shortcuts](configuration.md#keyboard-shortcuts).

### Duplicate a tab

**Duplicate tab** opens a tab beside the original with the same splits, name, color and text size. Every terminal in it is a new shell in the current folder of the original. An agent started from GladTerm opens the same launcher with a new conversation. A program or an agent that you started in a shell does not start again, because GladTerm never repeats a command. Files, Editor, Git and Sessions show the same folder or files. Unsaved text stays in the original. Lua views are left out. The command line has `gladterm tab duplicate`.

### Launch a tab or split

Click **+** for a shell in a new tab. Hover over **+** to open the launcher.

Click **New pane** next to **+** to add **Files**, **Git** and **Sessions** as tabs in the left dock, with Files selected. GladTerm adds only the tools missing from this window. If all three are open, nothing changes. Files [follows the active terminal of this window](#follow-a-terminal) when it opens this way.

To choose the position yourself, hover over **+** for programs or **New pane** for tools.

1. **Pick a destination.** The **+** menu defaults to **New tab**. **New pane** defaults to **Fixed left dock** and also offers the right and bottom docks. Docks stay visible across tabs. Both menus have **Split left**, **Split right**, **Split below**, **Split above**, **New tab** and **New window**. If a split is unavailable, enlarge the pane or close another view.
2. **Click a program or tool.** In the **+** menu, **Terminal** starts a shell. In a local window, the installed agents follow. A click starts the original program of an agent in a terminal or, [for some agents](../agents.md#launch-from-the-desktop), opens Chat over ACP. The tooltip shows which one and the command. Right-click an agent to choose, for example, **OpenCode TUI** or **OpenCode ACP**. Both keep the destination you picked. In the **New pane** menu, choose **Sessions**, **Files**, **Editor** or **Git**.

Choosing a destination alone starts nothing. Press **Esc** to cancel.

With the keyboard, open the **+** menu with **Ctrl+Alt+Shift+N** and the **New pane** menu with **Ctrl+Alt+Shift+P**. **↑** and **↓** change the row, **←**, **→** and **Tab** the icon. The name of the selected icon appears below the icons. **Enter** selects a destination or starts the program or tool. **Esc** returns to where you were. To start an agent in a new tab by its name, press **Ctrl+Shift+P** and type its name with `terminal` or `acp`.

To give **Editor** its own tab without starting a shell, select **New tab** in **New pane** and click **Editor**. Each explicit choice creates a new instance, even in a dock that already contains that tool. For example, open two Files panes to follow different sessions, or filter two Sessions lists independently. A shortcut returns to the most recently used instance in this window. To move an editor with its unsaved text, [drag its header](#move-work-to-another-window).

New tabs, splits and program windows inherit the selected terminal’s workspace and current working directory. For example, run `cd src`, then press **Ctrl+Shift+T** to start a second shell in `src`. When a tool tab has focus, GladTerm can use the last open terminal on the window’s original host.

The service reads the working directory of the shell or program that the session started. A child process such as a build can change directories independently. If that program has exited or its directory is unavailable, GladTerm uses the session’s launch directory when it still exists, then the service default. An explicit starting directory takes precedence.

A new shell starts in Terminal. Hidden tabs keep their sessions and drafts. Chat adapters can restart when you return.

### Arrange existing views

To keep a build visible while you switch between the file tree and Git changes, start in the terminal running the build.

1. Hover over **New pane**, choose **Split right**, then click **Files**. A new file tree opens beside your terminal. Any existing tree stays where it was.
2. With **Files** focused, hover over **New pane**, choose **Split below** and click **Git**. Both tools now share the right side.
3. Drag the **Git** header onto the **center** of **Files**. The two tools now share one pane. Click their headers to switch between them. The build stays visible on the left.
4. To see both tools at once again, drag the **Git** header to the bottom edge of that pane and release.

When a terminal has no header beside a split tool, drag the six dots to the left of its session number in the footer. The same drop targets work for pane headers and tools dragged from a pinned dock. Drop in the center to stack views or at any of the four edges to split the destination. Dragging a terminal keeps its session running. Resizing shows the terminal’s columns and rows for one second. Scrolling back shows the history position until you return to the bottom.

Click a pane to focus it, or use the keyboard to avoid sending a click to a TUI. The focused pane has a colored outline. For a terminal, check the session number in its footer. Drag a divider to resize adjacent panes or double-click it to halve that split. Try more commands in **Ctrl+Shift+P**.

- **Split left**, **Split right**, **Split below** and **Split above** each start a new shell in the chosen direction. **Focus next pane** and **Previous pane** cycle through the layout. Use **Ctrl+Alt+K** to bind these commands.
- **Balance splits** halves every divider. **Rotate panes** moves whole panes, keeping each stack together. **Move pane to new tab** takes just the selected view into its own tab.
- **Widen pane**, **Narrow pane**, **Increase pane height** and **Reduce pane height** move the nearest matching divider in five percentage point steps.
- **Last active tab** switches back. **Move tab left** and **Move tab right** reorder the tab strip.

### Move work to another window

Drag a pane header, a dock tab or the six-dot grip beside the session number. The highlight shows where the view will land.

- While you drag, **New tab** and **New window** replace the buttons after the tabs in the title bar. **New tab** gives the view its own tab in this window. **New window** puts it in a separate window that you can move to another monitor. A top-level tab dropped on **New tab** moves as a whole to the end of the tab strip.
- Drop on the tab strip to insert a tab, on a pane edge to split, or on an empty workspace to fill it. A single view dropped in the center of a pane stacks with it. A group of splits dropped there gets its own tab. This also works between windows of the same process. Windows started in separate processes cannot exchange views.
- Fixed docks accept individual tools, including tools from another dock.

| What you drag | What moves |
|---|---|
| A tab in the title bar | The whole tab, with its splits, stacks and selected view. Pinned docks stay in the original window. |
| A pane header or the terminal grip | Only that view. The shell keeps running in the same session. Editor keeps unsaved text. |
| A tool tab in a dock | Only that tool. It leaves the dock and opens in the main area. |

Finish any active text composition or paste review before moving a view. After you send a message in Chat, its pane can move to another window once the agent has received the message, or after 15 seconds. If a file operation is in progress, let it finish and try again. Moving the last view out [closes the original window](#close-panes-and-tabs). The new window can hold tabs, splits and docks of its own. Closing one window leaves the others running.

By default only the [main window’s layout](#restore-a-window) reopens automatically. Save edits before closing a secondary window. To return to a shell later, choose **Keep running** when closing its window and reconnect from **Sessions**. For automation, use `gladterm cli list-windows` to find the ID of each window, even when several share a process.

## Close panes and tabs

Right-click a tab to act on it, even when another tab is active. **Close tab**, **Close other tabs** and **Close tabs to the right** follow your [Closing settings](configuration.md#closing). Choose **Keep running** to reconnect later from [Sessions](#reattach-and-restore) or **End sessions** to stop the programs and delete their terminal history. Press **Esc** to cancel. GladTerm asks before discarding a draft.

The prompt flags sessions that may still be busy and shows the current shortcut for the Sessions pane. Check the total on the red button before clicking it. There is no second confirmation.

The **Detach pane** command (`pane.detach`) always keeps the session alive. Bind `tab.close`, `tab.close_others` or `tab.close_right` to act on the current tab.

**Close tab and session** stops the programs in the tab and deletes their terminal history for everyone. This includes every terminal in the tab, even one hidden in a stack. Reconnect any offline panes and take control of each session first. Save your work and copy any drafts. Review the listed sessions, then click **End session** or **End sessions**, or press **Y** to confirm. **Esc** cancels. If a connection fails, check **Sessions** to see which programs are still running.

When closing a local managed Chat tab with an unsent message, choose **Keep draft & detach** or press **K**. The window keeps just the text in memory. Reattach to the same running session **with control in this window** to continue editing. Another window or a read-only viewer cannot retrieve it. Reattaching sends nothing. If the agent has exited, start one in that shell to restore the draft. If it is a different agent, the footer names the one you wrote the draft for. This option applies only when every affected draft can be kept and no send is pending. Closing the window or ending the session discards the retained text.

Closing the last tab keeps your pinned docks. A window closes by itself when its last tab and dock are closed or moved to another window. A kept draft or an unsaved file keeps it open. The last open window stays. There, choose **New terminal** to start a shell or **Show sidebar** to open **Files**, **Git** and **Sessions** on the left. With docks open, the empty middle offers **New terminal** too if it has the room. Press **Ctrl+Shift+O** to open **Sessions**. Select a session and press **Enter** to reattach, or use **Ctrl+Shift+T** to start a new shell. To [restore a split later](#restore-a-window), close the entire window while the panes are still open.

### Log out of Linux with unsaved work

In GNOME, unsaved work holds back a logout, restart or shutdown that you start from the system menu. This covers edited documents, commit messages, Chat drafts, edits in Settings and running file operations. The question of GNOME lists GladTerm with the reason, for example **Unsaved changes**. Choose **Cancel**, save or discard your work and log out again. GNOME counts down in its question, usually from 60 seconds, and then goes on. **The text is lost if you do not cancel in time.** Work from the last second may not count yet. GladTerm never keeps the computer from sleeping.

| Desktop | What happens |
|---|---|
| GNOME | It asks as above, if GladTerm has an entry in the menu of applications. An AppImage without one is not listed. |
| KDE Plasma on Wayland | It closes every window first, so GladTerm asks its usual questions. If a window is still open after 10 seconds, KDE offers to cancel the logout. Recent versions log out after two more minutes. |
| Others, and KDE Plasma on X11 | Do not rely on a question. Save first. |

These rules come from the source code of the desktops. Nobody has tried them in a real session yet. Nothing protects against a crash, a forced shutdown or a loss of power. A logout does not save the layout. Closing the window does, and [running agents](../agents.md#continuing-after-a-restart) save it about every 15 seconds.

### Reopen a closed tab

Press **Ctrl+Alt+Shift+T** or right-click any tab and choose **Reopen last closed**. Whatever you closed last returns: a tab, a pane of a tab, or a view of a dock. Repeat to go further back. Each window remembers the last 10 of them together, in memory only.

A tab returns to its position with its splits, name and color. A pane or view returns to its stack or split, and a dock to its size. If that place is gone, a terminal gets its own tab and a view its usual dock.

| When you closed it | What returns |
|---|---|
| You kept the session running | The same session. If another window controls it now, you watch it. |
| You ended the session, or it ended later | A new shell in its last folder. Commands do not run again. |
| It held an agent with a conversation | The last conversation, or a new shell if you had quit the agent. This works only if [**Continue agent conversations**](../agents.md) is on. |
| It showed Files, Editor, Git or Sessions | The same folder and what Files followed, and all files of Editor. Text that you discarded is gone. |
| It showed a plugin | The view of an installed plugin. A view from a single Lua file does not return, because that would run its script again. |

A closed SSH tab connects to its host again. If a tab cannot open, for example because its host is out of reach, it moves to the end of the list. A session that you attach in another way leaves the list. So does a view that you open again yourself. Moving a view, `gladterm dock hide` and Sessions of another host add nothing to the list. For a single file closed inside Editor, press **Ctrl+Shift+F4** there. If the last tab closes its window, another open window with the same host can bring the tab back, but not the panes and views closed before it. Closing a whole window forgets its list. Find sessions that still run in [Sessions](#reattach-and-restore). The command line has `gladterm tab reopen`. It skips panes, views and tabs with a terminal on another host and opens the last closed tab that is entirely on this computer. The shortcut and the menu bring back what it skipped.

## Docks and project tools

Use the [**New pane** menu](#launch-a-tab-or-split) to place a tool in a specific tab or split. Use a shortcut or command to find a tool wherever you left it. If the tool is closed, the command opens it in a dock. A tool in a pane belongs to its tab. A pinned dock stays visible when you switch tabs.

| View | Shortcut |
|---|---|
| [Sessions](#sessions-and-notifications) | **Ctrl+Shift+O** |
| [Files](#browse-local-folders) | **Ctrl+Shift+B** |
| [Editor](#edit-a-local-file) | **Ctrl+Shift+K** |
| [Git](#inspect-git-changes) | **Ctrl+Shift+G** |

These shortcuts move the keyboard to the view. **Esc** in Files or Git returns to the terminal. Notifications are not a view: their [list](#read-notifications) opens under the bell in the title bar.

The shortcuts of the window work from every view. A view keeps the keys that it uses itself, such as **Ctrl+Shift+N** for a new folder in Files. Click the terminal first to use the window shortcut for such a key.

### Split a pinned dock

To keep a project visible as you switch between shells, start with a single terminal.

1. Click **New pane**. Files opens on the left, followed by the Git and Sessions tabs.
2. Click a text file. **Editor** opens between Files and the terminal, in the same dock. Files keeps its width if the window has room for both. When you close the last Editor in the dock, the dock returns to the width that it had before. The next Editor there opens as wide as the last one.
3. Focus the terminal and press **Ctrl+Shift+T**. The dock stays in place. Drag its inner divider to give Editor more room.
4. To put Editor below Files, drag the Editor header to the bottom edge of Files. To combine them as tabs, drop it in the center. Right-click the header to move it to the right or bottom dock. GladTerm remembers the place with the layout.

- A single tool has a plain title. Stacked tools share one tab strip in both docks and splits. The tabs of Files, Editor, Git and Sessions show only an icon. Hover over a tab for its name. If several Files, Editor or Git views are open, a number stands beside the icon. Terminals, agents and plugin views keep their names. A lone terminal next to tools keeps its full height.
- Any of the four edges splits a dock pane. You can also drag in a top-level tab containing just one tool. To move one tool out, drag its tab to a split, the empty workspace or the empty part of the tab strip. Other tools stay pinned.
- Docks accept tools only. To combine a tool with Terminal or Chat, click the pin in that tool’s header to unpin its stack into the current tab. Other splits in the dock stay pinned. Click the pin again to share a stack of tools across tabs.
- To choose a specific edge for the stack, select the tool, right-click the top-level tab and choose **Move view to left dock**, **Move view to right dock** or **Move view to bottom dock**.
- Drag the inner edge to resize a dock. Double-click the grip to restore its default size.
- Right-click a dock header to move its active tool to another edge.
- Click **Close view** to remove just the selected view. Middle-click a view tab to close it directly. Closing the last view removes the dock.
- To open a [custom Lua view](../extensions/README.md#dock-views), press **Ctrl+Shift+P** and search for the view by name.

### Browse local folders

Open **Files** with **Ctrl+Shift+B**. Choose a starting directory with `gladterm open --cd "$PWD"`. Files, Editor and Git use the desktop computer's filesystem, also while a terminal of another host is in front. For a [mounted remote folder](remote.md#open-a-mounted-remote-folder), the name of the host stands before the path, or above it in a narrow pane. Hover over the path to read all of it.

The footer shows the selected entry’s Unix permissions in symbolic and octal form. For files it also shows the size. Hover for the exact byte count. Selecting a folder never adds up the files in it. A symbolic link has a link icon. Click the entry to open its target.

Large folders show an initial batch while Files finishes sorting the full list in the background. Files watches expanded folders while visible. If your filesystem cannot report changes, click **Refresh** to reload the tree.

#### Go to a folder

- Click the path or press **Ctrl+L** inside Files. This also opens the [folder menu](#change-the-project-of-files-and-git), which closes when you type. Type an absolute path, a path relative to the displayed folder, `~` or `~/src`. Spaces and line breaks around a pasted path are ignored, also in Editor. Press **Enter** to open it. A file path opens its parent in Files and the file in Editor. **Esc** restores the current address. While the terminal has focus, **Ctrl+L** stays with the running program.
- Use the arrows at the left above the address for **Back**, **Forward** and **Parent folder**. The address field also accepts **Alt+Left**, **Alt+Right** and **Alt+Up**. Each Files pane remembers its own last 128 locations. Click the circular arrow beside **Parent folder** to refresh the tree.
- If a folder cannot be opened, the current tree stays. Correct the address and press **Enter** again, or click elsewhere to restore the address.
- Changing the address does not run a shell command. The shell stays in its current directory. To move it too, [change the terminal directory](#change-the-terminal-directory).

#### Open and select

- Click a file to show it in Editor. The keyboard stays in Files, so **Delete**, **F2** or **Ctrl+C** act on the selected file and typed text never reaches the document. Double-click it, press **Enter** or choose **Open in Editor** to go to Editor. If Editor is a tab behind this Files pane, or in another tab of the window, a click prepares the document there and Files stays in front.
- Click a folder to expand it. Right-click it and choose **Set as root folder**, or press **Enter**, to make it the root of this tree. If Files follows a terminal, it stops following.
- Right-click a file or folder to copy its path, relative path or name. **Copy file tree** in a folder’s menu [copies its structure as text](#copy-a-file-tree).
- Choose **Open containing folder** to see the parent in the desktop file manager, or **Open with default app** to open the entry itself.

#### Use the menu of the root folder

- Click **Folder actions**, the three lines at the end of the address, or right-click this button or blank space. The menu has the commands of any folder except **Set as root folder** and **Copy relative path**.
- **Cut**, **Copy**, **Rename…**, **Duplicate**, **Move to…** and **Move to Trash…** have no shortcut for the root folder. These commands and **Copy name** are off for the top of a file system, such as `/`.
- After a rename or move, Files shows the folder at its new place. After **Move to Trash…** it shows the parent folder and no longer follows a terminal. **Duplicate** puts the copy beside the root folder and says where.

#### Create, rename, copy and paste

- Choose **New file** or **New folder** from the context menu. A folder creates the entry inside it. A file creates a sibling. Choose them from **Folder actions** to act on the root folder, even if the tree is empty or a subfolder is selected. Type a single name and press **Enter** to create it or **Esc** to cancel.
- Right-click an entry and choose **Rename…**, or press **F2** with the selection in Files. Type a name and press **Enter**. For a file, only the part before the extension is selected, so the extension stays. Press **Ctrl+A** to replace the entire name or **Esc** to cancel. Editor keeps an open document on the new path.
- Choose **Copy** or **Cut**, then right-click a destination folder and choose **Paste**. On a file, Paste targets its containing folder. On blank space it pastes into the current root. Files panes in the same GladTerm process share a clipboard, even across windows. Cut leaves the original in place until Paste succeeds. Pasting cut folders asks first.
- An existing entry is never overwritten.
- Folder copies include hidden files and preserve nested symbolic links as links. Special files such as sockets prevent the copy. Copies keep modification times. If GladTerm detects a change during copying, it warns you to check the copy. Copying many small files to a network drive takes longer, because GladTerm waits until the drive has stored each one.
- Click **Cancel** next to **Updating files…** to stop a copy and remove its partial files. Closing the window also cancels a copy in progress.

#### Drop files into GladTerm

Drop a file from your desktop's file manager on a GladTerm window to open it in Editor. The highlight shows where, as when you [move a view](#move-work-to-another-window):

- An edge of a pane, also in a dock, splits it and shows the file in a new Editor. A pane without room for a split has no highlight at its edges.
- The center of an Editor opens the file there. The center of any other pane stacks a new Editor on it.
- Between two tabs in the title bar, on **New tab** or on an empty workspace, the file gets a tab of its own. On **New window** it gets a window.

Drop several files to open them together, at most 20 at once. A dropped folder goes to the same places in Files instead of Editor. If files and a folder come together, the files take the place and the folder opens in the usual Files pane. A file can be open in several Editors, which share its unsaved edits.

The original file stays where it is and terminals receive nothing. The path is always on this computer, even while a tab shows a remote host. Editor takes the keyboard. On Wayland, some desktops leave it with the file manager until you click GladTerm.

You can drag files and folders out of a Files pane to the same places. Over a Files pane of the same window they [move](#move-entries) instead.

#### Drag files to another program

- Drag an entry or a selection out of the window to give it to another program, such as the upload field of a browser, a chat, a file manager or another editor. The pointer has to leave the GladTerm window first, so a maximized window leaves no way to a program behind it. **Esc** cancels.
- The program always gets a copy, and the original stays where it is. A program that can only move files gets nothing. In another GladTerm window, the files open as if they came from your file manager.
- Some entries stay inside GladTerm: files that no longer exist, special files such as sockets, and everything in a network folder or a folder that a program provides with FUSE, such as SSHFS. This includes links that lead there.
- A sandboxed program, for example from Flatpak, can only open files in folders that it may read.

#### Move entries

- Drag an entry or a selection onto a highlighted folder to move it. You can drag between Files panes in the same window. Drop on a file to move to the folder that contains it. Drop on the address bar or on an empty place to move to the root of the current file tree. If the list has no empty place, a strip with the name of the root folder appears below it during a drag. Hold the pointer near the upper or lower edge to scroll the list. A very short drag does nothing, and **Esc** cancels a drag.
- A question first shows the names, the old folder and the new one. It starts at **Cancel**. Click **Move** or press **Tab** then **Enter** to confirm.
- For a destination outside the tree, choose **Move to…**, enter a folder path and press **Enter**.
- After a move by drag, **Paste** or **Move to…**, a note above the footer says what moved where. **Undo** moves the same entries back. If something else has taken an old place, or an entry was replaced or moved again, nothing moves and Files says why. Saving a file in Editor also replaces it. The note stays until the next move or until you close it.
- Moving requires the same filesystem. To cross filesystems, copy first and verify the copy. Moves cannot be canceled.
- Moves, renames and copies need a destination filesystem that supports atomic rename without overwriting existing entries. If it lacks this support, GladTerm leaves the original in place. Use your file manager instead.

#### Protected folders and Trash

- Your home directory, the folders in `~/.config/user-dirs.dirs` such as Desktop and Documents, and `~/.config`, `~/.local` and `~/.ssh` have extra protection. Files always asks with a warning before it moves, renames or trashes one of them or a folder that contains one.
- Choose **Move to Trash…** and review the path. The dialog initially selects **Cancel**. Click **Move to Trash** or press **Tab** then **Enter** to confirm. Save or discard edits in any open Editor before moving a file or its parent to another folder or to Trash. If Trash is unavailable, the operation fails without deleting the original. Use your desktop file manager to restore an entry.

#### Change the terminal directory

At a local shell prompt, right-click a folder, or open **Folder actions** for the root folder, and choose **Change terminal directory**. Without a [startup script](../startup.md#marks-of-prompts-and-commands), new default Bash and Zsh tabs change directories immediately through a shell key binding. Text at the prompt stays unsubmitted. Both shells refresh the prompt immediately. The displayed directory follows your shell prompt settings.

If you see paste review in an older or custom shell, start with an empty prompt, check the destination, confirm the paste and press **Enter**. Alternatively, open a new default tab for one-click changes.

#### Icons, list and details

Click the view button above the address, or press **Alt+V** in the file tree to use its menu with the arrow keys, **Enter** and **Esc**. The button shows the icon of the current view. The command palette finds the views as **Files as icons**, **Files as a list** and **Files as a table**.

- **List view** is the tree. It reads only names, unless you sort by something else.
- **Detail view** adds columns to the tree. Click a title to sort by it and again to reverse the order. A small triangle marks the sorted column. Drag the right edge of a title to change the width. Drag a title onto another one to move the column. Hold **Shift** and turn the wheel to scroll sideways. Right-click the titles to choose columns for general properties, documents, images, audio and video. **Default columns** brings back **Size** and **Modified**.
- **Icon view** shows one folder at a time with large icons. Pictures, PDFs, videos and fonts show a small preview, some of them with the [tools for other formats](#preview-other-formats). Click to select, double-click to open. The arrow keys move in all four directions. Hold **Ctrl** and turn the wheel to change the size of the icons.

The size of a folder is its number of direct entries, for example **12 items**. Numbers in names sort by value, so `file2` comes before `file10`. **Sort by** orders all three views and keeps **Folders first** unless you turn it off. **Ctrl+H** hides or shows names that start with a dot, and **Alt+I** files that Git ignores. Each pane keeps its own view. New panes start with the last choice.

With **Show ignored files** off, Files leaves out what the rules of Git exclude, such as `target/` or `node_modules/`. The `.gitignore` files, `.git/info/exclude` and your global ignore file count. A tracked file stays visible even if a rule matches it. The list follows changes of the rules in the project. After a change of your global file, refresh the tree. If you open an ignored folder as the root, its files appear. A folder whose own `.gitignore` excludes everything in it, such as `.venv/` or `.ruff_cache/`, is hidden too, unless it holds a tracked file or is a repository of its own. If Git cannot read a repository, its files stay visible. Outside a repository the switch changes nothing.

#### Find, duplicate and inspect entries

- Type the start of a name to jump to it. Repeat a letter to go on to the next name with it. Input methods work here too.
- Press **Ctrl+F** for **Filter names**. Only names that contain the text stay, with the folders that lead to them. The filter covers the folders that are open. **Enter** or **Down** returns to the tree, **Esc** removes the filter. Opening another root removes it too. A selected entry that the filter hides is not selected until its name shows again.
- **Duplicate**, or **Ctrl+D**, copies the selected entries beside themselves as `name copy.ext`, then `name copy 2.ext`. It never overwrites a file.
- **Properties**, or **Alt+Enter**, shows the type, full path, link target, size, dates, owner, group, permissions, further hard links, inode, tags, download address and Git status of an entry. Below them comes what the contents tell. Values that a file does not have are left out. Scroll with the wheel, the arrow keys, **Page Up**, **Page Down**, **Home** and **End**. Click a value to copy it, or reach it with **Tab** and press **Enter**. For a folder, click **Calculate** to add up everything in it. **Cancel** or closing the dialog stops this. In a terminal, `gladterm file properties` prints the same values, with `--total` for a folder and `--checksum` for a file.
  - Images, also HEIC photos: size, orientation, colors and color profile, and from the Exif data of a photo the date, camera, lens, exposure, flash, software, artist, copyright, description and GPS position. GladTerm never looks up the position.
  - Audio and video: tags, duration, size of the picture, container, codecs, sample rate, channels and the languages of subtitles. Most of it needs FFmpeg.
  - PDF documents: title, author, subject, keywords, programs, dates, pages and version. This needs Poppler.
  - Office documents (`.docx`, `.xlsx`, `.pptx`, `.odt`, `.ods`, `.odp` and their templates): title, author, last editor, subject, keywords, description, program, dates and the number of pages, words, sheets or slides, as far as the program saved them. Documents above 128 MB, and the old `.doc`, `.xls` and `.ppt` files have no such section.
  - Texts: encoding, line endings, lines, words and characters. Above 4 MB, only the encoding.
  - Archives: format, number of files and folders, unpacked size, compression and whether they are encrypted. Listing stops after 5 seconds, so a large compressed tar may show only its format.
  - Fonts: family, style, version, designer, copyright, license, weight, axes of a variable font, number of fonts in the file, writing systems, number of characters and glyphs, and whether it is monospaced or colored. Compressed WOFF and WOFF2 files can have up to 32 MB.
  - Programs and libraries for Linux, macOS and Windows: format, system, processors and whether they are 32-bit or 64-bit.
  - On a network drive, only the general properties appear, because reading the contents could take long.
- Click an empty place to select nothing. The footer then shows the free space of the file system. In the icon view, drag from an empty place to select with a rectangle. Hold **Ctrl** to add to the selection.

#### Checksums of files

A checksum shows whether a download is complete and unchanged. Choose **Checksums…** in the menu of a file, or in the menu of the Editor.

- **One file.** The window calculates the checksums at once. Select others and click **Calculate**. GladTerm remembers the selection, separately for one file and for several. **Reset** restores the defaults and calculates again. Click the copy button beside a value to copy it.
- **Compare.** Paste the checksum from the website, or an `ed2k://` link, into the field at the top. When pasting a list, keep one entry per line so GladTerm can match the full filename, including spaces. GladTerm recognizes the algorithm by the length and calculates it even if it is not selected.
- **Several files or a folder.** **Create** makes a list of all files, also of those in folders. **Copy list** or **Save list…** gives you the format that `sha256sum` and similar programs read. CRC32 gives an `.sfv` file and ED2K gives eMule links. Several algorithms share one list.
- **Verify.** Choose **Verify checksums…** in the menu of a list such as `SHA256SUMS`, `app.iso.sha256` or `files.sfv`. The window shows files that are different, missing or not readable. Select **Show all files** to see the others too. Names that lead outside of the folder of the list are never read.

Use SHA-256 if you have the choice. A crossed-out shield marks algorithms that are not secure. MD5 and SHA-1 still help to compare a file with an older list, but somebody can make a different file with the same value. CRC32, CRC32C, CRC64, Adler-32 and XXH64 only find accidental damage.

#### Extract and compress archives

Right-click an archive and choose **Extract**. Editor has the same three buttons above the list of an open archive.

- **Extract to “NAME” folder** makes a folder with the name of the archive beside it. An archive that already holds everything in one folder of that name gives you that folder, not a second one around it.
- **Extract here** puts the entries beside the archive.
- **Extract to…** asks for a folder with the folder dialog of your desktop.

An encrypted archive asks for its password, and again after a wrong one.

A ZIP file from an older program, or from Chinese or Japanese Windows, often does not say how its names are written. On Linux and macOS, GladTerm then finds the encoding from all these names together, such as GBK or Shift_JIS, and shows and extracts readable names. A few short names can lead to a wrong guess. The files are complete then too, only their names are not readable. A name that has no meaning in the encoding stays as it is. On Windows, 7-Zip uses the encoding of the system.

To make an archive, select files and folders, right-click them and choose **Compress…**. Type a name and choose **ZIP**, **7z**, **tar.gz**, **tar.xz** or **tar.zst**. The new archive goes beside the entries, or into the folder that contains all of them. A ZIP or 7z archive can have a password. Both use AES-256, which the Windows Explorer cannot open in a ZIP archive. ZIP archives always show the names inside. For 7z, **Hide file names** encrypts them too. A ZIP password has up to 99 letters, digits and symbols of a US keyboard. **tar.zst** appears if `zstd` is installed.

**Fast**, **Normal** and **Smallest** choose between a quick result and a small file, for every format. Smallest can take many times longer than Normal. For 7z and tar.xz, Smallest needs up to about 700 MB of memory. Normal can use up to 60% of the memory of a computer with many processors.

Nothing is ever overwritten. If a name is taken, the new entry gets a number, as in `name 2.ext`. If two files inside a ZIP, 7z or RAR archive have the same name, both arrive, the later one as `name_1.ext`. On macOS and Windows this includes names that differ only in upper and lower case, such as `README` and `readme`. In a tar archive, a later file replaces an earlier one of the same name, on macOS and Windows also if only the case differs, because that is how tar stores updates. The strip above the tree shows the work and has **Cancel**. The result appears only when it is complete. After **Cancel** or an error while unpacking, nothing stays behind. If **Extract here** or **Extract to…** fails later, while it puts several finished entries in their place, those already there stay, and the message names up to three of them. Remove them before you try again, or they arrive twice. If GladTerm itself is killed, a hidden folder named `.gladterm-archive-` with some more characters can remain. You can delete it.

GladTerm treats every archive as untrusted:

- An entry cannot leave the folder it is extracted to.
- Symbolic links that lead out of the folder are left out. So are links to other links whose target does not exist, links to a name that the folder has already, links with a name that two entries of a ZIP file get when GladTerm makes old names readable, and on Windows names that the system does not allow. A message names them.
- Programs lose their setuid and setgid bits.
- A tar archive with devices, with `..` in its names or with hard links to files outside is refused as a whole, with nothing extracted. On Windows, names with `..` go inside the folder, hard links to files outside are left out with a message, and a device becomes an empty file.
- An archive is also refused as a whole if a link that 7-Zip refuses has a line break or ` : ` in its name or target, or if 7-Zip refuses very many links.
- An archive can unpack to far more data than its own size, so check the free space before you extract one from an unknown source. A compressed tar archive needs space for the unpacked tar as well as for its files.
- On Windows, links in an archive need the right to create symbolic links, for example from Developer Mode.

On Windows and macOS, files from a downloaded archive keep its mark, so the system still checks programs among them before they start.

GladTerm gives passwords to 7-Zip through a pipe, never on a command line where other programs could read them. Scripts can use [`gladterm file extract` and `gladterm file compress`](../cli.md#files-editor-and-git).

The packages of GladTerm include the official 7-Zip, and GladTerm uses no other one. On Windows it also reads the formats based on tar. Linux and macOS use the `tar` of the system for them. On Linux it needs `gzip`, `bzip2`, `xz` or `zstd` for the matching format.

#### Copy a file tree

Click **Folder actions** at the end of the address and choose **Copy file tree** to copy the root folder. To copy another folder, right-click it and choose the same command. The last button above the address, **Collapse all folders**, closes every open subfolder.

The text looks like the output of `tree`, with folders first as in Files. It covers the folders on disk, including collapsed ones. It includes hidden entries, even while Files hides them, but leaves out `.git` and everything excluded by Git ignore rules, such as `target/` or `node_modules/`. Outside a repository, `.gitignore` files still apply. A folder you copy by itself appears even if a rule excludes it. A symbolic link appears as `name -> target` and is not followed. A folder that cannot be read shows its error.

The list stops at 20,000 entries or 64 levels of folders and says so in its last line. A message above the tree confirms the copy with the number of entries. Closing the pane cancels a copy in progress.

#### Git badges and selections

**Git status.** In a working tree, a green **A** marks added or untracked files, amber **M** marks modifications or renames, and red **U** marks conflicts. Folders summarize changes below them. A red **D** followed by a number counts deleted files. The marks in the footer cover the whole displayed tree. For example, **D2** means Git reports two deletions.

Status loads in the background. Badges can be absent if Git is unavailable, the repository uses clean or process filters or defines hooks in its Git configuration, or the status query times out or returns more than 256 KiB. Check `git status` in the terminal for the full list.

**Selecting several entries.** Ctrl-click to toggle a file or folder. Shift-click or hold Shift while navigating with **Up**, **Down**, **Home** or **End** to select a range. **Ctrl+A** selects all listed rows, including expanded children. **Esc** returns to a single selection. The footer shows the selected count, common permissions or **Mixed**, and the total size of individually selected files.

Right-click any selected row to act on the group. Copied names or paths appear one per line in tree order. Copy, cut, drag, **Move to…** and **Move to Trash…** process a selected folder and its descendants once. A name conflict detected before transfer stops the batch. If a later error or cancellation interrupts a batch, already completed entries remain at the destination. Check both folders before retrying.

#### Files shortcuts

Use **Up** and **Down** to select an entry without opening it. **Right** opens a folder in the tree. **Left** closes it or selects the parent. **Home** and **End** jump to the first and last entries. **Page Up** and **Page Down** move by one screen. The shortcuts below work in the file tree and its context menu. When editing a name or path, clipboard shortcuts operate on text.

| Action | Shortcut |
|---|---|
| Open a file in Editor or make a folder the root | **Enter** |
| Change the terminal directory to the selected folder | **Alt+T** |
| Open with the default app | **Ctrl+Enter** |
| Show the containing folder | **Alt+R** |
| Go back, forward or to the parent folder | **Alt+Left**, **Alt+Right** or **Alt+Up** |
| Show or hide hidden files | **Ctrl+H** |
| Show or hide files that Git ignores | **Alt+I** |
| Filter names | **Ctrl+F** |
| Choose the view or sort | **Alt+V** |
| Open the menu of the selected entry, or of the root folder if nothing is selected | **Menu** or **Shift+F10** |
| Duplicate | **Ctrl+D** |
| Show properties | **Alt+Enter** |
| Find AI conversations related to one file | **Alt+H** |
| Copy the full path, relative path or name | **Ctrl+Shift+C**, **Ctrl+Alt+C** or **Alt+C** |
| New file or folder | **Ctrl+N** or **Ctrl+Shift+N** |
| Cut, copy or paste an entry | **Ctrl+X**, **Ctrl+C** or **Ctrl+V** |
| Rename or move to another folder | **F2** or **Ctrl+M** |
| Review moving the entry to Trash | **Delete** |

#### Find related conversations

Right-click a single file in **Files** or the text in **Editor** and choose **Related conversations**. You can also press **Alt+H** in either view. In Git's **File changes** list, click the robot next to a path.

GladTerm looks through local Claude Code, Codex, OpenCode and Antigravity histories for edit requests targeting that path. Select a result to read the original prompt. A tool call can fail or be declined, so a match alone cannot tell you who changed a file or created a commit. This search does not start an agent.

#### Choose an editor for a file tree

In **Files**, click the editor icon above the address. **Most recent editor** opens files in the last editor you used, creating one if needed. To keep two file trees independent, choose a specific editor for each tree. With several editors open, match their numbers to the pane or tab headers. The list also shows their current filenames.

You can choose an editor in another window in the same process. Moving that editor keeps its link. Closing it returns the tree to **Most recent editor**. Separate app processes have separate editor lists.

#### Follow a terminal

When you open Files beside a local terminal, with **New pane** or **Ctrl+Shift+B**, the tree follows the active terminal of this window. It goes along when you switch to another terminal tab or split. In a tab without a local terminal, such as an SSH session, it stays with the last one. Files in a tab or window of its own has no terminal beside it and follows the session from which you opened it. With no terminal selected, **New pane** and **Show sidebar** start at `/` (the system drive on Windows). Files that opens for a certain file or folder, for example with **Show in Files pane**, stays in that folder. Moving an already open Files pane keeps what it follows. If it moves to a window without a terminal, it stays with the last one. **Ctrl+Shift+B** also brings back the choice of a pane you closed. A restored window opens Files in its last folder.

The icon before the path shows this. Click it to open the [folder menu](#change-the-project-of-files-and-git) and change it.

| Icon | Behavior |
|---|---|
| Pin | The folder is fixed. Switching tabs and running `cd` leave it alone. Going to another folder in Files also fixes it. |
| Terminal | **Active terminal in this window.** The folder changes when you focus a different local terminal tab or split in this window. |
| Terminal with a number | One of the terminals under **Session (PTY)**, by its number. It can be in another window or detached. Files follows it until the session ends or you change the choice. Then the last folder stays. |

Open the menu again to see newly started sessions. Following a session only reads its working directory. It leaves the shell detached or under its existing controller. **Change terminal directory** still targets the selected terminal in the Files window.

While Files is visible, it checks the working directory of the program in the foreground once a second. It follows Claude Code or Codex when the agent itself changes directories, but not a command that the agent runs in another directory. Terminal output never sets a local path. SSH and custom sockets cannot supply a local directory. For an SSH terminal, use [Files on the host](remote.md#look-at-files-on-the-host). Follow only trusted projects, particularly with Git views open. Open editor documents keep their own paths when Files changes folders.

### Search a project

Press **Ctrl+Alt+F** to open **File**. Type a name or some text. GladTerm lists matching files and folders first, then matching lines inside files. Press **Alt+1** to toggle **Search filenames only**. Try `src/main` for a relative path or `*.rs` for a filename pattern.

Click the path or press **Ctrl+L** to open the [same folder menu as in Files](#change-the-project-of-files-and-git), or type an absolute path or one starting with `~/`. Here the choice changes only Search. The first search takes the folder, or the terminal to follow, from the Files pane you used last. After that, **File** and **AI conversations** each [remember their own](terminal.md#what-search-remembers). To search [all indexed folders](index.md), press **Alt+A**. Press it again to return to one folder.

- Use **Alt+C** to match case, **Alt+W** for whole words and **Alt+R** for regular expressions. Narrow the results with **File pattern**, for example `*.md` or `src/**/*.{js,ts}`.
- **Alt+H** includes hidden files and **Alt+I** includes files excluded by ignore rules. You may need both for a hidden, ignored file.
- Each matching line appears once. Search includes unsaved text from editors in this app process. For files open in segments, it uses the saved copy.
- To [replace matching text](replace.md) in one folder, turn off **Search filenames only** and **All indexed folders**, then choose **Replace**. The preview includes only matches inside files. The replacement text is remembered, but the next search always starts without **Replace**.

Use **Up** and **Down** to select a result. Press **Enter** to open a folder in Files or jump to a match in Editor. Both open in the main window and [the search window](terminal.md#scroll-and-find) stays. **Ctrl+Shift+C** copies the full path of a file or folder. Press **F5** to refresh and **Esc** to go back. If you reach 2,000 results, narrow the folder or query.

To search [saved messages of Claude Code, Codex, OpenCode and Antigravity](../agents.md#search-saved-conversations), press **Ctrl+Alt+A** for **AI conversations**. In that section, **Alt+A** includes all local projects.

File searches stay on the selected filesystem. Choose a mounted folder directly to search it. GladTerm skips symbolic links and `.git` entries. Content search reads UTF-8 and BOM-marked UTF-16, skips binary data and reports incomplete scans if a file cannot be read or a single line exceeds 32 MiB.

### Edit a local file

Choose a file in **Files**, or open **Editor** with **Ctrl+Shift+K**. A new Editor opens in the left dock, to the right of Files. [Drag it](#split-a-pinned-dock) to any other place. In Editor, press **Ctrl+L** to enter a path such as `~/src/main.rs`. Relative paths start in the editor’s working folder. Initially this comes from Files or the workspace. **Enter** opens the file and sets its parent as the editor’s working folder. Files keeps its own location.

Click the Editor address or press **Ctrl+L** to see the last 100 files opened across all windows, newest first. The list skips the current file. Scroll for older files or type part of a filename or folder to filter the list. Matching ignores case. Click a file or select it with **Up** or **Down** and press **Enter**. With no selection, **Enter** opens the path you typed. **Esc** closes the list, then a second **Esc** restores the previous address. Choose **Clear history** at the bottom to clear the list for all windows. The list is kept in `~/.local/state/gladterm/recent-files.json`, which only your account can read.

Files with a [bookmark](#bookmark-folders-and-files) come first in this list. **Clear history** keeps them.

Without a file, Editor is an empty document that you can type in right away. **Save** asks for a path and never replaces an existing file. Once it contains text, closing it asks whether to save, as with any edited file.

Editor opens text, binary data as hex and supported pictures as images. If a file has two views, a switch beside the path selects one: **Text** or **Image** for SVG, **Hex** or **Image** for other pictures, **Hex** or **Player** for [sound files](#play-a-sound-file) and [videos](#play-a-video) and **Hex** or **Preview** for the [formats below](#preview-other-formats). Click a file once to preview it. Selecting another file replaces that preview. Double-click a file in Files or start editing to keep the document open. A document tab strip appears when you open a second file. An italic title marks the preview and a dot marks unsaved changes. Each document keeps its own selection, scroll position and undo history.

Click a document tab to return to it. Middle-click a tab or press **Ctrl+F4** in Editor to close a document. **Ctrl+Shift+F4** reopens the last closed file from disk. Press **Ctrl+S** or click **Save** to write the current document. **Discard** asks for confirmation before reloading the file from disk. Nothing is saved automatically.

Open another **Editor** from **New pane** and enter the same path to work on two sections side by side. Editors in the same GladTerm process share text, hex edits, undo history, encoding and save status for the same file. Each view keeps its own cursor, selection and scroll position. Saving or discarding edits affects both views.

When you close the last view of an unsaved document, GladTerm asks whether to save. Closing several editors or the window prompts once per unsaved document. Check the filename and full path before deciding. Drag the dialog by its header to see the file underneath. **Enter** saves and continues, **Don’t save** continues without writing to disk and **Esc** returns to the editor. If something changes behind an open question, GladTerm asks about that too before it closes anything. If a save fails, the dialog shows the error and keeps your edits. If you also have running terminal sessions, GladTerm handles the file first, then follows your [closing preferences](configuration.md#closing).

To edit a repeated name, press **Ctrl+D** to select the word and press it again to add the next occurrence. **Alt+click** adds a caret. See [multiple selections](editing.md#multiple-selections-in-the-file-editor) for regular expressions and undo. The editor highlights matching brackets near the caret and draws indentation guides using the current syntax window.

For tracked UTF-8 files, the marks beside line numbers compare the current text, including unsaved edits, with Git’s staging area. Green marks additions, yellow marks replacements and a short red bar marks removed lines. These marks appear after a brief pause. The comparison skips files over 1 MiB or 32,768 lines and hides marks if the diff takes too long. Larger files remain editable.

#### Open files with GladTerm

Your file manager can open files in GladTerm. Right-click one or more files and look for **GladTerm** under **Open with**. From a shell, use `gladterm edit FILE...`.

- Files open in Editor and a folder opens in Files, in the GladTerm window that you used last. If an Editor is on the screen, the files open there, otherwise in a new tab. A file that is already open there comes to the front with its edits.
- Without a window, GladTerm starts with only these files. This window never replaces your [saved layout](#restore-a-window).
- Up to 20 files and one folder open at once.
- GladTerm shows a file and never runs it, even if it is a script. Nothing is typed into a terminal.

GladTerm does not make itself the default program. Only a desktop without a chosen text editor can pick it for text by itself. To always use it for a type of file, choose it yourself:

| System | Steps |
|---|---|
| GNOME | Right-click a file, choose **Open With…**, select **GladTerm** and turn on **Always use for this file type**. |
| KDE Plasma | Right-click a file, choose **Open With → Other Application…**, select **GladTerm** and turn on the option that remembers it for this type. |
| macOS | Select a file, press **Command+I**, choose **GladTerm** under **Open with** and click **Change All…**. |
| Windows 11 | Right-click a file, choose **Open with → Choose another app**, select **GladTerm** and click **Always**. |

On Linux and macOS, GladTerm is suggested only for plain text and types based on it, such as source code. For anything else, such as pictures, choose it from the list of all applications. The Windows installer adds it for every type. The portable ZIP registers nothing, and an AppImage appears only once it has a menu entry.

If a file cannot open, the others still do. The window or a notification of the desktop tells you why.

#### Work with text

Double-click an identifier to select it, including digits and underscores. In `src/main.rs`, double-clicking `main` selects just that name. Spaces, slashes and punctuation separate words.

With no selection, **Ctrl+C** copies the current logical line and **Ctrl+X** cuts it. Both work across soft wraps. Use **Ctrl+Z** to undo a cut. With a selection, the commands affect only the selected characters.

Press **Ctrl+/** to toggle comments on the current line or all lines touched by a selection or an extra caret. The editor uses the language shown in the status bar. For example, it inserts `//` in Rust, `#` in Python and paired markers in CSS and HTML. Press the shortcut again to uncomment or **Ctrl+Z** to undo the whole edit. Plain text, strict JSON and unknown languages stay unchanged.

Click a line number to select the entire source line, including its line ending. Wrapping keeps a single line number. Choose **Copy path & line #** from the text menu to copy the full path with the right-clicked line, such as `/project/main.rs#L2`. When the selection spans several source lines, the command copies the selected range, such as `/project/main.rs#L2-L18`. A last line without selected characters is left out. The menu preserves your selection. Press **Ctrl+Shift+C** in the text editor to copy the same kind of reference using the caret or selected lines.

The current line is highlighted, also when it is wrapped or empty. Right-click text in the editor to undo, redo, cut, copy, paste, select all, find, go to a line or save.

**Page Up** and **Page Down** move the text and the cursor by one screen. Hold **Shift** to select up to there. **Up** and **Down** keep the column across shorter lines.

**Tab** indents and **Enter** carries the current indentation to the next line. The status bar below the text offers these controls.

| Control | How to use it |
|---|---|
| Line and column | Click the position or press **Ctrl+G**. Enter a line number starting at 1 and press **Enter** to move to its start. |
| Find | Click the magnifying glass or press **Ctrl+F**. A single-line selection fills the search field. All matches are highlighted while you type, and the current one stands out. Search matches exact text including case by default. Toggle **Match case** with **Alt+C**, **Whole word** with **Alt+W**, or **Regex** with **Alt+R**. Select text before opening Find and press **Alt+L** to limit the search to that selection. **Enter** or **F3** selects the next match. **Shift+Enter** or **Shift+F3** selects the previous one. Search wraps. **Esc** returns to the editor with the match selected. |
| Replace | Press **Ctrl+H**. Enter a search pattern and press **Tab** to move to the replacement. **Enter** there replaces the current or next match. **Ctrl+Alt+Enter** replaces all matches in one undo step. Regex searches run line by line and support capture references such as `$1`. Press **Esc** to return to the editor and **Ctrl+S** to save. |
| Wrap lines | Press **Alt+Z**, click the wrap icon beside Find or right-click text and choose **Wrap lines**. The highlighted icon means wrapping is on (the default). Turn it off to scroll horizontally with fixed line numbers. All three controls immediately save the same **Wrap lines in text editor** preference found in **Fonts & layout**. Wrapping never adds line breaks to the file. |
| Language | Click the language or press **Ctrl+Shift+Y**. Search by name or extension, select with the arrow keys and press **Enter**. **Auto** uses the filename or a script's interpreter. **Text** turns highlighting off. The choice applies only to the current editor. |
| Encoding | If the text looks wrong, click the encoding before editing, choose **Reopen** and select the correct encoding. **Refresh** restores automatic detection. To change the encoding on disk, choose **Convert**, select an encoding and save. If saving would lose characters, choose UTF-8. With some older encodings, saving could change bytes that you did not edit. GladTerm then refuses. Choose **Convert** and UTF-8, or select the same encoding there to save anyway. Undoing all edits withdraws that choice. |

The encoding menu offers UTF-8, UTF-16LE and UTF-16BE with or without a byte order mark, plus GBK, GB18030, Big5, Shift_JIS, EUC-JP, EUC-KR, windows-1252 and windows-1251.

Point at the menu button at the right end of the address bar, click it or press **Alt+M** in Editor. Choose a command with the arrow keys and **Enter**, or press **Esc** to close the menu. The commands work for every file in Editor, including images, PDFs and files without a preview.

- **Open with default app** opens the file outside of GladTerm. The other app reads the file on disk, so save your edits first.
- **Show in Files pane** selects the file in the Files pane you used last in this window, preferring a visible one. Without a Files pane, it opens one in the left dock. If the file is inside the current folder, the pane keeps that folder and what it follows. Otherwise it stops following a terminal and shows the root of the file’s Git repository, or the parent folder outside a repository. Hidden and ignored files appear like any other, unless you turned them off in the view menu. Files does not list the contents of `.git` inside a project, so the pane says so and leaves the folder unchanged. For a file opened through a symbolic link, it selects the target.
- **Open containing folder** shows the file in the system file manager. Desktops with the file manager portal select the file. Others open its folder.
- **Properties** shows the same dialog as [in Files](#find-duplicate-and-inspect-entries). It describes the file on disk, so save your edits first.

A line at the bottom of every viewer sums up the file, such as `4032 × 3024 · HEIC · 2.1 MiB` for a photo or `ZIP · 128 files · 35.0 MiB unpacked` for an archive. The **…** button beside it also opens **Properties**. For a text, the button is beside the line and column. The preview of Markdown has neither.

#### Read Markdown

Open a `.md`, `.markdown`, `.mdown` or `.mkd` file and click **Preview** in the address bar to read it as a document. Click **Code** to edit the source. Every document opens in Code and keeps its own choice until you close it. Preview follows unsaved edits and changes on disk. A new picture beside the document appears by itself. Any other new or changed picture appears while its folder is open in Files.

Preview covers GitHub Flavored Markdown: tables, task lists, alerts, footnotes, emoji names, highlighted code with a copy button and the HTML common in README files, such as centered pictures and `<details>`. It draws `$…$`, `$$…$$` and `math` blocks as formulas and `mermaid` blocks as diagrams. If one of them has an error, its source appears with the reason.

- Scroll with the arrow keys, **Page Up**, **Page Down**, **Space**, **Home** and **End**.
- Drag to select text across paragraphs and press **Ctrl+C**. Double-click selects a word and a triple click selects the block. **Ctrl+A** and **Ctrl+C** copy the Markdown source of the whole file.
- **Ctrl+F** switches to Code and opens Find there.
- Click the box of a task to check or clear it. This edits the file like a change in Code: **Save** and **Discard** appear, **Ctrl+S** saves and **Ctrl+Z** takes the last edit back. Boxes inside a table do not react.
- Web links open in the system browser. Links to local files open in Editor and links to headings scroll to them. A link to a folder opens its `README.md`. Without one, the folder is selected in Files.

Preview never uses the network. A picture on the web appears as a link with its description. GladTerm draws supported diagrams itself: flowchart, sequence, class, state, entity relationship, Gantt, pie, Git graph, mind map, timeline, user journey, quadrant and XY charts. Files over 16 MiB open only in Code.

#### Inspect bytes and images

- **Hex** preserves the file length. Click a byte or move with the arrow keys, **Page Up** and **Page Down**. Type two hex digits to overwrite it and advance. For example, type `41` for ASCII `A`. Hold **Shift** with these keys to extend the selection. **Ctrl+C** copies hex. **Ctrl+Z** undoes an edit and **Ctrl+Shift+Z** redoes it.
- **Image** shows all of a PNG, JPEG, GIF, WebP, BMP, ICO, TIFF or SVG picture and of a [HEIC photo](#preview-other-formats) in the pane. Use **Ctrl+wheel** or the zoom buttons to change scale. Drag an enlarged picture to move it, or use the wheel and **Shift+wheel**. **1:1** shows the original size, one picture pixel for each screen pixel. **Fit width** fills the width. A whole picture then starts at its top, so you can scroll through a tall one. **Fit to pane** restores the default. Animated GIF and WebP files play in the active window when reduced motion is off. Choose **Text** for SVG source or **Hex** for raster image bytes. Save or discard edits before switching back to the preview. The pencil opens the [picture editor](#edit-a-picture).
- Raster previews accept up to 32 MiB on disk, 8,192 pixels per side, 2,048 frames and 128 MiB of decoded frames in total. SVG previews accept up to 4 MiB and skip embedded and linked images.

#### Edit a picture

Click the pencil below a still PNG, JPEG, WebP or BMP picture to show the editing tools. This is also how you annotate a new screenshot: click **Open** in its notice, then the pencil. The pencil is off for animations (including animated PNG and WebP), stereo and panorama JPEG files with several pictures, SVG, ICO, TIFF, HEIC, AVIF and document pages.

| Tool | How to use it |
|---|---|
| Move picture | Drag to move an enlarged picture. |
| Select | Click an object to select it, drag it to move it or drag a handle to resize it. **Delete** removes it. Double-click text to edit it. |
| Brush, Rectangle, Ellipse | Drag on the picture. **Brush** is selected when you start. A new rectangle or ellipse stays selected. |
| Text | Click where the text starts and type on the picture, with an input method if you use one. Click existing text to continue it there. The mouse, the arrow keys and the usual shortcuts select, copy and paste as in other text fields. **Enter** starts a new line. **Esc** or a click beside the text finishes. |
| Crop | Drag an area, adjust it with the handles and press **Enter**. |
| Resize | Enter a width or height in pixels and press **Enter**. The link button keeps the proportions. |
| Rotate | Turn the picture and everything on it left or right by 90 degrees. |

The colors and the **−** and **+** buttons apply to the selected object and to the next one you draw. The last color button opens a color picker. For text, the button with the font name opens a list of all installed fonts, with the fonts of GladTerm first. Type a part of a name to find one, then press **Enter** or click it. Zooming and scrolling work as in the preview. **Esc** first leaves the current text, crop or selection, then returns to **Move picture**.

**Ctrl+Z** undoes and **Ctrl+Shift+Z** redoes. Drawn objects stay editable until you save. Saving with **Ctrl+S** or **Save** makes them part of the picture and closes the tools. If a crop or resize is still open, apply or cancel it before saving. A crop area or size that differs from the picture counts as an unsaved change even before you apply it. **Discard**, unsaved changes when closing and changes by other programs work as for [text files](#edit-a-local-file). **Save as…** in the Editor menu writes a copy, never replaces a file and leaves the original unchanged. The extension you type selects the format.

- Text starts in the interface font. If the font you choose has no glyph for a character, such as Chinese in a Latin font, that character uses the interface font and its fallbacks from **Fonts & layout**. One text can have up to 100 lines and 2,000 characters, and anything typed or pasted beyond that is left out.
- While an input method is composing, its text is underlined and not part of the picture. **Ctrl+S** saves after you confirm or cancel it.
- A picture can have up to 8,192 pixels on each side and about 33 million in total, also after resizing.
- JPEG is written at quality 92, so every save loses a little detail. WebP is always written lossless, which can make a photo much larger. Pictures are saved with 8 bits per color. PNG, WebP and BMP keep transparency, and JPEG gets a white background.
- A photo is saved the way it is shown. The color profile stays, except in BMP. Everything else in the file is removed, such as the camera, location, old orientation, thumbnail and HDR gain map.
- If the same picture is open in two Editors, both show unsaved drawings. For a file over 256 KiB, the other Editor updates only after you save.

#### Preview other formats

GladTerm checks the file contents in Rust without requiring a system `file` command. Select a file to run a matching preview tool. GladTerm includes 7-Zip and a small FFmpeg but does not install the other programs. If the tool is missing, check the message below the hex view. Only LibreOffice is optional without a message. Unknown files still open as bytes.

| Format | Local tool | What you can do |
|---|---|---|
| PDF | Poppler (`pdfinfo` and `pdftoppm`) | Scrolling stops at each page boundary. Use the arrows above the page, or click the page number, type a number and press **Enter**. Press **Esc** to cancel. Zoom works as in Image. Only the requested page is rendered. |
| Word, Excel, PowerPoint and OpenDocument files (docx, xlsx, pptx, doc, xls, ppt, odt, ods, odp), RTF | LibreOffice and Poppler | [Read the pages](#preview-an-office-document) as in a PDF. |
| HEIC, HEIF and AVIF photos | FFmpeg, included. AVIF needs the `ffmpeg` of your system. | View them in **Image**. The colors of a photo with a color profile, such as Display P3 from an iPhone, are converted to sRGB. A photo over 8,192 pixels on a side or about 33 million in total appears smaller. Depth maps, gain maps and transparency do not show, and of a sequence only the first picture. HDR photos from some cameras look pale. |
| Video | FFmpeg, included | [Play it](#play-a-video). |
| Opus, M4A and AAC sound | FFmpeg, included | [Play it](#play-a-sound-file). Other sounds need no tool. |
| TTF, OTF, TTC, WOFF, WOFF2 fonts | Built in | See letters and digits, sentences in several sizes and a line for every writing system that the font supports, in the colors of the theme. A symbol or icon font shows its first 200 glyphs. The arrows above the page switch between the fonts of a collection. |
| ZIP, 7z, RAR | 7-Zip, included | Read a table of names and sizes, with the icons of your file icon theme. Folders have no size. A long path loses its start, so that the file name stays visible. Point at a row to read all of it, and click the row to copy the path. [Extract](#extract-and-compress-archives) with the buttons above the list. |
| One file compressed with gzip, bzip2, xz or zstd | 7-Zip, included | Extract it with the same buttons. |
| TAR, including gzip, bzip2, xz and zstd tarballs | Linux: GNU tar and the matching decompressor. macOS: included. Windows: 7-Zip, included. | List entries without extracting files, or extract them with the same buttons. |

These previews are read-only. Choose **Hex** to inspect the underlying data. Previews run as your user with time and output limits. Treat files from unknown sources with care and keep your system tools up to date.

#### Preview an office document

If LibreOffice is installed, it converts the document to a PDF file in the background, and **Preview** shows the pages. An RTF file opens as text first. Without LibreOffice, documents open as before. Restart GladTerm after you install it.

- On Linux, GladTerm uses the `soffice` or `libreoffice` in `PATH`. A Snap or Flatpak version is not used, because it cannot read the private temporary folder of the conversion. On macOS, LibreOffice has to be in **Applications**, and on Windows in its usual folder in `Program Files`.
- LibreOffice works on a copy with a new, empty profile. It leaves your own profile and a LibreOffice window that you have open alone. Macros do not run, and pictures and objects that a document links to from the web or from your disk are not loaded.
- The preview shows what LibreOffice would print. The layout can differ from that in Microsoft Office, and a wide sheet covers several pages.
- A small document takes about a second. A sheet with a million cells took about a minute and 1.4 GiB of memory. The conversion stops after two minutes, when it needs too much memory (4 GiB of address space on Linux, 2 GiB in use on macOS and Windows) or when you open another file. The document can have up to 256 MiB and the PDF file up to 512 MiB. The conversion needs room for temporary files. Documents in several panes are converted one after the other. The PDF file is deleted when you close the document, or after a crash at the next conversion.
- GladTerm does not ask for the password of a protected document. Open it in LibreOffice instead.
- Files shows no thumbnails of documents.

#### Play a sound file

**Player** plays WAV, MP3, OGG Vorbis, FLAC, AIFF, Opus, M4A, M4B and AAC files. The line at the bottom shows the title and artist from the file and its format. **Properties** also has the sample rate and channels. Click the button to play or pause, and click or drag the slider to move. **Space** plays or pauses, **Left** and **Right** move five seconds and **Home** goes back to the start.

Nothing plays until you ask for it. One sound plays at a time. It goes on while you use another tab and stops when Editor shows another file or closes. In MP3 files with a variable bit rate, the time after a jump can be off by a few seconds. Sounds with more than two channels play as mono, or as stereo if FFmpeg decodes them. Some files, such as a cut OGG or a FLAC written into a pipe, do not say how long they are. For these, only the elapsed time appears and you cannot move the slider.

The FFmpeg in GladTerm decodes Opus, M4A, M4B and AAC files, and videos without pictures, such as an MP4 with only a sound. A cover picture is not shown. For Apple Lossless (ALAC) in an M4A file, GladTerm tries the `ffmpeg` of your system, [as for videos](#play-a-video). Without it, **Player** opens but says that it cannot play this sound. Files with copy protection do not play. An AAC file with an ID3 tag at its start does not play either.

`gladterm editor play --at 30` plays the sound file in Editor from second 30, and `gladterm editor pause` pauses it. Both take the path of an open file, and `gladterm editor show` prints the position and the length.

On Linux, the sound goes through `pw-play`, `paplay` or `aplay`, whichever works first. macOS and Windows need no other program.

#### Play a video

A video opens in **Player** with its first picture. The button, the slider and the keys work as for [sounds](#play-a-sound-file), and a click on the picture also plays or pauses. The buttons at the right zoom as in **Image**, and you can drag an enlarged picture with the mouse.

Nothing plays by itself. A click on the preview of a video [in Chat](../agents.md) opens the video here and plays it. If it is not ready within two seconds, or you do something else in the meantime, it waits for the play button. Playing another sound or video pauses this one, and at its end a video stands at the start again. While you use another tab, the sound goes on and the pictures rest. A video without sound, or whose sound is over, pauses instead. Closing Editor or opening another file ends the video.

The FFmpeg in GladTerm plays MP4, MOV, MKV, WebM, AVI and MPEG transport streams with H.264, H.265, VP8, VP9, MPEG-4 or Motion JPEG pictures and AAC, MP3, Opus, Vorbis, AC-3, FLAC or uncompressed sound. For anything else, such as AV1, MPEG-2, WMV or FLV, GladTerm tries the `ffmpeg` of your system. It has to be recent enough to read files through `fd:`. If nothing can decode the sound, or your computer has no working sound output, the pictures play without it. In the second case, a message above the picture says why.

Pictures are decoded in the size that you see, up to 1920 × 1080 and 30 per second. A slow computer skips some of them to stay with the sound. HDR videos look pale, because their colors are not converted. FFmpeg may use 2 GiB of memory, and the pictures stop if a video needs more. An 8K video takes up to about 1.5 GiB. If a file does not say how long it is, only the elapsed time appears and you cannot move the slider.

`gladterm editor play`, `pause` and `show` work for videos too.

**Live Photos.** An iPhone exports a Live Photo as two files, such as `IMG_1234.HEIC` and `IMG_1234.MOV`. Keep them in the same folder and open the photo. **Live Photo** below it, or **Space**, plays the video with its sound in place of the photo, and the photo returns at the end. If you pause, the picture button beside the times brings it back. This also works with a JPEG photo. The video can have up to 10 seconds, and its name can end in `.MOV` or `.mov`.

#### Save safely

**If the file changes elsewhere.** While Editor is visible, it follows the file it shows, whether Files is open or not. It checks other documents when you switch back to them. If Linux has no file watches left, Editor checks the file only when you show the pane again. Editor reloads the file if it has no local edits. Changed text keeps your line, column and scroll position but clears undo history. If another program changes a file with unsaved edits, copy your edits somewhere safe before discarding them. Compare the reloaded version and reapply the changes you want. Save checks the original file and content before replacing the file, but another program can still write between the check and the replacement. Avoid simultaneous writers. On a network drive without file locks, two GladTerm windows on one computer still save one after the other, but nothing coordinates two computers.

**If another program moved or deleted the file,** Editor keeps showing its text, but Save cannot recreate the file. Press **Ctrl+A** and **Ctrl+C** to copy your text, then paste it into a new file. For a file in [editable pages](large-files.md), this copies only the current page. Get the rest from another copy or a backup. If Files shows both the old and the new folder, the document follows the file instead. **Move to Trash** in Files closes the document instead. If a program moves the old file aside as a backup while saving, the document keeps its original name.

**Large files.** **Text** opens UTF-8 files over 64 MiB in [editable pages](large-files.md). Navigate by byte range or jump directly to a file search result. Search and editing commands inside Editor apply to the current page. Saving copies the rest from disk and requires space for a replacement file. Smaller files load in full and support other encodings. Very long lines can continue on another display row even when wrapping is off. The line number and the text on disk stay the same. Comments or strings that start far outside the visible region can have incorrect colors.

**Invisible characters.** Some invisible characters change the direction of text and can make code or a file name read differently from what it is. Files, Editor, previews, search results and Git show them as `⇄`, and the Arabic letter mark as `¤`. Arabic and Hebrew letters look as usual. Copying and saving keep the original characters. **Hex** shows their bytes.

**Hebrew, Arabic and Persian text.** Wrapped rows keep the order of the text, and the caret, clicks and selections are on the right letters. In a line that starts with such a letter, **Left** moves forward in the text, also inside its Latin words. Some things still differ from what you may expect. In Editor and Chat fields, lines start at the left edge. In Markdown, a paragraph that starts with such a letter begins at the right, and its code, links and formulas follow that direction, but a bracket alone beside bold text or code can face the wrong way. At the end of a Hebrew word inside an English line, the caret shows on the other side of the word, but typing goes to the right place. In a mixed line, **Left** can move from a selection to its right edge. An operator such as `->` that a wrap divides can look broken if one of the lines near it has such letters.

Check the selection before you delete or copy such text. Where the direction changes, **Down** and then **Up** can put the caret on the other side of a word, and a short selection in Markdown can stay empty. Joined Arabic letters such as `لا` show a selection of one of them on both or not at all, and on Windows a few Arabic marks stand beside their place. In Markdown, a double-click at the end of a word can select the blank after it, dragging past the end of a code line can reverse the selection, and Latin words beside inline code can change places.

**Hex** can edit up to 256 KiB. Larger binary files show a partial hex preview. So do files up to 64 MiB that start as text but contain control characters or invalid bytes further on. Git patches show up to 4,096 lines and 4,096 bytes per line. Files skips `.git` and special files such as pipes and devices. It lists symbolic links as individual entries, even for folders. Opening a link previews the target file or navigates to the target folder, which can be outside the current project.

**What Save refuses.** Save needs a writable project directory and a writable file you own, with matching group ownership, no hard links and no special permission bits. Replacement preserves ordinary permissions. GladTerm refuses to replace a file if its extended attributes would change, including `user.*` metadata, capabilities and custom access control lists. A matching SELinux label is fine. Use an editor that preserves that metadata.

### Change the project of Files and Git

The button before the path shows what the folder follows: a [terminal or nothing](#follow-a-terminal). Click the button or the path, or press **Ctrl+L** in the pane, to open the folder menu. From anywhere else, run **Choose project…** in the command palette (**Ctrl+Shift+P**). It opens Files if the window has neither pane.

Type to edit the path instead. The menu closes, and **Enter** goes to the folder. To choose from the menu, press **Down**, then use the arrow keys and **Enter**. **Esc** closes the menu, and a second **Esc** leaves the field.

- **Bookmarks** come first if you have any. See [Bookmark folders and files](#bookmark-folders-and-files).
- **Active terminal in this window** follows the selected local terminal as you switch tabs and run `cd`.
- **Choose folder…** opens the folder dialog of your desktop.
- **Session (PTY)** lists the running sessions on this computer by number, with their folders. Choose one to follow that session. Hover over a row to see the name of the session.
- **Mounted remote folders** appear only in Files.
- **Recent folders** lists up to ten folders that no running session is in, the last one first. A folder gets there when you open it in Files, Git or Search, and so does a repository that Files or Git shows while it follows a terminal. Folders that no longer exist are left out. GladTerm keeps the last 32 with the window layout, but a [saved layout](../cli.md) leaves them out.

A check marks the terminal that the folder follows. Choose it again to stay in the current folder. A path that is too long for its row loses its beginning. Hover over it to read all of it.

A choice in the menu changes Files and Git together. The Files pane you used last leads, even from a tab behind Git. Without a Files pane, the choice applies to Git alone.

A Git pane can have a [folder of its own](#inspect-git-changes). Its button is then orange. Open the menu and choose **Rejoin the project** to return, or choose a folder there to move Files and this pane together. With several Files panes, the buttons of those that do not lead are orange. Click in one to make its folder the project.

Changing the project leaves unsaved files alone. A Git pane with an unfinished commit message keeps its repository, message and staged files, and turns into a pane with its own folder. Finish or clear the message, then choose **Rejoin the project**.

### Bookmark folders and files

Click the bookmark at the end of the address in **Files** or **Editor** to keep that folder or file at hand. A filled bookmark is on. Click it again to remove it. A pane that is too narrow shows the empty bookmark only while you point at the address. **Add bookmark** and **Remove bookmark** are also in the right-click menu of a file or folder, in the **Folder actions** menu of Files and in the menu of Editor. From anywhere else, run **Add or remove bookmark** in the command palette. It applies to the Files or Editor pane you used last.

Bookmarks are on top of the list that opens below an address. Files, Git and Search list your folders, and Editor lists your files. In Editor, type to filter bookmarks and recent files together.

Right-click a bookmark in the list to rename it, move it up or down or remove it. With the keyboard, select it and press **Right** or the **Menu** key. A new name changes only the list. An empty one brings back the name of the file or folder.

A bookmark follows a file or folder that you rename or move in GladTerm. If the target is missing, its bookmark turns gray and stays until you remove it. All windows share up to 100 folders and 100 files. They are kept in `~/.local/state/gladterm/bookmarks.json`, which only your account can read.

### Inspect Git changes

Press **Ctrl+Shift+G** to open **Git**. It shows the folder of the Files pane you used most recently in this window. If this window has no Files pane, Git shows the [project you chose](#change-the-project-of-files-and-git) or follows the active local terminal. The branch stands at the end of the row above the path. Hover over it to read a long name.

- To keep this pane in [another repository](#change-the-project-of-files-and-git), press **Ctrl+L** in Git, type a folder and press **Enter**. Files stays where it is.
- Moving between subfolders of the same working tree keeps the selected commit and scroll position.

Before [staging or committing](git.md), check the path and branch. The address always names the repository that the buttons change. In a nested repository, a submodule or a linked worktree, that is the inner one. If a folder loses its own repository, **Refresh** moves the address to the outer one. If you have a commit draft, a branch list open or a Git write in progress, a requested repository change leaves Git pinned to the current folder. Finish the operation or clear the draft, then choose **Rejoin the project**.

1. In **History**, choose **Project** for the folder shown in Files or **File** for the file selected there. Scroll down to load older commits in batches of 200. If a new commit arrives meanwhile, the list can stop there and say that the repository changed. Choose **Refresh** to go on. The graph follows local branches, remote-tracking branches, tags and HEAD. Times are in your time zone. Hover over a commit to see all its labels. Hollow nodes mark merges. When more than eight tracks are needed, the list switches to simple dots.
2. Click a commit to read its patch. Above it are its full ID, parents, people, dates with time zones and message. Scroll them if they are long. They stop after 200 lines. Click a field or a line of the message to copy it. Switch between **Project** and **File** to keep the same revision and change the scope. Merge commits compare against the first parent. Click a patch line to copy it, or click the short commit ID in the toolbar to copy the full ID.
3. Choose **File changes** in the footer to browse the files in the patch below the same details. Click a filename to jump to that section. Use the two-column button in the footer to compare old and new lines side by side. The two-row button switches back to the unified patch. **History** returns to the previous position in the list.
4. Choose **Worktree** to compare tracked files with HEAD, including staged and unstaged changes. Untracked files are excluded. For a submodule, only another commit counts as a change, here and in the patches of commits. For a text file stored with Git LFS, the patch says so instead of comparing lines, because GladTerm runs no filters. Editor shows no change marks for such a file. The pane [follows most changes by itself](git.md#use-git-with-the-keyboard).

Choose **Source Control** to [stage a file or hunk, manage branches or commit staged changes](git.md). Choose **Blame** to see who last changed a line in a tracked file. This also works for an initial commit.

All these lists also work [with the keyboard](git.md#use-git-with-the-keyboard).

If a repository belongs to another account, Git asks you to add its folder to `safe.directory` in your own settings. Do that in a terminal if you trust it, then choose **Refresh**. GladTerm needs Git 2.38 or later for this. The rest of your Git settings, such as your name and ignore rules, applies only to **Source Control**.

Use trusted projects. History and Worktree need local Git and an initial commit. GladTerm uses the first Git in the absolute folders of its `PATH`. Git preview queries time out after five seconds. Working comparisons can be refused for repositories with clean or process filters or hooks defined in the repository’s Git configuration.

## Sessions and Notifications

Press **Ctrl+Shift+O** to open or focus **Sessions**, or hover over **New pane** and click the **Sessions** list icon to place the list in a tab or split. Opening the list does not start a shell. Click the monitor icon (**Hosts**) to list the sessions of another machine. For the local service, its tooltip says **This computer**. For another host, the SSH destination stands beside it. If the terminal in front is on another computer than the list, a line says so, and **Show** switches to its sessions. Each running session uses a pseudoterminal (PTY). The list also includes detached sessions and can retain the output of programs that have exited. **Esc** in the list closes Sessions. **Ctrl+Shift+M** opens the [notifications](#read-notifications).

### Filter and sort

Sessions starts as a flat list ordered by session ID. For example, to find a detached agent in a project, choose **Agents** in the type filter, **Available** in status and the project's folder in the directory filter. Press **Enter** on a matching session to reconnect.

| Key in the list | Control |
|---|---|
| **Ctrl+F** | Search names, session numbers, programs, agents, workspace names, current folders, projects and launch directories. **Esc** returns to the list without clearing the search. |
| **T** | Filter by type. **Terminals** includes shells other than Bash and other sessions without a recognized agent. |
| **S** | Filter by status. **Available** means running without a controller. **All running** includes every live session, even an agent waiting for approval. |
| **D** | Filter by current folder. |
| **O** | Sort by session ID, name, category, category and agent, directory, status or workspace. |
| **I** | Reverse the sort order. |
| **G** | Choose a grouping or return to a flat list. |

In a filter menu, use **↑** and **↓** to move. Click an option or press **Space** to toggle it. **Enter** selects and closes the menu. Choose **All types** to include both agents and terminals. You can select multiple statuses and directories. For example, choose **Needs approval** and **Failed** to see either state, then select two directories to restrict the results to those projects.

### How groups work

Press **G** and choose a field. Click a group heading to collapse or expand it. In the list, **←** collapses the group of the selected row and **→** expands all groups. Sorting applies within each group. Choose **No grouping** for the flat list. GladTerm remembers the last grouping, also after a restart.

- **Project** uses the Git repository of the current folder, or the folder itself outside Git. A nested repository or a worktree is a project of its own. After `cd` into another project, the session moves there with the next refresh. While the pointer or the keyboard is in the list, a background refresh leaves the rows in place until you leave. **F5** moves them at once.
- **Directory** uses the full path of the current folder. After the program ended, the session keeps the last folder that the list had, also with **F5**. If the list never had one, the folder where the session started counts. **Directory unknown** means that the service has neither.
- **Workspace** uses the explicit name assigned at launch. For example, `gladterm open --workspace Web --cd "$PWD"` puts the new session in Web. Use the same name in another directory to group the two. Sessions without a name appear under **No workspace**.
- **Category** separates recognized agents from other terminal sessions.
- **Category & Agent** makes one group for terminals and one for each agent. Terminals come first, then the agents in the order of the **+** menu: Claude Code, Codex, Antigravity, OpenCode and the rest. A program and its ACP adapter share a group.
- **Status** groups by reported activity, such as **Working** or **Needs approval**. A session can move to another group as its state changes.

### Start or find an agent

Press **T** in the list and choose **Agents**. GladTerm checks the foreground program and the script that Node.js, Bun, Python or a shell runs. For [22 agents](../agents.md#status-of-agents-without-events) started in a regular shell, it reads the status from the screen. Most other agents of the New menu show only their name and logo. The status is **Unknown** when the screen shows nothing it knows. **Needs input** means the agent asks for approval or an answer. Managed event sources supply exact turn status.

Sessions and the open Chat share an activity badge, and status filters and groups follow it. **Ready** describes the agent and never grants permission to send. Chat shows separately why you cannot send, for example **Sending paused until Terminal input is empty**. For a hidden tab, a detached session or a return to Terminal with **F6**, Sessions uses the periodic activity reports of the service.

**Needs approval** also covers requests from Claude Code subagents, even after the main conversation has stopped. The badge can stay until the requesting agent has finished all tools that it started together, or until the turn or subagent ends. You can open Chat and read in the meantime, but sending stays paused.

To start a new shell or Chat in the same workspace and current directory, open the desired session first, then use the [title bar launcher](#launch-a-tab-or-split). Agent launches require a local tab.

### Read notifications

The bell after **Tools** in the title bar shows how many notifications you have not read, up to **99+**. Hover over it to see them below the button. Moving the pointer away closes the list. A click on the bell, **Ctrl+Shift+M** or the command palette opens the list with the keyboard in it. It then stays open until you press **Esc** or the shortcut again, click outside or go to another window.

In the list, **Up**, **Down**, **Home** and **End** select a row, and **Enter** opens it. **Tab** goes to **Clear all** and back.

Each notification shows its agent, the number of the session, the time, what happened and the folder at that time. A message from a program or a script names its sender, with its title and text below. The newest comes first.

The list holds only what you have not read. Click a notification to go to its session. It leaves the list. Going to a session in the active window also removes its status notification and the messages that its programs sent, except critical ones. Those and messages of `gladterm notification show` stay until you click, clear or [mark](../cli.md#notifications) them, because the terminal may not show what they say. Opening the list alone marks nothing as read. **Clear all** empties it. What you read or clear in one window also leaves the lists of the other windows of the application. A [message](../cli.md#notifications) also leaves your desktop when you read or clear it, or go to its terminal. Check each request against the live session before acting.

A notification appears when an agent completes a turn, fails, is interrupted, or waits for approval or an answer, and when a program exits. For agents whose [status comes from the screen](../agents.md#status-of-agents-without-events), only **Needs input** and **Ready** can appear. The end of an agent inside a shell that keeps running gives none. Each session has one: a new one replaces the old one and moves to the top. **Needs approval** and **Needs input** stay while a subagent still waits, even after the main turn completes. The result of that turn follows once you answer. A plain message from a program does not replace an unread **Completed** or **Failed**. Of the messages sent with `gladterm notification show`, each one stays.

Each window collects notifications for the host of its current tab, even while their list is closed. They can appear up to five seconds late. When a window opens, a session that already waits for you appears there. Earlier completions do not. A window keeps the notifications of up to 64 sessions per host, also while you use a tab of another host. A remote host is watched only while one of its tabs is current. Nothing is collected once the application closes.

#### Desktop notifications and sound

While another program is in front, a new notification of a session also goes to your desktop. The title names the agent or program and the session, for example **Claude Code · 12**, and the text says what happened and in which folder. By default it includes no request text. A click goes to that terminal. A newer desktop notification of the same session replaces the older one, and it leaves the desktop once you read it, go to the terminal or close the window. More than three that arrive together become one with their number, and a click on that one brings GladTerm to the front and opens the list. The desktop gets nothing for muted sessions or for those that already waited when the window opened. A program that exits is only worth one if it failed or an agent ran in it.

**Settings → Tools & Notifications** has four options for them:

- **Pop-up notifications** turns off the desktop notifications and those that pop up in the window. The list and the number on the bell go on collecting. A permission question still appears in the window, because an agent waits for it.
- **Show agent requests on the desktop** is off by default. Turn it on with `gladterm settings set notification_request=true` or in Settings. While the tab shows Chat and Chat shows the request itself, the desktop notification then includes a command such as **Run: npm test**, a file name or the first line of a question. Otherwise you get the usual status. GladTerm masks likely secrets, but can miss some. The text can appear on the lock screen and in the system's notification history. The list under the bell and `gladterm events` never contain this text.
- **Sound** plays a short sound for a new notification.
  - It is **Marimba** at first. Choose **Off**, another of the five built-in sounds or a file of your own: WAV, MP3, OGG, FLAC or AIFF, up to 20 MB. GladTerm plays at most the first ten seconds. It plays a copy of its own, so you can move the original. A changed file is read again. Choosing a sound plays it, and the button beside it plays it again.
  - It sounds at most once a second and once for notifications that arrive together. Unlike a desktop notification, it also sounds while GladTerm is in front, unless you are looking at that terminal. It does not depend on the first option.
  - Muted sessions and messages of low urgency stay silent.
  - On Linux the sound needs `pw-play`, `paplay` or `aplay`. Without them it stays silent, and Settings says so when you play a sound there.
- **Count on the app icon** exists only on Linux. Docks such as the one of Ubuntu count what is in the notification list of the desktop. Without this option, GladTerm asks the desktop to keep its notifications out of that list. You then cannot find them there after their pop-up has closed, only in the list under the bell. The dock can still count a notification while its pop-up is visible.

#### Notifications from programs

A program can send a notification with the [Kitty protocol](https://sw.kovidgoyal.net/kitty/desktop-notifications/), OSC 99:

```sh
printf '\e]99;i=build:d=0;Build finished\e\\\e]99;i=build:p=body;2 warnings\e\\'
```

- **Where it appears.** Like one of [`gladterm notification show`](../cli.md#notifications), it appears in the window, in the list and, if the window is in the background, on your [desktop](#desktop-notifications-and-sound). The first line always names the terminal, so a program cannot pose as GladTerm. One that arrives while you look at its terminal appears only in the window, or in the list if the window cannot show it.
- **When it goes.** Going to the terminal marks it read and removes it from the list. If the window still shows it, it stays there for the rest of its 10 seconds. A critical one (`u=2`) always reaches the list and stays there until you click or clear it or the program takes it back.
- **Limits.** A session can send 10 a minute. All sessions over SSH share the limits of one. `gladterm notification mute` works for terminals on this computer.
- **What the program learns.** A click only selects the pane. If the program asked for it, it learns that you opened the notification or that it left the list, but only while it is still in the foreground. A command that you type at the prompt of a shell, such as this `printf`, gets no answer.

This works for terminals that a window controls, also over SSH. Otherwise, the session gets a notification without the text, as with OSC 9 and OSC 777. A session service started before an upgrade needs a [restart](../linux-release.md#switch-the-daemon) first.

## Reattach and restore

Open [Sessions](#sessions-and-notifications) with **Ctrl+Shift+O**. Choose a row with **↑** or **↓** and press **Enter**.

- **Number and name.** The number matches `gladterm list` on that host. A renamed session shows its name before the number. Other places call session 42 **Session (PTY) 42**.
- **Folder and status.** Beside the number stands the current folder. A long path is cut at its start. Below are the status and the process ID, or **Finished** once the program has exited. Hover over the row for the full path, the workspace and the folder where the session started.
- **Icon.** An agent shows only its logo, and any other program the icon of a terminal. Hover over it for the name. Managed agents keep their names after you close a tab. Wrappers can hide the actual program.
- **F5** refreshes the list. It reads the folders, and the foreground programs of plain shells, only when it opens or refreshes, so press **F5** after `cd`. On a host with an older service, it shows the folder where the session started.

If a tab goes offline, restore the connection and press **F5** or click **Reconnect**. GladTerm replays no keystrokes and waits for you to resume typing. **Delivery unknown. Check the terminal before continuing.** means the connection dropped during a send or paste. The program may have received it, so check the screen before sending again.

When an agent you started in a shell exits while its Chat is open, the footer shows **Agent exited. Draft kept in this tab.** Follow the footer to resume typing in the shell. Start an agent there again to return to the draft.

The buttons above the search field and in the rows are icons. Point at one to read its name. In a wide pane, the icon before the pencil shows what choosing the row does, a check mark being the current session:

| Row | What happens |
|---|---|
| Switch | Focus an already open pane |
| Attach | Connect to the running session |
| Watch | View a session controlled elsewhere. Press **W** on an unopened row to choose read-only access yourself. |
| View | Inspect the final screen of an exited program |

One client controls a session. Others can watch. To [hand off control](../remote.md#hand-off-control-between-machines), choose **Release** in Sessions on the controlling client, which keeps watching, then **Take control** on the other. The **A** shortcut affects the active pane. Its tooltip names the session. From a shell, `gladterm attach ID --watch` starts read-only. Replace `ID` with a number from `gladterm list` on that same service.

### Find and organize sessions

- Use [filters and sorting](#filter-and-sort) to find matching sessions. With the list focused, **Tab** cycles through **All states**, **Available**, **All running** and **Finished sessions**. **Shift+Tab** goes back.
- **F2** renames the highlighted session. Enter a single line of up to 128 UTF-8 bytes or leave the name blank to reset it. Press **Enter** to save. The name belongs to the session and survives detaching. A tab title belongs to a window. Take control before renaming a session that someone else controls.
- **Space** marks or unmarks a row. **Ctrl+A** in the list toggles all visible rows. With marks, batch actions apply only to marked rows that still match the filter. When you unmark the last row, batch actions apply to all matches again. If another client removes the last marked session, select rows again to enable batch actions. Rows in collapsed groups are excluded from selection and batch actions. Check the counts before confirming. **F5** refreshes the list without clearing your search, filters, sort order or marks. Renaming a session keeps collapsed groups closed.

### Attach available sessions

Choose **Attach available** or press **Alt+A** to open each matching detached running session in its own tab. The count excludes finished sessions, sessions already in this window and sessions controlled elsewhere. GladTerm asks before opening **five or more** tabs. Review the number of new tabs and the total, then click **Open tabs** or press **Y**. Press **Esc** to cancel. GladTerm focuses the first new tab and preserves the existing tabs and drafts.

### End a session

In Sessions, click the trash can at the end of a row. It is called **End session** for a running program and **Remove session** for a finished one. You can also highlight a row with the arrow keys and press **Delete**. These actions are available for sessions you control and detached sessions. If you are watching, take control first.

**Both actions delete terminal history for everyone and discard any local draft in that pane.** Check the host and session number, then press **Y** to confirm or **Esc** to return to the list.

**End all** or **Alt+Delete** opens a confirmation for the eligible sessions on the displayed host. Check the host and count. This stops running programs and removes finished sessions and their history. Sessions with a draft in this window, read-only tabs and sessions controlled elsewhere are skipped. To include a draft, copy or clear it first. To stop just that session, use **End session** in its row. Confirm with **End all** or **Y**. **Enter** does not confirm. If this ends every tab in the window and a docked Editor has unsaved changes, GladTerm offers to save them first. The Editor and its files stay open, even if you choose **Don’t save**.

The batch buttons change to **Attach selected** and **End selected** when you mark rows. **End filtered** applies when you filter without marking rows. Both batch actions use the displayed list. Sessions created afterward are excluded. If someone else takes control in the meantime, the affected session stays with them and the other changes still apply. Press **F5** to refresh before choosing another action.

### Restore a window

Close the main window while your tabs are open and choose **Keep running**. Click the GladTerm icon or run `gladterm` to resume the saved layout, even if it had only one pane. By default, windows created with **New window** leave this layout and window size untouched. For example, close a three-tab main window and then a separate one-tab window. The next normal launch reopens the three tabs. If the main window closes because it is empty, another open window of the same service takes over and saves its layout instead.

To restore several windows, turn on **Settings → Terminal → Startup → Restore additional windows** and keep **Restore previous layout** on. Close the main window first. GladTerm captures the other nonempty windows for the same local service at that moment. Changes made to those windows afterward are not part of the snapshot. Windows launched separately with `gladterm open` or **New terminal window** stay independent.

With the default [Startup settings](configuration.md#startup), the following rules apply.

- GladTerm restores the window size and maximized state. On X11 it also requests the saved position. Wayland chooses the position.
- GladTerm restores tab order, names, splits, stacks and the focused pane. Built-in docks keep their positions, sizes, internal splits, tab order and selection. Files remembers its folder. If Editor was open, it reopens only the active document from disk. Open custom Lua views again from the command palette. Save drafts before closing a window.
- If you close every tab before closing the window and the service is still running, the empty workspace and its docks reopen without starting a shell. Press **Ctrl+Shift+T** to start one.
- If the saved sessions are gone and no built-in tool tabs remain, a new shell opens alongside your saved docks.
- If prompted about local drafts, choose **Keep editing** to copy them before closing. The layout file contains local paths and session references. For an agent pane it also contains the conversation ID and folder. For an agent that [reports how to resume it](../agents.md#programs-that-report-how-to-resume-them), it contains the reported command instead of the ID. It excludes drafts, terminal output, the arguments of other programs and plugin paths. Restoring a session never reruns its command.
- If the service or computer restarted, panes with Claude Code, Codex, OpenCode with Chat, Antigravity on Linux and supported ACP agents [continue their conversations](../agents.md#continuing-after-a-restart). Each agent starts when you first show its tab. Other sessions cannot be restored.

The desktop writes the last layout to `$XDG_STATE_HOME/gladterm/last-window.json`, normally `~/.local/state/gladterm/last-window.json`. A replacement service can reuse session numbers. GladTerm checks the service instance before reattaching.
