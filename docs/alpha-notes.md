# GladTerm 0.1.0-alpha.1 for Linux

This unsigned x86-64 build is for testing. Keep a working terminal available. Read the [installation and rollback instructions](linux-release.md) before upgrading. Save your work outside GladTerm before switching daemon versions.

## Try these workflows

- Hover over **+**, choose a split direction and select a shell. Closing a tab detaches its sessions. Use **Ctrl+Shift+O** to reconnect. Ending a session stops its program and removes its history.
- Start the desktop from a project directory. Press **Ctrl+Shift+L** and choose **Files**. Select a disposable source file or a copy of a binary, click **Edit**, then save with **Ctrl+S**. Only complete files up to 256 KiB for Code and 32 KiB for Hex are editable. Hex overwrites bytes in place within the buffer. Save refuses to replace files with extended attributes or custom access control lists. Use the Files address field to browse local paths, including `~`. Choose a local terminal above the address to follow its working directory.
- In a new default local Bash or Zsh pane, type `claude` or `codex` with no arguments to start an installed agent in the same shell. Keep **Match foreground app** selected. **F6** switches views. Handle sign-in and approvals in Terminal. Exit the agent to resume your shell. The `opencode` shortcut uses ACP. Choose **Exit ACP** when idle with an empty draft.
- For a quick read-only test on the same trusted network, press **Ctrl+Shift+H** and choose **Share this computer → Wi-Fi / LAN → Create pairing code**. On a second Linux desktop, open **Ctrl+Shift+H → Join with code**. Keep the invitation private. Sharing exposes all session screens. Choose **Stop sharing** when done. For full remote tabs, use SSH. See [remote setup](remote.md).

## Known limits

- Existing aliases or functions with the same name take precedence. Options, pipes and redirections bypass automatic Chat. Use `command claude`, `command codex` or `command opencode` to run a CLI directly. **F6** cannot recover startup events that were never recorded.
- New binaries do not replace running services. If features seem missing, follow the [daemon upgrade steps](linux-release.md#switch-the-daemon) after saving your work. A reboot ends running sessions.
- Sessions shows current activity. A successful turn can show **Ready** there and leave a **Completed** notification in **Ctrl+Shift+M** (Inbox). A notification never authorizes input.

## Scope

The archive includes the desktop, daemon, CLI, shell integration and helper programs. It uses Lucide symbols for third-party agents. Install shells, fonts and agents separately. The archive does not include a mobile client or a hosted connection service.

Feedback is most useful with your distribution, desktop, display server, GladTerm version, exact steps and expected result. Remove private terminal contents, hostnames and file paths from examples. See the included SECURITY.md for reporting guidance.
