# What does scrollback compression cost on first access and resize?

**Keep the current scrollback limits in [gladtermd's Ghostty adapter](../../native/ghostty.c).** Avoid full compression when reading from the PTY, exporting frames, or resizing a window interactively. Under memory pressure, start with incremental compression for sessions that have been out of view the longest. Give other sessions time to process input between steps.

**Incremental compression saved about 8.6 MiB of proportional set size (PSS)** in a single process that retained all 12,000 colored, multilingual records. On this machine at reduced clock speed, narrowing the window decompressed every page. Reflow and the render state update took 141 ms, compared with 54 ms in the uncompressed control. Frequent handoffs between windows of different widths can undo the savings. The service has yet to adopt this scheduling strategy. The measurements cover only the engine.

## Reproducing the benchmark

Run these commands from the repository root on Linux x86-64 with the system GCC, Python 3, taskset, curl, GNU tar, and zstd. The first command extracts the Arch packages only into the repository's build directory. Skip it if they're already there. Replace 14 with a logical CPU available to your process.

```sh
scripts/fetch-ghostty-arch.sh
research/history/build.sh
taskset -c 14 research/history/run.py --raw
```

[history.c](history.c) uses the public C API of libghostty-vt 1.1.0. [run.py](run.py) rotates the order of the three compression modes and starts a fresh process for each trial. The default 3 rounds cover 2 retention policies × 2 follow-up operations × 3 modes per round, for 36 processes. Use `--rounds 6` for a longer run or omit `--raw` to see only the summary. The script reports times in microseconds, `pss_kib` in KiB, and other memory sizes from the library in bytes. It deletes the temporary VT export file on exit.

- **Test environment.** Intel i7-12700H, Ubuntu 26.04, Linux 7.0.0-38-generic, GCC 15.2.0 with `-O2`, and Arch's libghostty-vt 1.1.0-1 shared library. The benchmark ran on logical CPU 14 while other CPUs ran builds. Each process sampled `scaling_cur_freq` once after filling the terminal. All 36 readings fell between 399 and 400 MHz. **The machine was under load at low clock speeds.** Individual samples cannot characterize the whole run, and the timings cannot predict frame rates on another machine.
- **Workload.** The benchmark writes 12,000 deterministic, single-row log records to a 100×40 primary screen. Each has a sequence number, a true-color foreground, Chinese text, a combining mark, emoji, bold text, and a final CRLF. PSS excludes PTYs, GUIs, plugins, images, and other processes. The benchmark updates the render state once before compression. The current policy caps scrollback in the library at 2,000 rows and 10,000,000 bytes and lets users scroll back up to 1,000 rows. The deep scrollback policy lifts both library limits only in the test process and keeps the input count fixed.
- **Compression.** The `none` mode skips compression, `step` makes consecutive incremental calls until the library reports completion, and `full` makes one call. The benchmark sums wall time and thread CPU time separately across calls. It excludes process startup, filling the screen, collecting memory statistics, exporting, and validation. Consecutive calls measure the total cost. A real client should spread them over separate idle periods.
- **Scrolling and reflow.** Separate processes keep the scroll test from warming pages before reflow. The first scroll timing covers a jump to the earliest position the policy allows and one `ghostty_render_state_update`. The benchmark checks the offset, returns to the bottom, updates the render state, then times a second jump to the same position. The reflow timing covers a direct resize to 71×40 and a render state update. Both exclude application redraws, reading individual cells, serialization, and presentation on the display.
- **Validation.** After timing, the formatter exports the entire VT stream without trimming trailing whitespace. It preserves styles and physical line breaks. The benchmark compares the output of all three modes byte for byte, checks that retained record numbers are consecutive, and counts occurrences of Chinese text, combining characters, emoji, and true-color sequences. It verifies that the activity token stays the same during compression and changes after scrolling or resizing. These checks catch differences from the uncompressed path. A parsing or export error common to all three paths could go undetected.

## Results

All 12 sets of VT exports matched across the three rounds. With deep scrollback, 11,961 rows initially scrolled off the screen. Including the visible rows, the terminal held 12,000 records and a trailing blank row. The current policy retained 1,690 rows of scrollback, or 1,729 records including the visible ones.

At 71 columns, each record spanned two rows. Deep scrollback kept all 12,000 records. The current policy kept only the most recent 790. **The uncompressed control evicted the same records.** A limit on physical rows cannot guarantee how many logical records will remain accessible.

### Compression time and memory use

For each policy and mode, the table combines 6 compression samples taken before the two follow-up operations. Call counts, total times, and changes in PSS within a process are medians. The slowest call is the longest individual call across all samples. Resident page size comes from the library's `primary_resident_bytes`. PSS comes from `/proc/self/smaps_rollup` and includes code, the allocator, and other buffers. The two measures overlap and cannot be added together.

| Policy | Mode | Calls | Total wall time (ms) | Thread CPU (ms) | Slowest call (ms) | Resident pages (KiB) | PSS saved (KiB) |
|---|---|---:|---:|---:|---:|---:|---:|
| Current | none | 0 | 0 | 0 | — | 1,552 | 0 |
| Current | step | 4 | 9.31 | 9.31 | 3.31 | 538 | 1,399 |
| Current | full | 1 | 9.37 | 9.37 | 9.52 | 538 | 1,396 |
| Deep | none | 0 | 0 | 0 | — | 10,500 | 0 |
| Deep | step | 30 | 82.09 | 82.15 | 3.75 | 1,687 | 8,798 |
| Deep | full | 1 | 80.65 | 80.65 | 84.83 | 1,687 | 8,796 |

With the current policy, 3 of 4 pages compressed to 153,307 bytes of encoded data. With deep scrollback, 26 of 27 pages compressed to 1,330,203 bytes. Yet `primary_virtual_bytes` for deep scrollback rose from 10,752,000 to 11,149,312. The compressor borrows a standard page from the pool for temporary storage, and idle mappings in the pool count toward virtual memory.

Incremental and full compression yielded the same final page sizes. Incremental compression lets the host handle other events between calls. Small differences between the two clocks come from sampling them separately.

### First access, repeat access, and reflow

Each value is the median of 3 independent samples in ms. This sample size gives a rough sense of scale and the risk of blocking.

| Policy | Mode | First scroll | Repeat scroll | Narrow window in a separate process |
|---|---|---:|---:|---:|
| Current | none | 0.130 | 0.066 | 8.24 |
| Current | step | 3.428 | 0.066 | 19.08 |
| Current | full | 3.410 | 0.074 | 19.20 |
| Deep | none | 0.138 | 0.073 | 53.98 |
| Deep | step | 3.558 | 0.064 | 141.07 |
| Deep | full | 3.565 | 0.064 | 140.61 |

The first scroll decompressed just one page. With deep scrollback and incremental compression, median process PSS fell from 13,009 KiB to 4,209 KiB after compression and rose to 4,681 KiB after the first scroll. In separate trials with the same settings, a direct resize raised PSS from 4,199 KiB after compression to 17,899 KiB after reflow. Both policies had zero compressed pages left after reflow. The measurements capture memory use after each operation and omit transient peaks.

## How the implementation affects scheduling

See the [official scrollback guide](https://lib.ghostty.org/vt/guide-scrollback.html) and the [1.1.0 release source](https://release.files.ghostty.org/libghostty-vt/1.1.0/libghostty-vt-1.1.0.tar.gz). After running the repository's source build script, resolve the paths below relative to `target/vt/libghostty-vt-1.1.0/`.

- In `include/ghostty/vt/terminal.h`, `ghostty_terminal_compress` requires the caller to serialize reads, writes, searches, rendering, and compression on the same terminal. In `src/terminal/Terminal.zig`, `compress` handles only the primary screen. Completion means the traversal finished. Some pages may be incompressible.
- In `src/terminal/PageList.zig`, `CompressionIterator` skips pages that intersect the viewport or contain the active area. Each `compressIncremental` step examines up to 8 new candidates and tries to compress at most 1 page. A verification pass follows. Resuming the traversal may require searching from the start for the page index, so a step has no fixed time bound in microseconds. The `memoryUsage` function also walks every page. Avoid querying memory on every PTY write.
- In the same file, `compressPage` uses LZ4 blocks together with `src/terminal/compress.zig`. On 64-bit Linux, `src/terminal/mem.zig` uses `MADV_DONTNEED` to release physical pages while keeping their mappings. Check `canReclaim` and the runtime value of `compression_supported` for platform support. These measurements cover neither macOS nor Windows.
- Row limits can be misleading. The guide says the library typically keeps a few extra rows. The upstream test `PageList max lines does not round larger limits` covers the case where evicting whole pages leaves fewer rows. Read the scrollbar's `total - len` for the actual scrollback size. The adapter's 1,000-row window limits what users see. Hiding rows outside the viewport leaves any underlying history intact.

**A proposed scheduler would run one step at a time.** To decide when to compress, consider the host's last interaction, view visibility, memory pressure, and the library's activity token. Check only whether the token changed. For each idle session, run one step per turn and yield. Requeue the session if the result is pending. After completion, wait for the activity token to change. Never let another thread compress a terminal while the current thread continues writing to it. A single call took several milliseconds on this machine. If that exceeds the input latency budget, keep compression off by default and address session scheduling and ownership first.

**Large reflows need their own latency budget.** Clients can coalesce drag events to avoid sending a resize command for every pixel of movement. When multiple clients share a session, specify which one controls the PTY size. Open questions include which pages persistence and full-text search touch, how incompressible history behaves, how interleaving output and compression affects tail latency across dozens of real PTYs, and how scheduling changes with hardware and power settings. Avoid estimating total savings by multiplying a single process's PSS change by the session count.
