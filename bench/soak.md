# Resource cleanup after load spikes and failures in a long-running daemon

[soak.py](soak.py) starts a private gladtermd on Linux using Alacritty by default. It keeps the same 50 PTYs open at 100×24, grows to 100 PTYs each cycle, then returns to the original 50. Compare daemon PSS, file descriptors and child processes each time the count drops back to 50. A short run exercises the test cases and cleanup. Detecting sustained memory growth takes a longer series.

## Starting and stopping a run

Build the default release from the repository root, then choose the two-cycle smoke test or the 8-hour run. For Ghostty, follow the [VT build instructions](../docs/vt.md) to build a release with both engines and append `--engine libghostty` to the driver command.

```sh
cargo build --locked --release
/usr/bin/python3 -B bench/soak.py --seconds 24 --period 12 --log smoke
/usr/bin/python3 -B bench/soak.py
```

From another terminal, check the process IDs and the two most recent samples at any time. Logs are separate for each engine and run name. Use `--log candidate` to test a new build with the same engine while preserving the original `long` log.

```sh
head -n 1 target/soak/alacritty-long.jsonl
tail -n 2 target/soak/alacritty-long.jsonl
```

To stop early, press **Ctrl+C** in the terminal of the driver. Do not use the process IDs in the log for this, because another program can have them after the run. The driver finishes the current cycle, closes the persistent sessions, records `drained`, waits for the daemon to exit and writes `stopped`. A run that reaches its time limit ends with `finished`. On an exception, the driver terminates the daemon and writes `failed`. If the driver is forcibly killed, the Linux parent-death signal tells the daemon to exit. There is no normal shutdown record in that case.

The default cycle lasts 60 seconds. Timing starts when the first 50 PTYs are ready. The maximum duration is 28,800 seconds and the minimum interval is 10 seconds. Each run locks its log exclusively and clears it on startup. The log holds two numeric summaries per cycle plus startup and shutdown records. Both the daemon and the driver run at reduced scheduling priority. The daemon uses a temporary directory, a copy of the binary, a private Unix socket and an explicit set of environment variables. Bash skips personal configuration and leaves no history file. The workload uses only local PTYs and sockets, with no GUI, networking or live AI requests.

## Checks in each cycle

- The persistent group consists of 47 interactive Bash shells, one Bash shell for single keystrokes, one for scrolling and a Python redraw program. The controller reconnects each cycle and checks that session IDs still map to the same PIDs and idle terminals retain their revisions.
- The driver starts another 50 interactive Bash shells and records `peak` once all prompts appear. The redraw program sends 12 frames at a target of 30 Hz. The driver checks the Chinese text, column widths and foreground colors in 23 rows of the final frame. A fresh connection requests a delta using a previous nonzero revision. The response must match the full final frame on the original connection.
- Another reader sends 160 screen requests in a burst, then stops reading to trigger the daemon's 5-second write timeout. The driver checks that the connection closes after 1 to 159 complete replies. Meanwhile, it sends six single-byte keystrokes to the foreground shell. Bash disables terminal echo and prints each key's sequence number and character for the driver to check on screen. For the rest of the cycle the driver sends another key roughly every 5 seconds. The revision must advance, though updates may coalesce.
- The scrolling session writes 4,040 numbered lines and an end marker. Scrolling up 4,040 lines must stop at offset 4,000, the scrollback limit. The oldest 24-row page must contain exactly lines 19 through 42 of the current cycle. With the default engine the driver also fetches a search snapshot and verifies its first line, end marker, revision and viewport. Returning to the bottom must restore the entire original page.
- One temporary Bash shell exits with status 7 and another sends itself SIGKILL. The exit status in the final frame must match the session list. The driver starts a replacement shell, checks its formatted output and closes the temporary group. It verifies that every closed PID has disappeared from /proc, the remaining PIDs account for all daemon children and the file descriptor count matches the initial count for this number of sessions. The daemon may use one extra thread briefly while it returns free heap pages. It records this sample as `steady`. Only processes inside PTYs experience the simulated failures. The daemon keeps running so we can track its memory use.

## Reading the results

`daemon_pss_kib` and `daemon_rss_kib` come from `smaps_rollup` in /proc. `children_pss_kib` reports the combined PSS of processes inside the PTYs separately. When comparing early, middle and late `steady` samples, allow time for keystroke output and scrollback to accumulate and the allocator to warm up. PSS apportions shared pages across processes, so other processes can affect the measurements. Check whether later cycles reuse pages that remain resident after sessions close.

