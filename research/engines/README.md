# Who owns the authoritative terminal state?

This experiment builds the terminal engines separately to isolate their costs from the GUI, JSON, plugins, PTY scheduling, and the program running in the terminal. The main prototype needs only its own dependencies.

## Reproducing the comparison

Use Linux x86_64, Rust 1.99.0, Zig 0.17.1, a standard C/C++ toolchain, CMake, and Python 3. See `Cargo.lock` in this directory for pinned versions. The build script needs access to Ghostty's release site to download source code and dependencies. If you already have Zig, you can set `ZIG` to the compiler's absolute path. Start at the repository root and adjust logical CPU 5 to match your CPU affinity.

```bash
cd research/engines
export RUSTUP_TOOLCHAIN=1.99.0
scratch=$(mktemp -d)
python3 -m pip install --target "$scratch" ziglang==0.17.1
export ZIG="$scratch/ziglang/zig"
export CARGO_TARGET_DIR="$scratch/target"
cargo build --release --locked -j 3
bin="$CARGO_TARGET_DIR/release/compare-vt"
cargo test --release --locked -- --nocapture --test-threads=1
python3 corpus.py "$bin"
# Optional. Requires tmux and stock Claude Code. Skips login and sends no model requests.
python3 -B capture.py "$bin"
for engine in alacritty ghostty wezterm; do taskset -c 5 "$bin" "$engine"; done
taskset -c 5 "$bin" bench
```

You can delete the temporary directory containing the compiler and build cache after the experiment. By default, Zig built both the static and shared libraries. For this run, we stopped the shared build once the static library was ready, set `GHOSTTY_VT_LIB_DIR` to the directory containing the new `libghostty-vt.a` and `GHOSTTY_VT_INCLUDE_DIR` to the release source's `include` directory, then finished the Rust build and tests. The commands above let both builds finish. Avoid concurrent builds during performance comparisons.

The test machine ran Ubuntu 26.04 with kernel 7.0.0-38-generic on an i7-12700H. The benchmark feeds bytes directly into each engine, so the results tell us little about user input latency or rendering frame rates.

## Engine internals and host responsibilities

