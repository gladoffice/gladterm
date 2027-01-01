# Comparing two terminal engines in the same gladtermd binary

**Engine choice.** For 50 terminals with scrollback, Ghostty deserves the next round of evaluation. Both engines returned all 760 requested lines of scrollback page by page. Daemon PSS was about 52 MiB for Ghostty and 133 MiB for Alacritty. For idle sessions that had never scrolled, Alacritty used about 5 MiB less. Ghostty was faster at plain output and CUP redraws but slower at processing dense OSC 8 links and extracting unshared full ASCII screens. Keep both backends available and check visible frame extraction and protocol differences before choosing a default.

**What to keep.** Share one immutable frame per revision and let clients reuse unchanged rows. On a screen with 3,745 styled runs, changing only the status line cut the replies for one scroll from 123,464 to 419 bytes. When all 40 rows changed, the savings were negligible. Even for a one-row change, the daemon still builds the entire page before comparing it. When most terminals are hidden, extracting visible frames on demand and avoiding duplicate exports makes more sense than keeping a GUI snapshot in memory for every session.

## Reproducing the tests

Run these commands from the repository root. The first build requires Linux x86-64, Rust, a C toolchain, curl, Python 3.12 or later and pip. The [build script](../scripts/build_ghostty.py) downloads the libghostty-vt 1.1.0 source, its dependencies and Zig 0.17.1. It builds with ReleaseFast, the baseline CPU target and SIMD, and links statically. To use an existing Zig installation, point `ZIG` at the compiler. Adjust the CPU numbers for your machine or omit `taskset`.

```sh
scripts/build_ghostty.py
cargo build --locked --release --features ghostty
taskset -c 12,13 /usr/bin/python3 -B bench/engines.py
taskset -c 13 /usr/bin/python3 -B bench/engines.py --paired
taskset -c 12,13 /usr/bin/python3 -B bench/engines.py --input
```

The [script](engines.py) selects Alacritty, Ghostty, Ghostty and Alacritty in that order from the same release binary. Each run gets a fresh private HOME, Unix socket and daemon process. The script writes one JSON record per line to stdout, with `run` marking each new run. The last two runs reverse the order of the link workloads and the order of full and incremental transfers. Use `--bin` to select a previously copied dual-engine binary. The script runs only its own real PTYs, skips user configuration and never visits URLs in the output.

The test host ran Ubuntu 26.04, Linux 7.0.0-38, Rust 1.94, Python 3.14.4 and Bash 5.3.9 on an i7-12700H. The daemon, child processes and driver shared logical CPUs 12 and 13. PSS apportions shared pages across processes. RSS counts shared resident pages in full. Both come from `smaps_rollup` and exclude kernel buffers. CPU figures use changes in `schedstat` runtime for live threads (the current driver uses the CPU clock of the process), measured separately for the driver, children and daemon. The tests exclude GUI, plugin, networked model and GPU costs.

**Builds under test.** The default matrix used a statically linked binary built after frame sharing was introduced and before the input revision change. Large builds for this project were paused, though other applications kept running. CPU frequency varied so much across runs that we added `--paired` to alternate fixed workloads on one core. By then the build included the input revision change and a fix for half-displayed wide characters when DCH deleted columns. Finally, `--input` tracked the long polling change. A later section explains how these changes affected the results. Rerunning the tests today includes all the fixes.

## Experimental controls

