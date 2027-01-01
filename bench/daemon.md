# Daemon CPU and memory use with 50 terminals

**Key findings**

This machine handled 50 idle Bash sessions easily. The first place to optimize is the snapshot API, which fetches the entire screen and encodes each text run separately. With the same 3,744 grid cells of text, a Chinese snapshot transferred 12.5 times as many bytes as an ASCII snapshot. When several terminals redraw at once, track how long input waits in the queue, how long each request takes, and how many updates get coalesced.

## Quiet scrollback

Run `python3 bench/quiet_history.py target/release/gladtermd --sessions 50 --idle 0` on Linux. Each private 100×40 Bash PTY prints different numbered rows with styled Chinese and combining marks. The driver waits for cursor replies, checks the transcript and both ends of each viewport, verifies eviction on row 4,001 and clears history while the shells are still running.

In one release run on December 18, 2026, the daemon alone used 11.1 MiB PSS before scrolling, 18.7 MiB with one history row per PTY, 128.1 MiB with 1,000 and 478.5 MiB with 4,000. Four seconds after clearing all 50 histories, PSS was 17.7 MiB. Four seconds after closing all sessions, it was 1.6 MiB. A run with the previous build and its 1,000-row cap measured 11.8 MiB before scrolling and 128.6 MiB immediately after the first scroll. Shared pages and allocator behavior vary across runs.

### Earlier idle compaction experiment

The following measurements used 20 sessions with a 1,000-row limit and 125-second pauses, before staged allocation on line feeds.

| Daemon PSS in KiB | Release every spare row | Keep 32 spare rows |
|---|---:|---:|
| Screen only | 5,823 | 5,871 |
| One history line | 53,651 | 53,695 |
| Same line after 125 seconds | 6,607 | 7,103 |
| First new line per PTY | 53,863 | 7,379 |
| 32 new lines per PTY | 53,871 | 7,379 |
| 33 new lines per PTY | 53,875 | 55,203 |
| 1,000 history lines after 125 seconds | 53,371 | 53,717 |

These are single runs of Linux release builds under heavy CPU contention. Bash, the driver and the GUI are excluded. The daemon had zero SwapPss at all samples. In the earlier experiment without compaction, the daemon still held 53,687 KiB of PSS after 125 seconds with one history line per PTY. Dropping spare rows alone left most of those pages with the allocator.

**Cost on resume.** Across all 20 PTYs, daemon CPU for the first new line fell from 200 to 20 ms. Adding the next 31 lines took 20 and 10 ms respectively. The 33rd line cost 10 and 190 ms respectively. At that point Alacritty allocates 1,000 more rows. The reserve helps short bursts after a pause. It shifts the cost of sustained output and slightly increases peak memory. Process CPU ticks include worker threads and have 10 ms resolution here. They cannot predict individual keystroke latency.

The daemon samples once a minute. Grids that keep changing, alternate screens and partially filled histories deeper than a viewport keep their cache. Once history is full, scrolling rotates existing rows. A clear and refill to the same line count between samples can leave spare rows until the size changes again. Width changes can consume the reserve earlier through reflow.

## Optional Chat shell functions

Run `python3 bench/chat_shell.py` on Linux to compare idle Bash prompts with and without the [Chat helper](../shell/gladterm-chat.sh). The driver opens 50 of each in a private daemon and measures the shells for three seconds.

In one run on December 22, 2026, with other builds running, the 50 plain shells used 31,284 KiB PSS and the 50 with the helper used 32,470 KiB, about 24 KiB more per shell. Neither group used measurable CPU time while idle.

## Workspace queries

Run `python3 bench/daemon.py overview`. The test used a Linux release build with the default engine, plain Bash shells idle at their prompts, and no agent logs. At each session count, the driver ran `list`, `overview`, `overview`, then `list`. Each batch used 10 warmup requests followed by 100 timed requests, each on a fresh connection. Round-trip time includes the local connection and decoding in the Python client. Daemon CPU time came from changes in `schedstat` across the service's threads and excludes Bash and the client. The current driver reads the CPU clock of the process. This test used no CPU pinning. The ranges show the two runs for each operation.

