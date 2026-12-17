# PTY startup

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

Global Lua runs with the service user's privileges, including file and process access. The restricted Lua environment and budgets do not apply. Avoid blocking on user input and never concatenate untrusted arguments into shell code. Errors in the script or target launch end that PTY with an error. File lookup failures can reject the creation request directly. Fix the file before opening another session.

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
