# Extend GladTerm

## Extension points

Use a [Chat adapter](chat-adapters.md) to start a program and render its messages. The [extension guide](extensions/README.md) covers Chat hooks, startup scripts and dock views.

### Built-in Chat and the original programs

Managed Claude Code and Codex sessions use built-in Rust adapters. See [agent integration](agents.md) for session ownership, permission requests and event handling. What an agent may do with the command line has [its own rules](cli.md#permissions-of-agents).

### Add Lua hooks to built-in Chat

Run these commands from the repository root to try the examples in your local Chat. GladTerm leaves the examples disabled by default.

```sh
dir="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/chat-hooks"
mkdir -p "$dir"
cp -i plugins/chat-hooks/10-privacy.lua "$dir/"
cp -i plugins/chat-hooks/20-language.lua "$dir/"
```

Return to a managed Chat and press **F5**. Type `你好`, a space, and `private@example.com`, then press Enter. The draft should now read `请用中文回答。` on the first line and `你好 [email]` on the next. Review it and send it again. The hooks block prompts containing `PRIVATE:`. To disable them, move the scripts out of the directory and press F5 in each open Chat. The [email example](../plugins/chat-hooks/10-privacy.lua) replaces one specific email address. The [language example](../plugins/chat-hooks/20-language.lua) checks for a common range of Han characters and may mistake Japanese text or code for Chinese.

Regular `.lua` files in this directory run in filename order. Each script receives the previous script's output as its input. Each has a separate Lua state on the current Chat's worker thread. Reloading recreates the states and leaving the view releases them. The entry point is `function handle(event)`. The value of `event.harness` is `claude`, `codex`, or the filename of a third-party Chat adapter with the `.chat.lua` suffix removed. [ACP mode](agents.md#two-way-acp) uses the NAME specified at launch. Both modes use the same hooks for a given name. Draft-only Chat has no send action.

| event.kind | event.text | When the hook runs |
| --- | --- | --- |
| `before_prompt_send` | Current draft | When you click Send or press Enter. If a hook changes the draft, Chat shows the revised text and runs the entire chain again when you confirm. Processing the same content again should leave it unchanged. |
| `before_message_display` | Full assistant message text accumulated so far | Once per changed message in each event batch, before Markdown layout. Reloading also processes existing records. |

`event.initial` indicates whether Chat is reading the initial records. `event.complete` indicates whether the adapter has marked the message complete. For draft submission, these values are `false` and `true` respectively. Return `{}` to keep the original text, `{text = "…"}` to replace it, or `{block = "reason"}` to stop processing. Hooks can return up to 64 KiB of text. Sending still requires a draft of at most 64 KiB and a suitable original screen state. If an input script fails, Chat keeps the draft. If output processing fails, press F6 to see the original screen. Scripts cannot change tools, approvals, or the conditions for sending.

Hooks run in [restricted Lua](../shared/lua_script.rs) with 8 MiB per state. Each call has a budget of about 2 million instructions or 100 ms of processor time, checked at instruction intervals. Scripts have no file or network access. Load only scripts you trust, as they can read prompts and replies. The original screen and event file may still contain unfiltered replies, and sensitive text may appear in streamed fragments before filtering. Display filters provide no security boundary.

### Add translation or redaction

If you extend the hooks, let users choose a preferred language first. For automatic detection, count only natural language and exclude code, paths, and quotations. Favor the session preference for short or mixed-language prompts. To have the original model answer in a specific language, add the preference through the original program's submission hook. To preserve the original conversation, translate completed passages of prose asynchronously, one paragraph at a time. Keep the original text, code, link destinations, and exact wording of approval requests. Replaying history should never send another prompt to the original model.

Review changes to outgoing text before sending.

## Add a custom docked view

A docked view can display a checklist or a list of common commands. It has its own Lua state.

```sh
views="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/views"
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

Press **Ctrl+Shift+P**, search for **snippets** and press **Enter**. Click **Show Rust checks** to switch command lists, then click **Copy** on a row to copy that command. Copying a command leaves the terminal unchanged. After editing the installed copy, click **Reload** to reload it and reset the view's temporary state. Click the close button in the view's title bar to release the instance. To uninstall the view, close it and delete the installed copy.

Use the command palette or `gladterm plugin open snippets` to open a view. `gladterm plugin reload snippets` prints an error in the file. See [plugin commands](cli.md#plugins-ssh-hosts-and-updates).

For example, save this file as `review.lua` in the same directory, reopen the command palette and select **review**.

```lua
local checked = false
function view(event)
    if event.id == "check" then checked = not checked end
    return {
        {kind = "heading", text = "Pre-commit checks"},
        {kind = "text", text = event.root},
        {kind = "copy", text = "git diff --cached --check"},
        {kind = "button", id = "check", text = checked and "Checked, click to undo" or "Mark as checked"},
    }
end
```

The first call to `view(event)` receives `kind = "open"`. Clicking a regular button triggers a call with `kind = "click"` and the button's `id`. Return the complete new layout each time. Rows appear from top to bottom in array order, and you can scroll if they overflow. The host draws and handles Copy buttons directly, with no Lua callback or hidden value to copy.

- Return 1 to 64 rows. Set each row's `kind` to `heading`, `text`, `copy`, or `button`. The `text` field must be a single nonempty line of up to 1024 printable characters. Each button also needs an `id` unique within the layout, with 1 to 32 ASCII letters, digits, hyphens, or underscores.
- `event.root` is the project path on the local controller.
- Each open view has its own Lua worker thread. Scripts can be up to 256 KiB and the Lua heap is limited to 8 MiB. Loading and each callback have separate budgets of about 2 million instructions or 100 ms of processor time, whichever comes first. If a limit is reached or another error occurs, the view shows the cause. Fix the issue and click **Reload**. The shell remains usable. Install only scripts you trust. Lua hooks cannot interrupt a running C function, and a crash in the virtual machine can affect the entire process.

After building, run `native-ui/tests/run.sh native-ui/tests/dock_plugin.py` to test installation, switching command lists, copying, timeouts, reloading after a fix, and closing the view under Xvfb with an isolated HOME.