| PTYs | Median `list` (ms) | Median `overview` (ms) | `overview` p95 (ms) | Daemon CPU per `overview` (ms) |
|---:|---:|---:|---:|---:|
| 1 | 0.258–0.631 | 0.486–0.804 | 1.358–1.494 | 0.411–0.491 |
| 50 | 1.620–1.923 | 3.531–3.662 | 4.526–4.584 | 2.099–2.269 |
| 100 | 2.729–2.735 | 5.558–5.915 | 6.951–7.319 | 3.385–3.657 |

The overview response for 100 sessions was 14,013 bytes. When the workspace panel is active, it waits 2 seconds after each request completes. This back-to-back test excluded wakeups after long intervals, multiple windows, initial log parsing, remote connections, and rendering. The daemon still looks up foreground process groups and executables on the PTY event thread. With many sessions, measure tail latency when those lookups coincide with keystrokes.

## Reproduction and scope

Run these commands from the repository root on Linux with the system Python 3 and Bash. The CPU numbers match the test machine. On other machines, omit `taskset -c 12,13` or choose two physical cores. The last command requires Ubuntu x86-64 with `libjemalloc2` installed.

```sh
cargo build --release --locked
taskset -c 12,13 /usr/bin/python3 bench/daemon.py
taskset -c 12,13 /usr/bin/python3 bench/daemon.py contention
taskset -c 12,13 /usr/bin/python3 bench/daemon.py cycles
taskset -c 12,13 /usr/bin/python3 bench/daemon.py cycles --jemalloc
```

The [script](daemon.py) starts a fresh [gladtermd](../src/main.rs) with an isolated temporary `HOME` and a private Unix socket. It starts `bash --noprofile --norc -i` on each PTY and waits for a real prompt. It never connects to personal sessions. During the stress test, 10 shells use `exec` to replace themselves with Python programs that write pregenerated frames. Each terminal still has one process and one real PTY. The script writes JSON to stdout after each phase. Measurements cover the terminal service and decoding in the headless client. The test excluded plugins, GTK, and the GPU and used synthetic writers in place of 10 live AI services.

- **Machine**

  i7-12700H, Ubuntu 26.04.1, Linux 7.0.0-38, Rust 1.94.0 release build, Python 3.14.4, Bash 5.3.9. The daemon, its children, and the driver shared efficiency cores 12 and 13 with concurrent builds and other programs. The one-minute load average was 19.52 at the start of the main experiment. A later `scaling_cur_freq` sample showed about 400 MHz on both cores. Frequencies were unlocked and speeds varied widely between phases. This single run on a shared machine cannot predict millisecond timings on target hardware.
- **Memory**

  `/proc/PID/smaps_rollup` supplies proportional set size (PSS), which apportions shared pages, and resident set size (RSS), both in KiB. Child PSS is summed separately and excludes the driver. Figures omit kernel PTY and socket buffers and swapped-out pages.
- **CPU**

  For these results the driver measured the change in cumulative runtime in the first column of `/proc/PID/task/TID/schedstat` for live threads, in ms. The current driver reads the CPU clock of the process, which includes threads that have ended. It samples process groups sequentially, so the readings are not atomic. Activity below the sampling resolution is not visible, and neither was the time of threads that had already exited. Total CPU time can exceed elapsed time.
- **Builds**

  The main experiment used the initial build. The `cycles` and `contention` runs followed fixes to PTY slave descriptor inheritance and child exit handling. Both builds used the same snapshot format and yielded after each PTY read. The main results include only metrics recorded at the time. The current script also reports latency from the scheduled send time and checks the session list after closing all sessions.

## 1. Idle sessions, disconnects, and redraws

**Setup and results**

Terminals stayed at 100×40 with up to 1,000 lines of scrollback. Each idle observation lasted 3 s. Starting 50 terminals and waiting for all prompts took 194 ms on the first run and 1,316 ms on a later run under heavy load. After the first client disconnected, another connection could still see `detach-0007`, the formatted output of a command the original Bash shell had run.

| Phase | Daemon PSS / RSS (KiB) | Application PSS (KiB) | Daemon CPU (ms) | Daemon FDs |
|---|---:|---:|---:|---:|
| Connected, no sessions | 1,183 / 3,136 | 0 | — | 10 |
| 1 idle Bash shell | 1,510 / 3,464 | 790 | 0.04 | 13 |
| 50 idle Bash shells | 12,345 / 14,300 | 33,000 | 0.00 | 111 |
| 50 new idle Bash shells after heavy load | 46,118 / 48,076 | 34,137 | 0.09 | 111 |

