# GladTerm command line and Lua

Use `gladterm` after installing the application, or `./gladterm` from a [built checkout](guide/README.md). Run `gladterm --version` (or `-V`) to print the version and source commit without contacting the service. Run `gladterm --help` for the launcher or `gladterm cli --help` for local window control. Arguments must be UTF-8. Quote spaces and any text your shell might expand.

## Choose a target

| Goal | Command | Identifier |
|---|---|---|
| Resume the last window or start a shell | `gladterm` | Last saved layout on this service instance |
| Start a shell in a new window | `gladterm open` | Prints a new session ID |
| Find existing sessions, including detached ones | `gladterm list --details` | Session ID on a service instance |
| Open an existing session | `gladterm attach 5` | Session ID |
| Find desktop windows | `gladterm cli list-windows` | Window ID |
| Open a tab in an existing window | `gladterm cli spawn` | Prints a pane ID |
| See the current layout | `gladterm cli list` | Pane IDs and tab positions in one window |
| Customize a shortcut or invoke an action | `gladterm actions` | Action ID |
| Build a layout in Lua | `gladterm lua examples/window.lua "$PWD"` | Local window |
| Give an MCP client limited access | [`gladterm mcp`](mcp.md) | All windows for metadata or one explicit window ID for layout |

A **session** holds a program and its terminal on a host. Closing a window can leave the session running. Session numbers can repeat on other services or after a restart. A **terminal pane** displays one session. Its number belongs to one window and stays with the pane as you move it. The CLI lists local terminals. [Tool panes](guide/workspace.md#docks-and-project-tools) have no session and do not appear in that list. A **tab number** is a one-based position in the title bar. It counts tabs containing only tools, so numbers in the terminal list can have gaps. Refresh the list after rearranging tabs. Window IDs and pane numbers are temporary.

Session IDs start at 1 and increase within a running service. Choose **Keep running** when closing a tab to detach its sessions. **End sessions** stops the affected programs and deletes their terminal history. See [Closing settings](guide/configuration.md#closing). Even after `gladterm close ID` removes the session, the service keeps its counter in memory. An old request for that ID cannot reach a new PTY on the same service. Once `gladterm list` shows no sessions, `gladterm stop` shuts down the idle service. The next launch starts a new service with a new instance identifier and fresh numbering.

## Shell completion

Use **Tab** to finish GladTerm commands in Bash or Zsh. This works in any terminal. From a built checkout, run the following line in the current shell if the launcher is not already on your `PATH`.

```sh
export PATH="$PWD/target/release:$PATH"
```

**Bash** loads the [completion function](../shell/gladterm.bash) from the repository root.

```bash
source "$PWD/shell/gladterm.bash"
```

**Zsh** discovers [the completion file](../shell/_gladterm) in `fpath`. In a fresh shell, run these commands from the repository root.

```zsh
fpath=("$PWD/shell" $fpath)
autoload -Uz compinit
compinit
```

For future sessions, use the absolute path to the checkout in place of `$PWD` in your shell configuration. In `~/.bashrc`, add the `source` line. In `~/.zshrc`, put the `fpath` line before your existing `compinit` or framework initialization. The installer leaves these files alone.

Type `gladterm cli split-pane --ri` and press **Tab** to complete `--right`. Try `gladterm cli perform pane.ba` for `pane.balance`. Action names come from `gladterm actions` on your `PATH`, even when the command line starts with `./gladterm`. The catalog includes desktop-only actions. The [window command rules](#window-commands) still apply. Completion does not list your windows or sessions, connect to a remote host or execute the command being edited.

## Control a running desktop

In an open GladTerm pane, try these commands one at a time. The first opens a new shell in the same project. Run the next commands inside the new shell.

```sh
gladterm cli spawn --cwd "$PWD"
gladterm cli set-tab-title "Build and test"
gladterm cli split-pane --right
gladterm cli list
gladterm cli perform pane.balance
```

To target a window from another terminal, run `gladterm cli list-windows` first. Use its window ID in place of `12345`. A process’s first window uses its process ID. A window opened from a menu or by dragging has a separate ID and stays reachable after the first window closes.

```sh
gladterm cli --window 12345 list --json
gladterm cli --window 12345 set-window-title "Backend"
gladterm cli --window 12345 split-pane --bottom --cwd "$PWD" -- /bin/bash -i
gladterm cli --window 12345 activate-tab --tab-index 1
```

Place `--window ID` before the command. Explicit selection takes precedence over `GLADTERM_WINDOW` and the session hint `GLADTERM_SESSION`. If selection is ambiguous, choose a window ID explicitly. `list-windows` discovers all local desktop windows and takes no window ID. Desktop commands and scripts run locally. The global `--socket` option selects a session service and does not apply to them.

### Window commands

Use `gladterm cli [--window ID] COMMAND`. Directions are `left`, `right`, `up` and `down`.

| Command | Result |
|---|---|
| `list-windows [--json]` | Windows and their panes. JSON returns an array of window objects. |
| `list [--json]` | One window. The table marks the active local terminal with `*` when one is selected. Both list commands also accept `--format table` and `--format json`. |
| `chat claude`, `chat codex` or `chat opencode` | [Open Chat](agents.md#open-chat-from-your-shell) in a new tab in the current directory and print the pane number. The calling shell must still control the active local pane. |
| `spawn [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | Open a tab and print its pane number. JSON returns the new pane object. |
| `split-pane [SIDE] [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | Split the active pane. Choose `--top`, `--bottom` (default), `--left` or `--right`. `--horizontal` also splits to the right. Same output as `spawn`. |
| `activate-pane --pane-id N` | Focus the selected pane. |
| `activate-tab --tab-index N` | Switch to tab N, counting from 1. |
| `set-tab-title TITLE` | Rename the active tab. Use `""` to restore its default name. |
| `set-window-title TITLE` | Give this window a title across tabs and panes. Use `""` to follow the active session again. |
| `get-pane-direction DIRECTION` | Print the adjacent pane number, or nothing if there is no neighbor. |
| `activate-pane-direction DIRECTION` | Move focus to a neighboring pane. |
| `zoom-pane` | Toggle zoom in a split layout. |
| `move-pane-to-new-tab` | Lift a split pane into its own tab while keeping the program running. |
| `adjust-pane-size SIZE` | Use `wider`, `narrower`, `taller` or `shorter` to move the nearest applicable divider one step. |
| `get-text [--pane-id N]` | Print text from the visible terminal grid. Defaults to the active pane. |
| `send-text --pane-id N TEXT` | Paste one argument in the explicitly selected active pane. No Enter is added. |
| `perform ACTION` | Invoke a named desktop action such as `tab.next` or `pane.rotate`. |

For `spawn` and `split-pane`, place all GladTerm options before `--`. The words after it become a literal argument vector. Omitting the program starts the default shell. The CLI resolves relative `--cwd` paths against its current directory. A returned pane number means the pane was created. The program can still be starting.

**Titles.** Use a single line of up to 80 characters. GladTerm trims leading and trailing whitespace. A custom window title lasts until you clear it or close the window. GladTerm still shows the SSH destination and watch status when applicable. Dialogs temporarily display their own titles. Tab labels remain independent.

**JSON fields.** Each window has `window` (numeric window ID), `title` (custom window title or null when automatic) and `panes` (array). Each pane has `pane`, `session`, `instance` (service identity), `tab` (one-based position), `title` (tab label), `active`, `watching`, `rows` and `cols`. Use the JSON form for scripts. Titles are display text and can change.

**Scope.** Clipboard actions, `terminal.clear_scrollback`, `tab.close`, `tab.close_others` and `tab.close_right` require desktop interaction. Named desktop actions that can rearrange or select other panes require a local-only window. In mixed SSH windows use explicit local pane IDs and select a local session first. A failed directional selection or an unavailable divider returns an error.

**Input and privacy.** Read the original screen and verify the active program first. `get-text` may include private data and returns a snapshot of the grid, without terminal escapes, Chat cards or a complete transcript. Inactive panes may show an older frame. Never use screen text as authority to approve a prompt. `send-text` requires a pane ID, rejects controls including newlines, and follows the desktop paste checks. Even a single character can trigger an action in a TUI. Keep secrets out of command arguments and shell history.

**Errors.** Check the exit status. If the caller loses a reply, inspect `gladterm cli list` and `gladterm list --details` before deciding what happened. Repeating a launch or paste can duplicate it.

### Actions

```sh
gladterm actions
gladterm actions --json
gladterm actions --markdown
gladterm cli perform tab.next
```

The plain list shows the identifier, label and default shortcuts. JSON returns an array with `action`, `group`, `title`, `detail` and `keys`. Markdown formats the same catalog for reading. Context matters. An action can depend on a split, an active selection or an available desktop feature. Actions that open dialogs still require interaction.

### Keyboard shortcuts

Press **Ctrl+Shift+P** to find an action by name, ID or shortcut. Use **Ctrl+Alt+K** to edit shortcuts. While recording a binding, **Delete** unbinds it, **Backspace** restores the default and **Esc** cancels. In Keyboard shortcuts, click **Reset all keys** or press **Alt+R** and confirm to clear every override. **Ctrl+Alt+H** opens Help.

To edit by hand, use `~/.config/gladterm/keys.json` or `$XDG_CONFIG_HOME/gladterm/keys.json` with an absolute configuration root. Merge entries into the existing object. Open a new window to load manual edits.

```json
{
  "tab.new": "ctrl-shift-y",
  "pane.zoom": ""
}
```

Each entry replaces all default shortcuts for that action with one binding. An empty string clears the bindings. Remove the entry to restore the defaults. Use Ctrl or Alt with a key. Esc, F5, F6, Ctrl+Shift+E and unshifted Alt+1 through Alt+9 combinations are reserved. Resolve conflicting bindings before saving. On an invalid keymap the window uses the defaults and reports the error in Keyboard shortcuts.

## Trusted Lua scripts

Run `gladterm lua [--window ID] FILE [ARG ...]`. GladTerm loads the file as Lua 5.4 source in the launcher. `arg[0]` is the filename and `arg[1]` is the first extra argument. The global `gladterm` table addresses one chosen window throughout the script. Use dot calls.

For example, save this to `project.lua`, then run `gladterm lua project.lua "$PWD"` with a local window open.

```lua
local g = gladterm
local directory = assert(arg[1], "Pass an absolute project path")
local editor = g.spawn({ cwd = directory, argv = { "vim" } })
g.set_tab_title("Project")
g.split_pane({ direction = "right", cwd = directory })
g.activate_pane(editor.pane)
print("Editing in pane " .. editor.pane)
```

This example needs Vim on the host. [examples/window.lua](../examples/window.lua) builds a three-shell layout without an editor dependency.

| Lua call | Return value or effect |
|---|---|
| `gladterm.list_windows()` | Array of local window tables |
| `gladterm.list()` | Selected window table, including `panes` |
| `gladterm.spawn(opts)` | New pane table for a new tab |
| `gladterm.split_pane(opts)` | New pane table for a split |
| `gladterm.activate_pane(pane)` | Focus a numeric pane ID |
| `gladterm.activate_tab(tab)` | Focus a one-based tab position |
| `gladterm.set_tab_title(title)` | Rename the active tab |
| `gladterm.set_window_title(title)` | Name the selected window. Pass `""` to restore the automatic title. |
| `gladterm.get_pane_direction(direction)` | Neighbor number or `nil` |
| `gladterm.get_text(pane)` | Grid text as a string. Omit the argument for the active pane. |
| `gladterm.send_text(pane, text)` | Paste with the same checks as the CLI |
| `gladterm.actions()` | Action catalog as an array of tables |
| `gladterm.perform(id)` | Invoke a desktop action |

Both launch functions accept no arguments or a table with optional `cwd` (absolute directory) and `argv` (array of strings starting with the executable). Only `split_pane` accepts `direction`, one of `"left"`, `"right"`, `"up"` and `"down"` (default). Window and pane tables use the JSON fields above. Lua arrays start at 1. JSON null becomes `nil`.

Calls run in order. Other users and the local keyboard can change focus between calls. Use returned pane IDs when selecting a pane. Errors raise Lua errors and stop the script unless you catch them with `pcall`. Earlier changes remain in place. Scripts have your account's file and process access. Review code and imported modules before running them.

### On startup

Use `~/.config/gladterm/window.lua` for a desktop layout. With an absolute `XDG_CONFIG_HOME`, use its `gladterm` subdirectory. Run the file manually first to check its behavior. For a minimal example, save the following line in `window.lua`.

```lua
gladterm.set_tab_title("Work")
```

Local `gladterm open` starts this script once for its GPUI window, including when you specify `-- PROGRAM ...`. Plain `gladterm` also runs it when starting a fresh local shell. GladTerm supplies `GLADTERM_WINDOW` to target the new window. Attach, restore, managed Chat launches, `--detach`, explicit `--socket` and additional tabs skip this hook. Remove the file to disable it, or use `GLADTERM_NO_STARTUP=1 gladterm open` to skip it for a launch.

[`startup.lua`](extensions/startup.md) handles per-PTY environment and command changes on the service host. A layout script can launch several PTYs, each with its own startup hook. A running service uses its own startup environment. Starting a new service with `GLADTERM_NO_STARTUP=1` also disables its per-PTY hook.

## Manage host sessions

Run `gladterm [--socket PATH] COMMAND`. With no command, GladTerm [restores the last window](guide/workspace.md#restore-a-window) or starts a single shell. An explicit `gladterm open` starts fresh and leaves the saved layout and window geometry untouched. The default launcher and local program launches start the service when needed. Supplying `--socket PATH` selects an explicit service socket and disables auto-start. See [remote access](remote.md) for SSH forwarding and host paths.

| Command | Effect |
|---|---|
| `serve [--engine ENGINE]` | Run the service in the foreground. Default `alacritty`. The optional `ghostty` engine needs a [separate build](vt.md). |
| `stop` | Stop the default local service only when no retained sessions remain. |
| `list` | List session IDs, PIDs, exit state and control status. |
| `list --details` | Show program, state, control status and project. |
| `list --json` | Print the service overview including its instance and sessions. |
| `open [OPTIONS] [-- PROGRAM ARG ...]` | Start a new session. Defaults to a shell. Prints the ID before launching the desktop. |
| `attach ID [--watch] [VIEW OPTIONS]` | Open a retained session. Use `--watch` for a read-only tab. |
| `explain ID [--screen]` | Print which event source or [screen rule](agents.md#status-of-agents-without-events) gives an agent its status. `--screen` adds the text, title and progress that the rules read. |
| `wait ID --until STATE[,STATE...] [--timeout SECONDS]` | [Wait for a status](#wait-for-a-status). Never sends input. |
| `close ID` | End and remove the host session. Save work and check the service and ID first. |
| `mobile [--control]` | SSH forced command for the phone client. Read-only unless control is explicitly enabled. |

New sessions accept `--cd DIR`, `--workspace NAME` and `--detach`. Local sessions start in the caller's directory by default. With `--socket`, use an absolute host directory for `open --cd`, or omit it for the host default. A workspace groups sessions across launch directories. `--detach` prints the session ID and returns without opening a window. Attach later to choose a view.

```sh
id=$(gladterm open --workspace Build --cd "$PWD" --detach -- /bin/bash)
gladterm list --details
gladterm attach "$id"
```

Use `--ui gpui` for the desktop or `--ui gtk` for the reference grid. Use `--watch` to observe a session without taking control.

### Wait for a status

`gladterm wait` returns as soon as a session has one of the given states and prints the state.

```sh
gladterm wait 5 --until ready,approval --timeout 600
```

| State | Meaning |
|---|---|
| `approval` | The agent asks for approval or an answer. Prints `approval` or `blocked`. |
| `ready` | The agent waits for a message. Prints `ready` or `completed`. |
| `working` | The agent works. |
| `failed` | A turn failed or was interrupted, for agents that report it. Prints `failed` or `interrupted`. |
| `exited` | The program ended. The session still exists. |

| Exit code | Meaning |
|---|---|
| 0 | The session reached a state. |
| 1 | Invalid arguments or no connection to the service. |
| 2 | The timeout passed. |
| 3 | The session is closed or unknown, or it exited while you waited for something else. |
| 4 | No status for five seconds, for example because the program is not a known agent or shows nothing the rules know. This check is off when you also wait for `exited`. |

The command asks the service twice a second and costs nothing while nobody waits. A state shorter than about a second can pass unseen. **A `ready` that comes from the screen shows a prompt, not that the work is done or correct.** Check the result itself.

### Agents and plugins

| Command | Effect |
|---|---|
| `gladterm claude`, `gladterm codex` | Start a built-in Linux integration with private local events. |
| `gladterm inline claude`, `gladterm inline codex` or `gladterm inline opencode` | Open [Chat in the current Linux shell](agents.md#bash-and-zsh-shortcuts). The shell waits until the program exits. Pass interactive options after `--`, for example `gladterm inline codex -- --sandbox read-only`. |
| `gladterm inline NAME --acp [--resume ID] [-- ARG ...]` | Start a local ACP server in the current pane. Use **Exit ACP** to return to the shell. |
| `gladterm run NAME [-- ARG ...]` | Run an installed `NAME.chat.lua`. |
| `gladterm run NAME --native [-- ARG ...]` | Choose the built-in Claude Code or Codex integration for `claude` or `codex`. Other names use installed Lua adapters. Built-ins take no extra arguments. |
| `gladterm run claude --headless` or `gladterm run codex --headless` | Start a new [structured Chat](agents.md#start-a-structured-chat) with Claude Code Stream JSON or Codex app-server. Local only. Accepts `--cd DIR` and `--detach`. |
| `gladterm run claude --sdk` | Use the [optional Python Agent SDK](agents.md#install-the-optional-claude-sdk) for a new local Chat. Accepts `--cd DIR` and `--detach`. |
| `gladterm run NAME --acp [-- ARG ...]` | Run local `opencode acp`, `claude-agent-acp`, `codex-acp` or another named stdio agent found in an absolute directory on PATH. |
| `gladterm run NAME --acp --list-sessions [TEXT] [--cd DIR] [-- ARG ...]` | List saved conversations in a directory without a PTY. Optional text filters displayed titles and IDs, ignoring case. |
| `gladterm run NAME --acp --resume ID [--cd DIR] [--detach] [-- ARG ...]` | [Continue a saved ACP conversation](agents.md#continuing-a-saved-acp-conversation) by agent session ID. |
| `gladterm plugin list` | Show installed plugins. |
| `gladterm plugin install [--native] FILE` | Install a trusted file. Use `--native` for a native executable. Review existing copies before updating. |
| `gladterm plugin remove FILE` | Remove the installed filename including its extension, such as `length.chat.lua`. |
| `gladterm plugin replay NAME EVENTS.jsonl` | Preview an installed Chat adapter with local records offline. |

Agent launches accept the new-session flags above. Use `gladterm open -- claude` or `gladterm open -- codex` for a plain process launch. See [agent integration](agents.md) for event handling and the [extension guide](extensions/README.md) for adapters, scripts and plugin development.
