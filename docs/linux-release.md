# GladTerm for Linux · 0.1.0-alpha.1 preview

This is a development build. No reviewed public archive or checksum is available yet. Keep another terminal installed for recovery.

## What to try

- Start a build, close the window and reconnect to the same shell through **Sessions**.
- Hover over **+** to start a program in a tab or split. Search tabs and terminal history from the title bar.
- Press **F6** to switch between the original terminal and Reader or Chat. The original CLI still handles sign-in and approvals.
- Use [SSH](remote.md) to watch or control a session from a second Linux desktop.

## Install from source

The target is Linux with X11 or Wayland and a working Vulkan or OpenGL driver. The reference build used Ubuntu 26.04.1 on x86-64. Install the [build dependencies](guide/README.md#build-and-install) and [Rust 1.100.1 for the desktop](../native-ui/README.md#build-and-run). From the repository root, run these as your own user.

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh
~/.local/bin/gladterm --version
~/.local/bin/gladterm open
```

You should see a shell. Run `pwd`, close the window, then run `~/.local/bin/gladterm` from your original terminal. Select the session and press **Enter** to resume it.

The regular install shares sessions and settings with the source checkout. To keep your working terminals separate, follow the [Daily instructions](daily.md) instead. Updating the regular install leaves Daily alone.

## Upgrade without interrupting work

Keep the previous working checkout and its built files. Before updating, privately back up the `gladterm` directories under `${XDG_CONFIG_HOME:-$HOME/.config}` and `${XDG_STATE_HOME:-$HOME/.local/state}` if present. They can contain sensitive data. This backup cannot restore running processes.

Build both components in a separate checkout and rerun its installer. Existing windows and the daemon keep their loaded code. The CLI version identifies the installed launcher only. If you still need an active session, keep the old window open and postpone switching the daemon.

### Switch the daemon

1. From another terminal, run `~/.local/bin/gladterm list --details`. Check with anyone using these sessions remotely.
2. Save your work, exit programs normally and copy any output you need. Remove each finished session from **Sessions**. **Ending a session discards its history and can terminate running programs.**
3. Close GladTerm windows. Once the list is empty, run `~/.local/bin/gladterm stop`. If it reports remaining sessions, inspect them before continuing.
4. For an upgrade, launch GladTerm again. For removal or rollback, leave it stopped.

## Remove or roll back

Use the checkout that installed the **current** build. With the daemon stopped, run the following there.

```bash
./scripts/install.sh --uninstall
```

This removes the installed application, menu entry and icon. Configuration, plugins and saved layouts remain. If the installer reports extra files in its install directory, inspect and move the files you want to keep before continuing.

For rollback, now run `./scripts/install.sh` from the saved **previous** checkout. Installing old files directly over a newer build can leave helpers that the old uninstaller does not recognize. If the older version cannot read your settings, move the new configuration and state directories aside and restore your private copies. Launch `~/.local/bin/gladterm open` and check a new shell.

## Known limits

- A session survives closing the window only while its daemon runs. Rebooting ends sessions, and signing out may stop them.
- Use matching desktop and host builds. After a network interruption, inspect the live terminal before sending anything again. A previous submission may have reached the program.
- Agent features depend on the program and launch method. Return to Terminal to review an unfamiliar prompt or approval.
- Screen reader coverage is incomplete, especially terminal text and Chat. See the [release checklist](../TODO.md) and [troubleshooting guide](guide/troubleshooting.md).