The daemon used 1 thread throughout. Even detached sessions need output parsing, grid updates, and terminal protocol replies. To isolate that cost, 10 programs each wrote 120 frames at a target rate of 30 Hz. Each 3,992-byte frame used CUP cursor positioning across 39 lines, colored progress indicators, and Chinese text. The total was 4,790,400 bytes plus short control markers.

The hidden run checked the grids only at the start and end. The sampled run also sent 10×120 snapshot requests with `after`. In the slow-reader run, a second client sent 500 unconditional requests for the foreground screen and never read the replies. In the saturated run, all 10 programs wrote continuously for 4 s with no frame rate limit.

Each run scheduled 200 commands in the foreground Bash shell, one every 20 ms. Round-trip time (RTT) starts when the driver sends `input` and ends when a decoded `poll` response contains the unique string produced by that command's `printf`. It includes terminal input, Bash execution, PTY readback, parsing, and the JSON round trip. The formatted string never appears in keyboard echo. Percentiles use the nearest-rank method and exclude time spent waiting to send. A send counts as late when it misses its scheduled time by more than 20 ms. The driver keeps those samples.

| Workload | Window (s) | CPU (ms), daemon / apps / driver | RTT (ms), p50 / p95 / p99 / max | Late sends |
|---|---:|---:|---:|---:|
| Single Bash shell | 4.000 | 141 / 84 / 137 | 1.78 / 4.70 / 7.68 / 9.09 | 0 |
| Foreground shell among 50 | 4.000 | 122 / 76 / 127 | 1.43 / 3.70 / 6.90 / 9.29 | 0 |
| 10 hidden writers | 4.033 | 738 / 444 / 345 | 4.47 / 12.36 / 18.73 / 18.86 | 0 |
| 10 writers with sampling | 4.259 | 2,140 / 559 / 1,449 | 5.10 / 10.86 / 15.17 / 15.87 | 198 |
| Hidden writers and a slow reader | 4.045 | 969 / 577 / 463 | 6.32 / 13.40 / 18.51 / 19.04 | 1 |
| Hidden writers at saturation | 4.077 | 3,569 / 1,505 / 324 | 17.78 / 30.20 / 40.04 / 48.91 | 109 |

**Interpreting the results**

The sampled run received 959 replies with screen content. Including unchanged replies, the total was 7,129,311 bytes. Updates can coalesce, and a single PTY write can span multiple reads, so 959 cannot be interpreted as a count of rendered frames. The sampled run had a lower p99 than the hidden run, yet almost every command waited in the queue for longer than one send interval. RTT alone obscures that delay.

The foreground shell completed all 200 commands with a slow reader present. Closing that client brought the daemon's FD count from 112 back to 111. Under saturation, 9 writers completed 801 frames each and the other completed 833, for about 7.51 MiB/s overall. Every writer made progress in this run. The distribution tells us little about fairness in bytes, work per task, or wait time.

**Separate polling connection**

`contention` ran the same redraw workload in four phases, first polling serially, then independently twice, then serially again. Independent polling used a separate Unix socket connection and a Python thread in the same process. The four phases received 1,194 / 1,137 / 1,049 / 1,151 replies containing grid data. The p99 time from scheduled send to visible command output was 6.43 / 19.91 / 65.43 / 5.95 ms.

Both serial runs were much faster than the sampled run above, showing how much system load and CPU throttling can matter. Scheduling also affects whether requests coincide with PTY writes. These results give little reason to expect an extra connection and thread alone to solve the latency problem. A controlled test should hold power and frequency constant, measure queue time, and compare foreground prioritization, polling limits, reuse of encoded results across connections, and sharded executors.

## 2. How screen content affects full snapshots

**Measurements**

The same program held a static image of 39 rows × 96 columns plus a short marker line. The driver requested 120 full snapshots for each of three patterns, using a repeated ASCII character, double-width Chinese characters, or ASCII with alternating red and green cells. The table gives averages per snapshot, including the marker. There was no further PTY output, layout, or rendering.

| Content | Style or character runs | JSON bytes | Daemon CPU (ms) | Elapsed RTT (ms) |
|---|---:|---:|---:|---:|
| ASCII | 40 | 5,253 | 0.78 | 1.33 |
| Chinese | 1,873 | 65,585 | 6.74 | 16.52 |
| Per-cell colors | 3,745 | 123,424 | 12.45 | 27.99 |

