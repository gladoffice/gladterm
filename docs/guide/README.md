# GladTerm user guide

GladTerm runs your shell or program in a terminal session on a Linux, macOS or Windows host. The desktop window connects to that session. You can close the window, reopen it later, or [switch to another machine](remote.md) while the program keeps running.

| I want to… | Start here |
|---|---|
| Open a shell, try a build, upgrade | [First launch](#first-launch) · [Install](#build-and-install) · [Update](#update-or-uninstall) · [Isolate a development build](#isolate-a-development-build) |
| Copy, paste, search, take a screenshot, use an input method or a screen reader, show pictures | [Terminal and keyboard](terminal.md) · [Pictures](terminal.md#show-pictures) · [Screenshots](terminal.md#save-a-screenshot) · [Screen readers](terminal.md#use-a-screen-reader) |
| Read Markdown or work with an agent | [Chat](terminal.md#chat) |
| Arrange windows, split panes or edit files | [Color, duplicate or reopen a tab](workspace.md#arrange-tabs-and-panes) · [Move a tab or pane to a new window](workspace.md#move-work-to-another-window) · [Split a pinned dock](workspace.md#split-a-pinned-dock) · [Editor](workspace.md#edit-a-local-file) · [Open files from the file manager](workspace.md#open-files-with-gladterm) · [Large files](large-files.md) · [Code folding](editing.md#fold-code-in-the-file-editor) · [Search indexes](index.md) · [Git](workspace.md#inspect-git-changes) |
| Edit a picture, play a sound or video, open an archive | [Picture editor](workspace.md#edit-a-picture) · [Sounds](workspace.md#play-a-sound-file) · [Videos](workspace.md#play-a-video) · [Archives](workspace.md#extract-and-compress-archives) · [Office documents](workspace.md#preview-an-office-document) · [Previews of other formats](workspace.md#preview-other-formats) |
| Track agents or find a running shell | [Sessions and Notifications](workspace.md#sessions-and-notifications) · [Reattach and restore](workspace.md#reattach-and-restore) · [Agent status](../agents.md#status-of-agents-without-events) · [Continue agents after a restart](../agents.md#continuing-after-a-restart) |
| Change colors, fonts, shortcuts or startup | [Customize GladTerm](../customize.md) · [Preferences](configuration.md) · [Action reference](../actions.md) |
| Add an adapter or change new sessions | [Extension guide](../extensions/README.md) |
| Control windows, terminals and agents from a shell, a script or an agent | [Command line and Lua](../cli.md) · [All commands](../commands.md) · [Permissions of agents](../cli.md#permissions-of-agents) · [MCP](../mcp.md) · [Moving from WezTerm](../wezterm.md) · [Compatibility](../compatibility.md) |
| Connect over SSH or check a task from a phone | [Desktop and mobile access](remote.md) |
| Resolve an error | [Troubleshooting](troubleshooting.md) |

## First launch

After [installation](#build-and-install), choose **GladTerm** in the desktop launcher or run `gladterm`. The first launch opens a single terminal. Click **New pane** for **Files**, **Git** and **Sessions**. To start with Files and Sessions on the left, enable the dock in [Startup](configuration.md#startup). Later launches [restore the main window](workspace.md#restore-a-window) when possible. To start fresh, right-click the launcher and choose **New terminal window** or run `gladterm open`.

For a quick tour, use a project with an ordinary shell and no custom startup scripts.

1. Run `gladterm` in a project directory. Type `pwd` in the shell. Use the main window for this tour because `gladterm open` leaves the saved layout untouched.
2. Hover over **+**, select **Split right**, then click **Terminal** to open a second shell beside it. **Ctrl+Shift+Space** cycles between panes. Press **Ctrl+Shift+P** to find a command by name.
3. Click the top-right **×** and choose **Keep running**. In the original terminal, run `gladterm list --details`. Both sessions should still be there.
4. Run `gladterm`. The two shells should reopen side by side. To finish a shell, type `exit` in that shell. GladTerm retains the last screen until you remove the session.

The service starts on demand and inherits its launch environment, including `SHELL` and `PATH`. Variables of another terminal, such as `TMUX` and `TERM_PROGRAM`, do not reach the sessions. To set such a variable on purpose, use [`startup.lua`](../startup.md) or the startup file of your shell. It falls back to `/bin/sh` if `SHELL` is unset. Windows [chooses PowerShell first](../windows.md#shells). Sessions depend on that service staying alive. Logging out can stop user processes, and rebooting ends them. Supported agents can [continue their conversations](../agents.md#continuing-after-a-restart) afterwards.

To run a specific program, put its command after `--`, for example `gladterm open -- top`. To start a shell without opening a desktop window, use `gladterm open --detach` and attach later from Sessions.

## Build and install

To use a published Linux build, choose the [website installer](../linux-release.md#install-with-the-website-script), [Nix](../linux-release.md#run-or-install-with-nix) or a [distribution package](../linux-release.md#install-a-system-package). On a Mac, follow [GladTerm on macOS](../macos.md) to install the early preview. For Windows 11, there is a new preview with an unsigned installer. See [GladTerm on Windows](../windows.md).

To build GladTerm, use a Linux desktop with X11 or Wayland, a working Vulkan or OpenGL driver, [rustup](https://rustup.rs), a C compiler, pkg-config and Python 3. For [the small FFmpeg](../../native-ui/README.md#build-and-run), which plays videos and some sounds and shows HEIC photos, also install make, pip and, on x64, nasm. The desktop build uses Python to refresh translations. Install upstream OpenCC with `pipx install OpenCC==1.4.1` and make sure `opencc` is on PATH when regenerating Traditional Chinese. On Ubuntu, common build and font packages include the following.

```bash
sudo apt install build-essential nasm pkg-config python3 python3-pip pipx libxkbcommon-dev libxkbcommon-x11-dev \
  libwayland-dev libfontconfig1-dev libfreetype-dev fonts-dejavu-core \
  fonts-noto-core fonts-noto-cjk fonts-noto-color-emoji
```

Choose a graphics driver for your system, for example `mesa-vulkan-drivers` on hardware supported by Mesa. Build both projects from the repository root. `rust-toolchain.toml` selects Rust 1.100.1 for the whole repository, and the first command installs it if needed.

```bash
rustup toolchain install
cargo build --release --locked
./native-ui/build.sh
./gladterm
```

To keep a copy separate from the build directory, run the installer as your usual user.

```bash
./scripts/install.sh
~/.local/bin/gladterm --help
```

The installer puts a copy in `~/.local/lib/gladterm`, a launcher in `~/.local/bin` and a desktop entry and icon under `$XDG_DATA_HOME` (normally `~/.local/share`). Add `~/.local/bin` to your shell's `PATH` if needed. You can also use `./gladterm` from the repository wherever this guide uses `gladterm`.

## Update or uninstall

Update GladTerm the way you installed it. The [installation guide](../linux-release.md) covers each package in detail.

| Installation | Update |
| --- | --- |
| Website script | Run `curl -fsSL https://gladterm.com/install.sh \| sh` again |
| tar.gz archive | Extract the new archive and run its `scripts/install.sh` |
| deb, rpm or Arch package | Download the new package and [install it](../linux-release.md#install-a-system-package) with `apt`, `dnf`, `zypper` or `pacman` |
| AppImage | [Replace the file](../linux-release.md#run-an-appimage) with the new one and make it executable |
| Nix profile | Run `nix profile upgrade gladterm` |
| macOS app | Quit GladTerm and replace it in Applications |
| Homebrew | Run `brew update && brew upgrade --cask gladterm` |
| Windows installer | [Run the new installer](../windows.md#update) |
| Windows ZIP | End your sessions and close all windows. Open PowerShell in the GladTerm folder, run `.\gladterm.exe stop` and close PowerShell. Then [replace the folder](../windows.md#update) |
| Source checkout | Check out the new release and follow the steps below |

Open windows and the running service keep the version they loaded. [Restart them](#restart-after-an-update) to use the new one.

### Restart after an update

**Restart window** in **Settings → About & updates** or `gladterm restart window` starts the installed desktop with the same windows. Sessions keep running. All windows of the same process restart together. GladTerm refuses and changes nothing while one of them has unsaved edits, a draft, unfinished work such as a file operation, a tab of another host or a view of a plugin. If the new program does not start within 20 seconds, the old windows stay. `startup.lua` and `window.lua` do not run again.

**Restart service** or `gladterm restart service` replaces the local service. **This ends every terminal.** GladTerm first lists the sessions, also those without a tab, and the programs that run in them. Nothing ends until you confirm. Then the layout returns, and shells start again in their folders without their history. With **Restore previous layout** and **Continue agent conversations** on, saved agent conversations [continue](../agents.md#continuing-after-a-restart) when you open their tabs. If a session or another program starts after you saw the list, GladTerm ends nothing and shows the new list. A program with the same name as the one in the list ends without a new question. Save your work first and start nothing in these terminals until the restart is done.

- Other GladTerm processes, such as a window with its own `--socket`, have to close before a service restart. A service on another socket or a remote host is never restarted.
- For a command, also from an agent, the window shows a question like a [permission question](configuration.md#cli-permissions). It never takes the keyboard. Click an answer, or press **Ctrl+Alt+G** first. Always allow does not cover it.
- Without an open window, `gladterm restart service` prints the list. It also prints a value. Add `--yes VALUE` to end exactly these sessions. Run it outside of GladTerm.
- If a restart stops halfway, the new window says why and names a layout file. Run `gladterm layout restore --file FILE` to open what is missing.
- Nix and AppImages keep every version in its own folder, so a copy cannot restart as a newer one. GladTerm refuses and says so. Close its windows and open the new version. If About there says that the service is older, restart the service from that window. The sessions keep running until then.
- If the service already is the installed version, the question says that a restart does not change it.
- On Windows, the installer has to put the new programs in place first. A ZIP copy cannot be replaced while it runs, see [Update](../windows.md#update).

If the running service is not the installed one, About says so. The service of an earlier version can be restarted the same way.

### Update notices

About five seconds after the start and then once a day, GladTerm asks GitHub for its latest release. When a newer one exists, an icon appears at the right of the title bar. Click it to read the release notes, see how to update your installation and open the release page in your browser. **Dismiss this version** hides the icon until a newer release appears. GladTerm never downloads or installs an update.

Turn off **Check for updates** in **Settings → About & updates** to stop the automatic checks. **Check now** on the same page and the **Check for updates** command also work with the automatic checks off. A failed automatic check stays silent and waits for the next day.

Each check is one HTTPS request to `api.github.com` for the public [latest release](https://api.github.com/repos/gladoffice/gladterm/releases/latest). Its only headers are `Host`, `Accept: */*` and `User-Agent: GladTerm`. It carries no identifier, no account and no installed version. As with any request, GitHub sees your IP address. GladTerm respects `HTTPS_PROXY`, `ALL_PROXY` and `NO_PROXY`. It keeps the time of the last check, the latest release and your dismissed version in `update.json` in its state folder, normally `~/.local/state/gladterm`, so other windows and the next start do not ask again.

### Update a source checkout

1. Build both projects. When changing preview versions, follow the [upgrade guide](../linux-release.md#upgrade-without-interrupting-work). To reinstall the same build, rerun `./scripts/install.sh`. Existing windows and the running service continue using the versions they loaded.
2. To switch to the new build, [restart the window and the service](#restart-after-an-update). To stop the service by hand, first check `gladterm list --details`. Finish work in every session you intend to remove and save any local drafts. **`gladterm close ID` removes the session and can terminate its running program.** Replace `ID` with a number from the current service. Remove exited sessions too.
3. When the list is empty, run `gladterm stop`. The next `gladterm open` starts the updated local service. You can defer this step while you still need any of the sessions.

### Uninstall

Run `./scripts/install.sh --uninstall` from the checkout. This leaves running processes, settings, plugins and saved window state in place.

## Isolate a development build

The installed launcher and checkout normally use the same local service. To test a different service without touching daily sessions, use a private socket. In one terminal, from the checkout, run the following and leave it running.

```bash
dev=$(mktemp -d)
printf '%s\n' "$dev"
./gladterm --socket "$dev/control" serve
```

In a second terminal, from the same checkout, substitute the printed directory. Keep the `--socket` prefix on **every** command for this test.

```bash
dev=/tmp/REPLACE_WITH_PRINTED_DIRECTORY
./gladterm --socket "$dev/control" open --cd "$PWD" --workspace Dev
./gladterm --socket "$dev/control" list --details
```

An explicit socket requires a running service. Desktop shortcuts for local-only agent launchers are unavailable in this mode. To keep preferences, startup scripts and saved layouts separate as well, set `XDG_CONFIG_HOME` and `XDG_STATE_HOME` to fresh absolute directories in **both** terminals before starting the service and window. The shell still uses your account and personal files. When done, finish the test sessions and stop the foreground test service with **Ctrl+C** in the first terminal.
