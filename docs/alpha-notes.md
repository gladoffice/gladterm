# GladTerm v1.0.0-alpha.0.dev.3 pre-alpha for Linux

This x86-64 build is for testing. [Verify the signed build provenance](linux-release.md#verify-the-download) before installing. Keep a working terminal available. Read the [installation and rollback instructions](linux-release.md) before upgrading. Save your work outside GladTerm before switching daemon versions.

The new **GladTerm** light and dark theme pair is the default for new terminal and editor preferences. Open **Settings → Appearance** to try all 17 pairs. Existing theme choices are preserved.

## Try these workflows

- Hover over **+**, choose a split direction and click **Terminal**. Close the window and run `gladterm` to resume the split on the same service. Closing a tab detaches its sessions. Reconnect in **Sessions**. To open it from a terminal, press **Ctrl+Shift+O**. Ending a session stops its program and removes its history.
- Run `gladterm open` in a trusted project. Click **New pane** to add missing Sessions and Files tabs to the left dock. Fixed docks stay visible across tabs. Drag a tool tab into a split to keep it on one tab. To place Files alone, hover over **New pane**, choose **Split right** and click **Files**. Select a disposable text file or binary copy to open **Editor**. Press **Ctrl+F** to find text, **Ctrl+G** to go to a line or **Ctrl+S** to save. Try an animated GIF for an image preview.
- Click the logo or press **Ctrl+,** to open Settings. Try the Terminal, Chat and Editor previews in **Appearance**. Turn off **Always use scheme background** to see the native terminal and editor backgrounds. In **Fonts & layout**, choose a font, fallback order, size and ligature setting for each role.
- Press **Ctrl+Shift+G** for **Git**. Click a commit to read its patch. **History** returns to the list and **Worktree** compares tracked changes with HEAD.
- In a new default local Bash or Zsh pane, type `claude` or `codex` with no arguments to start an installed agent in the same shell. The original TUI appears first. **F6** switches views. Handle sign-in and approvals in Terminal. Exit the agent to resume your shell. Run `opencode` or another recognized ACP program to use its original TUI. Click **Chat** to start a separate conversation in a new tab.
- For a quick read-only test on the same trusted network, press **Ctrl+Shift+H** and choose **Share this computer → Wi-Fi / LAN → Create pairing code**. On a second Linux desktop, open **Ctrl+Shift+H → Join with code**. Keep the invitation private. Sharing exposes all session screens. Choose **Stop sharing** when done. For full remote tabs, use SSH. See [remote setup](remote.md).

## Known limits

- Text and Hex can edit complete files up to 256 KiB. Hex overwrites bytes without changing file length. Save refuses to replace files with extended attributes it cannot keep, such as `user.*` metadata, capabilities or custom access control lists.
- Files never overwrites an existing entry. On filesystems without an atomic rename that guarantees this, such as NFS and some FUSE mounts, a move takes two steps. An interrupted move can leave both names of a file or an empty folder. A file saved over the original during the move can be lost. If the filesystem also lacks hard links, files cannot be copied or moved there. Use your file manager instead.
- Existing aliases or functions with the same name take precedence. Options, pipes and redirections bypass the shell integration. Use `command claude`, `command codex` or `command opencode` to run a CLI directly. **F6** cannot recover startup events that were never recorded.
- If part of a Claude Code reply never reaches GladTerm, Chat can keep sending paused after the agent is done. Continue in Terminal. Chat recovers with the second message submitted after that reply began. The missing text does not come back.
- Bash and Zsh shortcuts isolate agent input in a PTY at startup. [Switching to Chat](agents.md#open-chat-from-your-shell) keeps the running Claude Code or Codex process. Without shell integration, Chat can display recent messages from a matching Claude transcript. Otherwise only the visible terminal screen is available. After an unexpected exit, check the last turn before resending.
- Claude Code permission events carry only a tool name. When several calls to the same tool run at once, **Needs approval** can clear early. The original screen is authoritative.
- New binaries do not replace running services. If features seem missing, follow the [daemon upgrade steps](linux-release.md#switch-the-daemon) after saving your work. A reboot ends running sessions.
- Sessions shows current activity. A successful turn can show **Ready** there and leave a **Completed** notification in **Ctrl+Shift+M** (Inbox). A notification never authorizes input.

## Scope

The archive includes the desktop, daemon, CLI, shell integration and helper programs. It uses Lucide symbols for third-party agents and file categories. It includes the desktop fonts and regional CJK fallback. Install your own shells and agents. Additional scripts and emoji may require system fonts. The archive does not include a mobile client or a hosted connection service.

Feedback is most useful with your distribution, desktop, display server, the output of `gladterm --version`, exact steps and expected result. Remove private terminal contents, hostnames and file paths from examples. [Report possible vulnerabilities privately](https://github.com/gladoffice/gladterm/security/advisories/new). See the included SECURITY.md for guidance.
