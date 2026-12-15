# Background sessions, reconnection, and resource costs

**Recommendation.** Let the daemon own the PTY, VT parser, protocol replies, and actual terminal dimensions. The GUI can fetch visible state on demand, and plugins can work on read-only copies. Hold off on forking a multiplexer. First make scrollback allocation, query timeouts, and isolation between clients part of the engine acceptance tests. The result that most affected this decision came from writing one extra line to each terminal.

## The cost of the first scroll

**Measurements.** We opened 50 real Bash PTYs, each 100 columns by 30 rows, repeatedly redrew the same line, and left the cursor on row 5. Each session then wrote log lines of 78 ASCII characters followed by CRLF. Each run started a fresh gladtermd process from a release build. After 25 lines the cursor was exactly on the bottom row. Line 26 sent the first row into scrollback.

| Lines per session | Daemon PSS before logging | Daemon PSS after logging | Combined PSS of 50 Bash processes after logging |
|---:|---:|---:|---:|
| 25 | 9.07 MiB | 9.08 MiB | 14.62 MiB |
| 26 | 8.84 MiB | **125.62 MiB** | 14.52 MiB |

**Why memory jumps.** When storage runs short, [alacritty_terminal 0.26.0 Storage::initialize](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/grid/storage.rs) grows and initializes the larger of 1000 rows or the number of additional rows needed. At an estimated 24 B per cell, 50 × 100 × 1000 cells occupy about 114.44 MiB, close to the observed increase. Even reducing the scrollback limit from 1000 to a smaller nonzero value can still trigger the full first allocation. The jump alone gives no evidence of an ongoing leak. A separate cost comes from [vte's synchronization buffer](https://docs.rs/crate/vte/0.15.0/source/src/ansi.rs). Each processor reserves 2 MiB of capacity, which need not become resident immediately.

### Trying smaller allocation batches

**Reproduction.** Run `bash research/mux/history.sh`. The script copies Cargo.toml, Cargo.lock, and the source into a temporary directory, builds the original, then copies the alacritty_terminal 0.26.0 source that Cargo resolved. It uses a Cargo `patch.crates-io` path override to change only `MAX_CACHE_SIZE` from 1000 to 32. This isolated experiment leaves the main project and the dependency sources in the local Cargo cache untouched. Each case starts a separate temporary daemon with 50 real PTYs. Both builds retain 1000 readable lines of scrollback.

| Workload | Original PSS (MiB) | 32-row batches, PSS (MiB) |
|---|---:|---:|
| 26 lines per session, first scroll | 126.30 | **13.28** |
| 1025 lines per session, scrollback exactly full | 126.31 | 129.56 |
| 13107 lines per session, continuous scrolling | 126.27 | 129.55 |

**Results.** The first scroll saved 113.02 MiB. With full scrollback, the 32-row build used about 3 MiB more. Fixed batches round 1000 rows up to 1024 and require repeated rearrangement of the circular buffer. During continuous logging, daemon CPU time was 1.01 seconds for the original and 1.06 seconds for the modified build. A single pair of readings with dynamic CPU frequency scaling cannot establish a speed difference.

**Looking for regressions.** The same constant also affects when `shrink_lines` truncates storage. At the end, the script runs `churn.py` with the original build, the smaller batches twice, then the original again. In one real PTY, it runs 300 cycles of clearing scrollback and printing 1030 lines, then resizes the terminal from 30 rows to 80 and back 500 times. Each run checks the cursor position report (CPR), final visible rows, and scrollback length. Timings include local scheduling. Each resize pair also includes opening two local socket connections and reading the replies.

| Workload | Original, two runs | 32-row batches, two runs |
|---|---|---|
| 300 clear and refill cycles, daemon CPU seconds | 0.02, 0.02 | 0.15, 0.28 |
| p95 per resize pair (ms) | 0.353, 0.423 | 0.629, 0.875 |
| PSS increase after 500 resize pairs (KiB) | 4788, 4788 | 116, 116 |

[Term::resize](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/term/mod.rs) adjusts both active and inactive grids. Either can trigger an allocation. The original build retains more spare rows, reducing allocations during repeated clears and refills. The smaller batches repeatedly release and reallocate storage. Two runs per build give too little data for a precise ratio, but future engine tests should include repeated clears and resizes.

**Recommendation and how to test it.** Propose separating the growth increment from the reclamation threshold upstream. Allocate a small batch initially, keep spare rows during active use, and reclaim them after an idle timeout or when total memory exceeds its budget. Then rerun the workloads above. For long-lived sessions with full scrollback, consider compressing cold rows as text, attribute runs, and wrap flags, or choose an engine with native support for compact pages. Adding a second full-text cache as large as the existing 1000-line scrollback would defeat the memory savings. A storage change is worthwhile only if it also preserves wide characters, reflow, selections, and hyperlinks in tests. This optimization remains unimplemented.

## Comparing the same workloads

Run from the repository root on Linux. You need read access to `/proc/PID/smaps_rollup` for processes under your UID, Python 3.10+, Bash, coreutils, tmux 3.6, the WezTerm CLI, and mux-server. If you change the CPU numbers, choose two distinct physical cores and record them, or omit `taskset`. The scripts clear the inherited environment, create private temporary `HOME` directories, FIFOs, and Unix sockets, and stop only their own servers. Use `--mux gladtermd` to test GladTerm alone. Avoid `python -O` because the checks depend on assertions.

```sh
cargo build --release --locked
python3 research/mux/compare.py --mux gladtermd --rows 25
python3 research/mux/compare.py --mux gladtermd --rows 26
taskset -c 14,15 python3 research/mux/compare.py --rows 6554 --mux gladtermd wezterm tmux
taskset -c 6,8 python3 research/mux/compare.py --latency --rows 26214
python3 -B research/mux/probes.py
```

**Setup.** We used Ubuntu 26.04.1, Linux 7.0.0-38-generic, an i7-12700H, Python 3.12.13, tmux 3.6, WezTerm 20240203-110809, and gladtermd with alacritty_terminal 0.26.0. All 50 PTYs ran at 100×30 with no GUI attached and a 1000-line scrollback limit. Timings excluded CLI startup before output. Each Bash process ran `stty raw -echo` and waited on its own FIFO. Once triggered, all shells used `cat` to print the same file.

The first phase repeatedly positioned the cursor at row 2 and wrote 74 characters. The second printed successive lines of 78 characters followed by CRLF. Each phase produced about 25 MiB. At the end of each phase, the test moved the cursor to row 5, wrote a marker, sent DSR 6, and waited for every child to read the correct CPR. It then used fresh clients to verify the marker on each screen. Proportional set size (PSS) counts each process's share of shared pages. We measured the service and managed shells separately, excluding transient `cat` processes, kernel caches, measurement scripts, and the GUI. Figures show memory at the end of each phase. Peaks may be higher.

| Service | Idle threads / FDs | Single-PTY PSS | Idle PSS, 50 PTYs | PSS after redraws | PSS after logging | Combined Bash PSS after logging |
|---|---:|---:|---:|---:|---:|---:|
| gladtermd | 1 / 110 | 0.92 | 9.49 | 9.00 | 125.78 | 14.11 |
| WezTerm | 205 / 260 | 11.19 | 35.40 | 55.13 | 82.44 | 14.80 |
| tmux | 1 / 56 | 2.71 | 2.96 | 3.39 | 32.32 | 14.37 |

All PSS values are in MiB. None of the three services showed a measurable increase in process CPU time during a two-second idle window. The following pairs give wall time / service CPU time in seconds, first for redraws and then for logging.

- gladtermd took 3.177 / 2.51 and 4.482 / 3.58.
- WezTerm took 1.835 / 3.14 and 1.779 / 3.01.
- tmux took 1.396 / 1.20 and 1.574 / 1.37.

Service CPU time comes from user and system ticks in `/proc/PID/stat`. Wall time includes scheduling, child process work, writing completion markers, and polling. Clients read each screen after timing ended.

**Interactive latency under load.** On a fresh service, 49 PTYs each printed about 2 MiB of logs. In the 50th, a Python program repeatedly positioned the cursor and sent DSR, waiting 5 ms after each correct CPR before querying again. We timed each query from initiation to receipt of the complete reply. This covers the PTY, parsing, and reply path. It excludes typing, plugins, the GUI, and display. Because each query waits for the previous one to finish, stalls prevent new probes and understate the queueing cost of fixed-rate arrivals.

| Service | Idle samples / p95 (ms) | Busy samples | Busy p50 / p95 / p99 / max (ms) |
|---|---:|---:|---:|
| tmux | 149 / 2.683 | 261 | 127.546 / 182.820 / 206.109 / 235.479 |
| WezTerm | 98 / 8.924 | 1459 | 12.256 / 30.970 / 51.278 / 200.953 |
| gladtermd | 190 / 0.200 | 175 | 8.069 / 18.411 / 24.877 / 105.793 |

**Limitations.** We collected one batch per condition while builds were running on the same machine. Load varied and logical CPU frequencies fell as low as about 400 MHz. A single run under this load cannot rank the services by speed. The latency tests ran in the order shown, with 1000 scrollback lines for gladtermd and 2000 for the others. The reproduction script now uses 1000 for all three. The 25 MiB throughput and memory comparisons above used 1000 throughout. Before setting product budgets, randomize the order on a quiet target machine, fix the power profile, and check scheduling and temperature. The results show substantial tail latency under saturation and highlight a cost that thread counts and idle PSS miss when scrollback fills up.

## Testing design assumptions in live sessions

`probes.py` opens a fresh CLI connection or Unix socket for each operation on a real Bash session. A program reads instructions from the PTY and emits the corresponding bytes. We observed the following behavior locally.

* **Identical screens can conceal different parser states.** All three services showed `sample` with the cursor in the same position in two cases. In one case the parser had also received ESC followed by `[`. After reconnecting, we wrote `2JZ` in both cases. The first displayed `sample2JZ`. The one with the pending escape sequence cleared the screen and showed only `Z` in column seven. A GUI snapshot suffices for display. Resuming parsing also requires state such as partial UTF-8 sequences for wide characters, unfinished OSC sequences, saved cursors, and current attributes.
* **Even perfectly aligned byte replay can lose content.** In tmux, we wrote `header` on row 1, then 8 MiB of complete 16-byte instructions that updated only row 2, and finally `done` on row 3. The full stream preserved `header`. Replaying only the 8 MiB and `done` lost the header permanently. This tested the recovery strategy in tmux. We did not run tty7. For ordinary programs that ignore redraw requests, increasing ring capacity only postpones the problem.
* **Synchronized updates can remain open.** After DECSET 2026, we overwrote `base` with `next` and waited silently for two seconds. tmux and gladtermd returned `next`. The tested WezTerm build returned `base`. After DECRST, all three returned `next`. These server snapshots cannot establish whether the display updated atomically at the pixel level. A missing terminator requires an independent flush deadline. Protocol replies must continue even when the GUI disconnects. See also the [WezTerm query latency report](https://github.com/wezterm/wezterm/issues/7918).
* **A slow client can fall behind.** We enabled `pause-after=1` on a tmux control connection and stopped reading it. The child wrote 128 KiB of cursor redraws, waited 1.3 seconds, and wrote `fresh`. A separate `capture-pane` client read `fresh`. When we resumed reading the first connection, it received `%pause`. Other workloads or remote connections could still stall. On resumption, fetch fresh state. Continuing from a partial byte stream can leave the display incomplete.

## Comparing implementations

We reviewed the source on 2026-12-13 using the tmux 3.6 tag and the tty7 and WezTerm `main` branches as of that day. Links to `main` can change. Our WezTerm measurements apply to an older release. The licenses below are those declared by the projects. Review the selected dependencies, fonts, and platform libraries individually before distribution.

### tty7

The [core manifest](https://github.com/l0ng-ai/tty7/blob/main/crates/tty7-core/Cargo.toml) declares Apache-2.0. It separates GPUI but still depends on product features such as SSH, Git, configuration, search, and agent hooks. Reusing the whole crate would import many decisions unrelated to the PTY. In [pane.rs](https://github.com/l0ng-ai/tty7/blob/main/crates/tty7-core/src/daemon/pane.rs), `ReplayRing` keeps up to 8 MiB and 64 size segments. `replay_state` prepends modes to the content. For alternate-screen programs whose first draw has been evicted, `redraw_nudge` briefly changes the row count and restores it. `detached_reply` handles some queries. The controller's `OutputGate` has a 16 MiB high-water mark and waits up to two seconds at a time. Observers have a separate 16 MiB budget. Exceeding it triggers a notification and removal. The high-water mark places no hard limit on total service memory. The payloads alone in 50 full rings can reach 400 MiB.

The [protocol](https://github.com/l0ng-ai/tty7/blob/main/crates/tty7-core/src/daemon/protocol.rs) negotiates `resize-echo` so clients can reflow at the correct point in the stream. It separates the size lease from controller identity. Permissions still need independent checks. The [26.10.0 release notes](https://github.com/l0ng-ai/tty7/blob/main/CHANGELOG.md) explicitly address eviction of the first draw, lost modes, and reclaiming observer allowances. [Handoff](https://github.com/l0ng-ai/tty7/blob/main/crates/tty7-core/src/daemon/handoff.rs) preserves PTYs through Unix `exec` and has [cross-process tests](https://github.com/l0ng-ai/tty7/blob/main/crates/tty7-server/tests/handoff.rs). [Scrollback](https://github.com/l0ng-ai/tty7/blob/main/crates/tty7-core/src/daemon/scrollback.rs) runs every 30 seconds and saves 256 KiB snapshots. Crash recovery restores the screen. We did not run the upstream tests locally. The size arbitration and tests are useful models. Avoid relying on arbitrary clients or TUIs to redraw correctly.

### WezTerm

This [MIT-licensed](https://github.com/wezterm/wezterm/blob/main/LICENSE.md) project's [mux](https://github.com/wezterm/wezterm/blob/main/mux/src/lib.rs) assigns threads to reading and parsing pane output. It passes bytes through a socket pair, coalesces short batches, and buffers synchronized output actions during parsing. The [server](https://github.com/wezterm/wezterm/blob/main/wezterm-mux-server-impl/src/sessionhandler.rs) uses sequence numbers to identify dirty rows and includes viewport changes and the cursor row. The [client](https://github.com/wezterm/wezterm/blob/main/wezterm-client/src/pane/renderable.rs) caches data, rate-limits requests for missing rows, and predicts input. A [Line](https://github.com/wezterm/wezterm/blob/main/wezterm-surface/src/line/line.rs) can switch between editable cells and compressed storage. Row-level updates are worth adopting. Keep input prediction away from confirmation prompts.

[dispatch](https://github.com/wezterm/wezterm/blob/main/wezterm-mux-server-impl/src/dispatch.rs) creates an unbounded `Item` channel, subscribes to notifications before reading requests, and waits on the stream during writes. A slow consumer could cause a backlog, but source inspection alone cannot establish peak memory use on this machine. We did not reproduce a [user report of an unresponsive controller](https://github.com/wezterm/wezterm/issues/7692). [client.rs](https://github.com/wezterm/wezterm/blob/main/wezterm-client/src/client.rs) makes different automatic reconnection decisions for Unix, SSH, and TLS and checks that the [codec versions](https://github.com/wezterm/wezterm/blob/main/codec/src/lib.rs) match. Reusing the entire mux would tie GladTerm to WezTerm's configuration, main-thread scheduling, codec version, and GUI assumptions. A smaller client protocol looks preferable.

### tmux

[Licensing follows individual file headers](https://github.com/tmux/tmux/blob/3.6/COPYING), most of which have permissive terms. [grid.c](https://github.com/tmux/tmux/blob/3.6/grid.c) frees about a tenth of the history when it reaches the limit. When a regular display client falls behind, [tty.c](https://github.com/tmux/tmux/blob/3.6/tty.c) drops queued drawing commands and redraws on recovery. In [control mode](https://github.com/tmux/tmux/wiki/Control-Mode), [control.c](https://github.com/tmux/tmux/blob/3.6/control.c) pauses output for a lagging pane or disconnects the client. The [ACL](https://github.com/tmux/tmux/blob/3.6/server-acl.c) tracks UIDs and read-only flags. The [control client sizing regression test](https://github.com/tmux/tmux/blob/3.6/regress/control-client-size.sh) provides a useful example. Supporting existing remote tmux sessions remains worthwhile. Using control mode as the local backend would require handling a second pass of VT interpretation, timing between control output and state capture, another input encoding, and cross-platform deployment. The Unicode and alternate-screen details in the [3.6 changelog](https://github.com/tmux/tmux/blob/3.6/CHANGES) also show why each version needs retesting.

### Rex

This review covers only the public protocol and product documentation. We had no authorization to access the service source and ran no server performance tests. In the [control API](https://www.superlogical.com/rex/docs/reference/api), `session.attach` subscribes before fetching the view and uses `seq` to separate subsequent updates. The `attach_all` event stream disconnects when it falls more than 8 MiB behind. That limit says nothing about terminal data. `data.connect` issues an expiring single-use ticket for a separate data connection. `session.own_block` resolves size conflicts without granting additional write access. The [shared server documentation](https://www.superlogical.com/rex/docs/linux/shared-server) explains permission boundaries for a shared system account. [Session restore](https://www.superlogical.com/rex/docs/features/session-restore) distinguishes reopening a client, restarting the service, and restarting programs according to rules. [OSC 7501](https://www.superlogical.com/rex/docs/build/program-status) can signal states such as waiting for approval. Any program that can write to the PTY can emit those bytes. Never use them to grant approval automatically or send input on a user's behalf.

## Engineering decisions and open risks

1. **Preserve order within each session.** Start locally with single-threaded, nonblocking I/O. Have each session yield after a batch. Send input and DSR replies through the same ordered write path, handle short writes, and never hold a state lock across a blocking write. If frequent redraws noticeably delay interaction, distribute sessions across a small pool of worker threads. When moving a session, transfer its parser, synchronized output timer, and queue of partially written data together.
2. **Serve observers on demand.** Coalesce repeated draw requests, but feed every byte to the engine. Keep only the frame being written and the latest state per client. On a write timeout, disconnect the client and release its resources. The server should answer protocol queries once, without duplicate replies from GUIs. Reconnect to the current state directly. Browsing scrollback must never trigger notifications, pastes, permission responses, or plugin side effects. Automation that requires every event should subscribe separately and stop with a clear error if it falls behind.
3. **Keep the current experiment local.** Today gladtermd shares the scroll offset, dimensions, and write permissions across clients. It retains the final screen after the program exits until the session closes. This design is unsuitable for direct exposure as a shared remote service. In production, keep viewport offset, selection, and zoom on the client. Assign size control and input permissions separately, starting with read-only observers. Revoke the previous controller's input rights during a handoff. Packet arrival order must never determine the terminal size. After a remote disconnection, raw bytes alone cannot establish whether a keystroke took effect. Never resend it automatically.
4. **Plan for failures and enforce permissions.** A private directory blocks direct connections from other users but cannot isolate plugins running under the same UID. A client with `spawn` access can already execute arbitrary code. Third-party plugins should receive only the data they need, without inheriting control FDs or accessing the socket path. Production also requires OS sandboxing. Avoid recording PTY data to disk by default or trusting restore instructions as commands. Sessions may end on a service crash, SIGKILL, logout, or system reboot. First allow service versions to coexist until old sessions exit. Then evaluate Unix upgrade handoff and a separate process to own ConPTY on Windows. Default to authenticated SSH forwarding for remote access. Before enabling multiple users, test authorization enforcement, rate limiting, version negotiation, and resource reclamation.
