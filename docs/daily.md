# GladTerm Daily on Linux

Use **GladTerm Daily** for your working sessions while rebuilding and testing
`./gladterm` in the same account. Daily is a local copy of a build you choose.
It only updates when you reinstall it.

## Install and start

From the repository root, build both parts from the same checkout. See the
[desktop guide](../native-ui/README.md) for the toolchain and dependencies.

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh --daily
~/.local/bin/gladterm-daily open
```

The **GladTerm Daily** application menu entry opens a shell. Its **Sessions**
action opens the picker. You can also use these commands if `~/.local/bin`
is on your `PATH`.

| What you want | Daily | Development checkout |
|---|---|---|
| Open the session picker | `gladterm-daily` | `./gladterm` |
| Start a shell | `gladterm-daily open` | `./gladterm open` |
| Check sessions | `gladterm-daily list` | `./gladterm list` |
| Reattach to session 1 | `gladterm-daily attach 1` | `./gladterm attach 1` |
| Find desktop windows | `gladterm-daily cli list-windows` | `./gladterm cli list-windows` |

Session numbers belong to a single daemon. Check the command and session list
before closing a session. The usual `gladterm` installation shares the
development profile with `./gladterm`. In help examples, substitute
`gladterm-daily` for `gladterm` when you want to target Daily.

To distinguish a Daily window in the desktop switcher, run
`gladterm-daily cli set-window-title "Daily"` in its shell.

To open Claude Code or Codex in a new Daily Chat tab by typing `claude` or
`codex`, put `~/.local/bin` on your `PATH` and run the following command
in a new Daily Bash or Zsh session.

```sh
source "$HOME/.local/lib/gladterm-daily/gladterm-chat.sh"
```

The [optional shortcuts](agents.md#optional-shortcuts-for-bash-and-zsh)
use the profile set by the daemon. If `echo "$GLADTERM_PROFILE"` is empty,
follow the [update steps](#update-or-remove) before trying the shortcuts.
The installer leaves shell startup files untouched.

## What stays separate

| Daily files | Default location |
|---|---|
| Binaries and helpers | `~/.local/lib/gladterm-daily/` |
| Menu entry | `~/.local/share/applications/gladterm-daily.desktop` |
| Settings, keys, hosts, plugins, `startup.lua`, `window.lua` | `~/.config/gladterm-daily/` |
| Last multi-tab layout | `~/.local/state/gladterm-daily/last-window.json` |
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
window with `--window PID` from the target profile's window list.

Shells and programs keep your usual home and XDG environment. Both profiles
run as you and can access the same projects, shell configuration and CLI logins.
Explicit [startup overrides](startup.md) still apply to the daemon that inherits
them. An explicit `--socket` chooses the daemon independently of the desktop
profile. For [remote access](remote.md), use the actual socket on the host.
To find the Daily socket path, run this on that host in the daemon's environment.

```bash
printf '%s/gladterm-daily-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
```

The [mobile companion](../mobile/README.md) generates a restricted command
for the standard profile by default. To pair a phone with Daily, change only
the executable in that command to `~/.local/bin/gladterm-daily` on the host.
Keep the restrictions, `mobile` argument and chosen permission. Check that the
SSH login uses the same runtime directory as Daily.

## Update or remove

To update, repeat the build and install steps. Existing windows and sessions
keep running their current versions. To switch the daemon too, finish your work,
close the Daily sessions you no longer need and quit its windows. Check
`gladterm-daily list`, then run `gladterm-daily stop`. It refuses to stop
while sessions remain. The next picker or `open` starts the installed build.

To remove the copy, stop the idle daemon first, then run
`./scripts/install.sh --daily --uninstall`. This removes the installed files,
command, menu entry and icon. It leaves settings, plugins, layouts and running
processes alone.

To test both builds together without touching your own sessions, run
`native-ui/tests/run.sh native-ui/tests/daily_install.py` after building.
It uses a temporary home and a private X display.