- **Equal scrollback.** In each of 50 Bash sessions at 100×40, the driver fills 40 rows, checks that the scrollback count is 0, writes the 41st line and continues to 800 lines. At each stage it samples memory before paging through every session. It checks sequence numbers, text, 80-column width, wrapping, offset, cursor position and the bold true-color rendering of Chinese text and the combining sequence `é`. During calibration, sending ED2 first caused Alacritty to push occupied rows into scrollback and allocate a large block early. The benchmark uses CUP to return to the upper left and overwrite existing text. It fails if scrollback starts nonempty. Alacritty's [screen clearing](https://github.com/alacritty/alacritty/blob/v0.17.0/alacritty_terminal/src/term/mod.rs) and [storage growth](https://github.com/alacritty/alacritty/blob/v0.17.0/alacritty_terminal/src/grid/storage.rs) explain the difference. alacritty_terminal 0.26.0 grows by at least 1,000 rows at a time. Since December 18, 2026 the daemon reserves scrollback in smaller stages, so a new run will not reproduce the memory jump at the first scrolled line.
- **Scrollback limits.** These results used the limits in place before December 18, 2026. Both engines now expose 4,000 lines. Ghostty keeps one page more. In the tested builds, Alacritty retained 1,000 lines. [Ghostty evicts whole pages](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/PageList.zig) and can discard several lines at once. The [adapter](../native/ghostty.c) configured 2,000 physical scrollback rows and 10,000,000 bytes for Ghostty, exposing at most 1,000 lines to the user. The test skips optional compaction. The 760-line test compares memory with identical content. The long streams compare only what users can scroll back to. The engines may allocate different amounts internally.
- **Sustained output.** One of those shells prints three 32,000-line files in succession. Each line contains 4 unique URLs. Plain text totals 2,624,000 bytes. Adding an OSC 8 target to each label brings the total to 6,976,000 bytes. Replacing OSC 8 with equal-length OSC 2 title updates controls for the byte count and number of control sequences, though the handlers still differ. After each file the script verifies the displayed text of every accessible scrollback line. The frame format used here omits OSC 8 targets.
- **Timing endpoint.** `cat` sends the file through a real PTY in raw mode, followed by CSI 6 n. Once Bash reads the terminal's reply indicating row 40, column 81, it writes to a private file. The driver checks the file every millisecond without requesting the grid. Wall time includes dispatch, process scheduling, file reads and completion notification. Daemon CPU excludes `cat` and Bash. Waiting for the cursor reply ensures parsing has completed, even when a write to the PTY buffer finishes earlier.
- **Redraws.** The driver closes the sessions, verifies cleanup and starts 50 new Bash shells using the [phase one workload](daemon.py). Frame generators replace 10 shells in place. The foreground shell is among the remaining sessions. Each 3,992-byte frame includes Chinese text, color and cursor positioning. Both the hidden and sampled groups schedule 10×120 frames at a target of 30 Hz. In the sampled group the foreground driver retrieves the other screens serially. In the saturated group 10 generators write as fast as possible for 4 seconds. Each group schedules 200 foreground inputs at 20 ms intervals. For each input the driver waits until a returned frame contains the unique text formatted by Bash. RTT starts at actual dispatch. Scheduled latency starts at the planned dispatch time. Dispatch counts as late after more than 20 ms in the queue. Percentiles use nearest rank, leaving only a few tail samples for p99.
- **Frame export.** The driver forces 120 full-screen reads of a static image. A fresh daemon avoids carrying over the allocator's high-water mark from the previous 50 terminals. A real PTY writes two pages, each with 39 rows of text that changes color every character and one status line, totaling 3,745 runs. Scrolling by ±40 rows switches between pages, advancing exactly one revision per step. For each transfer mode, the test runs 120 steps per case. One case changes only the status line. The other changes all 40 rows. RTT includes two local round trips, JSON decoding and any row merging. Byte counts cover the two replies only. Each step checks the number of updated rows and the status line. The final result is compared with a separate full page. Another 8 connections then warm up, hold delta baselines and switch back to full frames to measure the change in memory within the same process. The allocator affects how far resident memory falls afterward.

## How many copies of one screen do multiple clients keep?

**Preliminary test.** Both builds in this comparison used libghostty-vt 1.1.0 from the [Arch shared library](../scripts/fetch-ghostty-arch.sh). We ran `base_cost` in isolation with a screen containing 3,745 runs. The two scrollback pages differed by just one line. The table shows two separate processes, each measured from the point when all 8 additional connections had retrieved a full frame. Skipping the 120 timed reads as a warmup gave a different initial memory footprint from the full statically linked test matrix below.

