# GladTerm for Linux · v1.0.0-alpha.0 pre-alpha

This unsigned pre-alpha is available to build locally. Public release is pending. An independent third-party security review is planned before beta. Keep another terminal installed for recovery.

## What to try

- Start a build, close the window and run `gladterm` to return to the same shell.
- Hover over **+** for programs or **New pane** for tools to [open a tab or split](guide/workspace.md#launch-a-tab-or-split). Search tabs and terminal history from the title bar.
- Press **F6** to switch between the original terminal and Chat. The original CLI still handles sign-in and approvals.
- Use [SSH](remote.md) to watch or control a session from a second Linux desktop.

## Install a preview archive

Use a trusted build for x86-64 Linux. You need Bash, a graphical session, a working graphics driver, system fonts and the XCB and xkbcommon runtime libraries. The desktop runs under X11 or Wayland. The glibc requirement depends on the builder. For example, the Ubuntu 26.04.1 reference desktop uses glibc 2.43 symbols. Run `getconf GNU_LIBC_VERSION` to check your machine. If a binary reports a missing GLIBC version, build from source on that machine or use a compatible build. Do not replace your system libraries for this preview.

Put the archive and its companion checksum in the same directory. Check the digest before extracting anything. A matching checksum detects a damaged download. Anyone who can replace both files can also replace the checksum. These previews are unsigned.

```bash
bundle=gladterm-1.0.0-alpha.0-linux-x86_64
sha256sum -c "$bundle.tar.gz.sha256" &&
    tar -xzf "$bundle.tar.gz" &&
    "./$bundle/scripts/install.sh" &&
    ~/.local/bin/gladterm open
```

If the checksum fails, stop and obtain a fresh archive and checksum from the same trusted source. After a successful install, type `pwd` in the new shell. Close its tab. In **Sessions**, select that shell and press **Enter** to return to the same process.

Install as your own user. Keep the extracted directory for uninstalling or rolling back. The archive includes [preview notes](alpha-notes.md), LICENSE, NOTICE.md, SECURITY.md, THIRD-PARTY-LICENSES.txt, [theme credits](../licenses/theme-licenses.txt) and font licenses in `assets/fonts/`. Source and development guide links in these documents refer to the full repository.

## Build a preview archive

From a clean source checkout with the desktop dependencies and Rust 1.100.1 active, run the following. The script stops if Git reports local changes, then records the commit that `gladterm --version` prints. For a source tree without Git, set `GLADTERM_BUILD_COMMIT` to the commit it came from. The test needs Xvfb, xauth, xdotool and a software graphics driver such as Mesa Lavapipe.

```bash
scripts/package-linux.sh
tests/linux-preview.sh target/dist/*.tar.gz
```

Pass a previous extracted build directory as the second test argument to verify a live upgrade and launch a shell after rollback. For example, run `tests/linux-preview.sh target/dist/*.tar.gz /path/to/previous-build`. The test runs a temporary installation with a private home and X server. Only use archives you trust. The manual **Linux preview archive** workflow creates a short-lived Actions artifact and does not publish a release.

## Install from source

The target is Linux with X11 or Wayland and a working Vulkan or OpenGL driver. The reference build used Ubuntu 26.04.1 on x86-64. Install the [build dependencies](guide/README.md#build-and-install) and [Rust 1.100.1 for the desktop](../native-ui/README.md#build-and-run). From the repository root, run these as your own user.

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh
~/.local/bin/gladterm --version
~/.local/bin/gladterm open
```

You should see a shell. Run `pwd`, close the entire window, then run `~/.local/bin/gladterm` from your original terminal. The shell should reopen with the output of `pwd` still visible.

The regular install shares sessions and settings with the source checkout. To keep your working terminals separate, follow the [Daily instructions](daily.md) instead. Updating the regular install leaves Daily alone.

## Upgrade without interrupting work

Keep the previous extracted directory or working checkout and its built files. If you have no earlier build, uninstalling is your recovery option. Before updating, privately back up the `gladterm` directories under `${XDG_CONFIG_HOME:-$HOME/.config}` and `${XDG_STATE_HOME:-$HOME/.local/state}` if present. They can contain sensitive data. This backup cannot restore running processes.

Extract the new archive in a separate directory or build both components in a separate checkout. When switching between different preview builds, first run `./scripts/install.sh --uninstall` from the previous directory to remove retired helpers. This leaves running programs, settings and saved layouts in place. If it reports extra files, inspect them before continuing. Then run `./scripts/install.sh` from the new directory. You can reinstall the same build directly. Existing windows and the daemon keep their loaded code. The CLI version identifies the installed launcher only. If you still need an active session, keep the old window open and postpone switching the daemon.

### Switch the daemon

1. From another terminal, run `~/.local/bin/gladterm list --details`. Check with anyone using these sessions remotely.
2. Save your work, exit programs normally and copy any output you need. Remove each finished session from **Sessions**. **Ending a session discards its history and can terminate running programs.**
3. Close GladTerm windows. Once the list is empty, run `~/.local/bin/gladterm stop`. If it reports remaining sessions, inspect them before continuing.
4. For an upgrade, launch GladTerm again. For removal or rollback, leave it stopped.

## Remove or roll back

Use the extracted directory or checkout that installed the **current** build. With the daemon stopped, run the following there.

```bash
./scripts/install.sh --uninstall
```

This removes the installed application, menu entry and icon. Configuration, plugins and saved layouts remain. If the installer reports extra files in its install directory, inspect and move the files you want to keep before continuing.

For rollback, now run `./scripts/install.sh` from the saved **previous** directory. Installing old files directly over a newer build can leave helpers that the old uninstaller does not recognize. Restore your private configuration and state copies if the older build cannot read the new settings. Keep the newer files separately. Launch `~/.local/bin/gladterm open` and check a new shell.

## Known limits

- A session survives closing the window only while its daemon runs. Rebooting ends sessions, and signing out may stop them.
- Use matching desktop and host builds. After a network interruption, inspect the live terminal before sending anything again. A previous submission may have reached the program.
- Agent features depend on the program and launch method. Return to Terminal to review an unfamiliar prompt or approval.
- Screen reader coverage is incomplete, especially terminal text and Chat. See the [release checklist](../TODO.md) and [troubleshooting guide](guide/troubleshooting.md).
