# PTY startup and launch adapters

[Extension guide](README.md) · [Reader contract](reader.md) · [Chat adapters](chat.md)

## Global startup

Global startup runs on the **machine hosting the PTY**, once for every new session, including new tabs that create a PTY and detached launches. Reattach, reload, view changes and tab switches leave the running program alone. For SSH forwarding the daemon's environment, filesystem and shell apply.

The [daemon launcher](../../src/startup.rs) selects the first applicable option in this order.

1. `GLADTERM_NO_STARTUP=1` skips global customization.
2. `GLADTERM_STARTUP_EXEC` selects one trusted executable by absolute path. A bad path fails the launch.
3. An existing regular `startup.lua` in the service's [config root](README.md#installation-and-recovery) runs in the fresh PTY. No project directory lookup takes place. Keep the config directory on a responsive filesystem.
4. The daemon starts the requested program directly. No Lua VM runs on this path or the executable path.

The service reads the Lua file afresh for each launch. Remove it to disable future runs. Changing service environment variables requires a service started with that environment. Global startup runs before an adapter launcher, so the first argument in such a session can be the launcher itself. Its environment flows into the target. An adapter enters its own requested directory.

### Try global startup in isolation

To test without disturbing other sessions, run this from the repository root in an environment with neither startup variable set. Keep the printed socket path for a second terminal.

```sh
lab=$(mktemp -d)
mkdir -p "$lab/config/gladterm"
cat > "$lab/config/gladterm/startup.lua" <<'LUA'
env.EDITOR = "vim"
if argv[1]:match("[^/]+$") == "bash" then
    cwd = os.getenv("HOME")
    print("Welcome to GladTerm")
end
LUA
printf 'Socket for the other terminal: %s/control\n' "$lab"
XDG_CONFIG_HOME="$lab/config" ./gladterm --socket "$lab/control" serve
```

Run `./gladterm --socket /path/from/above/control open -- /bin/bash --noprofile --norc -i` from a second terminal, substituting the printed path. In the new PTY use `printf '%s\n' "$EDITOR" "$PWD"` to check for `vim` and your home directory. A normal interactive shell can override earlier settings in its own startup files. Exit the test shell, stop only this test service, then remove its temporary config and directory. For recovery, start a separate service with `GLADTERM_NO_STARTUP=1` and its own private socket.

### Lua fields

- `argv` is a nonempty dense array beginning at 1. Its first entry is the executable. If the command is omitted, the daemon chooses its own `SHELL` or `/bin/sh` if missing or empty. To override it set e.g. `argv = {"/bin/bash", "--noprofile", "--norc", "-i"}`. Arguments preserve their boundaries. No globbing, shell substitution or variable expansion occurs.
- `env` starts as an empty table of overrides for the child. Read inherited values with `os.getenv("NAME")`. Use nonempty string keys without `=` and string values.
- `cwd` starts as `nil`, retaining the session's initial working directory. A local `open` defaults to the caller's directory. Use `--cd` to choose another. A remote launch without a directory uses the service's directory.

Global Lua runs with the service user's privileges, including file and process access. The restricted Reader environment and budgets do not apply. Avoid blocking on user input and never concatenate untrusted arguments into shell code. Errors in the script or target launch end that PTY with an error. File lookup failures can reject the creation request directly. Fix the file before opening another session.

### Compiled startup

The [Rust example](../../examples/startup.rs) sets Bash's prompt to `ready> `. Run in a fresh temporary directory for the socket only, keeping the shell in the repository root.

```sh
cargo build --release --locked --bins --example startup
lab=$(mktemp -d)
printf 'Socket for the other terminal: %s/control\n' "$lab"
GLADTERM_STARTUP_EXEC="$PWD/target/release/examples/startup" \
  ./gladterm --socket "$lab/control" serve
```

Use the same isolated Bash command above. The executable receives the target and its arguments after its own program name. Preserve each element with `args_os()`, set up `Command`, then use Unix `exec` to retain the session leader's PID and controlling PTY. Build the binary yourself. A Rust shared library or source file cannot serve as this command. [Startup integration tests](../../tests/test_startup.py) cover execution, failure and reconnection.

## Launch adapters

