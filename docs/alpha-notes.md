# GladTerm v1.0.0-alpha.0.dev.6 pre-alpha for Linux

This x64 and ARM64 preview is for testing. Keep another terminal available. Before installing a release package, [verify the build provenance](linux-release.md#verify-the-download). Before upgrading, save your work and read the [upgrade and rollback instructions](linux-release.md#upgrade-without-interrupting-work). Installing new files leaves the running daemon and its sessions on their original version.

These notes describe the published dev.6 packages. The [current source guide](guide/terminal.md#scroll-and-find) covers later search changes, including the combined Terminal section.

## What changed since dev.5

### Move a running shell to a second window

Start a build in one pane and keep editing in another. Drag the build pane’s header or the six-dot grip beside its PTY number to **Drop to new window** in the title bar. The same shell keeps running in a separate window. Drag the top-level tab instead to take the whole split layout with you. Moving an Editor pane carries its unsaved text.

To start fresh, hover over **+** for a program or **New pane** for a tool. Choose **New window** at the end of the bottom row, then click what you want to open. You can position the new window independently, give it its own tabs and docks, and keep it open after closing the original window.

Only the main window saves its layout for the next launch. Save your edits before closing a window. To reconnect to a shell left running in another window, choose **Keep running** when closing it, then use **Ctrl+Shift+O** in the remaining window.

For automation, run `gladterm cli list-windows` and use the listed window ID with `--window ID`. The first window in a process uses its process ID. Additional windows have their own IDs. The list includes workspaces with only tools or no tabs.

### Split a pinned dock

Click **New pane** to add **Files**, **Sessions** and **Git** on the left. Files is selected. It follows the working directory of the selected local session, even when you change tabs. With no terminal selected, Files opens at `/`.

Open a text file and drag the **Editor** header to the right edge of **Files**. The two tools stay side by side when you switch terminal tabs. Drop on the bottom edge to stack panes vertically, or in the center to share the same space as tabs. The main window restores dock splits on its next launch when layout restoration is enabled.

### Search tabs, output and commands

Hover over the magnifying glass to pick **Tab search**, **Terminal search**, **Commands** or **Help**. Press **Ctrl+Shift+P** for Commands. Inside the panel, **Ctrl+Tab** cycles through available sections. In Tab search, press **Alt+2** to search the same text in retained terminal output across this window.

In narrow windows the tabs shrink to icons. Hover for the title or press **Ctrl+Alt+P** to find a tab. Terminal and Chat controls appear when there is another view to switch to.

### Type Chinese after opening an X11 window

An early focus event could interrupt the X11 input method connection and leave the terminal typing literal pinyin. GladTerm now waits for the relevant input method replies before sending focus and caret requests. This change does not delay opening the window. See the [Linux input checks](https://gladterm.com/docs/ime/) for the Fcitx5 and Rime cases.

## Changes in dev.5

Linux downloads now cover x64 and ARM64. Both architectures offer DEB, RPM, pacman, AppImage and tar.gz. Run `uname -m` and use the [package guide](linux-release.md#choose-a-package) to pick one. Existing x64 installations can stay on their current format. The AppImage keeps a local copy of its tools so a background session can continue when the last window closes.

## Changes in dev.4

### Launch a system installation

The dev.3 deb and rpm packages installed their program directory with access restricted to root. The dev.4 packaging scripts use `/usr/libexec/gladterm` with permissions that let regular users launch `/usr/bin/gladterm`. To [roll back](linux-release.md#remove-or-roll-back) to dev.3, use its tar.gz archive.

### Resume a workspace

The first launch opens one terminal. Click **New pane** to add Files, Sessions and Git on the left. Hover over **+**, choose **Split right** and click **Terminal**. Close the whole window with the tabs still open and choose **Keep running**. Click the desktop icon or run `gladterm` to return to the split and the original shells.

- **Settings → Terminal → Startup** controls layout restoration, window geometry and the optional sidebar separately. On Wayland the compositor chooses the window position.
- **New terminal window** and `gladterm open` start a fresh window without replacing the saved layout.
- Drag a dialog by its top edge to see the live panes behind it. If you close all tabs and docks, **New terminal** and **Show sidebar** let you start again.

### Choose what keeps running

**Settings → Terminal → Closing** has separate choices for a tab or pane and for a whole window. Both default to **Ask every time**. **Remember my choice** changes only the corresponding setting.

- Press **Enter** to keep the sessions running or **Esc** to cancel. Press **Ctrl+Shift+O** to open Sessions, select a detached shell and press **Enter** to reconnect.
- **End sessions** stops all affected programs and deletes their terminal history immediately. Only running sessions are affected. To delete the history of an exited session, remove it in Sessions. Check the total on the red button. The warning lists only sessions that may still be busy. Read-only views and sessions controlled elsewhere are excluded.
- If you choose automatic termination, GladTerm still asks by default before ending sessions that may be busy. That prompt starts on **Cancel**.

### Edit larger files

Text mode can edit UTF-8 files beyond the old 256 KiB limit. It lays out the visible rows as you scroll. The document still needs to fit in memory. Hex editing remains limited to 256 KiB and overwrites bytes without changing the file length.

- Right-click an entry in **Files** or text in **Editor** for grouped commands and shortcuts. Press **F2** in Files to rename an entry.
- In Text mode, press **Ctrl+G** to jump to a line or **Ctrl+End** to reach the end. Use **Ctrl+/** to toggle comments on the current line or selection in supported languages. When a programming ligature wraps across rows, each row shows its own characters.
- If a file has unsaved edits, closing it or switching files prompts you to **Save**, **Don’t save** or **Cancel**. Save can refuse to replace a file with metadata it cannot preserve, including custom access control lists.
- Moves, renames and copies require a destination filesystem that supports atomic rename without overwriting existing entries. If it lacks this support, GladTerm leaves the original in place. Use your file manager instead.

### Customize the desktop

Click the logo or press **Ctrl+,** to open **Settings**. In **Fonts & layout**, change **Tool panes** to adjust pane titles, lists and address bars independently. Seven of the eight font roles default to 14 px. **Status bar** defaults to 12 px. In **Terminal**, choose a solid block, hollow block or vertical bar cursor and set blinking separately. Open **About** to check the desktop version.

### Switch between Terminal and Chat

In a new default local Bash or Zsh pane, type `claude` or `codex` without arguments. The original interface appears first. Press **F6** to switch views on the same conversation. Handle sign-in and approvals in Terminal. Exit the agent to resume the shell.

Claude Code now tracks parallel approval requests by agent and batch. After a confirmed stop, a late tool result no longer pauses Chat input if the original prompt is ready.

For `opencode` and other recognized ACP programs, click **Chat** to start a separate conversation in a new tab. Your original interface stays in its own tab.

## Known limits

- Existing aliases or functions take precedence. Codex supports [interactive options](agents.md#bash-and-zsh-shortcuts). Other arguments, pipes and redirections bypass automatic shell integration. Without startup events, Chat can show recent messages from a matching Claude transcript or only the visible terminal screen. Missing reply fragments can leave gaps. Check the original program before resending.
- In the published dev.4 through dev.6 desktop builds, **End sessions** in the close dialog requires a daemon from dev.4 or later. If an older daemon is still running, choose **Keep running** and end individual sessions in **Sessions**.
- A session survives only while its daemon runs. Rebooting ends sessions. The layout file cannot restart an exited program or recover unsaved drafts.
- The published dev.6 packages use Lucide symbols for third-party agents and file categories. Install shells and agent CLIs separately. Additional scripts and emoji may require system fonts. The preview excludes a mobile client and a hosted connection service. See [remote setup](remote.md) for SSH and temporary sharing.

For feedback, include your distribution, desktop, display server, the output of `gladterm --version`, steps and expected result. Remove private terminal contents, hostnames and file paths from examples. [Report possible vulnerabilities privately](https://github.com/gladoffice/gladterm/security/advisories/new). See the included SECURITY.md for guidance.