| Implementation | Starting PSS (KiB) | 8 connections at one revision | 8 connections at different revisions |
|---|---:|---:|---:|
| One frame per connection (old implementation) | 4,980 | 10,744 | 10,744 |
| Shared frame per revision | 5,004 | 5,004 | 10,768 |

**Why memory changes.** [Session](../src/session.rs) keeps a weak reference to the latest frame. [Each client](../src/main.rs) holds at most one delta baseline. Clients at the same revision can reuse existing text and color buffers. Flat PSS after warmup still includes the frame itself. Stopping 8 clients one by one while alternating pages retained 8 distinct revisions and added 5,764 KiB to both PSS and RSS, even though only one line changed. The old implementation has been removed. The current script reproduces both reading patterns with frame sharing.

The [current limits](../src/screen.rs) allow up to 4,096 runs and 256 KiB of total text capacity per baseline. Exceeding either limit forces a full refresh next time. Color, container and allocator overhead is extra. These limits leave the total connection count unrestricted. If many observers routinely fall out of sync, compare sharing immutable rows with retaining only the latest two revisions and sending full pages to readers that fall behind. Use the same client count for both. Two cycles of reuse and release reveal only short-term residency and cannot rule out long-term leaks.

## Results from four runs

A1 and A2 are the first and second Alacritty runs. G1 and G2 are the Ghostty runs. Results appear in execution order. An external process read `scaling_cur_freq` for both cores about once per second. The one-minute load averages at startup were 21.30, 17.24, 17.06 and 14.30. Median sampled frequencies were about 500, 400, 2,300 and 800 MHz respectively, spanning roughly 400 to 3,000 MHz overall. **Each engine ran only twice, and frequency could swing sharply even within a run.** These latencies highlight risks to interactivity under specific workloads. The short batches on one core in the next section are better for comparing CPU work.

### 50 terminals

All values are daemon PSS in MiB. Each run verified 50×800 lines of mixed content. At the end of each long stream, all 1,000 lines of scrollback were accessible.

| Stage | A1 | G1 | G2 | A2 |
|---|---:|---:|---:|---:|
| No sessions | 1.45 | 1.59 | 1.52 | 1.52 |
| 50 idle Bash shells | 12.30 | 17.00 | 16.94 | 12.43 |
| Full screens, no scrollback | 12.47 | 19.99 | 19.87 | 12.60 |
| 1 more line per terminal | 129.27 | 21.12 | 21.07 | 129.40 |
| 760 scrollback lines per terminal | 132.69 | 51.79 | 51.73 | 132.81 |
| First 50 terminals closed after long streams | 133.29 | 18.35 | 18.36 | 133.44 |

The 50 idle Bash shells used another 30.99–31.04 MiB of PSS. The daemon consumed 0–0.07 ms of CPU time over 3 seconds. All prompts appeared within 94–550 ms of startup. With 760 lines of scrollback, daemon RSS reached 134.60–134.73 MiB for A and 53.64–53.70 MiB for G. The first scroll involved just 5,200 bytes of writes per engine across all terminals, yet A's PSS jumped by about 117 MiB. A's resident memory remained high after all child processes exited and the session list emptied. A single high-water mark cannot establish a leak. See the [allocator and repeated cleanup comparison](daemon.md). For many short sessions, changing how storage grows looks especially promising. See the [allocation batch experiment](../research/mux/README.md).

The full matrix with 8 extra connections agreed with the preliminary test. After warmup, two cycles of holding and releasing a shared frame showed no increase in PSS or RSS in any of the four runs. When each connection held a different revision, PSS and RSS each grew by 5,000–5,008 KiB.

### Long streams and interactivity

One PTY streamed each long file. Cells show wall time / daemon CPU time in ms. The OSC 2 and OSC 8 workloads had exactly the same byte count. In both Ghostty runs OSC 8 used more CPU than equal-length title updates.

