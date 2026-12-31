# Automating GladTerm

Use the [command line](cli.md) to control windows, terminals and agents, a [window action](actions.md) for a key or the command palette, or a [plugin](extensions/README.md) to change how content is presented. A window and a host service have different lifetimes. An action that rearranges panes requires a running desktop. A command that starts a detached PTY can run on a headless host.

## Start with one window

In a local GladTerm shell, run these commands. In a checkout use the absolute path to the built launcher or `./gladterm` from the repository root.

```bash
pane=$(gladterm tab new --title Monitor --json -- top | jq .pane)
gladterm pane split right --pane "$pane"
gladterm pane split down --whole-tab --size 25% --pane "$pane"
gladterm window rename Monitoring
```

The first command starts `top` in a new tab in the background. The first split opens a shell to its right, the second one a shell below both. The name helps you find the window in the desktop switcher. `gladterm window rename --reset` restores the automatic title. From outside GladTerm, add `--window N` with a number from `gladterm window list` if several windows are open. Names of commands and actions are the same in every interface language.

[Lua](cli.md#trusted-lua-scripts) can retain the returned pane number, choose the next target and build up a whole layout. Try [the three-pane example](../examples/window.lua) in a disposable local window.

```bash
gladterm lua examples/window.lua "$PWD"
```

## Open several projects together

Use [project.lua](../examples/project.lua) with one or more existing absolute directories. From the repository root, try the core and desktop projects in a single local window.

```bash
./gladterm lua examples/project.lua "$PWD/control" "$PWD/native-ui"
```

Each directory gets a named tab with two equal panes running the host shell. Focus returns to the first project's left pane. Switch back to your original tab to finish any pending command. The script passes literal paths and never sends input to the shells.

With multiple windows, place `--window ID` after `lua`. Leave the window focused on its new tabs until the script exits. Title and split commands target the active pane. If a folder is missing or a pane is too small to split, check `./gladterm cli list` before rerunning. Tabs already created stay open.

## Start sessions without a window

To create sessions independently of a desktop, use the service commands. The following example makes two detached sessions. Open Sessions with Ctrl+Shift+O to attach to either one.

```bash
gladterm open --workspace Web --cd "$PWD" --detach
gladterm open --workspace Web --cd "$PWD" --detach -- top
gladterm list --details
gladterm list --json
```

`gladterm terminal new --wait -- make test` runs one program in a session of its own and prints its output and exit code. The command itself also succeeds if the program fails, so a script should read `.finished.exit_code` with `--json`. See [Terminals](cli.md#terminals) for typing and waiting.

To act when an agent needs you, wait for its [status](cli.md#wait-for-a-status). This never sends input. To follow many changes, use [`gladterm events`](cli.md#events).

```bash
if state=$(gladterm wait "$id" --until ready,approval --timeout 900); then
  notify-send "Session $id" "$state"
fi
```

`ready` can come from [what the agent shows](agents.md#status-of-agents-without-events) and does not prove that a job succeeded. The [MCP server](mcp.md) does not offer this, because it gives no access to sessions.

## Choose a trigger

| Trigger | Where code runs | Use it for |
|---|---|---|
| A new PTY | [Service startup](startup.md) via Lua or an executable | Set the working directory, arguments and environment. Reattaching skips the hook. |
| A fresh local window from `gladterm open` or `gladterm` with no layout to restore | [window.lua](cli.md) in a separate launcher process | Create a layout once. Additional tabs, attach, restore, managed Chat and explicitly addressed services skip this hook. |
| Tab, pane, focus, title and size changes | [Window events](#format-a-running-window-with-lua) on a dedicated Lua worker | Format the active tab, window title and a short toolbar status. |
| User input | [Keyboard shortcuts and palette](actions.md) | Assign a key or search for a command. Context checks still apply. |
| Explicit local automation | [Command line, Lua](cli.md) or the Rust client | Arrange windows, run programs, read and type in terminals, work with agents and files. |
| A change in a window or session | [`gladterm events`](cli.md#events) as JSON lines | React in your own program to a finished command, a new agent status or a closed pane. |
| Chat and docks | [Plugin APIs](extensions/README.md) | Render a document, handle button clicks, transform a local draft or filter a supported Chat event. |
| An MCP client | [Local standard I/O](mcp.md) | List limited window metadata. Opt in to a fixed set of layout actions for a single window ID. |

## Format a running window with Lua

Create `~/.config/gladterm/window-events.lua` on the desktop. Use `$XDG_CONFIG_HOME/gladterm` if you set an absolute config directory. Save Settings with **Ctrl+,** then **Ctrl+S** or run `gladterm plugin reload window-events` to load or reload this file without closing your sessions. Each window has its own Lua state. For example, count tab switches while keeping your original names in [window search](guide/terminal.md#scroll-and-find) (**Ctrl+Alt+P**) and the CLI.

```lua
local switches = 0

function window(e)
  if e.kind == "tab-changed" then switches = switches + 1 end
  local prefix = e.focused and "● " or "○ "
  return {
    title = prefix .. (e.title or "GladTerm") .. " · " .. e.tab_title,
    tab_title = string.format("%d/%d", e.tab, e.tabs),
    status = string.format("Pane %d · %d switches", e.pane, switches),
  }
end
```

Return a table on each call. Every field is optional. Omit a field to restore the usual display or return `{}` to reset all three. Use 1–80 printable characters per label. `title` goes to the desktop window manager and keeps the **Watching** suffix in read-only mode. `tab_title` changes the active tab label. `status` appears next to the tabs in windows at least 1,050 logical pixels wide. Long labels can be truncated.

The callback receives a fresh table with the current values. Always derive labels from these values. Rapid changes can be combined into one update.

| Field | Meaning |
|---|---|
| `kind` | `window-opened` for the first local pane or `window-config-reloaded` after saving Settings. Subsequent events are `tab-changed`, `pane-changed`, `window-focus-changed`, `access-changed`, `window-resized`, `layout-changed` or `title-changed`. |
| `pane`, `session`, `tab` | Active window pane ID, service session number and one-based tab position. Switching a split can change the pane without changing the tab. |
| `tabs`, `panes` | Counts in the window, including inactive tabs and their panes. |
| `title`, `tab_title` | Original custom window name or `nil`, and the active tab's original label. Returned labels never replace those values. |
| `focused`, `watching` | Active desktop window and read-only access flags. |
| `width`, `height` | Window dimensions in logical pixels. |

The local desktop checks this file on launch, when you save Settings and with `gladterm plugin reload window-events`. Reloading recreates the Lua state. Remove the file and save Settings to stop it. Launches with `--socket` or `GLADTERM_NO_STARTUP=1` skip the script. Dialogs and SSH panes use their regular titles. Handlers receive no terminal output or keystrokes and cannot issue commands. Use [layout scripts](cli.md) for actions.

Only use scripts you trust. When enabled, a worker sleeps between changes and runs the same [restricted Lua environment](../shared/lua_script.rs) as Chat hooks, with a 256 KiB source limit, 8 MiB Lua memory limit and execution checks every 1,000 instructions. The hook cannot interrupt native functions. A script error stops the worker and restores normal labels. Fix the file and save Settings to try again.

## Rust API

The [control crate](../control/src/lib.rs) defines action IDs, groups, labels, descriptions and defaults. The palette, shortcut editor, CLI, Lua, MCP action checks and generated [reference](actions.md) share that catalog. Regenerate the reference from the built launcher with `./gladterm actions --markdown > docs/actions.md`. The [request types and client](../control/src/client.rs) also support operations with arguments. This is a local, unpublished crate. A Cargo project in a sibling directory can add `gladterm-control = { path = "../gladterm/control" }` under `[dependencies]`.

```rust
use gladterm_control::{Action, Client, Request};

fn main() -> std::io::Result<()> {
    let window = Client::connect(None)?;
    let pane = window.call(Request::Spawn { cwd: None, argv: vec![] })?;
    println!("Opened pane {}", pane["pane"]);
    window.call(Request::Perform { action: Action::Rename })?;
    Ok(())
}
```

Each request uses a short-lived Unix connection to a [window handler](../native-ui/src/tabs/control.rs). The handler applies changes on the desktop thread. Creating a tab or split waits for the pane to be attached. A paste waits for the host's decision. A dialog action returns when invoked and may need a person to finish it. A launch can still exit immediately. A disconnect or timeout can leave the result unknown. Inspect the window before issuing another command.

## Identity and trust

- The service owns PTY state. Use its instance identifier together with the session number. The window owns pane numbers and one-based tab positions. Position changes after reordering.
- An explicit window ID takes priority, then the window script's `GLADTERM_WINDOW`, then the controlling window for the calling PTY's `GLADTERM_SESSION`. Without a hint, a single local window can be selected. If there are several, name one. The client pins the socket inode for a script's lifetime.
- Local desktops publish an endpoint below the user's private runtime directory. A process running as the same user can access this API. Treat CLI callers, local plugins with process access and layout scripts as trusted code. Commands of a recognized agent need the [permissions of agents](cli.md#permissions-of-agents), which are no security boundary. The MCP process exposes a narrower set of operations. Its restrictions apply only to calls through MCP.
- Windows launched with explicit `--socket` skip window automation. `gladterm cli` and the older Lua calls omit SSH panes from metadata and grid reads. For their relative actions, such as moving to the next tab, use an entirely local window or select local panes explicitly. Operate remote services through the [remote workflow](remote.md).
- Screen reads return terminal text, including potentially sensitive data. `gladterm cli get-text` can lag for hidden panes, `gladterm terminal read` does not. No command pastes the clipboard. `gladterm cli send-text` requires the active local terminal and refuses control characters, composition and review states. Even one printable key can answer a TUI prompt. Never authorize operations based on screen text, replay or notifications.

## Current limits

Layout scripts run to completion. The persistent window callback can only return labels. No command answers the approval request of an agent. `gladterm agent draft` fills the message box of a Chat and [never sends it](cli.md#agents). `gladterm editor save-as` creates a file from a document without a name or an edited picture. Creating other files and copying paths are left to the shell. A sequence of requests can interleave with user input. Refresh identifiers before acting on an old selection. See [the WezTerm porting guide](wezterm.md) for individual mappings and gaps.

[The window integration test](../native-ui/tests/automation.py) exercises the real CLI, Lua, stdio MCP and two desktop windows. Run it from a built checkout on Linux with `native-ui/tests/run.sh native-ui/tests/automation.py`. Use `native-ui/tests/run.sh native-ui/tests/window_events.py` to exercise focus changes, live labels, reloads and recovery from a looping script.