Use a local `NAME.adapter.lua` to start a program that can write structured events and render them with a Reader. For a standard conversation and separate message input, see [Chat](chat.md). If there is only visible text, try [foreground matching](reader.md#foreground-matching).

Read [status.adapter.lua](../../plugins/status.adapter.lua), then run against the local service.

```sh
./gladterm plugin install plugins/status.adapter.lua
./gladterm run status
```

1. In Bash run `true` followed by `sh -c 'exit 7'`. Press **F6** to see recent results. **Collapse finished** leaves the failure visible. The example records prompt numbers and exit codes only. Commands that never reach another prompt can leave no result.
2. Press **Ctrl+Shift+E**, choose **Directory**, select the draft with **Ctrl+A**, then use **Alt+2** for `help pwd`. Choose **Review paste** to inspect the screen. **Paste once** leaves the line editable in Bash. Press Enter in Bash to execute.
3. Try **Follow up…** on the failed card, choose **Diagnose**, enter a note and use **Add to draft**. Multiline drafts can be copied. The fixed-prompt paste here accepts a single line.
4. Use **F5** after editing the installed copy. Launch changes require another `run`. On a local control reattach with `./gladterm attach ID`, GladTerm reopens the installed adapter and log without relaunching the process. Find the ID with `./gladterm list`. Close the test session after saving work, then remove the copy with `./gladterm plugin remove status.adapter.lua`.

[See the editor and templates](../images/native-adapter-input.png) · [Follow-up form](../images/native-follow-up.png) · [Interaction test](../../native-ui/tests/adapters.py)

### Two entry points

`./gladterm run NAME [--cd DIR] [--detach] [-- ARG ...]` resolves an installed file by name. Use distinct names for Reader and Chat adapters. The [launcher](../../src/bin/gladterm-adapter.rs) and desktop create separate [restricted states](README.md#lua-environment-and-trust). Top-level code runs in both. Use the event log to share information between them.

| Entry | Contract |
|---|---|
| `launch(ctx)` | Runs once in a new PTY. `ctx.cwd` is the absolute working directory, `ctx.args` the array after `--`, `ctx.events` the private JSONL path, `ctx.plugin_dir` the installed plugin directory. Return `{argv = {"program", "--log", ctx.events}, env = {MODE = "interactive"}}` with optional `env`. The [command rules](../../src/lua_command.rs) match global startup. |
| `handle(event)` | Reads [event batches](reader.md#event-files) on the desktop, first history and then new records. Return the entire desired Reader layout each time. This callback receives no keyboard events or draft text. |

The launched program keeps PTY stdin, stdout and stderr. It must append the events itself or through its own supported hook. Log files are local plaintext. Detaching a view leaves the producer running. Normal session cleanup removes its private directory. An abrupt daemon exit can leave files behind. Bound the writer, keep sensitive fields out and use a new session before reaching the 1 MiB reader limit. Remote and watch connections cannot auto-bind the local adapter.

### Optional input declarations

At file scope add an `input` table. Each item below is optional. Only a locally launched and automatically bound adapter can use these declarations. The desktop reads them before the first callback and again on reload. Returning `input` or actions from an event callback cannot register edits.

```lua
input = {
    templates = {
        {label = "Directory", text = "pwd"},
        {label = "Bash help", text = "help ${selection}"}
    },
    commands = {{name = "help", text = "help ${selection}"}},
    follow_up = {
        {label = "Explain", text = "What does this status mean?"},
        {label = "Diagnose", text = "How can I investigate it?"}
    },
    review = {program = "bash", prompt = "status$ "}
}
```

- **Templates** bind up to three distinct [button labels](reader.md#actions-and-forms) to **Alt+1** through **Alt+3**. Each body contains 1–8,192 bytes of printable text including optional newlines. Without `${selection}` the body replaces the selection. One such marker inserts the selection or places the cursor there. Review expansions before use. Shell metacharacters remain literal in the draft and can change the eventual command.
- **Commands** allow up to 64 unique names of 1–32 ASCII letters, digits, hyphens or underscores. Omit the slash in the declaration. Type `/he` at the start of the final line, press Tab and type `pwd` for `help pwd`. Arrow keys select, Esc hides, Enter inserts a newline. Text follows the same template limits.
- **Follow-up** offers 2–6 distinct choices on activity cards other than `attention`. Each question is one nonempty line of up to 240 code points without a selection marker. Progress can change while editing. If the title, state, ID or body changes, copy your notes and reopen the form. Give distinct tasks distinct IDs.
- **Review** opts into a host-controlled paste. Set `readonly = false` and supply an executable basename up to 128 bytes and the full nonblank printable ASCII prompt up to 128 bytes, including spaces. Claude and Codex have dedicated policies. A read-only rule overrides this setting. The host checks a fresh unwrapped empty prompt, foreground program and group, bracketed paste, primary screen, mouse state and screen revision. A changed screen cancels review and keeps the draft. Only a printable line up to 8 KiB can pass. The host adds no Return. A program may still interpret pasted data as an action. Handle login, approval and ambiguous prompts on the grid.

**Draft history** is local to the tab. **Ctrl+S**, **Copy draft** and an accepted reviewed paste record up to 32 distinct nonblank drafts of up to 8 KiB each, newest first. **Ctrl+R** opens substring search. Enter or Tab replaces the draft and Esc restores the previous selection. A three-character prefix can suggest an earlier draft, accepted with Tab. **Clear all** removes history before screen sharing. Switching tabs or reloading keeps history. Detach or window close discards it.