| 32,000 lines | A1 | G1 | G2 | A2 |
|---|---:|---:|---:|---:|
| Plain text | 273 / 247 | 181 / 102 | 31 / 17 | 70 / 64 |
| OSC 2 | 670 / 636 | 462 / 416 | 105 / 83 | 189 / 172 |
| OSC 8 | 847 / 802 | 999 / 972 | 216 / 206 | 214 / 198 |

The redraw tests still transferred full screens. RTT and scheduled latency are p99 values in ms. The CPU column lists total CPU milliseconds for the daemon, managed programs and driver, in that order. The frame counts show background snapshot replies containing new content over total frames written by all generators. The hidden and saturated groups checked only the start and end, with no intermediate sampling.

| Run | Workload | Retrieved / written | CPU ms | RTT | Scheduled latency | Late / 200 |
|---|---|---:|---:|---:|---:|---:|
| A1 | hidden | 0 / 1,200 | 891 / 489 / 384 | 10.190 | 12.429 | 0 |
| A1 | sampled | 969 / 1,200 | 1,839 / 467 / 1,251 | 10.096 | 48.161 | 34 |
| A1 | saturated | 0 / 9,930 | 4,005 / 1,652 / 351 | 31.394 | 65.361 | 42 |
| G1 | hidden | 0 / 1,200 | 890 / 461 / 381 | 11.849 | 13.252 | 0 |
| G1 | sampled | 852 / 1,200 | 2,836 / 518 / 1,300 | 11.147 | 1,130.003 | 199 |
| G1 | saturated | 0 / 19,498 | 4,001 / 2,848 / 343 | 16.502 | 37.228 | 3 |
| G2 | hidden | 0 / 1,200 | 187 / 116 / 87 | 4.600 | 4.707 | 0 |
| G2 | sampled | 1,170 / 1,200 | 684 / 125 / 315 | 3.681 | 4.457 | 0 |
| G2 | saturated | 0 / 122,634 | 3,998 / 2,992 / 68 | 2.684 | 3.139 | 0 |
| A2 | hidden | 0 / 1,200 | 298 / 180 / 141 | 4.853 | 7.440 | 0 |
| A2 | sampled | 1,032 / 1,200 | 947 / 245 / 663 | 5.055 | 5.745 | 0 |
| A2 | saturated | 0 / 23,210 | 4,035 / 1,542 / 154 | 9.935 | 11.166 | 0 |

In G1 with serial sampling, p99 was just 11 ms from dispatch to visible result but exceeded 1 second from the scheduled start. The foreground driver had to retrieve the other 10 screens in sequence, delaying dispatch. The delay disappeared in G2 at a higher CPU frequency. This favors scheduling foreground input separately from background reads. The engine alone cannot account for the entire delay. Saturation windows lasted about 4.02–4.18 s. Actual write rates were 9.04, 18.09, 116.25 and 21.84 MiB/s respectively. Frame counts varied under saturation, so these runs cannot compare fixed amounts of work or tell us the actual screen refresh rate.

### Costs and benefits of row deltas

Each arrow shows the change from full-screen transfers to row deltas. CPU time covers 120 scrolls and RTT is the p99 per scroll, both in ms. Every step checked the updated row count and status line. The final merged page matched an independent full snapshot.

| Rows changed | Run | Daemon CPU | Driver CPU | RTT p99 |
|---|---|---:|---:|---:|
| 1 | A1 | 1,447 → 1,083 | 1,609 → 99 | 37.11 → 12.31 |
| 1 | G1 | 259 → 217 | 268 → 16 | 6.31 → 2.58 |
| 1 | G2 | 251 → 254 | 254 → 17 | 6.11 → 2.57 |
| 1 | A2 | 1,000 → 926 | 1,105 → 70 | 22.78 → 10.88 |
| 40 | A1 | 1,266 → 1,204 | 1,394 → 1,299 | 31.49 → 26.60 |
| 40 | G1 | 234 → 259 | 239 → 260 | 5.99 → 6.15 |
| 40 | G2 | 249 → 262 | 262 → 267 | 5.92 → 6.48 |
| 40 | A2 | 891 → 848 | 980 → 914 | 21.42 → 21.57 |

