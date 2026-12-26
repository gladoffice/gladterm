# GladTerm on Windows

GladTerm for Windows is a new, unsigned preview. [Releases](https://github.com/gladoffice/gladterm/releases) after 1.0.0-alpha.0.dev.8 include an installer and a portable ZIP for x64 and ARM64. It has hardly been tried on real computers, so keep another terminal at hand.

GladTerm is made for Windows 11. The installer also accepts Windows 10 version 1809 or later, which has not been tested. Automated tests of the service, the window and the packages run on GitHub's Windows Server for x64 and on Windows 11 for ARM64, both without a graphics card. The service tests use the real PowerShell, cmd and Git Bash and stand-ins for Codex, Claude Code and ACP agents.

## Choose a package

| File | Use |
| --- | --- |
| `gladterm-VERSION-windows-CPU-setup.exe` | Installer |
| `gladterm-VERSION-windows-CPU.zip` | Portable folder without an installation |

Choose `x86_64` for x64 processors from Intel and AMD or `aarch64` for ARM64, such as Snapdragon. **Settings → System → About** names yours under **System type**. Neither package needs administrator rights or the Visual C++ runtime.

Compare the checksum of the download with the `.sha256` file beside it.

```powershell
Get-FileHash .\gladterm-*-setup.exe
```

With [GitHub CLI](https://cli.github.com/) you can also check that GladTerm's release workflow built it. Give the exact filename.

```powershell
gh attestation verify gladterm-VERSION-windows-x86_64-setup.exe --repo gladoffice/gladterm --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml
```

## Open an unsigned installer

GladTerm has no code signing certificate yet. Microsoft Defender SmartScreen therefore stops the installer after a download from a browser and shows **Windows protected your PC** with an unknown publisher.

1. Compare the checksum first.
2. Choose **More info**, then **Run anyway**.

SmartScreen counts downloads of each unsigned file separately, so the warning returns with every version. Your organization can remove **Run anyway**. **Smart App Control** on Windows 11 can block unsigned programs without a way around it. Turning it off affects the whole computer, so do not do that only for GladTerm.

For the ZIP, open **Properties** of the downloaded file, select **Unblock** and extract it afterwards. Otherwise Windows can warn about each program inside. In PowerShell, `Unblock-File` does the same.

## Install

The installer is in English or Chinese and copies GladTerm to `%LOCALAPPDATA%\Programs\GladTerm` for your account. It adds **GladTerm** to the Start menu and offers two options.

- **Add the gladterm command to PATH** is selected. Open a new terminal afterwards.
- **Add "Open in GladTerm" to the menu of folders** is not selected. On Windows 11 the entry is under **Show more options**.

**Open with** in Explorer can use an installed GladTerm for every file. It is not the default for any type unless you [choose that](guide/workspace.md#open-files-with-gladterm). The uninstaller removes the entry.

To use the ZIP, extract its folder to a place you can write to and open `gladterm-start.exe`. `gladterm.exe` is the command line. The portable copy uses the same settings and sessions as an installed one. It does not register itself for **Open with**. There you can choose `gladterm-start.exe` yourself.

## Update

Run the new installer over the old version. If the session service is running, the installer asks what to do.

- **Keep all sessions running** is the default. The installer moves the programs in use aside as `.exe.old-1` and puts the new ones in their place. Running sessions and open windows stay on the old version. To switch, [restart the window and the service](guide/README.md#restart-after-an-update). The next update removes the old files.
- **End all sessions** also ends the programs in them. If a session does not end, no files change.
- **Cancel** changes nothing.

The installer asks before it replaces a newer version. A silent installation replaces it without a question.

Run the installer outside GladTerm if you want to end the sessions. It would otherwise end itself.

For the ZIP, end your sessions, run `gladterm stop`, close the windows and replace the folder. Windows does not replace programs that run, so a restart cannot update this copy.

## Uninstall

Use **Settings → Apps → Installed apps**. If sessions are running, the uninstaller asks before it ends them. It waits until you close open windows. It then asks whether to delete your settings and history too. **No** is the default and keeps them in `%APPDATA%\gladterm` and `%LOCALAPPDATA%\gladterm`. Files that you added to the program folder always stay.

A portable copy has no uninstaller. Stop the service and delete its folder.

## Administrator rights

GladTerm does not run as administrator. Its settings, plugins and environment belong to your account, and all your programs can change them. Started with **Run as administrator** or from an elevated terminal, the window, the service and every `gladterm` command except `--version` show a message and end. Open GladTerm from the Start menu instead, or double-click `gladterm-start.exe` of the ZIP.

For a command that needs administrator rights, use `sudo` in a tab. Windows 11 version 24H2 and later have it. Turn on **Enable sudo** in **Settings → System → Advanced** and choose **In a new window**, which is the default, or **Input closed**, which shows the output in the tab. Avoid **Inline**, because every program of your account that can type into the tab could then type into the elevated command too.

```powershell
sudo netstat -ab
```

Without `sudo`, open an elevated PowerShell in a window of its own.

```powershell
Start-Process powershell -Verb RunAs
```

An administrator who signs in over the network, for example with SSH, can get these rights at once, without a question. GladTerm refuses there too. Sign in with an account without administrator rights.

GladTerm runs normally if User Account Control is off (`EnableLUA` is 0) or you use the built-in Administrator account without Admin Approval Mode (`FilterAdministratorToken`). All programs of the account have the same rights then, so there is nothing to keep apart. GladTerm reads this from Windows and the settings of the computer, which only an administrator can change. No option or environment variable changes it.

If you start the installer as administrator, it does not offer to open GladTerm at the end. It cannot end sessions either, and neither can the uninstaller. Both then change nothing and ask you to start them normally.

## Install without a window

The installer comes from [Inno Setup](https://jrsoftware.org/ishelp/topic_setupcmdline.htm) and accepts its options. These are useful for scripts.

| Option | Effect |
| --- | --- |
| `/VERYSILENT /SUPPRESSMSGBOXES` | Ask nothing. Sessions keep running |
| `/SESSIONS=end` | End all sessions. [As administrator](#administrator-rights), change nothing while the service runs and exit with code 7 |
| `/SESSIONS=cancel` | Change nothing while the service runs and exit with code 7 |
| `/MERGETASKS=folder` | Add the folder menu entry. `!folder` removes it, `!path` leaves PATH alone |
| `/DIR="D:\GladTerm"` | Install to another folder |
| `/LOG="setup.log"` | Write a log |

The uninstaller `unins000.exe` accepts `/VERYSILENT /SUPPRESSMSGBOXES`. Without a window it never ends sessions on its own. It changes nothing and exits with an error while GladTerm runs. Add `/SESSIONS=end` to end sessions. Open windows still stop it. `/DELETEDATA` also deletes settings and history.

An update keeps the earlier folder and options.

## Desktop

Windows moves, resizes and arranges the window. Point at the maximize button on Windows 11 to choose a layout. Shortcuts are the same as on Linux. AltGr types characters, and Ctrl+Alt with other keys stays a shortcut.

The Editor and Files keep these rules of Windows:

- Files deletes to the Recycle Bin. On a drive without one, such as most USB sticks and network folders, it refuses and changes nothing.
- Names that Windows reserves or changes, such as `CON` or a name with a dot at the end, are refused. Existing files with such names or with very long paths work.
- Saving keeps permissions, attributes and other streams of a file. If another program holds the file open, saving fails and the draft stays.
- Network folders, and files that a cloud drive has not downloaded, get no thumbnails or details by themselves.
- Files hides mode, owner and group, which Windows does not have.
- Windows lets no normal program, and so not GladTerm, drop files on a program that runs as administrator.
- While you drag files over a program that does not respond, GladTerm can stop too, until that program answers or ends. Windows waits for its answer.

These commands are missing. Menus and the command palette leave them out:

- Screenshots of an area and Scroll select. Press Win+Shift+S and paste the picture. `gladterm screenshot pane` and `window` work.
- The color picker of the desktop and the primary selection.
- `--env` for a new pane. Set the variable in the shell.

GladTerm uses the OpenSSH client of Windows for remote hosts. It cannot forward to a private socket, so the tunnel uses a random address and port that only this computer reaches. Programs of other users who are signed in to the same computer could connect to it while the window is open. Do not use remote hosts on a computer that you share at the same time.

## Shells

A new terminal starts the first of these that exists: PowerShell 7, Windows PowerShell, cmd. An absolute path of a program in the user variable `SHELL` goes first. GladTerm also finds the Bash of Git for Windows and the distributions of WSL.

GladTerm adds marks to the prompt of both PowerShells. They tell where a command starts and ends, its exit code and the current folder. Your profile runs first and your prompt stays as it is. The marks need PSReadLine, which both load by default. In other shells the commands work without exit codes. To turn the marks off for new tabs, clear **Settings → Terminal → Mark prompts and commands in shells**. PowerShell then still tells the current folder.

Windows has no foreground process group. GladTerm takes the latest program that a shell started as the one in the foreground. Programs with windows of their own do not count.

## End of a terminal

A terminal collects all programs that run in it. When you close it, GladTerm ends them, also a server without a console. Programs that show a window and what they started stay open, because they can hold unsaved work. The same applies to what Codex or an ACP agent opened when you leave the agent. If its helper crashes or is killed, the program that the helper started ends at once. Other programs of the agent can run until you close the terminal. When the shell exits by itself, programs without its console keep running.

`gladterm terminal signal` knows `interrupt`, `terminate` and `kill`. Windows has no counterpart of the others.

## Stop the service

The service keeps your terminals after the last window closes. The installer can [update GladTerm](#update) while it runs. End your sessions and stop the service only before you replace files by hand, such as those of the ZIP.

```powershell
gladterm list
gladterm stop
```

`stop` refuses while sessions exist. Restarting or signing out ends the service and its terminals.

## Where files are

| Files | Location |
| --- | --- |
| Settings, keys, plugins, `startup.lua` | `%APPDATA%\gladterm\` |
| Control sockets and Chat events | `%LOCALAPPDATA%\gladterm\run\` |
| Crashes of the service | `%LOCALAPPDATA%\gladterm\crash.log` |
| Crashes, errors and warnings of the desktop | `desktop.log` in the directory of the control sockets |

If the service crashes, `crash.log` gets one line with the version, the time, the place in the source code and a fixed message. It never contains text of a terminal, a session or a command line, and it starts again after 64 KB. Windows notes crashes outside of GladTerm's own code in Event Viewer under **Windows Logs → Application**.

Errors and warnings of the desktop go to `desktop.log` in the directory of the control sockets. The file stays on your computer. Paths of your files can appear in it, so read it before you send it to anyone.

The first notification adds the name GladTerm below `HKEY_CURRENT_USER\Software\Classes\AppUserModelId`. Windows needs this to show notifications.

An absolute `XDG_CONFIG_HOME` or `XDG_RUNTIME_DIR` replaces the first or second directory. `crash.log` is then in `$XDG_RUNTIME_DIR\gladterm\`. Windows limits socket paths to 107 bytes.

The control sockets are Unix sockets, as on the other systems. The directory gives access only to your account, and the sockets inherit this. GladTerm [does not run as administrator](#administrator-rights).

## Programs of npm

npm installs programs such as Claude Code and Codex with a `.cmd` launcher. GladTerm reads the launcher and starts Node with its script directly. Every other batch file runs through cmd, which cannot take all arguments literally. GladTerm refuses to pass it quotes, percent signs or control characters.

## Limitations

- Chat inside the terminal of a running shell works for ACP agents only. For a new tab with Chat, use `gladterm claude` or `gladterm codex`, or click **OpenCode** in the **+** menu.
- Programs that a terminal opened as another user or with more rights do not end with it.
- Command Prompt and Git Bash do not tell GladTerm whether a built-in command such as `copy` runs. GladTerm therefore asks before it closes them once you have typed something. The same applies to PowerShell without PSReadLine. PowerShell with it asks only while a command runs.
- GladTerm cannot see that a program reads a password without showing it. A [screen reader](guide/terminal.md#use-a-screen-reader) then still gets the text of the terminal, though not the hidden characters.
- New sessions use the libghostty engine. Nobody has used it on Windows yet, and its developers do not test this build for ARM64. Settings > Terminal > Terminal engine also offers Alacritty.
- Files cannot list a tar archive with names outside the system code page of the computer, such as Chinese names on an English system. ZIP archives have no such limit.

## Build and test the service

Install Rust and the Visual Studio Build Tools with the C++ workload. For the [libghostty engine](vt.md#build-for-other-targets) also install Python 3.12 or later with pip. Without it, leave out the first command and `--features ghostty`. Every session then uses Alacritty. Then build and test from the root.

```powershell
python scripts/build_ghostty.py
cargo build --release --locked --features ghostty
cargo test --release --locked --features ghostty
python tests/windows/test_service.py
```

To run the desktop from a checkout, build it and put it next to the other programs. Then start `gladterm.exe`.

```powershell
cargo build --release --locked --manifest-path native-ui/Cargo.toml
copy native-ui\target\release\gladterm-ui.exe target\release\
python scripts\fetch_7zip.py target\release
```

Videos and some sounds need an `ffmpeg.exe`, either on `PATH` or the small one of GladTerm. Its build needs a Unix shell and make. Run `python3 scripts/build_ffmpeg.py --target x86_64-pc-windows-msvc` in WSL, on Linux or on macOS, with [make and nasm](../native-ui/README.md#build-and-run) installed. Use `aarch64-pc-windows-msvc` for ARM64. Copy the folder `target/ffmpeg/x86_64-pc-windows-msvc` to the same place in the checkout on Windows, and then run `python scripts\build_ffmpeg.py target\release` there.

The test copies the programs to a temporary folder and keeps all its data there. To try a build beside an installation, set absolute folders of your own for `XDG_RUNTIME_DIR` and `XDG_CONFIG_HOME`.

## Build the packages

Install Rust, Git for Windows, Python 3.12 or later with pip, [7-Zip](https://www.7-zip.org/), [Inno Setup 6.7](https://jrsoftware.org/isdl.php), and the Visual Studio Build Tools with a Windows SDK and the C++ libraries for the target CPU. An x64 computer can build for both CPUs after `rustup target add`. First build FFmpeg on another system and copy it, as described above.

```powershell
python scripts\package_windows.py x86_64
python scripts\package_windows.py --placeholder all x86_64
```

The packages appear in `target\dist`. `tests\windows_package.py` installs, updates and removes them. It changes your account and PATH, so run it only on a disposable computer.

- [resources.rs](../packaging/windows/resources.rs) gives each program its icon, version and manifest during a normal `cargo build`. The manifest selects UTF-8, per-monitor scaling and long paths. GPUI links its own manifest into the desktop, without UTF-8 and long paths. The package script replaces it.
- [gladterm.ico](../packaging/windows/gladterm.ico) comes from `assets/gladterm.svg` with the dark center of the macOS icon, in nine sizes from 16 to 256 pixels. The smallest is drawn pixel by pixel in `assets/gladterm-16.svg`. `wizard.png` is the same picture for the installer window. Run `node scripts/app-icons.mjs` after changing the logo.
- [gladterm-start](../packaging/windows/programs/src/start.rs) opens GladTerm without a console window and shows errors in a dialog. Start menu, folder menu and installer use it.
- [gladterm.iss](../packaging/windows/gladterm.iss) is the installer. Its Start menu entry has the application ID `gladterm`. The desktop sets the same ID for notifications and taskbar pins.
- [fetch_7zip.py](../scripts/fetch_7zip.py) takes `7z.exe` and `7z.dll` out of the official installer of 7-Zip and checks its SHA-256.
- [build_ffmpeg.py](../scripts/build_ffmpeg.py) builds `ffmpeg.exe`. In the workflow, [a job on Linux](../.github/workflows/ffmpeg-windows.yml) does this for both CPUs.
- The programs contain the C runtime. The script refuses a program that needs the Visual C++ runtime, has the wrong CPU or names a local folder.

### How a package is made

The [workflow](../.github/workflows/windows-package.yml) runs only on demand and for a release. A manual run builds and tests both CPUs or the one you choose. Without `--release` the filename has `test` and the commit in it, and the installer shows them. Only the release workflow passes `--release`. The x64 test of a manual run also updates the last two packages of that branch, with a window and a session open.

`--placeholder all` packages stand-ins in place of every program, `--placeholder desktop` only for the desktop. Both test the installer when a program does not build. Add any further file to `stage` in [package_windows.py](../scripts/package_windows.py). The installer copies the whole folder.

The installer relies on this behavior.

- `gladterm list` prints one session per line and starts with its number. `gladterm close ID` ends it. `gladterm stop` ends an idle service.
- `gladtermd.exe` is the service. Its helpers start from the folder where it started, even after its file was renamed.
- Every `gladterm` command except `--version` ends with code 77 if GladTerm [refuses to run](#administrator-rights). The installer then does not offer to open it or try to end sessions, and `gladterm-start` lets the desktop show the message.
- User data is only in the two [folders above](#where-files-are). An uninstallation with `/DELETEDATA` removes both.

### Publish them

The job `windows` in [preview.yml](../.github/workflows/preview.yml) builds and tests the x64 and ARM64 packages for a release and in a manual run on `main`. They need the same checksums and build provenance as the others. If they fail, nothing is published for any system.

Signing, publishing and the text on the release page follow the packages of that job. To leave out ARM64, give the job `arch: x86_64` and correct the [release notes](alpha-notes.md), the READMEs, the website and this guide.

### WinGet

[packaging/winget](../packaging/winget) has the manifest templates. `scripts/winget.py` fills in the version, checksums and links for a folder with the installers or their `.sha256` files. It leaves out ARM64 if there is no such installer. A manual run of the package workflow for both CPUs validates the result. So does a release.

```powershell
python scripts\winget.py target\dist manifests
winget validate --manifest manifests
```

Nothing is submitted. After a release with Windows installers, a maintainer can propose these files in [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) under `manifests/g/GladOffice/GladTerm/VERSION/`. WinGet compares the checksum, so publish the release first and never replace its files. Afterwards the update notice can offer `winget upgrade GladOffice.GladTerm`.

### Code signing

A signature names the publisher and lets SmartScreen carry its trust from one version to the next. It does not remove the first warnings. Since 2024 that is also true for EV certificates. The table follows [Microsoft's comparison](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options) and the [terms of SignPath Foundation](https://signpath.org/terms.html), read in December 2026.

| Option | Cost | Needs |
| --- | --- | --- |
| Azure Artifact Signing | About $10 a month | A paid Azure subscription and an identity check. Open to organizations in the USA, Canada, the EU and the UK, and to individuals in the USA and Canada. Signs from GitHub Actions |
| OV certificate | $150 to $300 a year | An identity check. The key stays on a hardware token or in a cloud HSM. Only the latter works with GitHub Actions |
| EV certificate | $400 a year or more | As above, with a stricter check and no advantage in SmartScreen |
| SignPath Foundation | Free for accepted open source projects | A public code signing policy, multi-factor authentication and an approval of each release. Windows then names SignPath Foundation as the publisher |
| Microsoft Store | Free as MSIX | A developer account and another package format. An EXE installer in the Store still needs an own certificate |

To add a signature, sign the programs in `stage` before the ZIP and installer are made. Then pass Inno Setup a `SignTool`, so that it also signs the installer and the uninstaller. Use a timestamp, or the signature ends with the certificate.