`gladterm_tree_cpu_ms` sums user and kernel time for the daemon and its live and reaped children. Clock ticks in each process's `stat` file limit precision. `driver_cpu_ms` measures the driver's process CPU time. Divide the change across a sampling window by elapsed wall time in milliseconds to estimate the fraction of one logical core used. Each `steady` record's `rtt_ms` gives the median, p95, p99 and maximum time from keystroke to visible result for the six timed keys in that cycle. With so few samples the last three values coincide. Averaging the p99s across cycles would give an unreliable estimate of p99 for the whole run.

## Two 8-hour runs with the default Alacritty daemon on 2026-12-14

These builds retained 1,000 rows of scrollback and each cycle printed 1,040 lines. Current builds retain 4,000, so compare memory only between runs with the same limit.

The original installed build started at 00:45:42 Paris time and the final installed build at 01:11:12. Both runs used `taskset -c 12-15 /usr/bin/python3 -B bench/soak.py`, adding `--log candidate` for the new build. Each driver copied its executable at startup. The runs overlapped for most of their duration, with the load spikes about 30 seconds apart each minute. We stopped a separate intermediate build after cycle 10. It reaped all 561 processes and is excluded from the table.

| Metric | Original build | Final build |
|---|---:|---:|
| Elapsed seconds through daemon exit | 28,804.047 | 28,801.180 |
| Cycles from 50 → 100 → 50 sessions | 480 | 480 |
| PTY leaders started / reaped | 24,531 / 24,531 | 24,531 / 24,531 |
| Foreground keystroke results verified | 7,680 | 7,680 |
| Stalled readers disconnected on time | 480 | 480 |
| Median of the third-fastest of 6 timings per cycle (ms) | 2.34 | 2.34 |
| Slowest keystroke (ms) | 38.625 | 68.908 |
| Cycles with a maximum above 50 ms | 0 | 1 |
| CPU seconds for daemon and PTY processes | 733.22 | 723.30 |
| Driver CPU seconds | 146.85 | 146.53 |
| Daemon PSS immediately after closing all sessions (KiB) | 29,561 | 27,722 |

Both daemons had one thread at every sample. File descriptor counts held at 111 for 50 sessions and 211 for 100. After all sessions closed, both returned to the starting count of 11 and total child PSS fell to zero. Each stalled reader received 49 complete replies. All checks of Chinese text in final frames, scrollback searches and process exits passed. The new build's process tree averaged about 2.51% of one logical core, including the shells and redraw program.

Each cell gives the median of 60 daemon PSS samples per hour, in KiB. In the last hour the new build used 1,840 KiB less than the original at 50 sessions. Each cycle's 50-session sample follows the load spike and scrolling, so the allocator may still hold unused pages. Subtracting the two levels cannot tell us the cost of a new session.

| Sample | Hour 1 | Hour 2 | Hour 3 | Hour 4 | Hour 5 | Hour 6 | Hour 7 | Hour 8 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Original, 50 | 31,865 | 31,887 | 31,892 | 31,897 | 31,895 | 31,895 | 31,894 | 31,893 |
| Final, 50 | 29,802 | 29,949 | 29,949 | 30,056 | 30,054 | 30,054 | 30,053 | 30,053 |
| Original, 100 | 31,868 | 31,890 | 31,894.5 | 31,900 | 31,899 | 31,898 | 31,897 | 31,897 |
| Final, 100 | 29,805 | 29,952 | 29,952 | 30,059 | 30,058 | 30,058 | 30,057 | 30,057 |