Changing one row reduced the replies from 123,464 to 419 bytes in all four runs. Most savings came on the client side. Daemon CPU fell by much less, if at all. When the entire page changed, both paths sent 123,426–123,427 bytes and neither was consistently faster. A useful next experiment would have the engine flag potentially dirty rows and check when unchanged rows are safe to reuse, especially during scrolling, palette changes and synchronized updates. Keep full transfers available when reuse is rare.

## Short batches on one core to separate input processing from frame export

To reduce the effects of CPU frequency changes across the four runs, `--paired` puts two independent statically linked daemons, one real PTY each and the driver on logical CPU 13. For each workload it warms up both engines and compares the complete row data of their visible grids. Each batch exercises one instance at a time, alternating AB and BA over 8 pairs. Other builds had resumed by then. All 15 external frequency samples, taken once per second, were about 400 MHz. Frequency could still have varied between samples. These results show the direction of the difference, but absolute latencies may vary on other hosts.

### PTY writes timed through the cursor reply

Each batch contains 2,000 lines or 60 frames. Text and title updates use the same generator as the long streams above. The redraw batch appends 71 periods to leave the cursor in the same position. The table shows median daemon CPU time over 8 batches, including PTY I/O, parsing, grid maintenance and the reply. No frames were exported during timing. Ratios are calculated within each pair before taking the median.

| Workload | Bytes per batch | A ms | G ms | G / A | Ratio range over 8 pairs |
|---|---:|---:|---:|---:|---:|
| Plain URL text | 164,000 | 20.72 | 7.62 | 0.363 | 0.347–0.431 |
| Same text with OSC 2 | 436,000 | 56.09 | 29.27 | 0.530 | 0.505–0.549 |
| Same text with OSC 8 | 436,000 | 68.28 | 83.18 | 1.225 | 1.114–1.276 |
| Redraw with Chinese text, color and CUP | 239,591 | 27.81 | 15.96 | 0.575 | 0.543–0.597 |

**Findings.** All 8 pairs agreed on which engine was faster for each workload. Ghostty led on large volumes of plain output and hidden TUI redraws. Alacritty led when the stream included actual hyperlink targets. Input length alone cannot explain the difference. If tool call logs are a product priority, first measure how common OSC 8 is in real workloads. This test covered neither link clicks nor real tool calls and cannot identify a particular internal function as the cause.

### Screen reads with and without frame sharing

Each screen contains 39×96 cells of body text and 80 periods on the last row. Each batch reads the ASCII screen 16 times and the Chinese and per-character color screens 4 times each. The measured client always requests full JSON. A second connection alternates between an ordinary read and holding a delta baseline for the same revision. Holding the baseline lets the daemon reuse the immutable frame it already built. Both cases still require full encoding, a socket round trip and client decoding. The order of the shared and unshared cases reverses every two pairs.

Timings are CPU ms per request, with A first and G second in each cell. Each column uses its own median. Estimated extraction cost is the median of the paired differences between unshared and shared CPU time. It includes construction, allocation and deallocation and may reflect cache effects. It cannot isolate FFI, string generation and color conversion costs precisely.

| Body | Bytes per screen | Daemon, unshared | Daemon, shared | Estimated extraction cost | Driver, unshared |
|---|---:|---:|---:|---:|---:|
| ASCII | 5,323 | 0.758 / 1.759 | 0.200 / 0.183 | 0.560 / 1.576 | 0.601 / 0.615 |
| Chinese text | 65,656 | 6.403 / 7.216 | 1.268 / 1.224 | 5.165 / 5.974 | 8.361 / 8.588 |
| Per-character color | 123,493 | 11.858 / 12.530 | 2.105 / 2.079 | 9.711 / 10.433 | 13.281 / 13.341 |

