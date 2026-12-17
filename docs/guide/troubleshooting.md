# Troubleshooting

[Guide](README.md) · [Session recovery](workspace.md#reattach-and-restore) · [SSH](remote.md)

Start by checking the host, session number and whether you control it. Before retrying a command or prompt, check the program's actual screen. A missing reply can mean the host accepted the input before the connection dropped.

## Which screen am I on?

| Screen | What F5 does |
|---|---|
| Sessions | Refresh the host's session list |
| Search in terminal | Refresh the selected terminals and repeat the query |
| Reader | Reload the Reader or rematch the foreground program |
| [Disconnected](../images/native-disconnected.png) | Reconnect to the original service instance and session |

**F6** switches between the original terminal and the enhanced view when enabled. To get F6 through to an application on the grid, press **Shift+F6** or disable Reader in Plugins.

## Sessions and startup

- **An open request timed out.** Run `gladterm list --details` on the same host, with the same `--socket` prefix if applicable. If a new session exists, attach to it. Repeating the launch may run the command twice.
- **The host is busy.** Detach idle panes with **Ctrl+Shift+W** to free connections. Check the desktop, service and SSH process limits if you use many sessions.
- **The window is read-only.** Ask the controller to release the session. A disconnected controller can retain ownership until the host sees the connection close. Receiving a final screen from an exited program also leaves nothing to type into. Start a new shell in that case.
- **Connection lost.** Restore the tunnel or service connection, then click **Reconnect**. If the old SSH process is still exiting, wait for it to finish. If the service restarted, copy any remaining draft and open a fresh session list. A reused ID can refer to an entirely different program.
- **The last window did not reopen.** Run `gladterm` without `open`. If tools reopen but terminals are missing, check that the same service is running. If you closed every tab before closing the window, an empty workspace is expected. Use **Ctrl+Shift+O** to reconnect to a detached session. If the connection fails or [last-window.json](workspace.md#restore-a-window) is damaged, choose **Retry list** to attach manually. If saving fails, press **Esc** to keep working and check write access to the state directory.
- **The wrong shell starts.** Check the service's launch environment and [startup script](configuration.md#what-runs-when-a-session-starts). To try a particular shell, run `gladterm open -- /bin/bash`. Changing an environment variable in an existing shell only affects its descendants.

## Input and display

- **Typing paused.** Finish or cancel any [input method composition](terminal.md#input-methods), then follow the footer. After a slow connection or rejected input, inspect the program for partial commands before pressing Enter.
- **Send paused.** Open **Adapter**, copy the local draft and use **F6** to inspect the prompt. Resolve any pending approval or existing input in the program itself. A foreground match alone cannot establish that the agent is ready.
- **Unexpected shortcuts.** Check **Ctrl+Alt+K**. GladTerm skips entries in `keys.json` that it cannot use and names them when you open the palette. A file that is not valid JSON leaves every shortcut at its default. Correct the file or move it aside and reopen the window.
- **Settings prevent startup.** Launch from a shell to see the file and error. Correct unknown fields, invalid colors or out-of-range values in [ui.json](configuration.md#edit-uijson). Move the file aside to load defaults.
- **Missing symbols or a blank desktop.** Check that the configured font family is installed and includes the required glyphs. Verify the display session, graphics driver and [build prerequisites](README.md#build-and-install). A headless host can use `gladterm open --detach` with a separate desktop.
- **New controls appear but a feature is unavailable.** An old service can still be running after installation. Keep active work intact and [try the new version separately](README.md#isolate-a-development-build). [Switch services](README.md#update-or-uninstall) after finishing the old sessions.