We saw no sustained growth in the last four hours. This observation covers only the daemon under this workload. Each run timed 2,880 keystrokes, ending when the controller received the updated Bash screen. The new build peaked at 68.908 ms in cycle 386. The samples are insufficient to explain that outlier. Both runs shared a host with other workloads, so the results cannot establish a latency improvement or rule out leaks. The [100-tab test in a real window](desktop.md#100-tabs-with-gpui-and-the-default-alacritty-daemon) and [Wayland keypress-to-pixel test](../research/display/README.md#from-keypress-to-first-visible-echo) are separate measurements.

## MVP memory use after closing all sessions

A 120-second MVP test ran in 10-second cycles with 72 foreground keystrokes and 12 round trips from 50 sessions to 100 and back. It created and reaped 663 child processes. The daemon remained single-threaded. File descriptors rose from 11 to 211 and returned to 11 after all sessions closed. PSS rose from 3,297 KiB at startup to 22,154 KiB immediately after closing the sessions. The 8-hour Ghostty results below come from an earlier build.

To distinguish memory in use from pages retained by the allocator, we used a temporary build to collect glibc's `malloc_stats()` and time `malloc_trim(0)` with the session list empty. Across three cycles of opening and closing 100 Bash shells each, Ghostty had 143,344–150,448 bytes of heap in use. After a manual trim, PSS was about 4 MiB for Ghostty and 2.5 MiB for Alacritty. Each trim took about 3–7 ms. Heap statistics cover only some process mappings, so these results cannot rule out leaks.

**Current policy.** On Linux with glibc, closing any session or clearing its scrollback schedules a heap trim after 3 seconds. Another close or clear starts the 3 seconds again. Starting a session does not cancel the trim. Open sessions can now also return spare storage after [a quiet interval](daemon.md#quiet-scrollback). Each sweep that compacts grids asks glibc to release pages once on a worker thread. This keeps the scan off the PTY reactor, though allocator locks can still delay it. The measurements below come from an earlier build that trimmed only after the last session closed and canceled the trim when a session started. In current builds the sample with the reopened shell is also taken after the time of a trim. The driver does not see whether the trim has finished.

```sh
taskset -c 0,2,4,6 /usr/bin/python3 bench/engines.py --reclaim
```

The [comparison script](engines.py) starts 100 Bash shells at 100×40 in a release build with both engines. It closes them all, checks that their processes have exited and immediately opens one more. It runs two calculations, one on each side of the scheduled trim time. It then closes the last shell, samples memory after 3.5 seconds and starts a fresh Bash shell to compute 77. Use `--bin PATH` to test a build without idle trimming. The table shows daemon PSS in KiB.

| Engine | Reopen one shell immediately and wait 3.5 s | Close the last shell | Leave idle for 3.5 s |
|---|---:|---:|---:|
| Alacritty, original | 23,479 | 23,479 | 23,479 |
| Alacritty, idle trim | 23,640 | 23,640 | 2,572 |
| Ghostty, original | 31,141 | 31,133 | 31,133 |
| Ghostty, idle trim | 30,965 | 30,215 | 3,682 |

## Short run results

The short run lasted 24 seconds with a 12-second period. All 14 keystrokes produced visible results across two load spikes. Both slow readers received 49 complete replies before disconnecting. The run started 153 PTYs including warmup and replacements. All 153 PIDs were gone by the end. In another run we sent SIGTERM to the driver after the first cycle. It reaped all 102 PIDs and ended with `stopped`.

| Sample | PTYs | Daemon FDs | Daemon PSS (KiB) | Total PTY process PSS (KiB) |
|---|---:|---:|---:|---:|
| After warmup | 0 | 11 | 3,142 | 0 |
| Persistent group ready | 50 | 111 | 12,364 | 33,580 |
| First peak | 100 | 211 | 21,755 | 63,810 |
| After first cleanup | 50 | 111 | 22,740 | 33,957 |
| Second peak | 100 | 211 | 22,959 | 64,249 |
| After second cleanup | 50 | 111 | 23,612 | 33,965 |
| Persistent group closed | 0 | 11 | 21,701 | 0 |

## Earlier 8-hour run with Ghostty

On 2026-12-13 at 02:30:29 UTC we started a run on Ubuntu x86-64 using Ghostty in a dual-engine build. It ran continuously for 28,800.212 seconds. The driver and daemon both exited normally. These results exclude two earlier, shorter runs. The first received SIGTERM after about 502 seconds for unknown reasons and reaped 510 processes over 9 cycles. We stopped the second to switch to a corrected daemon after 18 cycles and 969 reaped processes.

- The run completed 480 cycles from 50 sessions to 100 and back to 50. It reaped all 24,531 PTY leaders, including the shells that exited, those forcibly killed and their replacements. Every sample showed a single daemon thread. File descriptor counts stayed at 111 and 211 for the two session counts, then fell from 111 to the post-warmup baseline of 11 when all sessions closed. All 480 slow readers disconnected after receiving 49 complete replies each.
- All 7,680 keystrokes produced the expected sequence number and character. Only the 6 keys sent during redraws in each cycle were timed, for 2,880 timings in all. The median of each cycle's third-fastest time was 1.443 ms. The slowest key took 57.937 ms and 3 cycles peaked above 50 ms. Timing ended when the controller read the updated Bash screen. It included the request, parsing and screen retrieval, and excluded display presentation.
- The daemon and PTY processes used about 190.24 CPU seconds in total, averaging about 0.66% of one logical core. The driver used another 37.816 CPU seconds. The workload was mostly idle or slow typing, so these figures tell us little about CPU use during sustained full-speed redraws.

The table shows median PSS in KiB for 60 samples per hour at each session count. Child PSS sums all processes inside the PTYs at that count, excluding the driver.

| Hour | Daemon at 50 | Children at 50 | Daemon at 100 | Children at 100 |
|---:|---:|---:|---:|---:|
| 1 | 24,366 | 34,556 | 24,559 | 64,748 |
| 2 | 25,179 | 33,300.5 | 25,372 | 64,438 |
| 3 | 25,927 | 33,015 | 26,126 | 64,141.5 |
| 4 | 26,023 | 33,066 | 26,222 | 64,164 |
| 5 | 26,119 | 33,014.5 | 26,316 | 64,101 |
| 6 | 26,166 | 33,169 | 26,362 | 64,284 |
| 7 | 26,216 | 33,169 | 26,414 | 64,295 |
| 8 | 26,268 | 33,169 | 26,466 | 64,297.5 |

The highest daemon PSS sample was 26,490 KiB. After returning to 50 sessions in cycles 240 and 480, PSS was 26,071 and 26,292 KiB respectively, a rise of 221 KiB over the last 4 hours. In the separate redraw experiment below, input echo added about 192 KiB over the same interval. The difference is 29 KiB. These runs give a sense of scale, but we cannot apportion the residual precisely among the allocator, shared pages and unreleased objects.

After all sessions closed and before the daemon exited, it still held 21,818 KiB of resident memory, up from 3,201 KiB idle after warmup. That matters for a long-running service that drops back to a handful of sessions after a peak. The test confirmed that processes and file descriptors were reclaimed. It cannot establish that all memory was returned or rule out long-term leaks. We need separate memory budgets for scrollback, terminal state and client frames, plus direct measurements of active allocator bytes and resident pages after larger peaks.

## Separating scrolling costs from repeated session startup and shutdown

From cycle 9 to cycle 121 of the long run, the cumulative foreground key count rose from 134 to 1,926. Daemon PSS on returning to 50 sessions rose from 24,055 to 25,591 KiB, about 14 KiB per cycle. One possible cause was the foreground shell adding a line of output for every key. To test this, the [isolated comparison](echo_history.py) starts a fresh Ghostty daemon and one 100×24 Bash shell for each variant. Both send 8,192 keys one at a time and verify the unique formatted response to each. The only command change replaces line-by-line output with a carriage return and overwrite of the current line. Neither variant adds temporary sessions, slow readers or redraw processes.

```sh
/usr/bin/python3 -B bench/echo_history.py
```

| Cumulative keys | Scrollback lines with newlines | PSS with newlines (KiB) | PSS with overwrite (KiB) |
|---:|---:|---:|---:|
| 128 | 106 | 2,847 | 2,874 |
| 512 | 490 | 3,159 | 2,874 |
| 1,024 | 1,000 | 3,563 | 2,874 |
| 1,920 | 1,000 | 4,275 | 2,874 |
| 2,304 | 1,000 | 4,591 | 2,874 |
| 3,072 | 1,000 | 4,639 | 2,874 |
| 4,096 | 1,000 | 4,687 | 2,874 |
| 8,192 | 1,000 | 4,686 | 2,874 |

Over the same increase of 1,792 keystrokes, the single scrolling session added 1,428 KiB. The overwrite variant showed no growth at these sample points. Physical page allocation continued after accessible scrollback reached 1,000 lines. [GladTerm's Ghostty settings](../native/ghostty.c) leave room for whole-page eviction. This comparison suggests that echoed output accounts for most of the early growth in the long run. Other sessions, the allocator and the workload may still have long-term effects.

### Redraw programs can also create scrollback

Memory continued to change slowly in the main test after growth in the keystroke experiment tapered off. We ran `/usr/bin/python3 -B bench/echo_history.py --paint` to start two fresh daemons in parallel. Each ran only the redraw program from the long test. The sole difference was setting `stty echo` or `stty -echo` before launch. Both received the same 480 commands, drew 12 frames per command at the original rate and checked the final sequence number and scrollback length. Both processes stayed alive throughout, so compare the changes within each run.

| Commands | Scrollback with echo | PSS with echo (KiB) | Scrollback without echo | PSS without echo (KiB) |
|---:|---:|---:|---:|---:|
| 1 | 0 | 1,848 | 0 | 1,998 |
| 120 | 119 | 1,947 | 0 | 1,999 |
| 240 | 239 | 2,043 | 0 | 1,999 |
| 360 | 359 | 2,135 | 0 | 1,999 |
| 480 | 479 | 2,235 | 0 | 1,999 |

Each redraw left the cursor on row 24. When the next command sent a number and a carriage return, terminal echo scrolled the screen up one line. PSS rose by 387 KiB with echo enabled and just 1 KiB with echo disabled. Even a program that redraws entirely in place can create scrollback indirectly through input echo. Writing to the same coordinates is no guarantee of constant memory use.