For **Alacritty**, the benchmark uses [alacritty_terminal 0.26.0](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/term/mod.rs) with the default serde feature disabled. The [changelog](https://docs.rs/crate/alacritty_terminal/0.26.0/source/CHANGELOG.md) lists fixes in 0.24.1 for a Unix PTY file descriptor leak and full-width character searches. Versions 0.25 and 0.26 changed the exit handling API. Using `Processor + Term` directly lets us supply our own host and PTY loop. The host must handle replies to queries, mode-dependent key encoding, mouse behavior, selections, and timeouts. The grid supports switching between primary and alternate screens, scrollback, reflow, and damage tracking. Damage excludes selections and the Vi cursor. For multiple clients, sample damage once and distribute it to everyone. Letting the first client reset it would discard other clients' updates.

- In [vte 0.15.0's synchronized update handler](https://docs.rs/crate/vte/0.15.0/source/src/ansi.rs), the default timeout records a deadline. `pending_timeout` only checks whether a deadline exists. If a program starts a DEC 2026 update and stalls, the old frame stays visible unless the host schedules `stop_sync`. The test `interrupted_sync_becomes_visible_when_host_flushes` checks what users see before and after an explicit flush. Even as new bytes arrive during the update, the old frame may no longer reflect application state. A captured frame must never authorize automatic approval.
- With `std` enabled, [OSC storage](https://docs.rs/crate/vte/0.15.0/source/src/lib.rs) uses a `Vec`. The default limit of 1,024 applies only to a different code path. Clearing the vector after parsing can leave its capacity intact. [CellExtra](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/term/cell.rs) stores additional zero-width characters in a cell. A scrollback row limit bounds neither allocation.
- `Handler::input` uses each `char`'s width and a spacer for wide characters. Selections and references should retain the engine's column ranges and additional characters. Recalculating columns in the GUI from Unicode string lengths would introduce a second cursor model. The [VS16 discussion](https://github.com/alacritty/alacritty/issues/481) and [ConPTY overdraw report](https://github.com/alacritty/alacritty/issues/9104) identify programs worth testing on target systems. The ConPTY report falls outside this Linux experiment.

For **libghostty-vt**, the benchmark uses the third-party [ghostty-vt 0.9.0 bindings](https://docs.rs/crate/ghostty-vt/0.9.0+ghostty-vt.1.0.1/source/src/lib.rs) to [upstream vt-1.0.1](https://github.com/ghostty-org/ghostty/tree/vt-1.0.1/src/terminal), with default Rust features disabled. The bindings' [build.rs](https://docs.rs/crate/ghostty-vt-sys/0.9.0+ghostty-vt.1.0.1/source/build.rs) builds Zig with ReleaseFast, the baseline CPU target, and SIMD. Rust uses the default release profile. The bindings forbid moving a `Terminal` between threads, and events need to be drained promptly. Keep each session on the thread that created it and send the GUI immutable frames defined by the host. Forcing a `Send` implementation to use a general-purpose thread pool would bypass the bindings' lifetime constraints.

- [render.h](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/include/ghostty/vt/render.h) provides row IDs, iteration over dirty rows, and overscan. Row IDs support only equality checks. The host must explicitly clear dirty flags after an update. A [tracked grid reference](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/src/terminal/c/grid_ref_tracked.zig) can locate a single point. It checks the screen generation and whether the pin has been reclaimed. The text at that point can still change.
- [Screen](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/src/terminal/Screen.zig) and [PageList](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/src/terminal/PageList.zig) provide paged scrollback with approximate row and byte limits. Incremental compression can run during idle time. Full compression blocks the calling thread. The [OSC implementation](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/src/terminal/osc.zig) and its tests distinguish fixed buffers from dynamically allocated capture buffers, which default to an 8 MiB limit. Images, plugin indexes, consumer queues, and the total number of terminals still need separate limits.
- The [1.x stability guarantee](https://lib.ghostty.org/vt/stability.html) covers the C ABI. The snapshot byte format has its own version. The [1.1.0 release notes](https://lib.ghostty.org/vt/release-notes.html) from 2026-12-10 report fixes for reflow and scrolling crashes involving many links and graphemes, plus support for ConPTY keyboard event encoding. Version 1.0.2 had already changed the width of skin tone modifiers and some soft-wrapping behavior. The version pinned for this controlled comparison needs updating before release.
- The [snapshot decoder and tests](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/src/terminal/c/snapshot.zig) support adding scrollback pages after `READY`. [Stream continuation](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/src/terminal/stream_continuation.zig) separately preserves unfinished control sequences or UTF-8 state. Lossless export at an arbitrary point is uncertain if continuation is disabled, capacity runs out, or input is incomplete. Export can wait until the parser returns to its ground state. A reconnecting GUI usually needs only the visible frame. A snapshot cannot restore a PTY connection, a process, unsent input, or user authorization.

**WezTerm** results apply only to [zeughaus-wezterm-term 0.1.0](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/terminal.rs), a fork that describes itself as a snapshot of WezTerm's source. The upstream [release marked latest](https://github.com/wezterm/wezterm/releases/latest) was dated 2024-02-03 when checked. That date alone says little about subsequent source maintenance. [TerminalState](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/terminalstate/mod.rs) handles input encoding, pasting, image caching, and device replies. To prevent pastes and child process output from waiting on each other, `ThreadedWriter` creates a thread per instance and sends `Vec` values over an unbounded channel. It checks for `Write` errors but leaves short writes incomplete. If we keep this implementation, our writer should accept an entire buffer before returning success. Bounding an outer queue leaves the internal queue unbounded.

- [screen.rs](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/screen.rs) distinguishes visible, physical, and stable row numbers, which helps track positions while scrolling. Partial overwrites still require content versioning. The [performer](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/terminalstate/performer.rs) groups print operations before splitting text into graphemes. At the end of each `advance_bytes` call, the local `Performer` flushes as it drops. The grid can change if the last character of one batch forms a grapheme with the start of the next.
- The [default configuration](https://github.com/wezterm/wezterm/blob/main/term/src/config.rs) uses Unicode 9 widths. [Feedback from an application author](https://github.com/wezterm/wezterm/issues/4223) and a [discussion of Indic text shaping](https://github.com/wezterm/wezterm/issues/8032) illustrate three distinct concerns. An application's assumptions about column widths, the terminal's state, and the font's actual glyph advances can all differ. Switching the engine to a newer width standard still requires agreement with the application.

## Dependencies and distribution

On Linux, use the experiment's lockfile to count distinct Cargo package versions reachable from each engine, including the root package and procedural macros. These counts indicate how many dependencies need maintenance. They say little about modules loaded at runtime, memory usage, or binary size.

```bash
for p in alacritty_terminal ghostty-vt zeughaus-wezterm-term; do
  for e in normal normal,build; do
    cargo tree --locked -p "$p" --edges "$e" --prefix none --format '{p}||{l}' \
      | sed -E 's/ \(\*\)$//' | sort -u | wc -l
  done
done
```

| Rust package | Normal dependencies | Including build dependencies | Items to review |
|---|---:|---:|---|
| alacritty_terminal | 27 | 27 | Apache-2.0. All current normal dependencies offer an MIT or Apache license option. |
| ghostty-vt | 13 | 70 | The Rust crate uses Apache-2.0. dirs-sys pulls in [option-ext 0.2.0](https://crates.io/crates/option-ext/0.2.0) under MPL-2.0. Cargo omits Zig and C/C++ dependencies. |
| zeughaus-wezterm-term | 200 | 211 | MIT. Image dependencies pull in AVIF and other codecs. Review Unicode data, terminfo's WTFPL, and fork maintenance. |

[Ghostty core](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/LICENSE) uses the MIT license. The `third_party` fields for [Highway](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/pkg/highway/build.zig.zon) and [simdutf](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/pkg/simdutf/build.zig.zon) both offer Apache-2.0. Before distributing a build, check the actual components and notices for each platform. Retain the notices required by [MIT](https://opensource.org/license/mit) and [section 4 of Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0). If a binary contains MPL-covered code, retain the license and explain how to obtain the relevant source as required by [section 3 of MPL-2.0](https://www.mozilla.org/en-US/MPL/2.0/). Our own code can still use a permissive license. This engineering review draws no legal conclusions about the final distribution.

## Experiment design and scope

1. **Real startup output.** The script reuses `pane` from the neighboring directory to start stock Claude Code in a 120×40 tmux PTY with a clean `HOME`. It waits for the theme picker, writes the actual PTY output to a temporary file, feeds all three engines identical bytes, and checks the title and code example. It compares every visible row and the cursor after feeding the whole stream at once and in chunks of 1, 2, 7, 64, 256, and 1024 bytes. Since tmux answers device queries, this tests only passive reconstruction. It leaves two-way negotiation between Claude and each engine, inference after login, and permission flows untested.
2. **Recorded sessions.** `corpus.py` locates 45 recordings totaling 956,209 bytes in the [Alacritty release's ref directory](https://github.com/alacritty/alacritty/tree/v0.17.0/alacritty_terminal/tests/ref) and reads the original dimensions and scrollback settings. Examples include tmux, htop, Vim, fish, zsh, and vttest. Each recording runs both as a single input and byte by byte. The script compares the final cursor position and text line by line, ignoring trailing whitespace and replacing each tab with one space. It reports only differences, labeling Alacritty **A**, Ghostty **G**, and the WezTerm fork **W**. It skips colors, link attributes, modes, persistent scrollback, intermediate redraws, and replies to the PTY. Differences alone cannot establish which engine is correct. The corpus favors Alacritty, and matching results here do not imply that the upstream tests passed.
3. **Throughput.** Each of five fixed streams of about 2 MiB runs in chunks on a fresh 120×40 engine with 1000 rows of scrollback. Ghostty also keeps its default 10,000,000-byte limit. ASCII scrolls continuously. ANSI combines SGR true color, Chinese text, and combining characters. The redraw workload repeatedly positions the cursor, clears text, and updates rows 20 and 21. OSC 8 opens and closes a link on each row. Timings cover parsing and state updates, excluding construction, destruction, visible text export, and graphics rendering. Engine order rotates. After one warm-up round, the benchmark reports the median and range of 9 runs. Here, 1 MiB is 1,048,576 bytes. Chunk boundaries can split UTF-8 and CSI sequences, and different engines can do different amounts of rendering work for the same byte count.
4. **Resident memory.** Each engine starts in a separate process. The benchmark measures proportional set size (PSS) from Linux `smaps_rollup` and counts tasks. It creates 50 empty instances, feeds each the same 1600 lines of ANSI output, drops them, and waits 100 ms. It then creates, fills, and drops a second batch to observe memory reuse. Ghostty also runs one synchronous `Full` compression pass before dropping the first batch. PSS includes code, the allocator, and small measurement buffers. The instances run without shells. The main prototype measures actual PTY costs separately.

## Failures and what they revealed

- The first attempt to read visible rows in the WezTerm fork used `screen.with_phys_lines(screen.phys_range(&(0..31)), …)`. It panicked on the upstream `delete_lines` recording at 116×31 with zero scrollback. The second slice had length 24, but the end index was 31. The [read-only implementation](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/screen.rs) splits a `VecDeque` into two slices, then indexes the second slice with the intersection in global coordinates. We completed the comparison by cloning rows with `lines_in_phys_range`. Throughput timings exclude these reads. The finding applies only to the tested version.
- The width test measures how many columns the cursor advances when receiving the entire input at once or one byte at a time. It also checks text and cursor position at every possible single split in three short strings. These isolated cases exposed problems that the real startup stream missed. A plugin that decodes chunks independently and joins the strings to match links can lose characters. Even two individually valid UTF-8 chunks can split a grapheme.

## Counterexamples from the tests

**Reflow and position tracking.** The test wrote 90 consecutive ASCII characters on the first row, shrank the grid from 120×40 to 60×40, then restored it without an application redraw. Coordinates are zero-based. Alacritty moved the cursor from (90,0) to (30,0), pushed one row into scrollback, and left 30 characters on the first visible row. Restoring the width moved the cursor to (0,0), left the first visible row blank, and kept one row in scrollback. The WezTerm fork moved the cursor to (30,1) and back to (90,0) without adding scrollback. Reconstructing a reference from the previous row number and text length alone can give the wrong answer. Use the current engine state, discard stale hit rectangles after a resize, and locate the target again. Even when the engine preserves an anchor, verify the current target region and contents.

**Recording differences.** A and W agreed on final visible text and cursor position in 41/45 recordings. The exceptions were `decaln_reset`, `erase_chars_reset`, `saved_cursor`, and `saved_cursor_alt`. In the last case, the final cursor positions were (0,13) and (0,3), respectively. Feeding input byte by byte changed W's results for `colored_underline` and `zerowidth`. A gave the same results at both chunk sizes throughout this corpus.

**Graphemes and column widths.** Both A and W handled every split in `A個B` consistently. W's results changed when the decomposed string `AéB` was split after byte 2 or 3, or when `A👩‍💻B` was split after any byte from 5 through 11. A gave consistent results across every split in all three strings. In another test, a single `a` was followed by a separate write of 4096 U+0301 marks. Both engines had zero rows of scrollback, yet the first row exported from A contained 8193 bytes while W retained just the initial one-byte letter. This difference matters when interpreting performance results for streams containing combining characters.

### Results across all three engines

Stock Claude Code 2.1.346 under tmux 3.6 produced 2950 bytes of startup output. All three engines recovered the title and sample code and placed the cursor at (1,22). At every chunk size, each engine's final text and cursor position matched its own result for the entire input.

All three agreed on the final text and cursor position for 36 of the 45 recordings. Most differences involved resets, saved cursor positions, erasure, and insertion. G always produced the same result for whole and byte-at-a-time input. It differed from A on 8 recordings, namely `decaln_reset`, `deccolm_reset`, `erase_in_line`, `saved_cursor`, `saved_cursor_alt`, `selective_erasure`, `vttest_cursor_movement_1`, and `vttest_insert`. In `deccolm_reset`, for example, A and W ended at (33,1) and G ended at (33,29). The harness only writes data to the engines and ignores their window resize requests. Some differences therefore depend on host policy.

| Cursor advance in columns | 中 | e + U+0301 | ❤️ | ⚠️ | 👩‍💻 | 🇨🇳 | ☝🏻 | 👩‍💻 after DECSET 2027 | ☝🏻 after DECSET 2027 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| A, whole and byte by byte | 2 | 1 | 1 | 1 | 4 | 2 | 3 | 4 | 3 |
| G, whole and byte by byte | 2 | 1 | 2 | 2 | 2 | 2 | 1 | 2 | 1 |
| W, whole | 2 | 1 | 1 | 1 | 2 | 2 | 2 | 2 | 2 |
| W, byte by byte | 2 | 1 | 1 | 1 | 4 | 2 | 3 | 4 | 3 |

The last two columns show results after sending DECSET 2027. Sending the sequence does not establish support for mode 2027. G handled every split in the three short strings consistently. For the 4096 combining marks, it exported only 129 bytes including the initial letter. Converting the grid to text loses some of the original output in this case. Capturing raw bytes can retain echoed user input and sensitive output in history, so it must remain off by default.

G behaved like W when the width changed and then changed back. In `a_reflowed_anchor_follows_positions_through_replacement`, G tracked the first letter of a link in column 91 to (30,1) after reflow. Overwriting that position with `z` left the pin valid, but reading it now returned `z`. Scrolling 3000 lines invalidated the pin. A reference that follows a position and a copy of the originally selected text serve different purposes. Semantic actions should also verify the source and the current state of the target.

The test `restore_a_split_stream` split a 43-byte input containing Chinese text, switches between primary and alternate screens, and color control sequences at all 44 possible positions. At each split, it took a snapshot of G, decoded it, and fed the remaining bytes to the restored terminal. With continuation disabled, the encoder rejected 29 attempts. With a 256-byte continuation buffer, all 44 succeeded with the correct first visible row and cursor position. This small sample left some attributes and large unfinished OSC sequences untested.

In a separate test, 100,000 repetitions of one ASCII character yielded a 103,660-byte snapshot. Across 21 runs, median encode and decode times were 149 and 481 µs, respectively. Timings exclude input generation, file I/O, and PTY handoff.

### Throughput

Results are in MiB/s, shown as median [minimum, maximum]. All engines ran in the same executable on logical CPU 5 while other builds ran on the host. Frequency samples before and after the run were about 2.40 and 1.00 GHz, respectively. These ranges reflect this environment alone. Absolute speeds may differ on users' machines.

| Workload and chunk size in bytes | A | G | W |
|---|---:|---:|---:|
| ASCII 4096 | 76.4 [69.7,85.2] | 637.3 [537.0,704.4] | 20.0 [17.0,21.0] |
| ANSI 4096 | 71.3 [59.6,73.6] | 125.7 [120.4,133.6] | 18.9 [14.8,20.1] |
| ANSI 64 | 61.4 [57.5,64.1] | 95.8 [94.1,110.2] | 16.4 [14.8,17.5] |
| redraw 4096 | 58.9 [45.1,60.5] | 92.8 [66.5,99.7] | 5.8 [5.5,6.2] |
| OSC 8 4096 | 72.2 [63.6,75.1] | 35.4 [29.1,41.7] | 23.9 [20.2,26.6] |

Ghostty's lead on ASCII narrowed considerably with styled text and Chinese characters. Alacritty pulled ahead on OSC 8. Shorter ANSI chunks change split points, call counts, and batching efficiency all at once, so the difference cannot be attributed solely to FFI overhead. The OSC 8 test measured writes only. It left open whether the engines interpret each link target and lifetime consistently. Upstream 1.0.2 also changed hyperlink hashing. Rerun the test on the version intended for release.

### Total process PSS for 50 engine instances

Memory figures are in KiB. The first comparison holds output volume constant and the second holds the number of retained rows constant. Each group runs in a separate process, which creates both batches of instances. Only G performs a full compression pass before dropping the first batch. All engines skip compression for the second batch.

| 1600 input lines | Startup | Empty instances | First batch filled | Scrollback rows per instance | First batch dropped | Second batch filled | Second batch dropped | Threads with instances live |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| A | 1670 | 13638 | 161618 | 1000 | 161422 | 263818 | 263826 | 1 |
| G | 1738 | 3058 | 61710 | 795 | 4502 | 62702 | 4502 | 1 |
| W | 1734 | 4991 | 32031 | 1000 | 24732 | 32072 | 31832 | 51 |

G retained only 795 rows with a limit of 1000, so scrollback sizes differed across engines. Compression left the row count unchanged, reduced first-batch PSS to 23,770 KiB, and took 9.15 ms across all 50 instances. In a separate run with 800 input lines, A, G, and W each retained 761 rows. First-batch PSS after filling was 160,542, 45,166, and 25,894 KiB, respectively. G dropped to 26,229 KiB after compression. The test did not verify individual rows after compression or time the first access to deep scrollback. [Alacritty's grid storage](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/grid/storage.rs) grows by at least 1000 rows at a time, so retaining a few hundred fewer rows may leave allocations unchanged.

A's PSS differed by about 100 MiB between batches. The [vte synchronization buffer](https://docs.rs/crate/vte/0.15.0/source/src/ansi.rs) reserves 2 MiB per instance at creation, though reserved memory need not become resident immediately. We ran two separate controls to distinguish allocator retention from leaked objects.

- With glibc's `mmap` threshold set to 131072, PSS remained at 161,526 and 263,930 KiB after the first and second batches were dropped.
- With the system jemalloc configured for immediate reclamation, PSS rose to 173,404 KiB during filling and fell to 5292 and 5304 KiB after the two batches were dropped.

Allocator behavior clearly affects resident memory after a peak. The exact cause remains unclear, and the measurements cannot rule out long-term leaks. Measure throughput and interactive tail latency before enabling immediate reclamation on the hot path.

```bash
for engine in alacritty ghostty wezterm; do taskset -c 5 "$bin" "$engine" 800; done
MALLOC_MMAP_THRESHOLD_=131072 taskset -c 5 "$bin" alacritty
# Optional. Requires system jemalloc. Adjust the path for your distribution.
taskset -c 5 env MALLOC_CONF=dirty_decay_ms:0,muzzy_decay_ms:0 \
  LD_PRELOAD=/usr/lib/x86_64-linux-gnu/libjemalloc.so.2 "$bin" alacritty
```

## Engine recommendation and when to revisit it

We chose Alacritty for the main prototype because its Rust implementation simplified integration and made it easy to test the division of responsibilities between the local daemon and the GUI. To evaluate switching engines for production, first run the same real PTY workloads through an updated libghostty-vt. Prioritize input encoding, semantic markers, anchors during reflow, deep scrollback compression, and snapshot restoration. Consider making it the first choice if visible content export, input method handling, and cross-platform packaging all work well, and if bulk extraction across the FFI boundary, real redraw latency, and background memory costs are acceptable. This experiment measured parsing and state updates on controlled streams. A full comparison of GUI costs remains open.

Keep a single, clear interface between the host and the engine. A process per session, or a thread within the same trust domain, should own the parser and active grid exclusively. It should handle resizes, PTY input, terminal replies, and application output in order. Send the GUI rows with column ranges, soft wraps, graphemes, and styles. Keep the engine's internal `Cell` layout private.

Base selections, hover hints, and copy operations on the source content and its version. Replaying history or snapshots must never send input or answer device queries again. When multiple clients receive incremental updates, send a current snapshot of the visible screen to any subscriber that falls behind. Version numbers can reveal changes the host has observed. They cannot establish that the application is waiting for a particular approval.

If images, bidirectional text, or complex multiplexing protocols become central to the product, consider retesting a pinned revision of upstream WezTerm once chunk sensitivity, write backpressure, and dependency maintenance are addressed. The results give little reason to fork a complete terminal or write a VT parser from scratch. Even with mature engines, most compatibility work concerns specific state transitions, width conventions, and timing.

Further tests should cover real Windows ConPTY and macOS systems, shells using different Unicode versions, TUIs with mouse tracking, and long sessions under memory limits. A single startup screen, dozens of replays, and two memory cycles leave all of these cases open.
