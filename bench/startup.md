# Startup cost of launchers

These are the measurements behind [Global PTY startup](../docs/startup.md).

Follow the [dual-engine build instructions](../docs/vt.md) for a release build. Run the following commands from the repository root. The two test runs use the default engine and Alacritty in turn. The [black-box tests](../tests/test_startup.py) use a temporary home directory, real startup files, the CLI and a PTY. They cover PID preservation, reconnection, script changes, working directories and environment variables, errors, recovery, SIGPIPE and other sessions running while a script waits for input.

```sh
cargo build --release --locked --features ghostty --bins --example startup
/usr/bin/python3 -B -m unittest tests.test_startup
GLADTERM_ENGINE=alacritty /usr/bin/python3 -B -m unittest tests.test_startup
taskset -c 10,11 /usr/bin/python3 -B bench/startup.py
```

The [startup benchmark](startup.py) ran on an i7-12700H with Ubuntu x86-64, Bash 5.3.9 and system Python 3.14.4. For each engine, the same dual-engine release binary started two isolated services, each with a temporary `HOME`. One service used `GLADTERM_STARTUP_EXEC`. The other handled the remaining three cases.

Each round ran the cases in order (no script, Rust, Lua, Python) and then in reverse. After two warm-up rounds, 20 measured rounds yielded 40 samples per cell. Each request waited for the previous process to be reaped. The launchers changed only `PS1`. The baseline used a prompt of the same length. The Python comparison explicitly launched a separate interpreter with bootstrap code in its arguments, so its request size differed slightly.

Timing began when the local client issued the spawn request and ended when it read the expected interactive Bash prompt in a 100×40 terminal. It excludes configuration writes, running the launcher CLI, loading personal Bash startup files, GUI rendering and network latency. Each cell gives p50 / p95 in milliseconds.

| Backend | No script | Rust executable | Lua | Python comparison |
|---|---:|---:|---:|---:|
| Alacritty | 1.248 / 1.593 | 1.550 / 1.974 | 1.975 / 2.122 | 11.368 / 11.763 |
| Ghostty | 1.311 / 1.517 | 1.745 / 2.015 | 2.126 / 2.419 | 11.561 / 12.000 |

This run used logical CPUs 10 and 11 with no fixed clock frequency. The initial one-minute load average was about 0.98. Rust reduced median startup time relative to Lua by 0.425 ms on Alacritty and 0.381 ms on Ghostty. Both launchers run once and leave no scripting process behind. Lua is easy to edit and a good starting point. A native executable can be useful for many short-lived commands or complex initialization if you already use Rust. The figures exclude any computation and I/O in your own startup code.

## Earlier three-way comparison

An earlier version used one service per engine. Each round ran the baseline, Lua and Python, then repeated them in reverse order. Each cell again covers 40 samples and gives p50 / p95 in milliseconds.

| Build and load | Backend | No script | Lua | Python comparison |
|---|---|---:|---:|---:|
| Initial build, one-minute load average ≈ 1.59 | Alacritty | 1.464 / 1.843 | 2.259 / 2.645 | 12.388 / 14.582 |
| Initial build, one-minute load average ≈ 1.59 | Ghostty | 2.256 / 2.410 | 3.375 / 3.665 | 18.385 / 19.690 |
| Explicit Lua teardown, one-minute load average ≈ 3.22 | Alacritty | 4.131 / 5.009 | 6.335 / 8.239 | 37.381 / 42.761 |
| Explicit Lua teardown, one-minute load average ≈ 3.22 | Ghostty | 3.730 / 4.059 | 5.610 / 6.025 | 30.653 / 32.698 |

Both runs used logical CPUs 10 and 11 with no fixed clock frequency. Other builds were running on the host during the second run. Compare results within each row. Relative to the baseline, Lua added about 0.8–2.2 ms to the median and Python added about 10.9–33.3 ms. Differences between runs cannot isolate the cost of explicit Lua teardown. These minimal scripts also cannot predict latency for your own scripts, a cold start or many sessions starting at once.

## Marks of prompts and commands

On an i7-12700H, 200 starts each to the first prompt with a one-line rc file had a median of 5.8 ms with Bash 5.3.9, both before this feature and with marks. Zsh 5.9 took 6.8 and 7.2 ms under other load, measured before the marks had a key.
