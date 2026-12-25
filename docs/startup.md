# Global PTY startup

Use Lua or a compiled program to customize how the service starts a PTY. See [Chat adapters](chat-adapters.md) to start an agent.

For a new local desktop shell, GladTerm can load [Bash and Zsh shortcuts](agents.md#bash-and-zsh-shortcuts) without modifying your startup files. A global startup program or script receives the actual shell as its argument and takes precedence over that helper. Explicit commands and detached launches also skip automatic shortcuts.

## Marks of prompts and commands

New Bash and Zsh tabs of the desktop mark prompts and commands with OSC 133. `gladterm terminal run` and `gladterm events` then know when a command ends and its exit code, and **Ctrl+Shift+Up** jumps between prompts. Your shell files stay unchanged and load as before. To turn this off for new tabs, clear **Settings → Terminal → Mark prompts and commands in shells**. On Windows, [PowerShell tabs](windows.md#shells) have such marks too, with the same setting.

- **Hooks.** The marks come last, after `PROMPT_COMMAND`, `precmd`, bash-preexec, Starship and Oh My Zsh. These see the same exit code and `PIPESTATUS` as without marks.
- **No double marks.** If your prompt or a hook already sends OSC 133, GladTerm adds nothing.
- **Only its own marks count.** The marks carry a key that programs do not get. In such a tab, marks of other shells, for example of Fish over SSH, serve only for jumps between prompts. Use `gladterm terminal send` there.
- **Lost hooks.** With Bash 5.1 or later the marks survive `source ~/.bashrc`, unless `PROMPT_COMMAND` is exported. If a command removes the hook, that command counts as running until you enter the next one. From then on the tab works as without marks.
- **Powerlevel10k** rebuilds its prompt last, so the mark at the end of the prompt is missing. Exit codes work. For all marks set `POWERLEVEL9K_TERM_SHELL_INTEGRATION=true` in `.p10k.zsh`.
- **Fish 4** marks its commands itself. Zsh 5.10, still in development, does so without the exit code. GladTerm is prepared to replace these marks, but this is untested.
- **Without marks** are Bash before 4.4 (such as the 3.2 of macOS), a read-only `PS1`, shells over SSH, shells inside another shell and explicit commands such as `gladterm open -- bash`.

On an i7-12700H, 200 starts each to the first prompt with a one-line rc file had a median of 5.8 ms with Bash 5.3.9, both before this feature and with marks. Zsh 5.9 took 6.8 and 7.2 ms under other load, measured before the marks had a key.

## Lua script

On the **machine running `gladtermd`**, save trusted Lua 5.4 code as `~/.config/gladterm/startup.lua`. If the service has an absolute `XDG_CONFIG_HOME`, it looks only in `$XDG_CONFIG_HOME/gladterm/startup.lua`. On Windows, the file is `%APPDATA%\gladterm\startup.lua`. The service uses its own environment, ignores relative XDG paths and skips project directories when looking for startup files. The daemon includes Lua, so no separate interpreter is needed.

This example sets `EDITOR` for every new session. When you launch Bash without arguments, it also switches to your home directory and prints a greeting. Remove the `cwd` line to keep the current directory.

```lua
env.EDITOR = "vim"

if argv[1]:match("[^/]+$") == "bash" and #argv == 1 then
    cwd = os.getenv("HOME")
    print("Welcome to GladTerm")
end
```

Save the file, run `./gladterm open -- /bin/bash` and type `printf '%s\n' "$EDITOR" "$PWD"` in the new terminal. Bash reads its own startup files afterward and can override these settings. Move or delete the Lua file to disable it for new sessions without restarting the daemon.

## Rust startup program

The [standalone example](../examples/startup.rs) sets the Bash prompt to `ready> `. Run these commands from the repository root on the service host to start a new service. If you have active sessions, leave their service running. Use a separate socket as shown under **Errors and recovery** below, replacing `GLADTERM_NO_STARTUP=1` with the `GLADTERM_STARTUP_EXEC` assignment shown here. Pass the same `--socket` option to `open`.

```sh
cargo build --release --locked --bins --example startup
GLADTERM_STARTUP_EXEC="$PWD/target/release/examples/startup" ./gladterm serve
```

In another terminal, run `./gladterm open -- /bin/bash --noprofile --norc -i`. The `ready>` prompt confirms that the launcher ran. Edit the example's `Command` to change the environment with `.env()`, the working directory with `.current_dir()` or the arguments with `.args()`. Add `--features ghostty` to the build command to include both engines.

New shells run their own startup scripts. Set the working directory in the startup configuration when a project requires one.

The service runs the executable at the absolute path you supply. Its first argument is the target program name, followed by that program's arguments. The example uses `args_os()` to preserve argument boundaries and Unix `exec` to replace the launcher with the target program. This keeps the PID the daemon tracks. Avoid joining arguments into a string for a shell to parse again. Compile the executable yourself. The service neither loads Rust shared libraries nor compiles user input.

The service checks these startup settings in order.

1. `GLADTERM_NO_STARTUP=1` skips all global PTY startup customization.
2. `GLADTERM_STARTUP_EXEC` in the service environment selects a trusted executable by absolute path. The service skips `startup.lua` and reports an error if the executable is missing.
3. With neither override, the service looks for the Lua file described above.

Changes to these environment variables take effect only for services started with the new environment. Use a program and directory you control so an untrusted project cannot replace your global launcher.

## How startup runs

- Startup runs once for every new PTY, including tabs that create sessions and `open --detach`. Reconnecting, switching tabs or views, and reloading Chat adapters leave the running program alone. With SSH forwarding, the script path, environment, files and programs all belong to the service host. You can leave the script off the client.
- [Launch adapters](extensions/chat.md#write-an-adapter) also go through global startup. In this case, `argv[1]` names the launcher, which starts the actual program later. The program inherits environment changes. The adapter switches to the caller's directory or the one specified with `--cd`.
- `argv` holds the entire command, starting with the executable. If you omit the command, the daemon uses its own `SHELL`, falling back to `/bin/sh` when it is missing or empty. Windows [chooses the shell differently](windows.md#shells). Use `table.insert(argv, "--login")` to append an argument when the target supports it, or replace the array with `argv = {"/bin/bash", "--noprofile", "--norc", "-i"}`. The array must start at 1, contain at least one entry and have no gaps. GladTerm passes arguments directly, preserving spaces and dollar signs literally.
- `env` starts as an empty table of overrides for the child process. Read an inherited value with `os.getenv("NAME")` and set a value for the target with `env.NAME = "value"`.
- `cwd` starts as `nil`, which keeps the initial directory for this PTY. Local `open` defaults to the caller's directory and accepts `--cd`. A new tab uses the current directory of the selected terminal. A remote launch with no directory specified uses the service's working directory. Changes to `env` and `cwd` affect only this launch.
- The [launcher](../src/startup.rs) runs the script in the new PTY, destroys the Lua state and uses `exec` to start the target with the same PID. A direct launch or a Rust launcher creates no Lua state. Checking for a startup file still accesses the configuration directory. Keep it on a responsive local filesystem.
- **Load only files you trust.** The script runs with the service user's permissions. It can access files, start programs and read the command line, service environment and anything you type during startup. Never concatenate remote arguments into an `os.execute` command or print sensitive data into scrollback. The launcher provides no sandbox, script timeout or automatic retry. A script waiting for input holds up only its own session.

## Errors and recovery

If the Rust launcher path is invalid or the file lacks execute permission, the service rejects the session request. Once the launcher starts, it reports errors in the PTY. The service also rejects the request if it cannot check the Lua file path or if the path points to something other than a regular file.

For a Lua error, invalid arguments or a failure to start the target, check the PTY for the error and suggested fix. The session exits with a nonzero status, preventing the original command from running without the expected configuration.

Fix the launcher or move the script aside. You can also start a service with `GLADTERM_NO_STARTUP=1`. The commands below start a temporary service with a socket in its own private directory. Leave the service hosting your active sessions running.

```sh
rescue=$(mktemp -d)
printf 'In another terminal, run ./gladterm --socket %s/control open\n' "$rescue"
GLADTERM_NO_STARTUP=1 ./gladterm --socket "$rescue/control" serve
rmdir "$rescue"
```

## Verification and startup cost

Follow the [dual-engine build instructions](vt.md) for a release build. Run the following commands from the repository root. The two test runs use the default engine and Alacritty in turn. The [black-box tests](../tests/test_startup.py) use a temporary home directory, real startup files, the CLI and a PTY. They cover PID preservation, reconnection, script changes, working directories and environment variables, errors, recovery, SIGPIPE and other sessions running while a script waits for input.

```sh
cargo build --release --locked --features ghostty --bins --example startup
/usr/bin/python3 -B -m unittest tests.test_startup
GLADTERM_ENGINE=alacritty /usr/bin/python3 -B -m unittest tests.test_startup
taskset -c 10,11 /usr/bin/python3 -B bench/startup.py
```

The [startup benchmark](../bench/startup.py) ran on an i7-12700H with Ubuntu x86-64, Bash 5.3.9 and system Python 3.14.4. For each engine, the same dual-engine release binary started two isolated services, each with a temporary `HOME`. One service used `GLADTERM_STARTUP_EXEC`. The other handled the remaining three cases.

Each round ran the cases in order (no script, Rust, Lua, Python) and then in reverse. After two warm-up rounds, 20 measured rounds yielded 40 samples per cell. Each request waited for the previous process to be reaped. The launchers changed only `PS1`. The baseline used a prompt of the same length. The Python comparison explicitly launched a separate interpreter with bootstrap code in its arguments, so its request size differed slightly.

Timing began when the local client issued the spawn request and ended when it read the expected interactive Bash prompt in a 100×40 terminal. It excludes configuration writes, running the launcher CLI, loading personal Bash startup files, GUI rendering and network latency. Each cell gives p50 / p95 in milliseconds.

| Backend | No script | Rust executable | Lua | Python comparison |
|---|---:|---:|---:|---:|
| Alacritty | 1.248 / 1.593 | 1.550 / 1.974 | 1.975 / 2.122 | 11.368 / 11.763 |
| Ghostty | 1.311 / 1.517 | 1.745 / 2.015 | 2.126 / 2.419 | 11.561 / 12.000 |

This run used logical CPUs 10 and 11 with no fixed clock frequency. The initial one-minute load average was about 0.98. Rust reduced median startup time relative to Lua by 0.425 ms on Alacritty and 0.381 ms on Ghostty. Both launchers run once and leave no scripting process behind. Lua is easy to edit and a good starting point. A native executable can be useful for many short-lived commands or complex initialization if you already use Rust. The figures exclude any computation and I/O in your own startup code.

### Earlier three-way comparison

An earlier version used one service per engine. Each round ran the baseline, Lua and Python, then repeated them in reverse order. Each cell again covers 40 samples and gives p50 / p95 in milliseconds.

| Build and load | Backend | No script | Lua | Python comparison |
|---|---|---:|---:|---:|
| Initial build, one-minute load average ≈ 1.59 | Alacritty | 1.464 / 1.843 | 2.259 / 2.645 | 12.388 / 14.582 |
| Initial build, one-minute load average ≈ 1.59 | Ghostty | 2.256 / 2.410 | 3.375 / 3.665 | 18.385 / 19.690 |
| Explicit Lua teardown, one-minute load average ≈ 3.22 | Alacritty | 4.131 / 5.009 | 6.335 / 8.239 | 37.381 / 42.761 |
| Explicit Lua teardown, one-minute load average ≈ 3.22 | Ghostty | 3.730 / 4.059 | 5.610 / 6.025 | 30.653 / 32.698 |

Both runs used logical CPUs 10 and 11 with no fixed clock frequency. Other builds were running on the host during the second run. Compare results within each row. Relative to the baseline, Lua added about 0.8–2.2 ms to the median and Python added about 10.9–33.3 ms. Differences between runs cannot isolate the cost of explicit Lua teardown. These minimal scripts also cannot predict latency for your own scripts, a cold start or many sessions starting at once.
