# GladTerm v1.0.0-alpha.0.dev.5 pre-alpha for Linux

This x64 and ARM64 preview is for testing. Keep another terminal available. Before installing a release package, [verify the build provenance](linux-release.md#verify-the-download). Before upgrading, save your work and read the [upgrade and rollback instructions](linux-release.md#upgrade-without-interrupting-work). Installing new files leaves the running daemon and its sessions on their original version.

## What changed since dev.4

Linux downloads now cover x64 and ARM64. Both architectures offer DEB, RPM, pacman, AppImage and tar.gz. Run `uname -m` and use the [package guide](linux-release.md#choose-a-package) to pick one. Existing x64 installations can stay on their current format. The AppImage keeps a local copy of its tools so a background session can continue when the last window closes.

## Changes in dev.4

### Launch a system installation

The dev.3 deb and rpm packages installed their program directory with access restricted to root. The dev.4 packaging scripts use `/usr/libexec/gladterm` with permissions that let regular users launch `/usr/bin/gladterm`. To [roll back](linux-release.md#remove-or-roll-back) to dev.3, use its tar.gz archive.

### Resume a workspace

The first launch opens one terminal. Click **New pane** to add Sessions and Files on the left. Hover over **+**, choose **Split right** and click **Terminal**. Close the whole window with the tabs still open and choose **Keep running**. Click the desktop icon or run `gladterm` to return to the split and the original shells.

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

- Existing aliases or functions take precedence. Options, pipes and redirections bypass automatic shell integration. Without startup events, Chat can show recent messages from a matching Claude transcript or only the visible terminal screen. Missing reply fragments can leave gaps. Check the original program before resending.
- The dev.4 and dev.5 desktops cannot use **End sessions** in the close dialog with a daemon older than dev.4. Choose **Keep running** and manage individual sessions in **Sessions** until you can stop the old service.
- A session survives only while its daemon runs. Rebooting ends sessions. The layout file cannot restart an exited program or recover unsaved drafts.
- The packages use Lucide symbols for third-party agents and file categories. Install shells and agent CLIs separately. Additional scripts and emoji may require system fonts. The preview excludes a mobile client and a hosted connection service. See [remote setup](remote.md) for SSH and temporary sharing.

For feedback, include your distribution, desktop, display server, the output of `gladterm --version`, steps and expected result. Remove private terminal contents, hostnames and file paths from examples. [Report possible vulnerabilities privately](https://github.com/gladoffice/gladterm/security/advisories/new). See the included SECURITY.md for guidance.
