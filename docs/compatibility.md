# Platforms, updates and compatibility

This page says which systems GladTerm supports, what an update changes and which interfaces scripts and extensions can rely on. It also lists the [promises for 1.0.0](#promises-from-100-on), which do not apply yet.

## Supported platforms

| System | State |
|---|---|
| Linux x64 and ARM64, glibc 2.39 or later, X11 or Wayland | Main platform. See [packages](linux-release.md#choose-a-package). |
| macOS 11 or later, Intel and Apple silicon | Early preview, not notarized. See [macOS](macos.md). |
| Windows 11 x64 and ARM64 | Early preview, not signed. The installer accepts Windows 10 from version 1809, which is untested. See [Windows](windows.md). |

A source build on Linux can run with an older or need a newer glibc, depending on the build machine.

## Updates

GladTerm never installs an update by itself. An update replaces files. Open windows and the service with your terminals keep running the old version until you [restart them](guide/README.md#restart-after-an-update).

- **Service and window.** Use the same version of both, also on remote hosts. After an update they can differ for a while. Running programs continue. If the service is too old to check permissions, the window refuses most newer commands. The older `cli` and `lua` commands continue to work. A check that is new in one of them works only once both are new. `gladterm update status` compares the versions.
- **Settings.** A newer version reads the settings of an older one. Going back is not guaranteed. From 1.0.0-alpha.1 on, an older version still opens a window with newer settings, uses its defaults for the unknown ones and keeps them in the file. A [rule for agents](guide/configuration.md#cli-permissions) with an unknown value refuses instead. Versions before that [need a copy of the old file](linux-release.md#remove-or-roll-back).
- **Fixes.** There is no branch for older releases yet, so a fix comes with the next release.

## What has a version

| Interface | Version | Unknown names |
|---|---|---|
| Command line, `gladterm GROUP COMMAND` | None. `gladterm --version` prints the release. | An unknown command or option fails with code 6. |
| `--json` | None | New fields can appear at any time. Ignore the ones you do not know. |
| `settings.json` | None. `gladterm settings schema` prints the schema of the installed version. | Reported at the start, replaced by defaults and kept in the file. Unknown values of rules for agents refuse. |
| `keys.json` | None | An unknown action is reported, skipped and kept. |
| `tui.json`, `acp.json`, `hosts.json` | None | Error |
| Color themes, `.gladtheme.json` | `version` 1 | Another version or an unknown field is an error. |
| Saved layouts | None | Not made for other programs |
| Plugins in folders, `plugin.toml` | `api = 0`, [experimental](worker.md#plugins-in-folders-experimental) | Another version or an unknown field is an error. |
| Chat hooks, Chat adapters, dock views, `startup.lua`, `window.lua` | None | See the [extension guide](extensions/README.md). |
| [MCP](mcp.md) | The dated versions of the MCP standard | `initialize` answers an unknown version with 2025-11-25. A request that names its own version is refused unless that is 2026-07-28. |
| Protocol between window, command line and service | None | Unknown requests are refused. The service ignores unknown fields, except in `command` and `authorize`, which it refuses. A window refuses them, except in `list`. |

The socket protocol is internal. Use the command line, Lua or MCP instead of talking to the socket.

## For scripts

- Use `--json` and check the [exit code](cli.md#exit-codes). The text for people can change in every release, and so can the text of errors. The `code` in a JSON error is made for scripts.
- Exit code 4 means that the command may have run. Check before you repeat it.
- `gladterm wait`, `cli`, `lua` and `actions` are older than the other commands and have [their own exit codes](cli.md#exit-codes).
- Commands do not take over the keyboard unless you add `--focus` or that is their purpose, as with `tab focus`.

## During alpha and beta

Commands, options, JSON fields, settings and extension interfaces can still change. Tests keep that from happening by accident. They compare the source with [the names in 1.0.0-alpha.1](../control/src/commands/published.txt) and fail if one of these disappears:

- a command, an option, a choice that the [command reference](commands.md) lists after “One of”, a JSON field in its tables or an exit code
- a setting, its type or one of its choices
- an [action ID](actions.md), unless the old one still works in `keys.json` and scripts

The tests do not see a change of meaning, and they do not cover Lua functions, plugins or the older commands `wait`, `cli` and `lua`. The fields inside a JSON list and the values of JSON fields are not covered either.

## Promises from 1.0.0 on

These promises start with the first stable release. Until then the section above applies.

1. **Stable:** the commands in the [command reference](commands.md) with their options, exit codes and JSON fields, action IDs, `settings.json`, `keys.json`, `tui.json`, `acp.json`, `hosts.json`, themes with `version` 1, and the documented functions for `startup.lua`, `window.lua` and Chat adapters. Within 1.x, releases add to them. They remove or change nothing.
2. **Not stable:** text for people, saved layouts, the socket protocol and everything marked experimental, such as plugins with `api = 0`.
3. **Replacing a name:** the old name works for the rest of 1.x, and the release notes name the new one.
4. **Settings:** every 1.x release reads the files of every earlier 1.x release.
5. **Service and window:** a window of one 1.x release works with the service of another for everything that both know.
6. **Fixes:** the latest 1.x release gets fixes, including security fixes.
