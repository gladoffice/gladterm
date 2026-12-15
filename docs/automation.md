# Automating GladTerm

Use a [window action](actions.md) for a desktop command, a [CLI request](cli.md) for an operation with arguments, or a [plugin](extensions/README.md) to change how content is presented. A window and a host service have different lifetimes. An action that rearranges panes requires a running desktop. A command that starts a detached PTY can run on a headless host.

## Start with one window

In a local GladTerm shell, run these commands. In a checkout use the absolute path to the built launcher or `./gladterm` from the repository root.

```bash
gladterm cli list
gladterm cli spawn --cwd "$PWD" -- top
gladterm cli set-tab-title "Monitor"
gladterm cli split-pane --right --cwd "$PWD"
gladterm cli perform pane.balance
```

The first launch starts `top` in a new tab. The split opens a shell on the right. Run `gladterm cli list-windows --json` to see which window owns the new panes. Use `gladterm cli --window PID list` to disambiguate from outside a terminal. The names of actions and their arguments are stable across the desktop's interface languages.

To recognize this window in the desktop switcher even when you change tabs, run `gladterm cli set-window-title "Monitoring"` or call `gladterm.set_window_title("Monitoring")` in Lua. The window's `title` in `list-windows --json` holds the custom name. Run `gladterm cli set-window-title ""` to restore the automatic session title.

[Lua](cli.md) can retain the returned pane number, choose the next target and build up a whole layout. Try [the three-pane example](../examples/window.lua) in a disposable local window.

```bash
gladterm lua examples/window.lua "$PWD"
```

## Open several projects together

Use [project.lua](../examples/project.lua) with one or more existing absolute directories. From the repository root, try the core and desktop projects in a single local window.

```bash
./gladterm lua examples/project.lua "$PWD/control" "$PWD/native-ui"
```

Each directory gets a named tab with two equal panes running the host shell. Focus returns to the first project's left pane. Switch back to your original tab to finish any pending command. The script passes literal paths and never sends input to the shells.

With multiple windows, place `--window PID` after `lua`. Leave the window focused on its new tabs until the script exits. Title and split commands target the active pane. If a folder is missing or a pane is too small to split, check `./gladterm cli list` before rerunning. Tabs already created stay open.

## Start sessions without a window

To create sessions independently of a desktop, use the service commands. The following example makes two detached sessions. Open Workspaces with Ctrl+Shift+M to attach to either one.

```bash
gladterm open --workspace Web --cd "$PWD" --detach
gladterm open --workspace Web --cd "$PWD" --detach -- top
gladterm list --details
gladterm list --json
```

## Choose a trigger

| Trigger | Where code runs | Use it for |
|---|---|---|
| A new PTY | [Service startup](startup.md) via Lua or an executable | Set the working directory, arguments and environment. Reattaching skips the hook. |
| A new local GPUI window from `gladterm open` | [window.lua](cli.md) in a separate launcher process | Create a layout once. Additional tabs, attach, restore, managed Chat and explicitly addressed services skip this hook. |
| User input | [Keyboard shortcuts and palette](actions.md) | Assign a key or search for a command. Context checks still apply. |
| Explicit local automation | [CLI and Lua](cli.md) or the Rust client | Focus a pane, run a program, read a grid snapshot or paste a single line. |
| Reader, Chat and docks | [Plugin APIs](extensions/README.md) | Render a document, handle button clicks, transform a local draft or filter a supported Chat event. |
| An MCP client | [Local standard I/O](mcp.md) | List limited window metadata. Opt in to a fixed set of layout actions for a single PID. |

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
- An explicit PID takes priority, then the window script's `GLADTERM_WINDOW`, then the controlling window for the calling PTY's `GLADTERM_SESSION`. Without a hint, a single local window can be selected. Specify a PID for ambiguous targets. The client pins the socket inode for a script's lifetime.
- Local desktops publish an endpoint below the user's private runtime directory. A process running as the same user can access this API. Treat CLI callers, local plugins with process access and layout scripts as trusted code. The MCP process exposes a narrower set of operations. Its restrictions apply only to calls through MCP.
- Windows launched with explicit `--socket` skip window automation. The local API omits SSH panes from metadata and grid reads. Use an entirely local window for relative actions such as moving to the next tab. In a mixed window, select local panes explicitly. Operate remote services through the [remote workflow](remote.md).
- Screen reads return terminal text, including potentially sensitive data. Hidden panes can lag. Clipboard actions require desktop interaction. `send-text` requires the active local terminal and refuses control characters, composition and review states. Even one printable key can answer a TUI prompt. Never authorize operations based on screen text, replay or notifications.

## Current limits

Window scripts run to completion. The desktop has no general subscription API for window events or persistent Lua window objects. Plugin-specific events, key handling in editors, approval dialogs and some platform actions remain separate. A sequence of requests can interleave with user input. Refresh identifiers before acting on an old selection. See [the WezTerm porting guide](wezterm.md) for individual mappings and gaps.

[The window integration test](../native-ui/tests/automation.py) exercises the real CLI, Lua, stdio MCP and two desktop windows. Run it from a built checkout on Linux with `native-ui/tests/run.sh native-ui/tests/automation.py`.
