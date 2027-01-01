# Troubleshooting

[Guide](README.md) · [Session recovery](workspace.md#reattach-and-restore) · [SSH](remote.md)

Start by checking the host, session number and whether you control it. Before retrying a command or prompt, check the program's actual screen. A missing reply can mean the host accepted the input before the connection dropped.

## Which screen am I on?

| Screen | What F5 does |
|---|---|
| Sessions | Refresh the host's session list |
| Terminal search | Refresh the selected terminals and repeat the query |
| File search | Repeat the file search with the current folder and filters |
| AI conversations | Read saved messages again to include new prompts and replies |
| Disconnected | Reconnect to the original service instance and session |

Use **F6** to switch between the original program and Chat in a managed Claude Code, Codex or OpenCode session. On Linux this also works for [Antigravity](../agents.md#antigravity-in-its-terminal). ACP sessions show their connection log instead. A plain shell has no Chat view.

## A new feature is missing after an update

Check the launcher first. `gladterm --version` prints the installed version, and `gladterm update service` prints the version of the running service. **Restart window** in **Settings → About & updates** loads an updated client. An already running service keeps its old code and PTYs. For example, the new desktop can [save a selected area](terminal.md#save-a-screenshot) while an old service still lacks scrollback export.

Use the same profile to list sessions and check for work in detached shells. To replace the service, use [Restart service](README.md#restart-after-an-update), which asks before it ends anything. For SSH, check the service on the remote host. Never end a session merely to diagnose a version mismatch.

## Bash leaves text behind after resizing

If a colored prompt wraps beside Files and Editor and the caret moves into the prompt when you widen the window, check `bash --version` on the session host. GNU [Bash 5.3 patch 20](https://ftp.gnu.org/gnu/bash/bash-5.3-patches/bash53-020) and [Readline 8.3 patch 6](https://ftp.gnu.org/gnu/readline/readline-8.3-patches/readline83-006) correct the prompt width calculation. Use a package with the fix and start a new shell. Reattaching to a session keeps the existing shell process.

Bash 5.1 and older also leave copies of a one-line prompt that is wider than the window after you resize it. Bash 5.2 and Zsh 5.8 or newer redraw such a prompt cleanly.

If the host cannot upgrade yet, a short prompt avoids the wrap. At an empty Bash prompt, run `PS1='\$ '` to try it for this shell. To keep the path on its own line, try `PS1='\w\n\$ '` instead. Neither command changes the shell startup files. On affected versions, Readline can send a cursor move without an erase when you press Backspace. GladTerm must keep the original text for programs that deliberately move over it.

## Sessions and startup

- **An open request timed out.** Run `gladterm list --details` on the same host, with the same `--socket` prefix if applicable. If a new session exists, attach to it. Repeating the launch may run the command twice.
- **The host is busy.** Choose **Detach pane** from the command palette for idle panes to free connections. Check the desktop, service and SSH process limits if you use many sessions.
- **The window is read-only.** Ask the controller to release the session. A disconnected controller can retain ownership until the host sees the connection close. Receiving a final screen from an exited program also leaves nothing to type into. Start a new shell in that case.
- **Connection lost.** Restore the tunnel or service connection, then click **Reconnect**. If the old SSH process is still exiting, wait for it to finish. If the service restarted, copy any remaining draft and open a fresh session list. A reused ID can refer to an entirely different program.
- **The last window did not reopen.** Enable **Restore previous layout** in [Startup](configuration.md#startup) and run `gladterm` without `open`. Only the main window saves its layout. A window created with **New window** or `gladterm open` leaves the saved layout untouched, even if you close it last. If tools reopen but terminals are missing, check that the same service is running. If you closed every tab before closing the window, an empty workspace is expected. Use **Ctrl+Shift+O** to reconnect to a detached session. If the connection fails or [last-window.json](workspace.md#restore-a-window) is damaged, choose **Retry list** to attach manually. If saving fails, press **Esc** to keep working and check write access to the state directory.
- **An agent conversation did not continue.** Read the reason in the pane, fix it and choose **Try again**. If the pane offers **Continue here**, close the conversation everywhere else first. Some programs and sessions [cannot come back](../agents.md#continuing-after-a-restart).
- **The status of an agent is wrong or Unknown.** Run `gladterm explain ID` to see [which source or rule decided](../agents.md#status-of-agents-without-events). You can add your own rules.
- **The wrong shell starts.** Check the service's launch environment and [startup script](configuration.md#what-runs-when-a-session-starts). To try a particular shell, run `gladterm open -- /bin/bash`. Changing an environment variable in an existing shell only affects its descendants.

## Input and display

- **Typing paused.** Finish or cancel any [input method composition](terminal.md#input-methods), then follow the footer. After a slow connection or rejected input, inspect the program for partial commands before pressing Enter.
- **Send paused.** Open **Adapter**, copy the local draft and use **F6** to inspect the prompt. Resolve any pending approval or existing input in the program itself. A foreground match alone cannot establish that the agent is ready.
- **Unexpected shortcuts.** Check **Ctrl+Alt+K**. GladTerm skips entries in `keys.json` that it cannot use and names them when you open the palette. A file that is not valid JSON leaves every shortcut at its default. Correct the file, and open windows apply it at once.
- **GladTerm opens with default settings and shows an error.** It could not read [settings.json](configuration.md#edit-settingsjson) and leaves the file alone. The message names the file and the place of the error. Correct it in another editor, and all windows apply it at once. To start over, use **Reset all** in Settings.
- **A program left the terminal with wrong colors, characters or modes.** Run `gladterm terminal reset --session N`. The program keeps running, but the screen and the scrollback are deleted. Press **Ctrl+L** to redraw a prompt.
- **Missing symbols or a blank desktop.** Check that the configured font family is installed and includes the required glyphs. Verify the display session, graphics driver and [build prerequisites](README.md#build-and-install). A headless host can use `gladterm open --detach` with a separate desktop.
- **New controls appear but a feature is unavailable.** An old service can still be running after installation. Keep active work intact and [try the new version separately](README.md#isolate-a-development-build). [Switch services](README.md#update-or-uninstall) after finishing the old sessions.