**Cause and next steps**

[Screen export](../src/screen.rs) merges only adjacent simple ASCII characters with the same style. Double-width and combining characters keep individual coordinates, and colors are repeatedly converted to hexadecimal strings. The Chinese text took only 50% more bytes in UTF-8, yet its JSON payload was more than ten times as large.

Try immutable row caches, a style table, runs of equal-width text, and explicit grapheme boundaries before comparing binary transport. Update [grid selection](../ui/grid.py) alongside any change to how runs are merged. Selection must still map clicks on a wide character's second cell, combining characters, soft wraps, and reflow correctly. Row deltas alone still require full-screen work when every cell keeps changing color. Measure both local edits and full redraws.

## 3. Cleanup and the memory high-water mark

**Measurements**

The foreground shell and 10 redraw processes stayed alive while each of the other 39 Bash shells produced two batches of 4,000 lines × 80 digits. The driver saw the end marker for each command after both batches. Each of the 39 sessions retained 1,000 lines. Daemon PSS rose from 38,679 KiB near the end of the redraw test to 131,950 KiB after the first batch and stayed at 131,950 KiB after the second. It fell to 39,587 KiB after all 50 processes closed. Application PSS, measured separately, was 144,397 / 160,153 KiB after the two batches. The main experiment did not capture transient peaks.

A separate test ran 10 consecutive cycles on one daemon. Each cycle opened 50 Bash shells, had 5 of them print 2,000 lines each to force scrollback eviction, then closed them all. After every cycle, the driver checked that the PIDs were gone, the session list was empty, and the FD count had fallen from 111 to 11. The current driver prints 4,200 lines, because a session now keeps 4,000, and fails if the FD count does not return to its value before the cycle. One series used the system glibc 2.43. The other loaded jemalloc 5.3.0 into the daemon alone. The table shows daemon PSS in KiB after closing the sessions.

| Allocator | Cycle 1 | Cycle 3 | Cycle 5 | Cycle 7 | Cycle 10 |
|---|---:|---:|---:|---:|---:|
| glibc | 11,413 | 30,755 | 48,139 | 53,258 | 54,118 |
| jemalloc | 22,741 | 24,397 | 28,233 | 24,073 | 21,921 |

**Interpretation**

The allocator has a substantial effect on how much memory stays resident when the daemon returns to idle. The results neither establish a leak nor rule out a small one. jemalloc retained more pages in the first cycle. Compare throughput, tail latency, and extended idle periods before switching. Allocation tracing would help distinguish live objects, fragmentation, and caches.

The scrollback limit bounds only the line count per session. Width, combining characters, and the number of sessions still affect total memory use. Priorities for production include a global memory budget, an eviction policy for infrequently used history, retention periods for exited sessions, and cleanup controls users can find. Users currently need to close retained sessions explicitly.

## 4. A counterexample to screen version checks

Run this program in a 100×40 PTY on a separate private daemon. It disables echo and leaves the screen unchanged between reads.

```python
import os
import tty

tty.setraw(0)
print("drawing", flush=True)
data = os.read(0, 1) + os.read(0, 1)
print("got", data)
```

**Result**

After fetching the frame showing `drawing`, two clients sent `input` in sequence. Both set `expected` to that frame's `seq`. Their `data` values were `[97]` and `[98]`. Both requests returned `ok`, and the program displayed `got b'ab'`. A program can advance its input state while the screen stays unchanged.

A multi-client product needs clear rules for who can write and when control changes hands. Even with a single writer, users should handle sensitive prompts directly in the original interface. An unchanged screen must never trigger automatic approval.

## 100 sessions with 12 continuous writers

This daemon-only MVP run used a release build with both engines. As above, `measure` used one connection to schedule 50 distinct `printf` commands per second in the foreground Bash shell. Of the remaining programs, 12 redrew at 30 Hz in one run and without pauses in the next.

