# Extending GladTerm

Start with the data your program exposes. An ordinary PTY gives GladTerm terminal state and rendered cells. A program that also publishes structured events can supply message boundaries, tool IDs and completion signals. A live protocol connection can carry requests in both directions. Each extension below has a different lifetime and authority.

| Goal | Entry point | Where it runs |
|---|---|---|
| Set the environment, command or working directory for every new PTY | [Global startup](startup.md#global-startup), `startup.lua` or an executable | Service host, once per new PTY |
| Highlight text, add Copy or restrict editing | [JSON rules](reader.md#json-rules) | Desktop, after the Reader projects content |
| Change layout or transform drafts on demand | [Reader](reader.md), `.lua` or a [standalone executable](reader.md#rust-and-other-processes) | Desktop, while reading |
| Pick a screen Reader by program | [`PROGRAM.auto.lua`](reader.md#foreground-matching) | Desktop, on matching a Linux foreground program |
| Keep a checklist or snippets beside the terminal | [Dock view](#dock-views), `views/NAME.lua` | Desktop, while the view is open |
| Launch an app and show its event stream as cards with draft templates | [`NAME.adapter.lua`](startup.md#launch-adapters) | Launch in a fresh PTY, render on the desktop |
| Render structured messages, tools and status with a separate editor | [Managed Chat or `NAME.chat.lua`](chat.md) | Local launcher and desktop |
| Review outgoing prompts or transform assistant Markdown | [Chat hooks](chat.md#chat-hooks), `chat-hooks/*.lua` | Desktop, per open Chat |
| Connect a protocol agent directly | [Live ACP](chat.md#live-acp) | Local ACP host and agent process |

Repository commands assume a [built daemon and native client](../../native-ui/README.md), run from the repository root. Start the matching service with `./gladterm serve` if needed. Avoid restarting a daemon with live sessions. [Isolate an experiment](startup.md#try-global-startup-in-isolation) on its own socket.

## Try a Reader in an ordinary shell

```sh
./gladterm open --plugin "$PWD/plugins/inline.lua" -- bash --noprofile --norc -i
```

In the new shell enter `printf 'See #42 for details.\n'`. Press **F6**. In the reflowed line use **Copy** beside `#42` or choose **Ask**, select **Risks** and **Add to draft**. Open the editor with **Ctrl+Shift+E** if hidden. Inspect the question, then press **F6** again. The original grid and shell input remain separate. [The example](../../plugins/inline.lua) computes character offsets and constructs the question in Lua. No install or account is required.

## Installation and recovery

**Config root** means `$XDG_CONFIG_HOME/gladterm` when `XDG_CONFIG_HOME` is absolute, otherwise `$HOME/.config/gladterm`. Desktop and service processes can have different environments and home directories. The desktop uses `plugins/` under its config root. Name files with ASCII letters, digits, dots, underscores or hyphens, starting with a letter or digit. Keep the directory private and install only regular files from sources you trust.

```sh
./gladterm plugin install plugins/lens.lua
./gladterm plugin install plugins/guide.json
./gladterm plugin list
```

- **Choose per tab.** Press **Ctrl+Shift+P** or open **Plugins** from the app menu. Use arrows and Space to select one Reader and toggle rules in the desired order. **Apply** or Enter opens it. Esc cancels the selection. The panel takes keyboard focus while the current view remains visible behind it. New and reattached tabs normally use foreground matching or their own bound event source.
- **Update.** CLI install copies without overwriting. In the local Plugins panel use **Install / update…**, pick a script or rules file, or **Paste path** with an absolute path. Review the destination, permissions and diff. **Install** or **Update** saves the previewed copy. Preview checks syntax or rules without executing the script. It does not fetch dependencies. Reapply the selection. Canceling after updating an active file can leave the Reader paused. Use **F6** to reopen or **F5** in another active Reader to reload its installed file.
- **Switch.** In an enabled tab **F6** toggles the projection and original grid. **F5** while reading rebuilds plugin state. Startup changes require a new PTY. Reader state in plugin memory can disappear on a tab switch. Drafts belong to the tab.
- **Recover.** If the view fails or input pauses, check the error, return to the grid, or choose **Rust Lens** or **Disable** (Delete) in Plugins. Disable clears this tab's selection and returns F6 to the application. Re-enable through Plugins.
- **Uninstall.** Disable or replace the active choice, then run e.g. `./gladterm plugin remove lens.lua`. Use the filename from `plugin list`. Removing a copy leaves running programs and already loaded instances alone. Dock views, Chat hooks and global startup use their own paths outside `plugins/`.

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

Press **Ctrl+Shift+X**, search for **snippets**, press **Enter**, click **Show Rust checks**, then **Copy** on a row. Paste somewhere safe to inspect it. The control copies only the displayed text. To build your own view, save this as `$config/views/review.lua` and search for **review** in the command palette.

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

The [restricted script host](../../shared/lua_script.rs) runs Reader, dock, hook and adapter Lua. It accepts UTF-8 Lua 5.4 source up to 256 KiB. Each state has an 8 MiB Lua heap. Loading and each call get roughly two million VM instructions or 100 ms, checked every 1,000 instructions. Keep callbacks short. A hook cannot interrupt a running C function. Host allocations live outside the Lua heap. In-process faults can affect the desktop.

Available globals are `assert`, `error`, `ipairs`, `next`, `pairs`, `select`, `tonumber`, `tostring`, `type`, `math`, `utf8` and trimmed `string` and `table`. `string.find` searches literal bytes. There is no `string.match`, `gmatch`, `gsub`, `dump`, `table.move`, `pcall`, `xpcall`, coroutine, module loading, user metatable setup, file, process or network API.

**Review every launcher.** A restricted `launch` function still chooses an arbitrary program that runs with the user's permissions. Global startup Lua has a different environment with system access. External Readers also inherit user authority. Treat terminal text, remote input and event files as untrusted data. A display filter cannot erase secrets from the PTY, original logs or clipboard. Keep credentials, private paths and prompt contents out of test fixtures and logs.
