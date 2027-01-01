# GladTerm Daily on Linux

Use **GladTerm Daily** for your working sessions while rebuilding and testing
`./gladterm` in the same account. Daily is a local copy of a build you choose.
It only updates when you reinstall it.

## Install and start

With a verified [Linux preview archive](linux-release.md#install-a-preview-archive), run `./scripts/install.sh --daily` from its extracted directory, then `~/.local/bin/gladterm-daily`. This installs the preview in the Daily profile.

For a source installation, build both parts from the same checkout. See the
[desktop guide](../native-ui/README.md) for the toolchain and dependencies.

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh --daily
~/.local/bin/gladterm-daily
```

Open **GladTerm Daily** to resume your last window.
The first launch opens one terminal. Choose [Startup settings](guide/configuration.md#startup) separately for each installation. Right-click the
launcher and choose **New terminal window** for a fresh shell that leaves the saved layout untouched. You can also
use these commands if `~/.local/bin` is on your `PATH`.

| What you want | Daily | Development checkout |
|---|---|---|
| Resume the last window | `gladterm-daily` | `./gladterm` |
| Start a shell | `gladterm-daily open` | `./gladterm open` |
| Check sessions | `gladterm-daily list` | `./gladterm list` |
| Open files in Editor | `gladterm-daily edit FILE...` | `./gladterm edit FILE...` |
| Reattach to session 1 | `gladterm-daily attach 1` | `./gladterm attach 1` |
| Find desktop windows | `gladterm-daily cli list-windows` | `./gladterm cli list-windows` |

The file manager lists **GladTerm Daily** as its own program under **Open with**. Files that you open with it go to a Daily window.

Session numbers belong to a single daemon. Check the command and session list
before closing a session. The usual `gladterm` installation shares the
development profile with `./gladterm`. In help examples, substitute
`gladterm-daily` for `gladterm` when you want to target Daily.

To distinguish a Daily window in the desktop switcher, run
`gladterm-daily cli set-window-title "Daily"` in its shell.

To see which build each one uses, compare `gladterm-daily --version` with
`./gladterm --version`. Builds from a Git checkout include the commit. Uncommitted
changes are not marked. A running service can be older than the installed files.

In a new default local Daily Bash or Zsh shell, type `claude` or `codex` without arguments. The original interface appears first. Press **F6** to switch to Chat in the same pane. Press **F6** again to return to Terminal and exit the agent normally to resume the same shell. If the agent exits while Chat is open, typing pauses and your draft stays in the tab. Click the terminal to continue.

If **New Codex** shows formatted replies but typing `codex` shows a copy of the terminal in Chat, run `type codex` in a fresh default shell. The [shell shortcut](agents.md#bash-and-zsh-shortcuts) should be a function. After an upgrade, an older service can still be launching shells without the shortcut. [Update the service](#update-or-remove) when you are ready to close your sessions. In the meantime, **New Codex** starts a separate managed conversation.

Typing `opencode` opens [its TUI with Chat](agents.md#opencode-in-chat). For other recognized ACP programs, right-click the tab and choose **New ACP conversation** to open a separate conversation in a new tab. To launch ACP directly in the current shell, run `gladterm-daily inline opencode --acp`. Choose **Exit ACP** with an empty draft when idle.

Existing aliases and functions take priority for Claude Code and Codex. Supported Codex options keep structured Chat. Subcommands, other arguments, pipes, redirection and explicit launch commands skip automatic integration. Daily leaves your personal startup files alone. Existing shells keep their current definitions. For aliases, direct CLI use, manual setup and opt-out, see [Bash and Zsh shortcuts](agents.md#bash-and-zsh-shortcuts).

## What stays separate

| Daily files | Default location |
|---|---|
| Binaries and helpers | `~/.local/lib/gladterm-daily/` |
| Menu entry | `~/.local/share/applications/gladterm-daily.desktop` |
| Settings, keys, hosts, plugins, `startup.lua`, `window.lua` | `~/.config/gladterm-daily/` |
| Last window layout | `~/.local/state/gladterm-daily/last-window.json` |
| Last search inputs | `~/.local/state/gladterm-daily/search.json` |
| Bookmarks | `~/.local/state/gladterm-daily/bookmarks.json` |
| Files opened in Editor | `~/.local/state/gladterm-daily/recent-files.json` |
| Session and desktop control sockets | `$XDG_RUNTIME_DIR/gladterm-daily-<uid>/` |

The menu entry and icon honor `XDG_DATA_HOME`. Configuration and state honor
absolute `XDG_CONFIG_HOME` and `XDG_STATE_HOME` paths. The runtime base defaults
to `/tmp` when `XDG_RUNTIME_DIR` is unset.

GladTerm chooses its profile from the directory of the actual executable.
Keep the installed directory name intact. Daily starts with its own defaults.
To reuse a customization, copy just the files you trust into its config directory.
Use `gladterm-daily` for [plugins](worker.md) and [automation](automation.md),
including Lua and MCP. Even inside a Daily shell, `./gladterm` in the checkout
still addresses development. For automation across profiles, select an explicit
window with `--window ID` from the target profile's window list.

Shells and programs keep your usual home and XDG environment. Both profiles
run as you and can access the same projects, shell configuration and CLI logins.
Explicit [startup overrides](startup.md) still apply to the daemon that inherits
them. An explicit `--socket` chooses the daemon independently of the desktop
profile. For [remote access](remote.md), use the actual socket on the host.
To find the Daily socket path, run this on that host in the daemon's environment.

```bash
printf '%s/gladterm-daily-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
```

For temporary LAN sharing, press **Ctrl+Shift+H** inside Daily and follow [Pair without SSH](remote.md#pair-without-ssh). For repeat SSH access, the [mobile companion](../mobile/README.md) generates a restricted command
for the standard profile by default. To pair a phone with Daily, change only
`gladterm mobile` in that command to `gladterm-daily mobile` on the host.
Keep the restrictions, `mobile` argument and chosen permission. Check that the
SSH login uses the same runtime directory as Daily.

## Update or remove

To update, repeat the Daily installation with the new build. Keep the previous extracted directory or compiled checkout available for rollback. Existing windows and sessions
keep running their current versions. To switch the daemon too, finish your work,
close the Daily sessions you no longer need and quit its windows. Check
`gladterm-daily list`, then run `gladterm-daily stop`. It refuses to stop
while sessions remain. The next launch of `gladterm-daily` starts the installed build.

To remove the copy, stop the idle daemon first, then run
`./scripts/install.sh --daily --uninstall`. This removes the installed files,
command, menu entry and icon. It leaves settings, plugins, layouts and running
processes alone.

To roll back after removal, run `./scripts/install.sh --daily` from the saved previous directory. Use the Daily configuration and state paths above when making or restoring backups.

To test both builds together without touching your own sessions, run
`native-ui/tests/run.sh native-ui/tests/daily_install.py` after building.
It uses a temporary home and a private X display.
