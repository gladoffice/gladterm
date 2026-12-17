# Write a plugin with hot reload

By default, the GPUI client chooses an adapter based on the foreground program. If nothing matches, it uses [Rust Lens](../native-ui/src/lens.rs). Rust Lens recognizes headings, links, diffs, and the Claude Code theme picker in the versions tested. It also provides a local `/upper` transform. Use `--plugin` to supply your own Lua script or precompiled Rust program. All three options support [layering JSON rules](extensions.md). Reader uses one projection at a time. When you switch back to the grid, the Reader worker thread exits.

## Extension points

The Linux GPUI client and server expose the following extension points. You can enable one Reader and multiple rule files at the same time. Choosing another Reader replaces the current projection. Only the documented callbacks are available to scripts.

| When or where | What you can do | Entry point |
|---|---|---|
| Before each new PTY runs its target program | Set arguments, environment variables, and the working directory, or start a wrapper. Reconnecting skips this step. | [Global startup script](startup.md) in Lua or an executable |
| Before a specific program starts | Get the project directory, arguments, and a dedicated log path. Choose a CLI and configure its public event source. | `launch(ctx)` in a [launch adapter](#write-a-launch-adapter) |
| When opening or reloading Reader | Match the foreground program to an adapter. Override, disable, or reload it per tab. | [Automatic selection](#select-an-adapter-by-foreground-program), Plugins, F5 |
| After VT parsing and before Reader lays out the text | Hide, replace, or regroup paragraphs from visible logical lines. Configure the editor and read-only state. Reader may combine redraws. It rereads the screen when you scroll. | [`screen`](#events-and-replies) |
| When application events reach Reader | Read an explicitly bound event file. Handle the initial replay separately from later appends and organize messages and tool states across turns. | [`events`](#read-your-own-event-file-with-lua) with `initial` and `records` |
| Chat messages, tools, and status for a new program | Provide an event source per session, map events to the shared conversation UI, and declare limited input capabilities. | [NAME.chat.lua and offline replay](chat-adapters.md) |
| After the main projection and before rich text layout | Match text to add styles, Copy buttons, or read-only restrictions. Rules have no access to drafts. | [JSON rules](extensions.md) |
| Document rendering and interaction | Use paragraphs, Markdown, code, diffs, collapsible cards, progress indicators, information fields, inline actions, buttons, and forms. | [Layout](#lay-out-the-output-and-composer), [inline actions](#add-actions-next-to-text), [forms](#add-a-form-to-a-card-action) |
| Draft editing and review | Define an editor, templates, slash command completion, follow-up questions, and prompts eligible for paste review. A click or keyboard shortcut triggers a transform and returns the result to the local editor. | [Input templates](#input-templates-and-review-on-the-original-screen) and [`draft`](#add-draft-actions) with `action` and `fields` |
| Custom docked views | Generate content from the project root when the view opens and update it on clicks. | `open` and `click` in a [Lua view](#add-a-custom-docked-view) |

### Built-in Chat and the original programs

Managed Claude Code and Codex sessions use built-in Rust adapters. Your own Reader can use the screen, event, and draft requests listed above. Built-in Chat also offers two kinds of [Lua hooks that you can chain](#add-lua-hooks-to-built-in-chat). The standard terminal exposes no callbacks for individual PTY bytes, VT state writes, arbitrary keystrokes, clipboard access, selections, menus, GPU drawing, or arbitrary session lifecycle events.

* The [Claude adapter](../src/bin/gladterm-claude.rs) registers `SessionStart`, `UserPromptSubmit`, `MessageDisplay`, `PreToolUse`, `PostToolUse`, `PostToolUseFailure`, `PermissionRequest`, `PermissionDenied`, `Interrupt`, `SubagentStop`, `Stop`, and `StopFailure`. It records only filtered observations. Submission markers omit the prompt text. Your own [UserPromptSubmit](https://code.claude.com/docs/en/hooks#userpromptsubmit) hook can block submission or add context. [MessageDisplay](https://code.claude.com/docs/en/hooks#messagedisplay) can replace streamed text in the original UI. The session transcript and model context stay unchanged. This event was introduced in [Claude Code 2.1.152](https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md#21152).
* The [Codex adapter](../src/bin/gladterm-codex/events.rs) uses [app-server](https://developers.openai.com/codex/app-server/) to observe thread state, turn and item starts and completions, assistant text deltas, three types of approval requests, request resolutions, and errors. It never calls `turn/start` or answers approval requests. Configure Codex's own [hooks](https://developers.openai.com/codex/hooks/) separately.
* [Chat](../native-ui/src/chat.rs) can send directly to both Claude Code and Codex. In a regular Reader, [reviewed paste](../native-ui/src/main.rs) pastes text into the original screen for further editing. Input from the raw terminal, other clients, and tools bypasses the Chat draft.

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

`event.initial` indicates whether Chat is reading the initial records. `event.complete` indicates whether the adapter has marked the message complete. For draft submission, these values are `false` and `true` respectively. Return `{}` to keep the original text, `{text = "…"}` to replace it, or `{block = "reason"}` to stop processing. Hooks can return up to 64 KiB of text. Sending still requires a draft of at most 8 KiB and a suitable original screen state. If an input script fails, Chat keeps the draft. If output processing fails, press F6 to see the original screen. Scripts cannot change tools, approvals, or the conditions for sending.

Hooks run in [restricted Lua](../shared/lua_script.rs) with 8 MiB per state. Each call has a budget of about 2 million instructions or 100 ms, checked at instruction intervals. Scripts have no file or network access. Load only scripts you trust, as they can read prompts and replies. The original screen and event file may still contain unfiltered replies, and sensitive text may appear in streamed fragments before filtering. Display filters provide no security boundary.

### Add translation or redaction

If you extend the hooks, let users choose a preferred language first. For automatic detection, count only natural language and exclude code, paths, and quotations. Favor the session preference for short or mixed-language prompts. To have the original model answer in a specific language, add the preference through the original program's submission hook. To preserve the original conversation, translate completed passages of prose asynchronously, one paragraph at a time. Keep the original text, code, link destinations, and exact wording of approval requests. Replaying history should never send another prompt to the original model.

Check for sensitive information before passing input to the original program. Let the user review any changes. If redaction is mandatory and detection fails, keep the draft and stop the send. Masking displayed text only changes the view. The original screen, logs, clipboard, and program context may still contain the original text. You can run an external model on demand in a separate process shared across sessions. Avoid running inference during rendering, on every keystroke, or for every streamed update. Lua Readers cannot access the network or start a model on their own. Standalone executable plugins run with the local user's privileges, so handle their permissions and data boundaries separately.

## Add a custom docked view

To keep a list of commands or a checklist beside the terminal, write a local Lua view. It runs independently of the tab's Reader. When you switch tabs, the view does not read the new tab's terminal contents. To try [snippets.lua](../plugins/views/snippets.lua), run these commands from the repository root.

```sh
views="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/views"
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

Press **Ctrl+Shift+P**, search for [**snippets**](images/native-dock-plugin.png) and press **Enter**. Click **Show Rust checks** to switch command lists, then click **Copy** on a row to copy that command. Copying a command leaves the terminal unchanged. After editing the installed copy, click **Reload** to reload it and reset the view's temporary state. Click the close button in the view's title bar to release the instance. To uninstall the view, close it and delete the installed copy.

Each time you open the command palette, it lists regular files in the directory under **Lua view**. A view runs only when you select it. Name the file `NAME.lua`. The name must begin with an ASCII letter or digit and may contain letters, digits, periods, hyphens, and underscores. As with Reader, GladTerm uses `XDG_CONFIG_HOME` only if it's an absolute path. Otherwise it uses `~/.config`. Views do not use `plugin install`.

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
- `event.root` is the local project path on the controlling client. Even for remote sessions, views run locally. This API provides no access to the terminal screen, keyboard, clipboard contents, file I/O, network, or command execution. To format terminal output, use Reader as described below.
- Each open view has its own Lua worker thread. Scripts can be up to 256 KiB and the Lua heap is limited to 8 MiB. Loading and each callback have separate budgets of about 2 million instructions or 100 ms, whichever comes first. If a limit is reached or another error occurs, the view shows the cause. Fix the issue and click **Reload**. The shell remains usable. Install only scripts you trust. Lua hooks cannot interrupt a running C function, and a crash in the virtual machine can affect the entire process.

After building, run `native-ui/tests/run.sh native-ui/tests/dock_plugin.py` to test installation, switching command lists, copying, timeouts, reloading after a fix, and closing the view under Xvfb with an isolated HOME.

## Manage plugins for the current tab

In a GPUI window, press **Ctrl+Shift+X** and click **Install / update…** (I) to choose a local Lua plugin, launch adapter, or JSON rule file. You can also copy the file's absolute path and click **Paste path** (P). Installed plugins are available to all tabs for the current user. Each tab has its own Reader selection.

Check the source, destination, permissions, and contents. To update a plugin, choose a file with the same name and [review the changes](images/native-plugin-update.png). Red shows the lines being replaced and green shows the new content. Click **Back** (Backspace) to cancel. Click **Install** or **Update** (Y) to save the previewed version. If the installed copy changes during the preview, select the file again and review the changes. The preview checks only Lua syntax or JSON rules. It skips plugin execution and dependency downloads.

Back in the list, press Space to select the highlighted item, then click **Apply**. If you update a plugin that's in use and close the panel without applying, GladTerm pauses the associated Reader. Press F6 to reload it explicitly. In other windows, press F5 to reload. Changes to a launch adapter's startup command affect only new sessions.

You can also install plugins from a terminal without a graphical desktop or a running server. This example installs local copies of three files from the repository. Installation never executes the plugins.

```sh
./gladterm plugin install plugins/lens.lua
./gladterm plugin install plugins/guide.json
./native-ui/build.sh --example rust_lens
./gladterm plugin install --native native-ui/target/release/examples/rust_lens
./gladterm plugin list
```

1. Run `cat tests/guide.txt` in the terminal. Press **Ctrl+Shift+X** or choose **Plugins** from the icon menu at the top left to open the [plugin panel for this tab](images/native-plugins.png). If an X11 input method is active, follow the footer prompt to finish selecting a candidate first.
2. Select lens.lua, then click guide.json. You can also use ↑ and ↓ to move and Space to select. Choose one Reader and any number of rules. Rules apply in selection order. Click a rule again to remove it. Click **Apply** or press Enter to open Reader immediately. The panel takes input while the current pane stays visible behind it. Press Esc to discard your selection.
3. To reload a plugin, edit the installed copy listed by `plugin list` and press F5 in Reader. Press F6 to return to the grid and keep your selection. To clear the tab's selection, click **Disable** in the panel or press Delete. The application then receives F6 directly. Use Ctrl+Shift+X to enable plugins again. Your draft stays in the original tab.
4. To uninstall a plugin, disable or replace it in every tab that uses it, then run a command such as `./gladterm plugin remove lens.lua`. This deletes the installed copy. There is no background watcher, so removing the file from another process leaves running instances alone. If a plugin fails, GladTerm pauses input to protect the terminal. Reopen the panel and choose Rust Lens or Disable.

The plugin directory is `$XDG_CONFIG_HOME/gladterm/plugins`. If `XDG_CONFIG_HOME` is unset or relative, GladTerm uses `~/.config/gladterm/plugins`. If the home directory is also relative, the management commands ask you to set an absolute path. The list includes only regular files. To remove a plugin, specify the filename of a local file in the list. Filenames must begin with an ASCII letter or digit and may contain ASCII letters, digits, periods, hyphens, and underscores. Use `.lua` for Lua and `.json` for rules. Installing an executable without an extension requires `--native`. Use it only for local programs you fully trust. Command-line installation refuses to overwrite an existing file of the same name. Reader checks scripts and rules when you apply them. Keep untrusted processes from writing to the plugin directory.

Your selection lasts for the lifetime of the tab. New tabs, reattached tabs and automatically restored tabs default to foreground matching. Controlling tabs with local event bindings prefer Session events. Use `--plugin` or `--events` when reattaching to specify a different source.

## Write a launch adapter

If a program provides structured output or can write events through official hooks, put the launch and Reader logic in one `NAME.adapter.lua` file. If you only need to format visible text, use a [script matched to the foreground program](#select-an-adapter-by-foreground-program). Both options work without changes to the GladTerm source.

**Try Bash first.** On Linux, [build and run matching versions of the server and client](../native-ui/README.md#build-and-run). Read [status.adapter.lua](../plugins/status.adapter.lua) first. A launch adapter can run any program with your user privileges. GladTerm never runs adapters during installation or listing. In another terminal, run these commands.

```bash
./gladterm plugin install plugins/status.adapter.lua
./gladterm plugin list
./gladterm run status
```

1. In the new Bash session, type `true` and press Enter, then run `sh -c 'exit 7'`. Press F6 to see the most recent result first. Click **Collapse finished** to collapse results with exit status 0. Exit status 7 stays visible. Click **Expand finished** to restore the results. Press **Ctrl+Shift+E** to open a three-line draft editor.
2. Click **Directory** to insert `pwd`, press Ctrl+A to select it, then press **Alt+2** to produce `help pwd`. Click **Review paste** to check the original screen and the draft. After clicking **Paste once**, you can still edit the command in Bash. Press Enter to run it. To take notes, use **Quote** to include the exit status, then click **Copy draft**.
3. Close the window and reattach with `./gladterm attach ID`. Press F6 to reread the log for the current PTY. Find the ID with `./gladterm list`. You can also start with `./gladterm run status --cd ~/project --detach` and attach later.
4. Edit the installed copy in the plugin directory and press F5 to reload the Reader logic and input templates. Changes to launch arguments take effect on the next `run`. When you're done, save your work and run `./gladterm close ID` to remove the session and its log. Uninstall with `./gladterm plugin remove status.adapter.lua`. Any running Bash session stays open.

[![Using a template to edit help pwd below Bash exit results](images/native-adapter-input.png)](images/native-adapter-input.png)

The example starts an interactive Bash that skips personal startup files. Before each prompt, Bash uses its built-in `printf` to append a sequence number and an exit status. The first entry marks the startup prompt. Pressing Enter on an empty line can also produce a prompt. A command that exits without another prompt produces no result. The log omits command text, output, and paths. It records up to 8192 prompts, and the UI shows the 8 most recent results. Start another session when you reach the limit. The example leaves your usual shell configuration unchanged.

### Launch and Reader run separately

| Entry point | Caller | Input and return value |
|---|---|---|
| `launch(ctx)` | The [launcher](../src/bin/gladterm-adapter.rs) calls it once inside the new PTY when you run `./gladterm run NAME [--cd DIR] [--detach] [-- ARG ...]`. | `ctx.cwd` is the absolute working directory, `ctx.events` is the path to a private JSONL file that already exists, and `ctx.args` is the array of arguments after the separator. Return `{argv = {"program", "argument"}, env = {EVENT_LOG = ctx.events}}`. The environment table is optional. |
| `handle(event)` | The Reader plugin on the controlling client calls it when you open Reader with F6, reload with F5, or receive new records. | `event.kind == "events"`. [Read batches](#read-your-own-event-file-with-lua) using `event.initial` and `event.records`. Return `readonly` and `blocks`, optionally with `sections` and `composer`. |

Both entry points run in the [same restricted Lua environment](../shared/lua_script.rs), each with its own Lua state. Global variables cannot pass values from the launcher to Reader. The launcher first changes to `ctx.cwd`, which defaults to the caller's current directory if you omit `--cd`. It executes `argv` directly without expanding wildcards, variables, or command substitutions. Put each argument in a separate table entry. If you need an interpreter such as Bash, avoid interpolating arguments into a command string. Custom programs inherit the server's environment, including changes made by the [startup script](startup.md).

Use the program's own configuration or arguments to append events to `ctx.events`. You can also launch a trusted standalone Rust bridge. The original program's stdin, stdout, and stderr remain connected to the PTY. The terminal cannot reconstruct messages or input state that the program never exposes. If you see no events, check the program's event source and permissions. Press F6 to return to the original screen.

**Customize the input area.** Include [`composer`](#lay-out-the-output-and-composer) in the first result to set the title, placeholder text, number of rows, monospace font, and side-by-side layout on wide screens. This works only in the Reader of a launch adapter with a filename ending in `.adapter.lua`. The layout stays fixed until you leave Reader. The event API receives neither draft text nor keystrokes. Read-only windows hide the input area.

### Input templates and review on the original screen

Declare an optional top-level `input` table in `NAME.adapter.lua`. You can use templates and review rules independently. The controlling client reads the table once before the first call to `handle` and reloads it on F5. These declarations work only for local adapter sessions started and automatically bound by `gladterm run NAME`, including when you reattach to the same session. Custom scripts bound manually with `--events FILE --plugin FILE` support only local editing and copying.

```lua
input = {
    templates = {
        {label = "Directory", text = "pwd"},
        {label = "Bash help", text = "help ${selection}"},
        {label = "List files", text = "ls -la"}
    },
    commands = {
        {name = "branch", text = "git branch --show-current"},
        {name = "files", text = "ls -la"},
        {name = "help", text = "help ${selection}"},
        {name = "status", text = "git status --short"}
    },
    review = {program = "bash", prompt = "status$ "}
}
```

- **Buttons** map to Alt+1 through Alt+3 in order and work only while the draft is open. Labels must be unique and may contain up to 18 letters, digits, spaces, hyphens, or underscores. Each template can contain up to 8192 bytes and may span multiple lines. Templates only edit local text. They cannot execute commands. Event callbacks cannot register actions by returning `actions` or `input`.
- **Selections** are replaced by default. Include `${selection}` once to insert the selected text verbatim at that position. If the selection is empty, the cursor lands there. Templates apply no shell escaping, so special characters in quoted content can change the meaning of a command.
- **Review** is off by default. When you enable it, `handle` must return `readonly = false`. Read-only rules can still hide the option. The foreground executable's filename must match `program`. The prompt must match an entire line of 1 to 128 printable ASCII bytes with at least one non-space character. Trailing spaces count toward the cursor column. GladTerm accepts only a prompt line on the latest primary screen with no soft wrapping. The program must have bracketed paste enabled and mouse capture off. Press F5 to detect the foreground program again after it changes. The built-in restrictions for `codex` and `claude` still apply.
- **Paste** accepts a single line of printable text up to 8 KiB. Entering review takes you out of the event stream. When you click **Paste once**, the server rechecks the screen version, foreground process group, and program name. A screen change cancels review and leaves the draft in the tab. GladTerm never adds Enter.

Prompt matching checks only visible text and the cursor. It cannot verify that the program's internal input is empty, that you're editing text, or that no confirmation is pending. A program on the primary screen may also treat pasted text as an action. Use review only at familiar text prompts. Return to the original screen for sign-in, authorization, and confirmation.

### Custom follow-up questions

In the [Bash example above](#write-a-launch-adapter), run `true` and `(exit 7)`, then press F6 and Ctrl+Shift+E. On the card with exit status 7, click **Follow up…**, select **Diagnose**, enter a note, and click **Add to draft**. Reader appends the card title, exit status, full question, and note to your draft. Turn off **Quote details** to omit the exit status. You can copy a multiline follow-up. The single-line paste limit for Bash still applies.

[![Choosing a diagnostic question about an actual Bash result and adding a note in Chinese](images/native-follow-up.png)](images/native-follow-up.png)

Set `follow_up` in the installed copy's top-level `input` table. For example, replace the field of the same name in [status.adapter.lua](../plugins/status.adapter.lua) with this list, save the file, and press **F5**.

```lua
follow_up = {
    {label = "Explain", text = "What does this exit status tell us?"},
    {label = "Investigate", text = "What else do we need to diagnose this issue?"},
    {label = "Reproduce", text = "How can I reproduce this result in a clean shell?"}
},
```

Provide 2 to 6 questions. Labels follow the button rules above and must be unique within this set. Each question must be one nonempty line of up to 240 Unicode code points. Questions do not support `${selection}`. You can preview the full text when choosing a question. The client reads the list before the first call to `handle`. Later events cannot change it. Manually bound event plugins and adapters without a question list use the built-in questions.

Follow-ups are available on `kind="activity"` cards in any state except `attention`. Progress updates preserve the note you're editing. If the title, state, body, or ID changes, copy your note and reopen the form. Give different tasks distinct IDs. The client cannot tell tasks apart if their IDs and all visible details are identical.

### Draft history and completion

Try these actions in an editable Reader draft. In the raw terminal, the foreground program still receives Ctrl+R, Tab, and other keystrokes.

| Action | Result |
|---|---|
| Ctrl+S | Save the current draft. The clipboard and original screen stay unchanged. |
| Ctrl+R or History | Open this tab's history. Type to search for a substring, ignoring case. Select an entry with the arrow keys or mouse wheel. Press Enter or Tab, or click the entry, to replace the current draft with the entire entry. To keep both drafts, save the current one with Ctrl+S first. |
| Esc or Cancel | Close search and restore the original text, cursor, and selection. Clear all removes only this tab's history and keeps the current draft. |
| Type the start of a draft | Once you type three Unicode code points, Reader suggests a completion at the end of the draft. It uses the latest entry with the same case-sensitive prefix. Press Tab or click to complete, or Esc to dismiss. |
| Type `/` at the start of the last line | Launch adapters that declare `input.commands` list matching commands. Select one with the up and down arrows or mouse wheel. Press Tab or click to expand it. Enter inserts a newline. Esc dismisses only the list. |

| Search history by keyword | Type a slash to choose a command |
|---|---|
| [![Searching draft history for GIT](images/native-draft-history.png)](images/native-draft-history.png) | [![Local commands in the Bash adapter](images/native-slash-commands.png)](images/native-slash-commands.png) |

**What gets saved.** Pressing Ctrl+S or clicking **Copy draft** saves the full draft to history. History also records the full draft when the server accepts a reviewed paste. Acceptance alone does not mean the command ran. History excludes ordinary selection copies, typing or pasting on the original screen, canceled reviews, and search terms. Each tab keeps up to 32 distinct drafts in memory, each up to 8 KiB and containing at least one non-whitespace character. Reusing an entry moves it to the front. When the list fills up, the next entry displaces the oldest. History survives tab switches, F5, and F6. The server cannot restore history after you detach, close the window, or restart.

**Privacy.** Event requests exclude history and search terms. Completion can show earlier drafts on screen, so you may want to use **Clear all** before sharing your screen. As with any draft, choosing **Transform** sends the restored text to the screen plugin.

**Command declarations.** Reader takes `commands` only from the launch adapter's top-level `input` table. Commands have their own limit of 64 entries, independent of the three buttons. Each name must be unique and contain 1 to 32 ASCII letters, digits, hyphens, or underscores. Omit the leading slash. Each `text` value follows the same limits as button templates. Expanding a command replaces only the command at the end of the line and keeps earlier lines intact. Use `${selection}` once to set the cursor position after expansion. For example, type `/he`, press Tab, then type `pwd` to get `help pwd`. The list comes entirely from the declaration. Reader never queries the shell, file system, or original program to discover commands.

If you installed an earlier version of the example, use `./gladterm plugin list` to locate the installed copy. Add the `commands` table above to its `input` table, then return to Reader and press F5. The install command leaves existing files intact.

**Installation and reattachment.** `run` accepts only installed names. It skips files with the same name in the project directory and symbolic links in the plugin directory. The plugin list labels launch adapters as **Adapter**. A launch adapter needs its own event source, so you cannot select it as an ordinary screen plugin in another tab. In the original tab's plugin panel, you can switch to Rust Lens or choose Disable. When a controlling window reattaches, it reads the Lua file of the same name from the local plugin directory and skips the launch command. If the installed copy is missing or fails, follow the prompt to return to the original screen. Read-only `--watch` sessions and remote files have no automatic binding.

**Logs and trust boundaries.** Each PTY has its own private directory. The event file stores plain text locally. The program can keep writing after you detach the window or close Reader. Closing the session or stopping the server normally removes the directory. Forcibly terminating the server may leave files behind. Custom adapters must use an append-only log of at most 1 MiB. Custom programs can write files with your user privileges. Limit log size and filter sensitive fields in the writer. Restrictions on the Lua Reader cannot constrain an external program once launched. The [GPUI tests](../native-ui/tests/adapters.py) cover reattachment, uninstallation, hot reload, and cursor position and layout when a real Bash command finishes while you edit.

## Select an adapter by foreground program

Local sessions created with [`gladterm codex`](agents.md#launching-codex-in-one-step) or [`gladterm claude`](agents.md#launching-claude-code-in-one-step) default to the built-in Session events option. Explicit `--plugin` or `--events` arguments take precedence when you reattach. Automatically bound events never go to `codex.auto.lua` or `claude.auto.lua`. To use your own screen adapter, switch to **Match foreground app** in the plugin panel.

On Linux, once you select [Match foreground app](images/native-prompt-plugins.png), GladTerm checks for a match each time you open Reader, press F5, or restore a Reader tab. The following rules determine which adapter runs.

1. GladTerm looks for a regular file named `PROGRAM.auto.lua` in the local plugin directory only. For example, `codex.auto.lua` can override the built-in Codex adapter. Reserve this naming pattern for scripts you want to enable automatically.
2. The built-in Codex and Claude Code adapters use [local drafts](agents.md#handing-a-draft-to-the-original-app). Other programs use Rust Lens.
3. Selecting Rust Lens or a specific script in the Ctrl+Shift+X panel, or opening with `--plugin`, uses that plugin directly. Read-only observers, PTYs whose programs have exited, and Session events skip automatic Lua matching. If a file fails to load, input pauses. Choose Rust Lens or Disable to continue.

For example, install a script that automatically provides review and explanation templates in Reader for Bash.

```bash
d=$(mktemp -d)
cp plugins/review.lua "$d/bash.auto.lua"
./gladterm plugin install "$d/bash.auto.lua"
rm -r "${d:?}"
./gladterm open -- bash --noprofile --norc -i
```

Press F6, type `shutdown order`, then press Alt+2. The template adds a request for an explanation to the draft. The original screen stays unchanged. To remove the automatic match, run `./gladterm plugin remove bash.auto.lua` and press F5 in Reader. Automatically matched scripts use the same `screen` and `draft` APIs and support additional rules. For an automatically matched interactive TUI, you can edit a local draft and hand it off when the host's review conditions are met. Otherwise, you can copy it. Manually selected general-purpose plugins still pause on the alternate screen or when the program captures the mouse.

The server looks up the executable filename of the leader of the PTY's foreground process group. It returns only the group ID and filename. It recognizes standalone Claude installations under `claude/versions/VERSION` as `claude`. With script interpreters, command wrappers, pipelines, nested tmux, or ssh, it may identify only the outer program. If startup is still in progress when you open Reader, wait for the original screen to settle and press F5. Matching happens at specific times, without continuous process monitoring. The active script receives subsequent grid contents for as long as Reader stays open, even if you switch programs. Neither a program name nor a remote endpoint proves an application's identity. Give scripts only text you trust them to handle. Automatic matching never starts an external executable or Python.

## Try a Lua plugin

Start `./gladterm serve` first. From the repository root, run the following command.

```sh
./gladterm open --ui gpui --plugin "$PWD/plugins/lens.lua" -- bash --noprofile --norc -i
```

In the new window, enter `cat tests/guide.txt` and press F6. If an external X11 input method is active, follow the footer prompt to finish switching. Click **Copy** after a link and check the URL in the clipboard. Type `/upper hello` in the draft and click **Transform**. The draft should change to `HELLO` and the terminal should receive no new input. Edit the heading style in [lens.lua](../plugins/lens.lua) and press F5 to reload. The example handles only the first HTTPS link in each paragraph and uses spaces to delimit URLs. Lua's built-in `upper` is suitable only for the English example here. To restore the built-in version, press Ctrl+Shift+X, select **Rust Lens**, and click **Apply**.

Custom scripts must define `handle(event)`. This example adds a Copy button to each nonempty heading and leaves the other paragraphs unchanged.

```lua
function handle(event)
    if event.kind == "draft" then return {text = event.text} end
    local blocks = {}
    for _, text in ipairs(event.lines) do
        if text:sub(1, 2) == "# " and #text > 2 then
            local title = text:sub(3)
            blocks[#blocks + 1] = {
                text = title, style = "title",
                links = {{0, utf8.len(title)}}
            }
        elseif text ~= "" then
            blocks[#blocks + 1] = {text = text, style = "body"}
        end
    end
    return {blocks = blocks, readonly = false}
end
```

## Lay out the output and composer

**Built-in Reader.** Run both commands in Bash. The second compares two text snippets. Git exits with status 1 when it finds a difference. Press F6 to open Reader, then click a card title to collapse or expand it.

```bash
printf '%s\n' '# Retry policy' 'Increase **retries** to `5`.' '[Guide](https://example.org/retries)' '```rust' 'fn retries() -> u8 {' '    5' '}' '```'
git diff --no-index <(printf 'start\n2\nend\n') <(printf 'start\n5\nend\n')
```

[![Real file contents and Git output. Below the Rust code, the diff highlights a change from 3 to 5, with old and new line numbers in separate columns.](images/native-rich-reader.png)](images/native-rich-reader.png)

- **Markdown** supports single-line headings, bold, italics, strikethrough, inline code, block quotes and HTTP(S) links. Links show both the label and the destination. **Copy** only writes to the clipboard. Reader leaves images, HTML and links it cannot map reliably in their original form. It fetches no remote content.
- **Lists and tasks.** Reader and Chat keep up to three leading spaces on bulleted and numbered items, including `- [x]` and `1. [ ]` tasks. Checkboxes show the state reported by the message. Each line stands alone, so a four-space indent stays literal. Outside message cards, the built-in screen plugin treats a leading `+ ` or `- ` as a diff marker first.
- **Code blocks** start with three backticks and an optional short language name. End the block with three backticks on a line of their own. Reader and Chat highlight Rust, Python, JavaScript, JSON, `diff` and `patch`. They keep the text and skip highlighting for other languages and for blocks over 32 KiB, counting UTF-8 bytes plus one newline byte per line.
- **Fenced patches.** In `diff` and `patch` blocks, red and green backgrounds distinguish removals and additions even in short snippets. A complete unified hunk also highlights the changed text within a single-line replacement. Reader shows old and new file coordinates only when the hunk counts match. Otherwise the numbers refer to the snippet.
- **Unified diffs** use the `@@` header to verify the old and new line counts. The left column shows old line numbers and the right column shows new ones. For a single-line replacement, Reader compares grapheme clusters and highlights the difference between the shared prefix and suffix. For multiline changes, it highlights whole lines. In a complete hunk with both changes and context, click **Changes only** to hide unchanged lines and **Show context** to restore them. If only part of a hunk is on screen, Reader omits line numbers and filtering.
- **Copying and quoting.** Drag to select text, then press Ctrl+C or click **Quote selection** to take just the visible text, excluding line numbers, controls and hidden lines. A card's **Copy** and **Quote** buttons always use the full body, including filtered context. **Quote** adds a quote prefix to each line and inserts the result into the local draft. Collapsing the card, switching views or changing the body clears the selection.
- **Message cards.** On a formatted event message, click **Source** to see the original paragraphs and **Preview** to return to the formatted view. Copying the whole card preserves Markdown and code fences. When new content arrives, cards that changed expand and return to preview mode. An unclosed code fence cannot extend into the next message.

Screen mode reads only the logical lines currently in view. The built-in plugin puts the language from the opening fence in the title. Copying a code block takes only the text inside the fences. Reader cannot reliably reconstruct trailing whitespace, line endings or hidden content. Press F6 at any time to return to the original screen. Use that screen to verify commands, permissions and anything you plan to send.

**Custom layout.** Make sure the server is running and run this command from the repository root.

```sh
./gladterm open --plugin "$PWD/plugins/commands.lua" -- env 'PS1=$ ' bash --noprofile --norc -i
```

In the new window, run `cat /etc/os-release`, then `printf 'https://example.org/  Docs\n'` and press F6. Click [Quote](images/native-layout.png), widen the window to see the [composer on the right](images/native-split.png), then press Alt+2 to join the quoted lines into one. The host still manages the draft and input method. After clicking **Review paste**, review the text on the original screen and confirm again. GladTerm pastes the text without pressing Enter.

The [sample script](../plugins/commands.lua) guesses command boundaries from `$ ` at the start of a line. It treats `cat` output as code and `git diff` output as a diff. A different prompt or the same prefix in command output can cause grouping errors. This heuristic cannot tell whether the program is asking for permission, what input state it is in or whether a command succeeded.

Lua plugins and standalone programs can include `sections` and `composer` in a screen reply. This Lua reply groups the first two paragraphs into a code block and leaves the third separate.

```lua
return {
    readonly = false,
    blocks = {
        {text = "local value = 2", style = "code"},
        {text = "print(value)", style = "code"},
        {text = "2", style = "body"}
    },
    sections = {{id = "sample", title = "Lua", kind = "code", start = 0, count = 2}},
    composer = {
        label = "Notes", placeholder = "Ask a question or quote output",
        rows = 5, monospace = true, side = true
    }
}
```

- Third-party plugins can opt into Markdown per paragraph, as in ``{text = "Check **settings** and `main`", style = "markdown"}``. Ordinary `body` text stays literal. Each paragraph in a card still corresponds to one logical line. If an inline action spans hidden markup or its boundary falls inside a grapheme cluster after formatting, Reader shows the entire line in its original form.
- A code section can use `title = "rust"` or a title with a file extension, such as `cat main.rs`. Reader recognizes full language names and `rs py js jsx mjs`. It checks only the title and never opens the file.
- `start` is a zero-based paragraph index and `count` is a positive integer. Sections must appear in order, stay within bounds and never overlap. Valid `kind` values are `card`, `code`, `diff` and [`activity`](#task-cards). Use the paragraph styles `added` and `removed` for diff colors.
- Each `id` must be unique on the screen and contain 1 to 32 ASCII letters, digits, hyphens or underscores. Reader preserves collapse, source and filter settings for the same ID only while the title, kind, actions, body, links and styles all match. Reloading or leaving Reader resets these settings.
- Titles and placeholders can each contain up to 120 code points. The composer label can contain up to 32. All three must be nonempty and fit on a single line. Set `rows` to 1 through 8. The window limits the actual height. Both `monospace` and `side` default to off. With `side` enabled and a window at least 1040 logical pixels wide, the composer moves to the right and fills the available height. Read-only mode hides the editor and quote actions. Copying still works.
- In Rust, use `Reply::Screen(Screen { blocks, ..Screen::default() })` and optionally set `sections`, `composer`, `actions` and `readonly`. Callers using the old struct variant must switch to this syntax and recompile. Existing JSON screen replies can omit the new fields.

## Task cards

Use an `activity` section for build progress, deployment steps or tool calls. The host displays status labels, progress bars and summary counts, and lets users collapse, copy and quote cards. A Lua screen plugin's `handle` function can return this table.

```lua
return {
    readonly = true,
    blocks = {{style = "markdown", text = "**8** tasks complete, **2** remaining."}},
    sections = {{
        id = "build", kind = "activity", title = "Build",
        state = "running", progress = 80, start = 0, count = 1
    }}
}
```

[![GPUI shows four local sample tasks read by tasks.lua, including a failure and a progress update.](images/native-activities.png)](images/native-activities.png)

- `state` is required. Choose from `pending`, `started`, `running`, `finished`, `failed`, `attention` and `unknown`. Use `started` when you have only a start event and `running` when the source explicitly reports work in progress. Use `finished` when the task ends and mark failures separately as `failed`.
- `progress` is optional. When known, supply an integer from 0 to 100. Reaching 100 leaves the state unchanged. Progress stays visible on collapsed cards. Progress updates alone preserve selections and collapsed cards. A change to the body or state expands the card. Give each concurrent task its own stable `id`.
- A summary bar appears when there are at least two task cards. **Collapse finished** affects only `finished` cards and **Expand finished** expands all of them. Only `failed` and `attention` count as needing review. Collapsing cards leaves the draft, PTY and plugin state unchanged.
- The [Rust API](../native-ui/plugin-api/src/lib.rs) uses `SectionKind::Activity { state: ActivityState::Running, progress: Some(80) }`. In JSON, `kind`, `state` and `progress` sit alongside `start`. **Copy** and **Quote** use the body from `blocks`. In the event view, [Follow up…](#custom-follow-up-questions) also quotes the title. Include the state and progress in the body if you want to quote them.
- The [Bash example](../plugins/status.adapter.lua) uses actual exit codes. [tasks.lua](../plugins/tasks.lua) keys tasks by name, so tasks with the same name share a card. To distinguish calls with identical names, use a stable identifier from the event source. [Tool call cards](agents.md#tool-call-cards) use the same API.

## Add actions next to text

Run this command from the repository root. If the server is down, first run `./gladterm serve` in another window.

```sh
./gladterm open --ui gpui --plugin "$PWD/plugins/inline.lua" -- sh -c 'printf "%s\n" "# Release checklist" "**Build**  Track #42 before merging the fix for #107 today." && exec bash --noprofile --norc -i'
```

Press F6, click **Ask…** after **#107**, choose a question and add a note. Click **Add to draft**. The question refers only to #107 and preserves your previous draft. Drag to select the whole line and press Ctrl+C. The clipboard contains only the visible body text. Narrow the window to see the buttons wrap with the paragraph. [Window screenshot](images/native-inline.png) · [Full script](../plugins/inline.lua)

Add a `links` list to a paragraph in `blocks`. Here `start = 3` skips two Chinese characters and a space, and `stop = 6` points just past the end of the match.

```lua
{text = "工单 #42", style = "body", links = {
    {start = 3, stop = 6, copy = true, id = "ask", label = "Ask"}
}}
```

Handle the click in `handle(event)`. This example has no fields, so clicking generates draft text immediately. For a form, add [the same `fields` used for card actions](#add-a-form-to-a-card-action) to the same object. The host adds an ellipsis to the form button and sends the request only when the user submits it.

```lua
if event.kind == "draft" and event.action == "ask" then
    return {text = "What is the next step for " .. event.text .. "?"}
end
```

- In this draft request, `text` contains only the match and `fields` contains the form values. The plugin still sees the entire screen text it receives when processing a screen request. The draft request excludes the existing draft. The host appends the reply to the local editor. Sending takes a separate action.
- Each range can declare one action. Set `copy = true` to also show the host's **Copy** button. A plain `{3, 6}` range shows only **Copy**. The action name cannot be Copy. Other naming rules match [draft actions](#add-draft-actions). Different ranges can share an action ID. If a JSON rule applied later tries to add **Copy** to an occupied range, the host skips the conflicting button.
- Custom actions work only with editable screen plugins. Watchers, history and event views retain only declared **Copy** buttons. If Markdown formatting cannot preserve the entire match, Reader shows the original line. Selections and quotes exclude button labels.
- Identical text can occur more than once. An inline form is tied to the terminal frame in which you opened it. Even an update to another line prevents submission. Copy your notes, cancel and reopen the form. To fill out a form across frames, use a card with a stable ID. If the screen, draft or fields change while a reply is pending, the host discards the reply.
- The [Rust example](../native-ui/examples/rust_lens.rs) adds **Cite** beside HTTPS links. Click it to add `<URL>` to the draft. Rust plugins now use `Vec<Link>` for `Block.links`, `Link::Copy(start, stop)` for copy ranges and `Link::Action` for custom actions. Lua and JSON still use two-element arrays for copy-only ranges.

## Arrange information fields and buttons

In the [Git review example](#add-a-form-to-a-card-action), each hunk title has a summary underneath showing the old and new line ranges and the net change in line count. If Git supplies context such as a function name after `@@`, it gets its own row. Click a field to copy its value. **Test plan** appends a question about testing immediately. **Review…** and **Explain…** open the review and explanation forms.

[![A three-column summary, a full-width function name and three actions above a real Git diff.](images/native-card-layout.png)](images/native-card-layout.png)

Here is one entry in `sections`. The fields in `facts` appear in declaration order, share the row equally and wrap when space runs out. A field with `wide = true` takes a full row. Fields collapse with the title. They affect only the Reader layout. **Copy**, **Quote** and form submissions still use the original card body. Put any text the plugin needs to process in the body.

```lua
{
    id = "build", kind = "card", title = "Build", start = 0, count = 2,
    facts = {
        {label = "Target", value = "Linux"},
        {label = "Duration", value = "12 s"},
        {label = "Output", value = "target/release/example", wide = true}
    },
    actions = {
        {id = "diagnose", label = "Diagnose"},
        {id = "summarize", label = "Summarize"}
    }
}
```

Each section can have up to 6 fields with unique labels of up to 24 code points. Values must be nonempty, single-line strings of up to 160 code points. Each card can have up to 3 actions. One action appears in the title bar. Multiple actions form a separate group above the body. You can collapse a card, switch views or reload without saving the fields. The next projection supplies their current values. Read-only windows support copying field values. Event plugins can declare fields. The client provides [local follow-up actions](#custom-follow-up-questions).

Rust uses `Section.facts: Vec<Fact>` and `Section.actions: Vec<SectionAction>`. For consecutive lines with links, [Rust Lens](../native-ui/examples/rust_lens.rs) displays the number of lines and distinct URLs. When a URL repeats, click **Unique URLs** to append each address once in order of first appearance. The example recognizes only the first HTTPS URL on each line.

**Update your plugin.** Replace `action = {id = "ask", label = "Ask"}` in a card with `actions = {{id = "ask", label = "Ask"}}`. In Rust, use `actions: vec![action]`, set `facts: vec![]` if there is no summary and recompile. For installed plugins, update the installed copy and press F5 to reload. Clicking still passes a single action ID in `event.action`.

## Add an action to a card

Click [Explain code or Review diff in commands.lua](images/native-split.png) to turn the code or diff into a question you can edit. This example only prepares text and never starts a model. The standalone Rust example groups two or more consecutive paragraphs with HTTPS links into one card. Click **Extract URLs** to append the first URL from each line to the draft.

Screen plugins declare actions in each section's `actions` list. Without a form, clicking the button calls the plugin's text transformation function directly. The request's `event.text` contains only the card body, with newlines between paragraphs. The button works even with an empty draft. The request excludes the user's existing draft. Put the first snippet in your Lua section list and the second at the start of `handle`.

```lua
-- One entry in sections
{ id = "source", kind = "code", title = "Lua", start = 0, count = 2,
  actions = {{ id = "explain_code", label = "Prepare question" }} }
```

```lua
if event.kind == "draft" and event.action == "explain_code" then
    return {text = "Please explain this code.\n" .. event.text}
end
```

- Card actions follow the same ID and label rules as the draft actions below. Card action labels must avoid host button names. All cards reserve **Copy** and **Quote**. Regular and task cards also reserve **Source** and **Preview**, and diff cards reserve **Changes only** and **Show context**. These checks ignore ASCII case. You can reuse an action across cards. The button's location determines the input source. Use distinct IDs for different behavior.
- When you click a card action, the host appends nonempty reply text to the draft, starting a new line if needed. You can keep typing while the plugin works. The host discards late results if the terminal frame or draft text has changed, input method composition is active or a view switch is in progress.
- A collapsed card shows only its title. In read-only mode, you can expand cards and copy text. Quote and plugin actions stay hidden. Plugins cannot send keystrokes through this API. Standalone executables still have the local user's permissions.

## Add a form to a card action

First [build and run the local server](../native-ui/README.md#build-and-run). Open another Bash shell at the repository root and use [review.lua](../plugins/review.lua) directly from the repository. This leaves installed plugins untouched.

```bash
./gladterm open --plugin "$PWD/plugins/review.lua" -- bash --noprofile --norc -i
```

Run this example in the new window. Git reports a difference between the two text snippets and exits with status 1. You can also run `git --no-pager diff` in your own project.

```bash
git --no-pager diff --no-index <(printf 'start\n2\nend\n') <(printf 'start\n5\nend\n')
```

1. Press **F6** and write a sentence of background in the draft. Click **Review…** below the line number summary.
2. Select **Performance**, click the toggle beside **Suggest tests** and add a note. Enter only inserts a newline. At a window width of 1040 logical pixels, the form moves to the right.
3. Click **Add to draft**. The question and full hunk appear after your original draft, including any context hidden by **Changes only**. This action never calls a model, pastes text or sends Enter. The example groups visible lines by `@@ -` markers and line prefixes. It cannot reconstruct a complete patch.
4. To discard the form and return to your draft, click **×** in the upper right, click **Cancel** or press **Esc**. Reloading with F5, switching tabs, closing the window or leaving Reader clears temporary fields. Copy any notes you want to keep first. The existing local draft is stored separately.

[![Chinese and English review notes below a real Git diff.](images/native-form.png)](images/native-form.png)

**What the plugin sees.** The client handles opening the form, changing options and editing text. The screen plugin still receives visible terminal output. Only when you click **Add to draft** does the request include the field values and the full body of the corresponding card. The existing draft stays out of the form request. Standalone executables still have the current user's permissions, so run only trusted plugins. Screen plugin forms are unavailable in read-only windows and when the terminal state prevents editing. Event cards use [local follow-ups](#custom-follow-up-questions). The event plugin never receives the field values.

**When content changes.** Moving the same card within the viewport preserves your notes. If the card disappears or its body, title, summary or action list changes before submission, the window prompts you to copy your notes and reopen the form. Canceling after submission cannot retract data already sent to the plugin. The host discards a pending reply if you cancel or if the terminal frame, main draft or form values change before it arrives.

### Declare fields

Add `fields` to a button in the section's `actions` list. The array sets the display order. Each form allows up to six fields. Field IDs follow the section ID rules and labels can contain up to 24 code points. Both IDs and labels must be unique within the form.

```lua
actions = {{
    id = "hunk", label = "Review",
    fields = {
        {id = "focus", label = "Review focus", kind = "choice",
         options = {"Correctness", "Performance", "Readability"}},
        {id = "tests", label = "Suggest tests", kind = "toggle", checked = true},
        {id = "notes", label = "Additional context", kind = "text",
         placeholder = "Optional constraints or questions"},
    }
}}
```

| kind | Defaults and limits | Submitted value |
|---|---|---|
| `choice` | 2 to 6 distinct options of up to 24 code points each. The first is selected by default. | Selected string |
| `toggle` | `checked` is optional and defaults to off. | Boolean |
| `text` | Starts empty. The optional single-line `placeholder` can contain up to 100 code points. | Multiline text. All text boxes together allow up to 8 KiB. NUL is forbidden. |

In `handle(event)`, identify the form with `event.action == "hunk"` and read `event.fields.focus`, `event.fields.tests` and `event.fields.notes`. Return `{text = ...}`. Card actions without fields still return the transformed body directly. Closing the form releases its fields and controls.

The [Rust plugin](../native-ui/examples/rust_lens.rs) declares forms with `SectionAction { button, fields }`, `Field` and `Control`. Match `Request::Draft { text, action, fields }` and read the results with `FieldValue::Text` and `FieldValue::Checked`.

```bash
./native-ui/build.sh --example rust_lens
./gladterm open --plugin "$PWD/native-ui/target/release/examples/rust_lens" -- \
  sh -c 'echo https://example.org/terminal; exec bash --noprofile --norc -i'
```

Press F6 and click **Format link…**. Choose **Markdown** or **Plain text** and enter a link name. The command above prints the URL before starting interactive Bash so the plugin won't also pick up the command itself as a line with a link. Consecutive lines with links still use **Extract URLs**.

## Add draft actions

On the controlling machine, run `./gladterm plugin install plugins/review.lua`. In a Bash tab, press Ctrl+Shift+X, select **review.lua** and click **Apply**. Type some text in the draft and click the [Draft actions buttons](images/native-actions.png) or use Alt+1 for the review template, Alt+2 for the explanation template and Alt+3 to remove the template prefix. These actions edit the local draft. GladTerm attempts to paste only after you click **Review paste**, check the original screen and confirm **Paste once**.

You can edit the `templates` table and `actions` list in the [Lua example](../plugins/review.lua). Edit the installed copy and press F5 to reload. To add a button, declare `actions = {{id = "review", label = "Review"}}` in the screen reply, then handle `event.action == "review"` in the draft branch of `handle(event)`. **Transform** still uses `event.action == nil` when no action is specified. JSON rules only decorate the document and cannot register draft actions.

- Each projection allows up to 3 actions. IDs contain 1 to 32 ASCII letters, digits, hyphens or underscores. Button labels contain 1 to 18 characters drawn from letters, digits, Chinese characters, hyphens, underscores and interior spaces. IDs and labels must each be unique.
- Only an editable Reader shows these actions and handles their shortcuts. The buttons are unavailable to watchers, when scrolling through history, after the program exits or when the plugin requests read-only mode. Back in the original grid, the program still receives Alt+number shortcuts.
- Clicking requires a nonempty draft and an up-to-date screen projection. The plugin receives the draft text as it stands at that moment. If the draft text has changed or input method composition is active when the reply arrives, the user's input takes precedence. The buttons have no API to send keystrokes to the terminal or approve actions. Standalone executables still have the local user's permissions.

## Read your own event file with Lua

Run `./gladterm serve` locally first. This example starts Bash, displays a task card and updates that same card. Run all commands from the repository root. In the new window, click **Draft**, then **Quote**. Run the command that appends to the log. The card changes to “Tests passed” while the draft keeps the original `> Compiling` quote. Enter a follow-up question, click **Copy draft** and press F6 to return to Bash. Type `exit` to end the test shell and close the window, then clean up the test session and temporary files.

```bash
d=$(mktemp -d)
printf '%s\n' '{"task":"Build","status":"running","progress":60,"detail":"Compiling"}' > "$d/build.jsonl"
sid=$(./gladterm open --detach -- bash --noprofile --norc -i)
./gladterm attach "$sid" --rich --events "$d/build.jsonl" --plugin "$PWD/plugins/tasks.lua" &
viewer=$!
# Once the card appears, run the next line in the terminal that launched the viewer.
printf '%s\n' '{"task":"Build","status":"done","detail":"Tests passed"}' >> "$d/build.jsonl"
# Run these commands after finishing the test and closing the window.
wait "$viewer"
./gladterm close "${sid:?}"
rm -r "${d:?}"
```

You can also update the same task repeatedly before closing the window. In a test with `open --rich` and an initially empty file, appending 1,000 records left a single card. Clicking **Copy** returned `step 999`. After F6 returned to Bash, calculating 7 × 9 gave 63. This test checks only that the final update is visible. Intermediate updates can share a frame.

```bash
for i in {0..999}; do
  printf '{"task":"Build","status":"running","detail":"step %d"}\n' "$i"
done >> "$d/build.jsonl"
```

The [sample script](../plugins/tasks.lua) keeps tasks in order of first appearance and retains the latest content for each. Adapt the fields and grouping to your needs. Events come from the file, so original screen updates do not trigger the script again. The client explicitly selects the file and script. The default built-in implementation understands only the [three listed source types](agents.md). If you switch to a regular plugin in the plugin panel, it receives only projections of the original screen and explicit user actions. Select **Session events** again to resume reading the file.

- On local Linux systems, the client uses inotify. The file must already exist and the final path component cannot be a symbolic link. Write one UTF-8 JSON object per line. The client delivers each record after its terminating newline. Files supplied with `--events` are append-only with a total limit of 1 MiB. Built-in launchers manage [their own journals](agents.md#long-conversations-and-search). File replacement, detectable truncation, invalid data or exceeding the limit pauses input and releases the watch. Some in-place edits to the same file between reads can go undetected.
- Opening the file creates a fresh plugin instance. The first request sets `initial=true` and can contain zero records. Subsequent requests batch newly appended lines by read, so a single call can deliver several lines. F5, switching back to the tab and reopening all reread the history. Rebuild the view from the records and avoid using them to trigger external actions. After you switch to the grid, the event producer manages writing and cleanup.
- Event plugins receive only `events`. The host ignores draft and card actions in event replies. Regular event plugins use the default composer. A [launch adapter](#input-templates-and-review-on-the-original-screen) can set the initial layout and local templates. The event plugin API cannot read drafts or write to the PTY. After switching to a regular plugin, explicitly clicking an action such as **Transform** hands that plugin the current tab's draft. The script receives **every field** in the event file. Use only trusted code. These API limits leave a standalone program's operating system permissions intact. Long logs are also subject to the document, Lua memory and process message limits below.

## Write a standalone plugin in Rust

The [sample program](../native-ui/examples/rust_lens.rs) uses the same [gladterm-plugin API](../native-ui/plugin-api/src/lib.rs) as the built-in Lens. The local crate has only two direct dependencies, `serde` and `serde_json`. To build a separate Rust binary, add this dependency to its `Cargo.toml`, substitute the path on your machine and copy the example to `src/main.rs`. Use `serve(handle)` to process events. Your handler returns `Result<Reply, String>` and the host validates the reply. The API is still in development and is unavailable on crates.io.

```toml
[dependencies]
gladterm-plugin = { path = "/path/to/gladterm/native-ui/plugin-api" }
```

To use the example in the repository, start the server and run these commands on the controlling machine.

```sh
./native-ui/build.sh --example rust_lens
./gladterm open --plugin "$PWD/native-ui/target/release/examples/rust_lens" -- bash --noprofile --norc -i
```

As before, run `cat tests/guide.txt` and press F6 to open Reader. After editing the Rust code, recompile before pressing F5. Point the path at the executable. The `.lua` and `.py` suffixes are reserved for scripts. The host neither compiles `.rs` source files nor loads third-party dynamic libraries.

The process reads one UTF-8 JSON request per line from standard input. It writes one JSON reply per line to standard output in request order and flushes after each reply. The table below shows request bodies. Wrap each reply in a two-element array. Successful replies look like `[null,{"blocks":[{"text":"Hello","style":"title"}],"readonly":false}]` or `[null,{"text":"HELLO"}]`. For errors, use `["Explain how to fix the problem",null]`. Keep standard output exclusively for the protocol. The host discards standard error.

Each message in either direction can contain up to 1 MiB including the newline. Only one request can be in flight. The first exchange has a timeout of 1 second and subsequent exchanges have 350 ms. Timing excludes process creation and reading rules. The host ends the instance when you reload, close the window or switch tabs. Returning to Reader starts it again. Store anything that must survive a tab switch outside the plugin's memory.

**Run only programs you trust.** The host uses a separate process group to clean up the plugin. A separate process isolates ordinary crashes, but the plugin still inherits the permissions and environment of the user on the controlling machine. It can read files, access the network and spawn processes on its own. Trusted application adapters can use the application's official event sources to generate paragraphs and set read-only status. The host supplies an editor and paragraph components. There is currently no API for registering arbitrary controls, synchronizing internal application input state or approving actions on the user's behalf.

## Events and replies

The table shows data structures in JSON. Lua passes tables with one-based lists. Inline ranges start at zero. The built-in Rust plugin passes requests between threads over channels and reuses strings directly. Lua creates its VM and converts data only on its own worker thread. Neither implementation requires an interpreter subprocess or encodes JSON on every request.

| Input event | Expected reply |
|---|---|
| `{"kind":"events","initial":true,"records":[{"task":"Build","detail":"Running"}]}` | `{"blocks":[…],"readonly":true}`. Rust uses `Request::Events`. The reply can include `sections`. This event replaces `screen` and `draft` only when an event file is explicitly bound. |
| `{"kind":"screen","lines":["…"]}` | `{"blocks":[…],"readonly":false,"actions":[{"id":"upper","label":"Uppercase"}]}`. The `actions`, `sections` and `composer` fields are optional. The host also checks access rights, scrollback offset, program exit status and bracketed paste mode. |
| `{"kind":"draft","text":"…"}` | `{"text":"…"}`. Sent when the user clicks **Transform**. |
| `{"kind":"draft","text":"…","action":"upper"}` | `{"text":"…"}`. Sent when the user triggers a named action. The Rust example uses Alt+1 for uppercase and Alt+2 for lowercase. |
| `{"kind":"draft","action":"hunk","text":"…","fields":{"focus":"Performance","tests":false,"notes":"Check latency"}}` | `{"text":"…"}`. When the user clicks **Add to draft**, the plugin receives the card body and field values. |

Screen input contains visible text after VT parsing, with soft-wrapped lines joined. It may start in scrollback or partway through a logical line. Refreshes can be combined. Screen input carries no guarantee of character-by-character delivery and grants no authority to run external tools. Initial loading and scrolling through history can deliver the same text. Keep screen matching free of side effects.

Available paragraph styles are `body markdown title label code accent added removed`. Optional `links` [add Copy or custom actions](#add-actions-next-to-text) without navigating. Each range uses Unicode code point offsets with an inclusive start and exclusive end. Both boundaries must fall between complete grapheme clusters. Ranges must be in ascending order with no overlap. They refer to the raw paragraph returned by the plugin. When formatting Markdown, the host maps these offsets to visible text. They cannot be mapped back to PTY coordinates. Avoid using UTF-8 bytes, UTF-16 code units or terminal columns for these offsets. The default plugin handles URL detection. It may copy only up to the edge of the viewport and ignores hidden OSC 8 destinations.

Each reply allows up to 200 paragraphs, 65,536 code points (including information field labels and values), 64 inline ranges and 3 draft actions. Each section can also declare 3 card actions. The [GPUI worker](../native-ui/src/worker.rs) validates the result before applying rules. Treat remote terminal text as external input too. Never grant permissions, send commands or run external code automatically based on a text match. For separate tool call and editor state, see the [verified scope of application adapters](agents.md).

## Lua runtime limits

The [script host](../native-ui/src/lua.rs) uses mlua 0.12.3 and Lua 5.4. The environment exposes only `assert`, `error`, `ipairs`, `next`, `pairs`, `select`, `tonumber`, `tostring`, `type`, `math`, `utf8` and limited versions of `string` and `table`. `string.find` always searches literally and returns byte positions. Convert them to code point indices before using them for **Copy**. The environment excludes `string.match`, `gmatch`, `gsub`, `dump`, `table.move`, file access, system calls, module loading, coroutines, settable metatables, `pcall` and `xpcall`. F5 recreates any state the script keeps across frames. This environment applies only to Reader plugins. Server startup scripts have their own scope.

Script source files can be up to 256 KiB and the Lua VM heap can use up to 8 MiB. Initialization and each call have separate budgets of about 2 million VM instructions and 100 ms each. Every 1,000 instructions the host checks the budgets and looks for a request to stop the plugin. A script error or an exhausted budget ends that plugin instance. Destroying the Lua state frees the memory it holds, though the allocator may retain unused pages. **Run only trusted local scripts.** The instruction hook cannot immediately interrupt a file read, compilation or a C function. The Lua heap limit excludes the host's own Rust objects and runtime libraries. The operating system cannot isolate crashes in plugins that run inside the host process.

## Comparing built-in Rust, Lua, standalone Rust, and Python on the same workload

The [benchmark](../native-ui/examples/rule_cost.rs) sends the same 40 lines of text to the actual GPUI Worker. Each line contains 100 code points, including Chinese text. Every eighth line contains an HTTPS URL. For each of the four implementations, the benchmark checks the text and positions of all 5 links, compares the full result at each rule count, and runs one `/upper` draft transformation. The outputs need to match only on this input. The Lua and standalone Rust examples recognize fewer patterns than the full Lens implementation.

Run these commands from the repository root. Adjust the CPU affinity to suit the logical CPUs available on your machine.

```sh
./native-ui/build.sh --example rule_cost --example rust_lens
ext="$PWD/native-ui/target/release/examples/rust_lens"
for p in builtin plugins/lens.lua "$ext" plugins/lens.py plugins/lens.py "$ext" plugins/lens.lua builtin
do
    taskset -c 12,13 native-ui/target/release/examples/rule_cost "$p" urls
done
```

Each row represents a separate benchmark process, in execution order. First-frame timing starts when the Worker starts. Warm request times include copying input, queuing across threads, projecting the document, validating the response, and evaluating rules. For standalone Rust and Python, timings also include JSON encoding, JSON decoding, and interprocess communication.

For each rule count, the benchmark runs 40 warmup requests, sorts the times of 300 subsequent requests, and uses the 151st and 286th values to estimate p50 and p95. The proportional set size (PSS) column shows the increase in host PSS since startup and the plugin child process's total PSS, both measured after the first batch. Zero-rule timings come from that first batch. Of the 64 rules, 40 match and each adds one Copy button.

| Implementation | First frame (ms) | 0 rules, warm p50 / p95 (µs) | 64 rules, warm p50 / p95 (µs) | PSS, host increase / child total (KiB) |
|---|---:|---:|---:|---:|
| Built-in Rust | 0.167 | 21.3 / 24.5 | 208.4 / 219.3 | 301 / 0 |
| Lua | 0.440 | 86.7 / 103.7 | 278.8 / 321.6 | 624 / 0 |
| Standalone Rust | 1.011 | 109.5 / 120.9 | 303.9 / 322.1 | 197 / 705 |
| Python | 29.579 | 161.6 / 190.7 | 471.6 / 492.6 | 224 / 9,821 |
| Python | 42.850 | 232.4 / 251.3 | 605.6 / 627.8 | 200 / 9,828 |
| Standalone Rust | 1.586 | 190.3 / 202.5 | 557.4 / 573.2 | 221 / 685 |
| Lua | 0.627 | 153.0 / 174.8 | 554.6 / 617.9 | 637 / 0 |
| Built-in Rust | 0.212 | 35.8 / 43.1 | 409.4 / 469.0 | 149 / 0 |

**Limitations.** The release build ran on Ubuntu x86-64 on an i7-12700H. CPU frequency varied, and other work was running on the host. Evaluating 64 rules alone took 186.8 to 345.7 µs at p50. Scheduling, clock speeds, and shared memory pages all affect the results. The benchmark excludes the PTY, GUI, layout, and GPU, so it cannot predict end-to-end typing latency. Memory usage may also vary with each additional tab. An earlier experiment used a regular expression to match URLs. Rust took 0.686–1.505 ms for the first frame and added 944–981 KiB of PSS. Both figures fell after switching to a direct scan, though other factors may explain some of the timing difference.

**Choosing an implementation.** Rust handles the default projection. Start with Lua for general user scripts or JSON rules for simple color changes and extra buttons. With zero rules, embedded Lua was faster than standalone Rust in both runs on this workload. Process boundaries, data conversion, and implementation differences all contributed. At 64 rules, matching accounted for a substantial share of the time, and the two implementations had similar medians in the second run.

Choose standalone Rust when you need file access, native libraries, or process isolation. For complex analysis, measure with real data first to see whether the computation time saved covers the cost of communication. Avoid separate cross-process requests for each line, character, or background PTY. Python adapters remain available for experiments and for users who explicitly select them.

### Measurements after adding draft actions

The table above gives the baseline before action buttons were added. The current Rust example also returns draft, card, and inline actions. The benchmark compares only paragraphs, Copy ranges, and the result of the standard Transform action. Since process creation moved to the worker thread, the benchmark reads the `children` file of every thread to find child processes. In one sequential run of the `urls` command above on CPUs 12 and 13, the updated standalone Rust example added 378 KiB to host PSS, and the plugin child process used 573 KiB of PSS.

To separate host overhead from changes in the plugin, we also compared release builds of `rule_cost` from before and after the action API was added. We used the same plugin without any declared actions and ran the builds in the order old, new, new, old. With `taskset -c 4,6`, we recorded the warm p50 for the zero-rule batches at the start and end of each process. Each cell gives the minimum and maximum of four p50 values in µs.

| Same workload | Original host | Host with the action API |
|---|---:|---:|
| Built-in Rust | 55.5–104.7 | 58.4–101.1 |
| Lua | 361.0–505.0 | 339.7–460.3 |
| Standalone Rust, no declared actions | 286.0–355.1 | 338.1–438.5 |

The standalone process ran more slowly with the new host. This warrants a follow-up at a fixed clock speed under a steadier load. Timings varied considerably even within the same version, so these results cannot attribute the difference to the new API. This benchmark excludes GUI, PTY, and keyboard events. A separate [test in a live tab](../native-ui/tests/plugins.py) checks that disabling the plugin stops the worker thread and process and immediately restores the existing F6 binding in Bash.

### Cost of grouping paragraphs into cards with actions

The initial comparison used four separate processes on the same 40 lines and 5 links, in the order plain, grouped, grouped, plain. Across the first and last zero-rule batches, p50 ranged from 445 to 990 µs for plain Lua projections and from 645 to 1041 µs for 10 cards with actions. CPU frequency varied enough to obscure the difference. To reduce the time between comparisons, we then alternated variants on consecutive requests in the same Lua instance.

```sh
./native-ui/build.sh --example rule_cost
taskset -c 4,6 native-ui/target/release/examples/rule_cost --cards urls
```

[rule_cost](../native-ui/examples/rule_cost.rs) reuses `lens.lua` and runs A, B, C, C, B, A in the same Lua instance. Each request checks the body text, links, and counts of cards, fields, and buttons. After 25 warmup rounds, it records 500 rounds for a total of 1,000 samples per variant. Within each round it averages the two times for each variant. The last column shows the median of the 500 paired differences between adjacent variants.

| Same 40 lines and 5 links | p50 (µs) | p95 (µs) | Median paired increase over previous row (µs) |
|---|---:|---:|---:|
| A. Plain paragraphs | 106.5 | 167.4 | — |
| B. One card per 4 paragraphs, 1 action per card | 130.2 | 218.3 | +28.8 |
| C. Each card has 3 information fields and 3 actions, one with a text box | 215.1 | 369.5 | +80.8 |

These results come from a Linux release build pinned to CPUs 4 and 6 with variable clock speeds. An earlier version with a four-step alternating sequence measured a plain p50 of 678 µs, a grouped p50 of 890 µs, and a median paired increase of 166 µs. The baselines differed substantially, so compare variants only within the same run.

Timing starts with copying the input and includes queuing, constructing the result in Lua, conversion, and validation. It ends when the main thread receives the projection. The benchmark involved no button clicks and excluded the PTY, GPUI layout, glyph shaping, rendering, and typing latency. These figures apply only to this workload. They cannot predict costs for high frame rates or multiple windows.

### Reader layout costs

Built-in Lens and plugins that explicitly select Markdown share the [same layout code](../native-ui/src/worker/rich/mod.rs). The worker thread first validates the plugin's paragraphs and actions, then applies rules and generates display text, highlight ranges, and line numbers. GPUI uses the same display text for drawing and selection hit testing. Raw mode skips this step. The host retains the complete body of each block. Line numbers and buttons affect only the view layout.

```sh
./native-ui/build.sh --bins --example rule_cost
native-ui/target/release/examples/rule_cost --rich
native-ui/target/release/examples/rule_cost builtin
```

In one release run on an i7-12700H under Linux x86-64, `--rich` reused the same built-in Worker for the cases below, in order. Each case had 25 warmup requests followed by 500 samples. The first timing column lists the first request separately, including any initialization triggered for the first time in that case. Timings run from copying the input to receiving the result. They include thread scheduling, validation, parsing, and display data generation, and exclude the PTY, GPUI glyph shaping, drawing, and typing latency.

| 40 lines of input | First request (µs) | Warm p50 / p95 (µs) |
|---|---:|---:|
| 38 lines of functions and two fence lines, tagged `text` | 115 | 15.6 / 20.2 |
| 40 paragraphs with Chinese text, bold, inline code, and italics | 116 | 76.6 / 128.0 |
| Same functions, tagged `rust`, contents unchanged | 27,540 | 20.3 / 26.2 |
| Same Rust functions, one identifier changed per frame | 659 | 544.4 / 794.0 |

The client compiles syntax queries on demand and shares them within the process. Each Reader caches only the previous frame's code block contents and highlight ranges. It compares blocks in order, checking both the language and the full source. A change to any line triggers a fresh parse of the whole block to catch multiline comments. The Reader frees cache entries when blocks disappear and releases the worker thread's parser when the Reader closes. The 32 KiB limit caps input size per block but leaves worst-case processing time open. Continuous edits to large blocks still need testing on real workloads.

CPU frequency and host load varied considerably. In an early experiment without caching, warm p50 was 118.2 µs for `text` and 4,617.2 µs for repeated Rust code. The first Rust request took 204 ms. For the same plain-text `builtin` benchmark with zero rules, warm p50 changed from 134.8–162.0 µs before the change to 23.2–30.1 µs afterward. The differences across runs cannot be attributed to caching alone. The most useful comparison in the table is between repeatedly displaying and continuously editing the same code in one process.

The local `gladterm-ui` release binary grew from 43,317,032 to 46,507,544 bytes, an increase of about 3.04 MiB. File size does not measure resident memory. The new direct dependencies are `pulldown-cmark`, `tree-sitter-highlight`, and four grammar packages. The locked versions all declare the MIT license in their Cargo manifests. The build bundles the grammars with the client, which downloads no code at runtime.

## Python reference implementation

GPUI starts a Python plugin process only when you explicitly select a `.py` file. The GTK reference client continues to use Python. You can use this option to run the original [Python Lens](../plugins/lens.py) and the experimental scripts that read [Codex](../plugins/turns.py) and [Claude](../plugins/claude.py) events. The latter two depend on local event files. Restricted Lua plugins can read only the events supplied by the host.

Save the example below as `headings.py` and run `./gladterm open --plugin "$PWD/headings.py" -- bash --noprofile --norc -i`. In the new window, run `cat tests/guide.txt` and press F6. Click Copy after a heading to copy it. Edit the script to change the style and press F5 to reload. Transform changes only the local draft.

```python
def handle(event):
    if event["kind"] == "draft":
        return {"text": event["text"].strip()}

    blocks = []
    for line in event["lines"]:
        if line.startswith("# ") and line[2:]:
            title = line[2:]
            blocks.append({"text": title, "style": "title", "links": [[0, len(title)]]})
        elif line.strip():
            blocks.append({"text": line, "style": "body"})
    return {"blocks": blocks, "readonly": False}
```

## Python process boundaries in the GTK reference client

On Linux, the [Worker](../ui/worker.py) uses GLib's default main loop for scheduling. Load only Python files you have reviewed. **Plugins inherit your permissions and environment and can access files, the network, and terminal contents.** A separate interpreter, `-I`, process groups, and resource limits only reduce the impact of mistakes and failures. Never let a repository, terminal output, or a remote session choose the path to the code you run.

- `Worker(path, on_error)` starts a child process on the first call to `request(payload, callback)`. The plugin implements `handle(payload: dict) -> dict`. Both sides exchange UTF-8 JSON, so the plugin cannot return GTK widgets directly. Module globals persist until shutdown. Only one request can be pending at a time. The caller coalesces outdated frames, and the response callback can submit the next request directly.
- The child's standard streams connect to the null device, so plugin output stays separate from RPC traffic. The main thread's end of the socket pair is nonblocking. It reads or writes when the socket is ready. Each message can be up to 1 MiB including the newline. The child has a 256 MiB address space limit. Startup, JSON encoding and decoding, and callbacks still take time on the main thread. Message limits constrain transfers but cannot prevent the cost of constructing large objects.
- The first request has a 1-second timeout including startup. Subsequent requests have 350 ms. The first version allowed 350 ms for every request. During a concurrent build, starting Python and importing modules alone took 227–330 ms, causing even normal requests to time out. Both timeouts are for failure recovery. Interactive latency needs separate targets. Main loop scheduling can delay GLib timers.
- Timeouts, exceptions, invalid responses, and crashes close the instance and trigger `on_error(str)`. Disabling or reloading calls `close()` to remove event sources, discard undelivered results, kill the process group, and wait asynchronously for it to exit. Reloading creates a new Worker with fresh state. The Linux parent-death signal handles the case where the GUI exits unexpectedly while the plugin is stuck in `handle`. You still need to trust the plugin with descendants that leave the process group, background tasks it starts, and any changes it makes on disk.
- A production version should separate permissions for reading the screen, accessing the draft, generating input, and accessing files. Untrusted third-party code needs independent capability restrictions. The calling layer must check that the content belongs to the current session. Never resend user input because of a timeout.

## Reproducing the results

`/usr/bin/python3 -m unittest -v tests.test_worker` uses real child processes to test reloading, cancellation, large Unicode frames, endless printing on cold start, timeouts on warm calls, exceptions, and crashes. The microbenchmark below measures the round trip from a request to its GLib callback. The plugin echoes each request unchanged to isolate serialization and scheduling costs. The benchmark excludes the PTY, GUI rendering, and semantic analysis. After the initial request, each batch consists of 500 consecutive requests. It reports the median and the nearest-rank p95.

```bash
/usr/bin/python3 - <<'PY'
from pathlib import Path
from statistics import median
from tempfile import TemporaryDirectory
from time import perf_counter_ns
from ui.worker import Worker, GLib

with TemporaryDirectory() as directory:
    plugin = Path(directory) / "echo.py"
    plugin.write_text("def handle(x): return x")
    loop = GLib.MainLoop()
    errors = []
    worker = Worker(str(plugin), lambda msg: (errors.append(msg), loop.quit()))
    for n in (4096, 65536, 524288):
        samples = []
        data = {"text": "a" * n}
        def submit():
            start = perf_counter_ns()
            def done(value):
                samples.append((perf_counter_ns() - start) / 1e6)
                if len(samples) < 501:
                    submit()
                else:
                    loop.quit()
            worker.request(data, done)
        submit()
        loop.run()
        assert not errors, errors
        print(n, "first", samples[0], "p50", median(samples[1:]), "p95", sorted(samples[1:])[474])
    print(next(row for row in Path(f"/proc/{worker._proc.pid}/smaps_rollup").read_text().splitlines() if row.startswith("Pss:")))
    worker.close()
PY
```

One run used Ubuntu 26.04, an i7-12700H, and Python 3.14.4 during a concurrent build, with no CPU pinning. Startup including the first 4 KiB round trip took 56.96 ms. At the end, the plugin process alone had a PSS of 10,247 KiB. This included memory from the large frames it had just handled. That reading cannot predict idle resident memory.

| One-way ASCII text size | Warm round trip p50 (ms) | Warm round trip p95 (ms) |
| --- | ---: | ---: |
| 4 KiB | 0.334 | 0.638 |
| 64 KiB | 1.959 | 4.857 |
| 512 KiB | 17.893 | 32.592 |

On this workload, the median round trip for a 512 KiB echo already exceeded the 16.7 ms frame interval at 60 Hz. Sending the entire history back and forth every frame would leave the plugin lagging even with no computation. Supply visible text, changed ranges, or snapshot indices as needed. Update asynchronously and keep the main grid and keyboard handling independent of the plugin. Contention among real plugins, the density of structured fields, and GPU presentation costs still need separate measurements.
