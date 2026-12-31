# Extending GladTerm

Start with the data your program exposes. An ordinary PTY gives GladTerm terminal state and rendered cells. A program that also publishes structured events can supply message boundaries, tool IDs and completion signals. A live protocol connection can carry requests in both directions. Each extension below has a different lifetime and authority.

| Goal | Entry point | Where it runs |
|---|---|---|
| Set the environment, command or working directory for every new PTY | [Global startup](startup.md#global-startup), `startup.lua` or an executable | Service host, once per new PTY |
| Keep a checklist or snippets beside the terminal | [Dock view](#dock-views), `views/NAME.lua` | Desktop, while the view is open |
| Draw a companion, a badge or a panel that follows the agent, or replace a part of the window | [Plugin in a folder](../worker.md#plugins-in-folders-experimental), `plugins/ID/`, experimental | Desktop, while one of its places is visible |
| Render structured messages, tools and status with a separate editor | [Managed Chat or `NAME.chat.lua`](chat.md) | Local launcher and desktop |
| Review outgoing prompts or transform assistant Markdown | [Chat hooks](chat.md#chat-hooks), `chat-hooks/*.lua` | Desktop, per open Chat |
| Connect a protocol agent directly | [Live ACP](chat.md#live-acp) | Local ACP host and agent process |

Repository commands assume a [built daemon and native client](../../native-ui/README.md), run from the repository root. Start the matching service with `./gladterm serve` if needed. Avoid restarting a daemon with live sessions. [Isolate an experiment](startup.md#try-global-startup-in-isolation) on its own socket.

## Installation and recovery

**Config root** means `$XDG_CONFIG_HOME/gladterm` when `XDG_CONFIG_HOME` is absolute, otherwise `$HOME/.config/gladterm`, or `%APPDATA%\gladterm` on Windows. Desktop and service processes can have different environments and home directories. The desktop uses `plugins/` under its config root. Name files with ASCII letters, digits, dots, underscores or hyphens, starting with a letter or digit. Keep the directory private and install only regular files from sources you trust.

```sh
./gladterm plugin install plugins/length.chat.lua
./gladterm plugin list
```

Run `./gladterm run length` to start the installed Chat adapter. To uninstall it, run `./gladterm plugin remove length.chat.lua`. Hooks, dock views and startup scripts have their own directories.

## Dock views

A view is a local, scrollable column with its own state across tab switches. To try the [snippets example](../../plugins/views/snippets.lua), set the desktop config path in the current shell.

```sh
case "$XDG_CONFIG_HOME" in
  /*) config="$XDG_CONFIG_HOME/gladterm" ;;
  *)  config="$HOME/.config/gladterm" ;;
esac
mkdir -p "$config/views"
cp -i plugins/views/snippets.lua "$config/views/"
```

Press **Ctrl+Shift+P**, search for **snippets**, press **Enter**, click **Show Rust checks**, then **Copy** on a row. Paste somewhere safe to inspect it. The control copies only the displayed text. To build your own view, save this as `$config/views/review.lua` and search for **review** in the command palette.

```lua
local done = false
function view(event)
    if event.id == "check" then done = not done end
    return {
        {kind = "heading", text = "Before commit"},
        {kind = "text", text = event.root},
        {kind = "copy", text = "git diff --cached --check"},
        {kind = "button", id = "check", text = done and "Undo" or "Mark checked"},
    }
end
```

`view` receives `kind = "open"` once and `kind = "click"` with `id` for a button. Each call returns the entire layout in order. `event.root` is the desktop's project path even for remote tabs. A copy operation stays inside the host. Lua has no screen, keyboard, clipboard read or command access here.

Drag the view header to a pane edge to split, or to the center to stack it with the destination. Moving the view preserves Lua state. Reopening a saved window does not start custom views.

Return 1–64 rows of the four kinds above. Use one nonempty printable line of at most 1,024 characters per `text`. Give each button a unique ID of 1–32 ASCII letters, digits, underscores or hyphens. Discovery lists regular files. Selecting a view starts its worker. **Reload** resets state and retries a corrected file. Close the view to release it, then delete the installed copy to uninstall. See the [host](../../native-ui/src/dock_plugin.rs) and [interaction test](../../native-ui/tests/dock_plugin.py).

## Lua environment and trust

The [restricted script host](../../shared/lua_script.rs) runs dock, hook and adapter Lua. It accepts UTF-8 Lua 5.4 source up to 256 KiB. Each state has an 8 MiB Lua heap. Loading and each call get roughly two million VM instructions or 100 ms of processor time, checked every 1,000 instructions. Keep callbacks short. A hook cannot interrupt a running C function. Host allocations live outside the Lua heap. In-process faults can affect the desktop.

Available globals are `assert`, `error`, `ipairs`, `next`, `pairs`, `select`, `tonumber`, `tostring`, `type`, `math`, `utf8` and trimmed `string` and `table`. `string.find` searches literal bytes. There is no `string.match`, `gmatch`, `gsub`, `dump`, `table.move`, `pcall`, `xpcall`, coroutine, module loading, user metatable setup, file, process or network API.

**Review every launcher.** A restricted `launch` function still chooses an arbitrary program that runs with the user's permissions. Global startup Lua has a different environment with system access. Treat terminal text, remote input and event files as untrusted data. A display filter cannot erase secrets from the PTY, original logs or clipboard. Keep credentials, private paths and prompt contents out of test fixtures and logs.
