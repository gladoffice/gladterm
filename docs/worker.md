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

Regular `.lua` files in this directory run in filename order. Each script receives the previous script's output as its input. Each has a separate Lua state on the current Chat's worker thread. Reloading recreates the states and leaving the view releases them. The entry point is `function handle(event)`. The value of `event.harness` names the agent:

- `claude`, `codex`, `opencode` or `agy` (Antigravity) in the built-in Chat of these programs
- the filename without `.chat.lua` for a Chat adapter
- the NAME specified at launch for [ACP mode](agents.md#two-way-acp), for example `claude-agent-acp`. From the **+** menu it is the ID of the entry, which is the executable name for a built-in one.

The same name can stand for both modes: OpenCode is `opencode` in its terminal and over ACP. A hook that protects private text should not check `event.harness` at all, because a list of names misses every agent that you add later. Draft-only Chat has no send action.

| event.kind | event.text | When the hook runs |
| --- | --- | --- |
| `before_prompt_send` | Current draft | When you click Send or press Enter. If a hook changes the draft, Chat shows the revised text and runs the entire chain again when you confirm. Processing the same content again should leave it unchanged. `gladterm agent message` runs the same chain, also while no Chat is open, and sends nothing if a hook changes or blocks the text. |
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

## Recover from a script failure

A dock view, a Chat mapper and its hooks keep their loaded code when you replace or remove a file. **Reload** in a dock or **F5** in Chat starts a fresh worker with the files now on disk. A removed hook drops out of the chain. For a missing view or adapter, restore the file before reloading or close the view. If a prompt hook fails, review the draft before sending it again. A block reason tells you what to change in the draft.

A [Rust event producer](chat-adapters.md#events) runs as the original program in its PTY. The desktop reads its events on a Chat worker thread. Closing Chat stops that worker and leaves the program running. Start a new session to use a changed launch function. If the event file exceeds 1 MiB, continue in Terminal and shorten the log at the source.

GladTerm shows up to 512 characters of a script error or block reason on one line.

After building, run `python3 native-ui/tests/plugin_offline.py` for launcher and replay failures without a display or daemon. Run `native-ui/tests/run.sh native-ui/tests/plugin_stress.py` for ten open views, updates, removal, keyboard input and worker cleanup.

## Plugins in folders (experimental)

A plugin in a folder has its own images and can draw in several places. This interface is an experiment. It has the version `api = 0` and can change in any release without a transition.

```sh
gladterm plugin install plugins/blob
gladterm plugin list
```

Open **Plugins** with **Ctrl+Shift+X** and turn on **Blob**. The [example](../plugins/blob/main.lua) sits above the message box of Chat and in the status bar of a pane, and moves while the agent works. It also joins the welcome page of Chat. Its panel is in the command palette under **blob**. A new folder is always off. Settings shows its name, version, ID, places, [parts that it replaces](#replace-a-part-of-the-window), events and files before you turn it on.

**Install and update.** The command installs a new folder. It reads the files before asking permission for an agent. To review a folder yourself or update an existing copy, copy its absolute path, open **Plugins** and choose **Paste path**. Review the removed and added lines and the sizes and checksums of binary or large assets. **Back** cancels. **Install** or **Update** writes only the reviewed bytes. If the installed files changed during review, start again.

GladTerm checks a temporary copy next to the destination and renames it into place. The last version stays in `plugins/.ID.previous`. Updating an enabled plugin reloads it in this desktop. Other running desktops can use `gladterm plugin reload ID`. To remove the folder, its backup and its [saved state](#saved-state), turn it off first and run `gladterm plugin remove ID`. This also works if the folder is already gone. Write the ID exactly as **Plugins** shows it, including upper and lower case. If the folder, its backup or the settings cannot be changed, GladTerm puts everything back. If that fails, or something cannot be deleted, the error names what is left. Check it there. An installed copy with a mistake in `plugin.toml` or for another `api` can be updated and removed too. If the folder of a plugin that is on is gone, **Plugins** still lists its ID, so that you can turn it off. Installing, updating, removing and turning on a plugin all forget its [**Always allow**](#buttons-that-run-a-command) answers, because the files under this ID can be different ones.

To turn a plugin off, use its switch, **Turn off this plugin** in the right-click menu of its areas (except the mouse-transparent Chat corner), or `gladterm plugin off blob`. **Turn off all plugins** in the command palette stops all of them. `gladterm --no-plugins` and `GLADTERM_NO_STARTUP=1` start the desktop without any.

**Write your own.** Make the folder in the one that `gladterm plugin folder` prints and turn it on in **Plugins**. Run `gladterm plugin reload ID` after each change of its files. `gladterm plugin status` shows the error of a plugin that stopped.

### Files

`plugins/ID/` contains `plugin.toml`, `main.lua` and the images. The ID is the name of the folder and has 1 to 32 ASCII letters, digits, hyphens or underscores.

```toml
id = "blob"
name = "Blob"
version = "1.0"
api = 0
places = ["composer", "status", "dock"]
```

These fields are required, except that a plugin with [`replaces`](#replace-a-part-of-the-window) can leave out `places`. `events` is optional, see [events](#events). An unknown field, place or event is an error. Use at most 256 files and 256 subfolders, up to four levels deep. The installer accepts up to 16 MiB total, 16 KiB for the manifest, 256 KiB for `main.lua` and 1 MiB per other file. Use regular files and portable names. Links, special files, backslashes and Windows device names are errors.

Add a line such as `refresh = 5` to call `view` every five seconds for each visible place in the active window. Use a whole number of seconds of at least one. Without it, `view` runs only when something changes.

Add `themes = ["colors/night.json"]` to offer theme files of the folder. Choose **Import theme** beside a file in **Plugins** to preview it in the regular theme importer. Installing, updating or enabling a plugin never applies a theme.

| Place | Where |
| --- | --- |
| `composer` | Above the message box of Chat, up to 96 pixels high. It disappears while the pane waits for an approval or an answer. |
| `status` | The status bar of a pane. A narrow pane leaves it out. |
| `dock` | A panel that you open from the command palette or with `gladterm plugin open ID`. It does not come back after a restart, and **Restart window** asks you to close it first. |
| `tab` | Beside the activity dot on a visible terminal tab. Each plugin gets at most 24 pixels of width. Narrow tabs omit it. |
| `toolbar` | Beside the window status when the window is at least 1,050 pixels wide and there is space after the tab controls. Buttons join the keyboard order of the bar. |
| `strip` | Below the grid of a terminal you control. Choose **Settings → Terminal → Plugin strip height** (24–96 pixels, default 48). Short panes omit it. |
| `corner` | Bottom right of the Chat message list. Only `image`, `icon` and `text`, optionally in rows or columns. Clicks and scrolling reach the messages. It disappears while an answer is pending. |

Up to three plugins share each place outside a dock, in the order of `enabled_plugins`. The strip takes rows from the terminal only after a plugin first returns a tree there. Later `nil` results and pending questions leave the reserved space blank so the terminal keeps its size. Turning off the last plugin using the strip returns the space to the grid.

### Replace a part of the window

A plugin can draw some parts of the window instead of GladTerm:

```toml
replaces = ["empty-window", "chat-welcome", "tab-content", "status-content"]
```

| Part | What it is |
| --- | --- |
| `empty-window` | The page of a window without tabs, and the room beside a dock |
| `chat-welcome` | The page of a Chat without messages. GladTerm draws it while the pane waits for an answer or has little room. |
| `tab-content` | The mark and title of a visible terminal tab, but not of a narrow one. Only `image`, `icon`, `text` and `original`, optionally in rows or columns. Clicks, dragging, the tooltip, the activity dot and the close button stay those of the tab. The menu of the tab can turn off the plugin. |
| `status-content` | The left of the status bar with the number of the terminal. GladTerm draws it while there is a message or something waits for an answer, in a narrow pane and for a remote terminal. |

Turning on the plugin in **Plugins** gives it all parts in its `replaces` for which you made no choice. Of several plugins for one part, the one that you turned on last draws it. The switches below a plugin that is on show which parts it has. Turn one on to give the part to this plugin, or off to let GladTerm draw it. Your choice stays when you turn on another plugin. It is `plugin_parts` in `settings.json`, such as `{"chat-welcome": "blob"}`, with an empty name for GladTerm. If the chosen plugin is off, the order counts again. If the plugin with the part stops, GladTerm draws the part. An agent cannot change your choice.

`view(ctx)` gets the name of the part as `ctx.place`. The part can hold `{kind = "original"}` once, which is what GladTerm would draw there. GladTerm draws the whole part itself while the plugin loads and starts, when `view` returns `nil`, and after an error or when you turn the plugin off. If a view waits and nothing comes from the plugin for five seconds, GladTerm draws all of its parts until the next answer. The page of `empty-window` scrolls. The other parts cut off what is larger than `width` and `height`.

The terminal grid, the message box, approvals and other questions, checks before pasting and Settings cannot be replaced.

### `view(ctx)` and `on(event)`

`view(ctx)` returns what to draw in one place, or `nil` for nothing. GladTerm calls it when a visible place needs a new picture, and never calls it to move an image.

| Field | Value |
| --- | --- |
| `place` | One of the names of places and parts above |
| `width`, `height` | The room in pixels |
| `dark`, `language` | The look and language of the window |
| `pane`, `session` | Numbers, or `nil` |
| `agent` | Such as `claude`, or `nil` |
| `status` | `ready`, `working`, `approval`, `blocked`, `completed` for five seconds after a turn, `failed`, `interrupted`, `running`, `exited`, `unavailable` or `unknown` |
| `certain` | Whether the agent reported this status itself. Otherwise GladTerm read it from the screen. |
| `tool` | The kind of the running tool, which is `command`, `read`, `edit`, `search`, `agent` or `other`, or `nil`. Only Chat knows it, and not for every agent. |
| `folder`, `branch` | Only in `tab-content`, `status-content` and `chat-welcome`, and `nil` if unknown. See below. |
| `time`, `offset` | The seconds since 1970 and what to add for the local time. Every event has them too. They tell when Lua is called. |
| `refresh` | `true` if `refresh` in the manifest is why this call comes |

`folder` is the folder of the agent in Chat, and otherwise the one in the tooltip of the tab. For a shell that one is known, and up to date after `cd`, once the pointer enters its tab or Sessions lists it. `branch` is known only while a visible Files pane shows the same folder or watches the repository there, and never for a remote terminal. GladTerm looks up neither of them for a plugin. Both need the permission [layout](cli.md#permissions-of-agents), which also covers `terminal list` and `git status`. They are `nil` unless that setting is **Allow**, which is the default. A `text` node refuses control characters, which a folder name can have, so check `folder` before you show it.

Otherwise a plugin never gets commands, paths, messages or the contents of a terminal.

`on(event)` is optional. A press on a button calls it with `kind = "click"` and the `id` of the button, but not with the pane. Every visible place is drawn again afterwards.

All places and panes share one Lua state, so keep what belongs to a pane under its `ctx.pane`. Lua has `math`, `string`, `table` and `utf8`. It has no files, `require` or `pcall`, and no patterns, so `string.find` looks for plain text. To measure time, keep `time` and subtract it later. `refresh` calls come only in the active window, so do not count them.

### Events

Name the other events that the plugin wants in `plugin.toml`, such as `events = ["agent.status", "pane.focused"]`. `click` and `result` need no entry. `event.kind` is the name.

| Event | Fields |
| --- | --- |
| `agent.status` | `session`, `agent`, `status`, `previous`. For every local session, with the words of `gladterm events`. A finished turn reports `ready`, never `completed`, and `previous` is usually `working`. The service looks once a second, so a shorter turn can go unnoticed. |
| `agent.tool` | `session`, `pane`, `agent` and `tool`, which is `nil` once the tool ended. Only for the agent of a place where the plugin is visible, and once for each such place |
| `command.finished` | `session` and `exit_code`, if known. Needs the shell integration |
| `pane.focused` | `pane` and `session`, which is `nil` for a tool or a remote terminal |
| `theme.changed` | `dark` |
| `result` | `command`, `id` of the button if it has one, `ok`, and `value` or `error` |

A plugin gets events only while one of its places is visible, except for `result`, which also arrives later. An empty place counts too, so `view` can return `nil` until something happens. GladTerm asks the service for `agent.status` and `command.finished` only while a visible plugin wants them, and for `agent.status` the service checks all sessions once a second. Of several events of one kind and session that wait for a slow plugin, only the newest arrives.

`pane.focused` reports only changes, so the pane that has the focus at the start is not reported.

Events only inform. They cannot stop or change anything, and they hold no command, path or text. The only exception is the `value` of a command that the plugin ran itself.

### Saved state

A plugin can keep one small value, such as a counter or what the user chose:

```lua
function on(event)
    if event.id == "add" then saved.set({count = (saved.get() or {count = 0}).count + 1}) end
end
```

`saved.set(value)` takes text, a number, a boolean or a table, up to 64 KiB as JSON and 16 levels, and `nil` deletes it. A table is either a list without gaps or has text as keys. `saved.get()` returns the last value or `nil`. Use both inside of `view` and `on`. GladTerm writes the value after each call that did not fail, into a file that only you can read. It is `~/.local/state/gladterm/plugins/ID.json` or below `XDG_STATE_HOME`, and `%LOCALAPPDATA%\gladterm\plugins\ID.json` on Windows. A capital letter of the ID is `+` and the small letter there, so the file of `Cat` is `+cat.json`. Do not keep passwords there.

The value survives updates, failed installations and turning the plugin off. `gladterm plugin remove ID` deletes it. With several desktops the last one to write wins. If the file is damaged or cannot be read, the plugin stops with the reason when it uses the value, and the file stays as it is. Repair or delete it and choose **Reload**. A plugin that defines its own global `saved` keeps that one.

### Buttons that run a command

A button with `run` instead of `on(event)` runs a [command of GladTerm](commands.md):

```lua
{kind = "button", text = "Split", run = {"pane split", side = "right"}}
{kind = "button", text = "Read", id = "read", run = {"terminal read", {pane = 3}}}
{kind = "button", text = "Notes", run = {"tab new", {focus = true}, directory = "/home/me/notes"}}
{kind = "button", text = "Review", run = {"agent draft", text = "Review the uncommitted changes."}}
{kind = "button", text = "Monitor", run = {"tab new", {focus = true}, argv = {"top"}}}
```

It has the form of `gladterm.command`: the name, a table with `pane`, `session`, `tab` or `focus` if you need one, and the arguments by name. The name of an argument is the one in the [reference](commands.md) in lowercase, with `_` for a hyphen inside. `TEXT` is `text`, `--ignore-case` is `ignore_case`, `-- COMMAND ...` is the list `argv`, and `PATH ...` is the list `paths`. A few differ, such as `file` for the `PATH` of an editor or Git command. Write absolute paths, since `~` does not work. Without a target it works on the pane of the place. The tooltip shows the whole command. While the window shows a terminal grid, it has only the name of the command, or the ID of the plugin on other buttons. While something waits for an answer, plugins have no tooltips. Screen readers always hear the whole command.

- Only your own press runs it, with the mouse, the keyboard or a screen reader. Lua, an event and `gladterm plugin press` cannot. A held key counts once, when you release it. A press within 0.4 seconds after the command appeared or changed does not count, and neither does one on a view that still belongs to the pane you just left. The keyboard reaches the buttons in `toolbar`, see its place above.
- The plugin is the caller, as `plugin:ID`, and not you. The [permissions of agents](cli.md#permissions-of-agents) apply to it: layout is allowed, and reading, input and managing ask. It cannot write into GladTerm's settings folder.
- Input to an existing terminal asks every time, even if input is allowed in Settings. The question shows the whole text and the terminal. It is refused while an agent there waits for an approval.
- `agent draft` in a button inside of a Chat puts its text into the message box of that Chat, also in a new one. It asks nothing if the box can show the whole text without scrolling, because you see it before you send it. This depends on the size of the pane and the font. One or two short sentences usually fit. A text with invisible characters is refused. GladTerm never sends it and never replaces text that is already there. With a longer text or `replace`, for another pane, while something waits for an answer or if input is set to **Deny**, it is a command like the others. To send a prompt after a question use `agent message`.
- **Always allow** belongs to the ID and lasts until you update, remove or turn on the plugin. An answer to the question of an earlier version is not saved. If you edit the files of an enabled plugin yourself, it stays. You can also remove it in Settings.
- Buttons cannot run `events`, `permission`, commands of the launcher such as `guide`, commands with a password, or anything outside of the catalog. A command has at most 1024 characters.
- If the plugin stops, its open question disappears and GladTerm no longer waits for its command. What the command already did stays. A failure appears in the window, and `result` tells the plugin.
- At most eight commands of a plugin can run or have a result that it did not read yet.

### What a plugin can draw

| `kind` | Fields |
| --- | --- |
| `row`, `column` | `children`, `gap` (up to 64), `align` (`start`, `center`, `end`) |
| `text` | `text`, `style` (`body`, `heading`, `muted`, `code`), `color` |
| `image` | `file`, `label`, `width`, `height` |
| `icon` | `file` (SVG), `label`, `size` (8 to 96, default 16), `color` |
| `button` | `id` or `run`, `text` or `icon` (an SVG file) with `label` |
| `copy` | `text` |
| `progress` | `value` from 0 to 1 |
| `original` | None. Only in a [part that the plugin replaces](#replace-a-part-of-the-window) |

`color` is `text`, `muted`, `accent`, `warning` or `error`. An image needs a `label` for screen readers. An animated image repeats while the status is `working` and otherwise plays once. It stands still if the system asks for less motion.

### Limits

- A tree has at most 200 parts on 8 levels and 16 KiB of text.
- `view` and `on` run at most ten times a second. Only the newest state counts. All images move on together, at most five times a second. Each step draws the whole window again, so give a moving image few frames. Images stand still in a window that is not active. GladTerm asks for nothing new while no place is visible.
- Each call has the limits of a [docked view](#add-a-custom-docked-view). A plugin can also use at most one second of processor time in ten seconds.
- An image file has at most 1 MiB, and all decoded images of a plugin at most 16 MiB. An SVG file has at most 64 KiB, and all of them 256 KiB.
- Any error stops the plugin. Settings and the panel show the reason and **Reload**. GladTerm never starts it again by itself.

A plugin cannot send a message, type, answer an approval or run a program by itself. Only your press on a [button with a command](#buttons-that-run-a-command) can, with your permission. A press on it leaves the keyboard where it was, except that a press in another pane selects that pane, as anywhere in it. A plugin can draw something that looks like a question of GladTerm, but a press there allows nothing: a command that needs your permission always brings the real question. Install only plugins you trust all the same, because Lua runs in the process of the desktop.

`native-ui/tests/run.sh native-ui/tests/plugin_packages.py` tests the switch, the example and a plugin that fills every place next to an approval. With `--work` a plugin fails, changes and disappears while an agent works in Chat, also in two windows and two processes. `plugin_parts.py` in the same folder replaces every part, gets it back after errors and checks the saved state.