```sh
PYTHONPATH=bench taskset -c 0,2,4,6 /usr/bin/python3 - <<'PY'
from pathlib import Path
from engines import server, bench
for engine in ('libghostty', 'alacritty'):
    print(engine, flush=True)
    with server(Path('target/release/gladtermd').resolve(), engine) as (c, pid, home):
        sessions = bench.spawn(c, pid, 100, idle=False)
        writers = list(sessions)[-12:]
        bench.painters(c, writers)
        bench.measure(c, pid, sessions, 'hidden', writers)
        bench.measure(c, pid, sessions, 'saturated', writers)
        bench.reap(c, pid, sessions)
PY
```

| Engine and load | Frames per writer | Daemon CPU (ms) | Foreground RTT p50 / p95 / p99 (ms) | Scheduled send to completion p99 (ms) |
|---|---:|---:|---:|---:|
| Ghostty 30 Hz | 120 | 112 | 0.865 / 1.207 / 1.545 | 1.784 |
| Ghostty, saturated | 14,593–15,745 | 4,003 | 1.320 / 1.689 / 1.766 | 2.089 |
| Alacritty 30 Hz | 120 | 120 | 0.746 / 1.279 / 2.011 | 2.182 |
| Alacritty, saturated | 1,569–1,601 | 4,098 | 12.492 / 16.037 / 19.557 | 20.056 |

