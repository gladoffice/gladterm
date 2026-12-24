# GladTerm on Windows

The service and the commands of GladTerm run as native programs on 64-bit Windows, on x64 and ARM64. The desktop does too. There is no download yet.

GladTerm needs Windows 10 version 1809 or later. Automated tests run on GitHub's Windows Server for x64 and Windows 11 for ARM64, with the real PowerShell, cmd and Git Bash. They use stand-ins for Codex, Claude Code and ACP agents.

## Build

Install Rust and the Visual Studio Build Tools with the C++ workload. Then build and test from the root.

```powershell
cargo build --release --locked
cargo test --release --locked
python tests/windows/test_service.py
```

The test copies the programs to a temporary folder and keeps all its data there. To try a build beside an installation, set absolute folders of your own for `XDG_RUNTIME_DIR` and `XDG_CONFIG_HOME`.

The desktop is a project of its own. Build it and put it next to the other programs. Then start `gladterm.exe` or `gladterm-ui.exe`.

```powershell
cargo build --release --locked --manifest-path native-ui/Cargo.toml
copy native-ui\target\release\gladterm-ui.exe target\release\
```

## Desktop

Windows moves, resizes and arranges the window. Point at the maximize button on Windows 11 to choose a layout. Shortcuts are the same as on Linux. AltGr types characters, and Ctrl+Alt with other keys stays a shortcut.

The Editor and Files keep these rules of Windows:

- Files deletes to the Recycle Bin. On a drive without one, such as most USB sticks and network folders, it refuses and changes nothing.
- Names that Windows reserves or changes, such as `CON` or a name with a dot at the end, are refused. Existing files with such names or with very long paths work.
- Saving keeps permissions, attributes and other streams of a file. If another program holds the file open, saving fails and the draft stays.
- Network folders, and files that a cloud drive has not downloaded, get no thumbnails or details by themselves.
- Files hides mode, owner and group, which Windows does not have.

These commands are missing. Menus and the command palette leave them out:

- Screenshots of an area and Scroll select. Press Win+Shift+S and paste the picture. `gladterm screenshot pane` and `window` work.
- The color picker of the desktop and the primary selection.
- `--env` for a new pane. Set the variable in the shell.

GladTerm uses the OpenSSH client of Windows for remote hosts. It cannot forward to a private socket, so the tunnel uses a random address and port that only this computer reaches. Programs of other users who are signed in to the same computer could connect to it while the window is open. Do not use remote hosts on a computer that you share at the same time.

## Shells

A new terminal starts the first of these that exists: PowerShell 7, Windows PowerShell, cmd. An absolute path of a program in the user variable `SHELL` goes first. GladTerm also finds the Bash of Git for Windows and the distributions of WSL.

GladTerm adds marks to the prompt of both PowerShells. They tell where a command starts and ends, its exit code and the current folder. Your profile runs first and your prompt stays as it is. In other shells the commands work without exit codes.

Windows has no foreground process group. GladTerm takes the latest program that a shell started as the one in the foreground. Programs with windows of their own do not count.

## End of a terminal

A terminal collects all programs that run in it. When you close it, GladTerm ends them, also a server without a console. Programs that show a window and what they started stay open, because they can hold unsaved work. When the shell exits by itself, programs without its console keep running.

`gladterm terminal signal` knows `interrupt`, `terminate` and `kill`. Windows has no counterpart of the others.

## Stop or update the service

The service keeps your terminals after the last window closes. Windows does not replace programs that run, so end your sessions and stop the service before you update GladTerm.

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
| The same for a service started as administrator | `%LOCALAPPDATA%\gladterm\run-admin\` |

Errors and warnings of the desktop go to `desktop.log` in the directory of the control sockets. The file stays on your computer. Paths of your files can appear in it, so read it before you send it to anyone.

The first notification adds the name GladTerm below `HKEY_CURRENT_USER\Software\Classes\AppUserModelId`. Windows needs this to show notifications.

An absolute `XDG_CONFIG_HOME` or `XDG_RUNTIME_DIR` replaces the first or second directory. Windows limits socket paths to 107 bytes.

The control sockets are Unix sockets, as on the other systems. The directory gives access only to your account, and the sockets inherit this. A service started as administrator has a directory of its own that ordinary programs cannot connect to or change, because its terminals have more rights. It refuses a directory without this protection, and it ignores `startup.lua`, which ordinary programs can change.

## Programs of npm

npm installs programs such as Claude Code and Codex with a `.cmd` launcher. GladTerm reads the launcher and starts Node with its script directly. Every other batch file runs through cmd, which cannot take all arguments literally. GladTerm refuses to pass it quotes, percent signs or control characters.

## Limitations

- Chat inside the terminal of a running shell works for ACP agents only. Use `gladterm claude` or `gladterm codex` for a new tab.
- Programs that a terminal opened as another user or with more rights do not end with it.
- Command Prompt and Git Bash do not tell GladTerm that a built-in command or a batch file runs. Closing the terminal then gives no warning.
- The Ghostty engine is not built for Windows.
- Files cannot list a tar archive with names outside the system code page of the computer, such as Chinese names on an English system. ZIP archives have no such limit.