A separate batch made 32 requests using an unchanged sequence number. Both engines returned just 13 bytes per request. Median CPU time per request was about 0.095–0.100 ms for the daemon and 0.252–0.276 ms for the driver. This gives a reference for a short request and reply. For forced full screens without sharing, the median paired G / A daemon CPU ratios were 2.33, 1.124 and 1.075 respectively. With a shared frame available, they were 0.934, 0.978 and 1.009.

**Findings.** Extracting a full screen from the engine when no frame is shared accounts for much of the difference between implementations. With per-character colors, text segmentation and JSON processing are also expensive for both engines. The next comparison should test exporting rows in batches and reusing immutable rows while preserving scrollback content and colors. Continue to measure first reads separately from reads that reuse another client's frame. Python driver costs tell us little about the GPUI client.

## When input revisions cause redundant frames

`--input` runs 50 separate printf commands in the same Bash shell. Before each command the driver pauses for 20 ms and takes a snapshot. It then sends the input and immediately starts a long poll with the old sequence number, waiting up to 250 ms per poll. A command counts as complete only when its formatted marker appears. The test counts every reply containing screen content up to and including the frame that shows the marker. A frame counts as unchanged when its rows match those in the snapshot taken before input.

| Statically linked build | A total frames / unchanged frames | G total frames / unchanged frames |
|---|---:|---:|
| Build used for the four-run matrix | 70 / 0 | 69 / 0 |
| Revision advances on nonempty input (single-core tests) | 101 / 40 | 110 / 46 |
| [After changing the long poll condition](../src/session.rs) | 65 / 0 | 66 / 0 |

**Impact.** Advancing the revision when nonempty input enters the queue helps reject a repeat paste based on stale state. Even without an explicit wakeup, a client polling immediately after sending input could first receive an unchanged screen. The final long polling logic tracks the last display change separately from the current revision and waits for output or a timeout. All 50 commands completed on each engine, with no redundant frames in this run. Programs that disable echo and stay silent for long periods may behave differently.

The four runs above retain the redraw and saturation tail latencies observed before the fix. We did not remeasure saturation tail latency on the final build. The timed scrollback and row delta tests did not depend on long polling immediately after input. The single-core output test used CSI replies and the screen reads used zero wait, so both avoided this difference. A separate DCH fix handles wide characters split by a column deletion. These streams never deliberately issue such a deletion, so the benchmark cannot verify that fix. The single-core screen reads already include the new per-cell check.

## Open decisions

- The memory trade-off reverses depending on whether most sessions sit at empty prompts or build up scrollback. Before choosing a default, obtain user permission to collect distributions of scrollback length and update frequency with all session content removed.
- On the same target machines, revisit Alacritty with an improved scrollback allocation strategy if real TUIs use OSC 8 frequently, many screens are visible or batch extraction still leaves Ghostty behind. If most sessions have long scrollback and frequent background redraws, Ghostty warrants broader compatibility testing.
- The comparison covers fixed dimensions, real Linux PTYs and local JSON only. It leaves out long runs, remote networks, ConPTY, host graphics stacks and full control protocol coverage. Consider the [replay experiments](../research/replay/) and [GUI measurements](desktop.md) alongside throughput before choosing a production engine.

## Phase 6 · Foreground fairness with 100 PTYs

This phase used a statically linked dual-engine build with fixes for input revisions, redirected job exits and long lines in canonical input mode. The earlier experiments above explain why the changes were needed. Each run starts 100 fresh Bash sessions at 100×40. In 12 of them, `exec` replaces Bash with a Python process that writes colored Chinese text and cursor positioning sequences. The remaining shells include the foreground session. These 12 processes simulate redraws without running actual coding agents. Both engines use the same binary in A, G, G, A order. The last two runs reverse the workload order after `quiet`. Tests ran on logical CPUs 12 through 15 with variable frequency and a separate long-running experiment in the background at low priority.

```sh
taskset -c 12,13,14,15 /usr/bin/python3 -B bench/engines.py --foreground
```