All 200 commands in each run returned the correct results. None went out more than 20 ms late. The FD count returned to 11 after all sessions closed. The frame counts track writes to the PTY. GUI presentation was outside the test. At saturation the service used a full core, and the two engines processed different byte counts. A single sequential run with unlocked CPU frequencies cannot establish a speed ratio. For GUI echo latency, see the [tab benchmarks](desktop.md#the-cost-of-multiple-tabs-in-one-window).

## Keyboard input under heavy output

**Change**

Previously, each keystroke entered a queue and woke the PTY task. The first write attempt had to wait until the scheduler ran that task again. As the daemon parsed output from 12 continuous writers in turn, those delays could add up. The [current implementation](../src/session.rs) tries one nonblocking write immediately when the queue is empty. Any unwritten suffix, previously queued input, and VT replies still use the same queue. Before writing, the daemon checks control rights, the version reviewed by the user, the foreground program, the single-line length limit, and the total byte limit. A single writer and input version checks now cover the old counterexample in section 4. Direct writes also advance the version.

**Reproduction**

Run from the repository root. To compare release builds, set `previous` to the path of a binary that differs only in the input change. Each run starts a private temporary daemon with Alacritty, waits 3 seconds at idle, and tests three foreground Bash workloads. In `idle`, every session except the foreground one stays idle. Each workload schedules 200 commands. Under load, the redraw programs above replace the last 12 Bash shells. Each writes 120 frames at 30 Hz or writes continuously for 4 seconds at saturation. The driver finishes by checking that all child processes are gone and the session list is empty.

```sh
PYTHONPATH=bench taskset -c 0,2,4,6 /usr/bin/python3 - <<'PY'
from pathlib import Path
from engines import server, bench
current = Path("target/release/gladtermd").resolve()
previous = None
for n, binary in [(50, previous), (50, current), (100, current), (100, previous)]:
    if binary is None:
        continue
    print(n, binary, flush=True)
    with server(binary, "alacritty") as (c, pid, home):
        sessions = bench.spawn(c, pid, n)
        bench.measure(c, pid, sessions, "idle")
        writers = list(sessions)[-12:]
        bench.painters(c, writers)
        bench.measure(c, pid, sessions, "hidden", writers)
        bench.measure(c, pid, sessions, "saturated", writers)
        bench.reap(c, pid, sessions)
PY
```

**Measurements**

The test ran on an i7-12700H with Rust 1.94.0 and Linux 7.0.0-38. The two source trees differed only in the input path and used identical build flags. The daemon, driver, and all PTYs shared the four physical cores listed above. Frequencies were unlocked, with samples as low as 400 MHz. Other workloads shared the machine. The one-minute system load average was 17.07 at the start and 23.84 at the end. RTT ends when the driver decodes the foreground shell's formatted result. Sends more than 20 ms behind schedule count as late. No GUI or plugins were loaded.

| PTYs and input path | Others idle, RTT p50 / p99 (ms) | 12 at 30 Hz, p50 / p99 (ms) | 12 saturated, p50 / p99 (ms) | Late sends at saturation | Scheduled send to completion p99 at saturation (ms) | Total frames at saturation |
|---|---:|---:|---:|---:|---:|---:|
| 50, queued | 3.08 / 6.11 | 4.71 / 16.00 | 22.60 / 44.11 | 199 | 576.26 | 8,844 |
| 50, direct | 5.21 / 31.69 | 7.30 / 42.23 | 12.80 / 47.54 | 33 | 72.87 | 7,692 |
| 100, direct | 5.99 / 22.25 | 4.24 / 36.65 | 4.99 / 9.71 | 0 | 10.42 | 18,508 |
| 100, queued | 4.92 / 14.81 | 5.91 / 40.86 | 16.15 / 37.95 | 123 | 295.75 | 11,212 |

With direct writes and 50 / 100 idle Bash shells, daemon PSS was 12,523 / 23,436 KiB and combined application PSS was 31,616 / 61,935 KiB. Daemon CPU time over 3 seconds was about 0.09 / 0.06 ms. With 12 writers at 30 Hz, daemon PSS was 43,637 / 54,552 KiB, combined application PSS was 159,960 / 191,160 KiB, and daemon CPU time was 1,035 / 895 ms. The FD count returned to 11 after each of the four runs.

**Trade-offs**

A shorter test with 50 PTYs ran only at saturation. It tested queued input, immediate retry on wakeup, and direct writes, then repeated the three in reverse order. Median foreground RTTs were 12.87, 20.15, 9.40, 8.11, 19.91, and 19.02 ms. Neither direct-write run had late sends.

Reducing the read size from 16 KiB to 2 KiB lowered p99 at saturation with 50 sessions from 41.57 to 16.78 ms, but raised p99 at 30 Hz from 10.63 to 22.70 ms. A full 3,992-byte redraw also needed at least two reads. We kept the original read size and removed only the input wait. Foreground queueing improved fairly consistently under saturation. Some idle and 30 Hz runs regressed, as did p99 at saturation with 50 sessions. Frame counts also varied widely. These data cannot establish a speedup under light load or a fixed upper bound on tail latency.

The [regression test](../tests/test_daemon.py) `test_enter_follows_all_pasted_text_even_when_the_pty_is_full` pauses reads in a raw-mode program, pastes 6,000 lines of Chinese text, and presses Enter. After resuming reads, it compares the file saved by the program byte for byte to verify that the keystroke stayed behind the queued input.

## Measuring input submission and echo separately

The [comparison script](daemon_latency.py) gives each daemon a separate temporary `HOME` and opens the requested number of PTYs on each. It alternates the load in A, B, B, A order. In these commands, `before` is the earlier release binary. Use the same engine and build flags and change one factor at a time. Replace the four CPU numbers with distinct physical cores on your machine, in order for the daemon, foreground Bash, test client, and all background writers. Each writer runs on a real PTY. No client fetches its screen during the measurement window.

```sh
taskset -c 0-7 /usr/bin/python3 bench/daemon_latency.py before target/release/gladtermd \
    --cpus 0 2 4 6 --sessions 100 --modes saturated hidden phased quiet
taskset -c 0-7 /usr/bin/python3 bench/daemon_latency.py before target/release/gladtermd \
    --cpus 0 2 4 6 --sessions 50 --painters 1 --modes saturated
```

- Each phase still runs 200 Bash commands. `input_ack_ms` measures the time from sending input until the daemon accepts it. Some bytes may still be queued. `after_ack_ms` measures the time from receiving that acknowledgment until the driver reads the formatted result. Both intervals include client and system scheduling delays. Their percentiles cannot be added. Each set reports p50, p95, p99, and the maximum, in that order.
- In `quiet`, writers stay idle. In `hidden`, they redraw 30 times per second on the same schedule. `phased` staggers those schedules evenly. In `saturated`, writers run continuously for 4 seconds. The output includes actual frames written by each program and `main_thread_runqueue_ms`, the time the main thread of the daemon, foreground Bash, and driver each spent runnable but waiting for a CPU over the whole run. CPU pinning neither reserves the cores nor locks their frequency. The results below come from a driver that pinned only the main thread of the daemon. Its worker threads could use the other CPUs. That thread handles all PTYs and connections.
- To investigate the regressions above, we first compared queued and direct input with 50 sessions and 16 KiB read buffers in both builds. At saturation, the median time from submission to visible output was 15.36 / 15.03 ms for queued input and 6.85 / 6.71 ms for direct writes. Of 200 commands, the number sent over 20 ms late fell from 142 / 153 to 1 / 15. With the other sessions idle, RTT p99 changed from 11.09 / 11.95 to 8.03 / 10.10 ms. The earlier idle regression did not recur. Synchronized redraws still produced long tails. The direct-write runs had RTT p99 of 14.90 / 22.89 ms, with input acceptance alone at 7.79 / 14.07 ms p99. Terminal rendering cannot explain all that delay.
- An experimental build read only 1 KiB while the PTY stayed ready and allowed 4 KiB after a wait. With 100 sessions and 12 saturated writers, RTT p50 fell from 8.05 / 8.36 to 3.22 / 4.48 ms. With 50 sessions and one writer, total frames across two runs fell from 26,882 to 19,650. We dropped the change because it cost too much throughput.
- With a fixed 4 KiB read size, one writer produced 20,066 frames over two runs. The 16 KiB build produced 20,802 in the same comparison. We also tried Tokio's `event_interval(1)` in the 4 KiB build. With 50 sessions and 12 saturated writers, p99 rose from 38.70 / 29.68 to 60.89 / 51.52 ms, and the daemon's cumulative wait for CPU rose from 324 / 277 to 815 / 431 ms. The results give no clear reason to shorten the polling interval.

### Sharing the reactor during redraws

The daemon now passes complete cursor moves and line erases to the terminal parser along with their text when there are no graphics or prompt markers to track. Reads still allow 16 KiB. After a read of at least 1 KiB, a PTY takes a shorter 1 KiB turn if another PTY produced output in the meantime.

With 50 PTYs and 12 writers on the same laptop, command RTT p95 changed from 6.01 / 7.78 to 4.85 / 6.83 ms at 30 Hz and from 10.20 / 9.32 to 7.67 / 5.30 ms at saturation. At 30 Hz both builds delivered all 1,440 frames per trial. At saturation total frames fell from 27,160 to 23,480. For a single saturated writer, two trials totaled 23,522 vs. 18,338 frames, but reversing the binary order gave 22,754 vs. 23,842. This tradeoff favors interactive latency under contention. It does not establish a throughput gain.

### Releasing read buffers while tasks are suspended

Each read still has a 16 KiB limit. Reading and parsing now happen in the same nonblocking callback, so the stack space is reusable as soon as the callback returns. There is no shared mutable buffer. Read and write ordering, voluntary yields, and draining on exit are unchanged.

The [daemon test](../tests/test_daemon.py) `test_foreground_typing_during_hidden_redraws_preserves_each_final_screen` types Chinese text in the foreground while four other PTYs redraw continuously. It then verifies the actual cursor position replies received by all four background programs, their exit status, and their final screens after they leave synchronized updates open.

The commands above compared two Alacritty release builds that differed only in buffer lifetime. Once the writers had started but before they began redrawing, daemon PSS fell from 12,611 to 11,788 KiB for 50 PTYs and from 23,388 to 21,766 KiB for 100 PTYs. That saves about 16 KiB per session, excluding application memory.

Slashes separate the two results for the same build in one interleaved comparison. The last row swaps the binaries and runs only `--modes saturated` to check the effects of run order and other workloads on the machine.

| Workload | Original RTT p99 (ms) | Revised RTT p99 (ms) | Original frames, both runs | Revised frames, both runs |
|---|---:|---:|---:|---:|
| 50 sessions, one saturated writer | 13.03 / 39.54 | 13.07 / 15.61 | 15,358 | 18,210 |
| 100 sessions, 12 writers at 30 Hz in sync | 41.12 / 26.03 | 36.60 / 12.00 | 2,880 | 2,880 |
| 100 sessions, 12 writers at 30 Hz staggered | 6.82 / 7.13 | 9.32 / 7.01 | 2,880 | 2,880 |
| 100 sessions, 12 saturated writers | 47.86 / 30.25 | 84.34 / 57.03 | 19,928 | 16,504 |
| 100 sessions, 12 saturated writers, reverse order | 13.39 / 10.59 | 13.69 / 14.32 | 37,400 | 39,160 |

Performance regressed markedly in the first saturation comparison. Foreground Bash also spent more time waiting for CPU in each phase, rising from 185 / 140 to 429 / 406 ms. In reverse order, it waited only 47–63 ms per phase. None of the four phases had late sends, and the PSS gap was still 1,625 KiB. In both comparisons, every continuous writer on the revised build completed at least 641 frames. Closing all sessions reclaimed the processes and session records and brought the daemon back to 11 FDs. The allocator still retained considerable memory.

The sole aim of this change was to save memory. The stack buffer may be zeroed again before each read, which could hurt p99 at saturation. These measurements do not establish an improvement in throughput or latency. Measuring the CPU cost requires another run with controlled power, frequency, and competing workloads.

### Revisiting the cost of each read

On 2026-12-14 we reran `daemon_latency.py` with the default Alacritty engine, 100 sessions, 12 writers, and `--cpus 0 2 4 6 --modes saturated`. Each row used two fresh daemons in A, B, B, A order. The first comparison also covered three lighter workloads.

The original installed build kept 16 KiB per async task. An intermediate build zeroed the same amount of stack space on every read. The final build uses the existing safe `rustix` read API to get a slice of the bytes actually written. The application code uses no raw pointers or `unsafe`. Disassembly confirmed that the intermediate build's 16 KiB `memset` was gone in the final build. Both keep the stack buffer only for the duration of a synchronous call.

| A vs. B | A RTT p99 (ms) | B RTT p99 (ms) | A frames, both runs | B frames, both runs |
|---|---:|---:|---:|---:|
| Original vs. intermediate | 18.47 / 20.01 | 25.20 / 20.29 | 24,440 | 18,616 |
| Intermediate vs. final | 18.27 / 28.77 | 21.92 / 18.29 | 19,416 | 21,208 |
| Final vs. original | 16.42 / 25.64 | 22.26 / 27.65 | 22,328 | 20,376 |

At the start of the last comparison, daemon PSS was 21,891 KiB for the final build and 23,827 KiB for the original installed build. The FD count returned to 11 after cleanup in every comparison.

A separate test on a raw PTY wrote `CSI 6 n` once, read the cursor position reply, and verified row 1, column 1 before sending the next query. Each build ran 4 rounds of 16,000 exchanges. Median daemon CPU times for the original, intermediate, and final builds were 1,352, 1,436, and 1,450 ms, respectively. These short exchanges showed no improvement. Scheduling delays and processing speeds varied widely between rounds. We kept the final build because it saves resident memory and removes the fixed cost of zeroing the buffer. A general reduction in input latency remains unproven.

## Plain output before and after the picture protocols

SIXEL, animations of the Kitty protocol and Unicode placeholders added checks to the path of all output. The [script](plain_output.py) prints the same text through one PTY of each build and alternates the builds after every round. A round ends when the shell has the terminal's reply to `CSI 6 n`. It needs under ten seconds.

```sh
taskset -c 2,4 /usr/bin/python3 -B bench/plain_output.py before/gladtermd after/gladtermd
```

The table shows the median daemon CPU time of 20 rounds in milliseconds, for three runs in a row on December 24, 2026. Each round prints 16,000 lines of 80 columns. The last two runs named the builds in the opposite order.

| Text | Bytes | `066369d2`, before | `89847832`, with pictures | `093cc303`, alpha.1 candidate |
|---|---:|---:|---:|---:|
| Links in plain ASCII | 1,312,000 | 26.5 / 16.9 / 18.1 | 25.7 / 18.9 / 19.3 | 26.4 / 16.4 / 19.4 |
| Chinese | 1,888,000 | 28.5 / 29.6 / 28.8 | 29.2 / 29.4 / 29.3 | 26.0 / 29.9 / 28.4 |
| Ten colors per line | 2,176,000 | 42.8 / 40.0 / 43.3 | 42.8 / 40.4 / 43.2 | 40.5 / 36.8 / 43.9 |

**There is no clear change.** The builds differ by less than the runs of one build. The middle half of the rounds often spread over 5 to 10 ms, so a difference of a few percent would not show. The median time until the reply was 23 to 50 ms and also showed no trend.

All three are release builds from GitHub's Ubuntu runners with the Alacritty engine. The test ran on an i7-12700H with Ubuntu 26.04 and Linux 7.0.0-38, limited to two performance cores that other programs could use too. The load average was 11 to 12 on 20 logical CPUs, and the CPU frequency was not fixed. The numbers cover the service only, not drawing in the window, and no picture was shown before the text.