The [measurement function from phase one](daemon.py) schedules 200 foreground Bash commands at 20 ms intervals, waiting for each formatted result to appear. Each set of percentiles covers 200 independent commands. In `quiet`, the redraw processes stay idle. In `hidden`, 12 generators each target 30 Hz and the driver skips intermediate frames. In `observed`, the generators send the same input while a separate thread on its own connection attempts 30 reads per second per generator. In `saturated`, the generators write without rate limits and the driver skips intermediate frames. The last three groups each last about 4 seconds. At fixed rates each process wrote all 120 frames of 3,992 bytes each. The driver verified the final counts in every group. The tests exclude the GUI, plugins, GPU, keyboard and display scanout.

| Run | Workload | RTT p50 / p95 / p99 ms | Scheduled p99 ms | CPU ms for daemon / children / driver | Updates read / frames written |
|---|---|---:|---:|---:|---:|
| A1 | quiet | 1.99 / 2.56 / 3.23 | 3.87 | 211 / 103 / 205 | 0 / 0 |
| A1 | hidden | 2.18 / 4.20 / 5.38 | 5.74 | 476 / 281 / 213 | 0 / 1,440 |
| A1 | observed | 4.17 / 7.40 / 8.40 | 9.26 | 1493 / 390 / 1100 | 1,163 / 1,440 |
| A1 | saturated | 12.95 / 17.57 / 21.68 | 33.56 | 4023 / 1665 / 291 | 0 / 14,636 |
| G1 | quiet | 4.54 / 6.88 / 8.55 | 8.85 | 569 / 162 / 345 | 0 / 0 |
| G1 | hidden | 5.84 / 9.03 / 11.14 | 13.26 | 965 / 509 / 402 | 0 / 1,440 |
| G1 | observed | 6.79 / 12.51 / 15.30 | 35.44 | 2777 / 461 / 1347 | 1,219 / 1,440 |
| G1 | saturated | 6.82 / 7.98 / 8.39 | 10.37 | 4068 / 3126 / 245 | 0 / 33,580 |
| G2 | quiet | 3.96 / 5.19 / 6.12 | 7.25 | 510 / 144 / 298 | 0 / 0 |
| G2 | saturated | 6.69 / 9.77 / 11.15 | 12.38 | 4035 / 3089 / 241 | 0 / 33,196 |
| G2 | observed | 5.36 / 9.21 / 12.30 | 12.71 | 2191 / 391 / 1109 | 1,131 / 1,440 |
| G2 | hidden | 4.63 / 7.19 / 11.34 | 13.43 | 771 / 420 / 342 | 0 / 1,440 |
| A2 | quiet | 3.05 / 4.40 / 5.41 | 8.28 | 316 / 153 / 311 | 0 / 0 |
| A2 | saturated | 12.53 / 16.78 / 18.82 | 20.55 | 4104 / 1753 / 296 | 0 / 14,988 |
| A2 | observed | 4.95 / 9.08 / 11.18 | 13.41 | 1709 / 446 / 1260 | 1,142 / 1,440 |
| A2 | hidden | 3.46 / 7.00 / 8.48 | 9.38 | 748 / 428 / 350 | 0 / 1,440 |

On this machine both A runs had lower p99 latency in `quiet` and `hidden`. Both G runs had lower foreground RTT p99 under saturation while writing more data. Both engines used about one full core under saturation. The number of frames generated depended on processing throughput, so the workload varied. In `observed`, one run recorded 15.30 ms RTT p99 and 35.44 ms scheduled p99. This experiment has no run with the same reads on the foreground connection, so it does not show whether the separate reader helps. The UI thread did not drive screen reads here, so these numbers cannot predict keypress-to-pixel latency.

At the end of `observed`, daemon PSS was 53.62–53.69 MiB for A and 33.06–33.27 MiB for G. Managed processes used another 185.66–187.44 MiB, including Python interpreters and pregenerated frames. At the end of every run all 100 PTY processes were gone and daemon file descriptors fell from 211 to 11. Scrollback lengths varied in this test. Use the 50-shell test with equal scrollback for memory comparisons.
