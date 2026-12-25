# Phase 2 · Choosing a terminal engine in live sessions

**Recommendation.** For an MVP supporting 30–50 everyday sessions, prioritize a controlled trial of the libghostty-vt 1.1 series. Alacritty remains the default in the prototype. Its empty sessions use less memory, it requires only the Rust toolchain, and it provides a baseline for behavior and performance. With both engines built, run `./gladterm serve --engine ghostty` to select Ghostty. The service chooses the engine at startup. Running sessions keep their original engine and state.

**What drove the decision.** Both engines support the current Bash, Vim, Claude theme selection, input review, and failure recovery workflows. Memory use after repeated scrolling in live sessions, CJK cell widths, and handling of terminal control sequences matter more for GladTerm than raw byte throughput. Ghostty has an advantage on the first two. A common frame format cannot hide all differences, particularly when an application changes the column count. [Packages for every platform](#build-for-other-targets) contain both engines.

## Reproducing the results

Run from the repository root on Linux with [Rust](../rust-toolchain.toml), a C compiler, curl, Python 3.12 or later, and pip. The first build downloads pinned upstream sources, dependencies, and Zig 0.17.1 into `target/vt`. If you already have the matching Zig version, set `ZIG` to the absolute path of its executable. See the [README](../README.md) for GTK and Xvfb dependencies.

```sh
scripts/build_ghostty.py
cargo build --locked --release --features ghostty
cargo test --locked --release --features ghostty
ALACRITTY_REF="$(python3 -m research.replay.compare --path)" \
  cargo test --locked --release --features ghostty chunks:: -- --ignored
python3 -m research.replay.compare
GLADTERM_CLAUDE="$(command -v claude)" GLADTERM_ENGINE=alacritty tests/run.sh
GLADTERM_CLAUDE="$(command -v claude)" GLADTERM_ENGINE=ghostty tests/run.sh
./gladterm serve --engine ghostty
```

The [source build](../scripts/build_ghostty.py) links a static library. We also [tested the Arch shared library](../scripts/fetch-ghostty-arch.sh) of the same version on this machine. To use it, run that script and prefix the Cargo commands above with `GHOSTTY_VT_DIR="$PWD/target/vt/arch/usr"`. This embeds an absolute local library path and is suitable only for local experiments. Timings from different packaging configurations are not directly comparable. The default `cargo build --release --locked` requires neither Zig nor an external C library and skips research dependency downloads.

## Build for other targets

`scripts/build_ghostty.py TARGET` takes a Rust target and writes to `target/vt/TARGET`, where [build.rs](../build.rs) finds it. A second call does nothing until the script changes. `--jobs` limits the processes. The checksums of the sources and of Zig for each host are in the script. The CPU baseline is the oldest one of the target, which needs nothing beyond what Rust's needs. The SIMD code chooses faster instructions at run time.

| Rust target | Build on | Upstream support |
|---|---|---|
| `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` | Linux | Tier 1, built and tested |
| `x86_64-apple-darwin`, `aarch64-apple-darwin` for macOS 11 | macOS | Tier 1 from macOS 14, built but not tested for 11 to 13 |
| `x86_64-pc-windows-msvc` | Windows with Visual Studio Build Tools | Tier 1 only for the GNU ABI. Upstream's CI also tests this static MSVC library, but links it with Zig. |
| `aarch64-pc-windows-msvc` | Windows with Visual Studio Build Tools | None. The GNU ABI is built but not tested. |

The tiers are those of `PACKAGING-LIBGHOSTTY.md` in the 1.1.0 source. The GNU static library does not work with Microsoft's linker, for which upstream [recommends the DLL](https://lib.ghostty.org/vt/installing.html#installing-windows). GladTerm builds the library for the MSVC ABI instead. Build for macOS on a Mac. On another system the build skips a step of upstream, and Zig's slower memory functions replace those of macOS.

## What belongs in the core

- [Screen](../src/screen.rs) handles one batch of bytes at a time, synchronized update deadlines, sizing, scrollback, and visible frames. [Session](../src/session.rs) owns the PTY, process, ordered input and terminal replies, timers, revisions, and exit handling. The hot path uses one dynamic dispatch per read batch. Plugins stay outside the session loop. Each session drives one parser.
- The [C layer](../native/ghostty.c) wraps library handles and borrowed iterators. The [Rust layer](../src/ghostty.rs) copies out owned strings and column spans and releases handles on drop. Callbacks only write to a bounded reply queue and set the synchronized update deadline. The plugin ABI exposes neither Zig internals nor Rust traits. Two copies of the C layout must stay in sync. Add layout checks for every supported target before a cross-platform release.
- **Synchronized updates.** DECSET 2026 can arrive in the same `read` between an editable prompt and a permission menu. Ghostty's [render hold callback](https://lib.ghostty.org/vt/guide-rendering.html) copies the visible frame, cursor, modes, and colors at that exact boundary. During the update, the service exposes only the frozen frame and blocks guarded pastes. On timeout it resets the engine mode directly so injected bytes cannot interrupt a UTF-8 sequence. Alacritty uses vte to buffer uncommitted data. Long work on one read or one update takes turns of about 10 ms with other sessions. Until all of it is parsed, clients keep the frame before it, and commands that read or write the terminal wait. A client without a frame waits for the whole screen. On exit, flushing output, recording exit status, and advancing the revision must happen without an intervening `await`. A review reproduced two different frames exported under one revision during the child exit grace period. A dedicated regression test now covers this case.
- **Terminal grid.** The desktop draws single-cell straight light and heavy box borders and solid horizontal and vertical bars directly to the cell edges. Adjacent cells share device-pixel boundaries. Other symbols, including rounded corners, double lines, shading and combining sequences, use the configured font stack. Selecting and copying always uses the original text.
- **Frame deltas.** Both GUIs request `delta:true` on a dedicated `poll` connection. Metadata always contains absolute values. In the row array, `null` reuses that row from the previous frame and an empty array clears it. With `row_refs:true`, a number refers to a zero-based row of the previous frame. The daemon checks the exact row contents before sending a reference. The desktop reuses glyph layouts for unchanged and moved rows, paints selection and cursor colors separately, and drops cached layouts when the pane is hidden. The connection's baseline must match the session, `after` revision, and dimensions. Initial reads, reconnects, size changes, stale revisions, and missing baselines all require a full frame when new content is available. Each connection holds at most one baseline and releases it on replacement, when deltas are disabled, or on disconnect. If the next request is still incomplete 2 seconds after the server sends a reply, it releases the baseline but keeps any bytes already read. Even after that timeout, an unchanged revision returns only the sequence number. The next change triggers a full frame. Frames exceeding 4,096 runs or 256 KiB of text capacity are ineligible as baselines. `Session` uses a weak reference to share a frame across readers of the same revision. Freeing objects may leave resident pages in the allocator. The service still scans the entire visible screen and compares it row by row. Direct export of dirty rows from the parser remains unimplemented.
- **Pictures.** Only the Alacritty backend shows them. Ghostty runs with its picture storage turned off. The [service](../src/screen/graphics.rs) checks the size, stores what the program sent and moves the cursor. The [desktop](../native-ui/src/grid/pictures.rs) decodes it in a background task of its own, so PTY output, drawing and input do not wait for a decoder. Only opening a session decodes its pictures before the first frame. Both use one [SIXEL reader](../shared/sixel.rs).
  - *SIXEL* pictures live in grid cells with private characters. Scrolling, margins, erasing and later text therefore need no extra rules. The cursor goes to the row where the last band starts, as on a VT340. Mode 8452 leaves it to the right. Mode 80 draws at the top left without scrolling. Every picture has its own 1,024 colors. An unused pixel shows the cell background. The service answers DA1 with `62;4;22`, and XTSMGRAPHICS with its fixed limits. Pictures that no cell shows are freed when the terminal is idle, when scrollback is cleared or when room is needed. That search reads the whole history, so each piece of output causes at most one. After that, the oldest pictures make room.
  - *Placeholders* (U+10EEEE) are read from the cells of each exported frame. Neighboring cells join into one rectangle. Search, copied text and the command line see spaces.
  - *Animations* are stored as steps, and each step reaches a window once. The time since the last command tells the frame, so the service has no timer and a window that reconnects continues at the right place. Painting a visible animation starts one timer for its next frame. A picture takes at most 1,024 steps, and the animations of one terminal can paint 32 Mi pixels in total. After that, or without room, a program gets `ENOSPC`.
  - *Limits.* A side has at most 8,192 pixels. SIXEL data that paints the same pixels again and again is refused. Relative placements and transfers through files or shared memory return `ENOTSUP`. A new width while a full-screen program runs can tear a SIXEL picture in the hidden scrollback.
- **Search snapshots.** The Alacritty backend returns logical lines and their distances above the live viewport on a `transcript` request. Each entry in the snapshot’s `wraps` array gives the zero-based logical line index and UTF-8 byte offset of a continuation row. This lets a client jump to a match after a wide character without inferring the terminal’s wrapping from the search font.
- **Input.** As soon as the daemon accepts nonempty user input, it invalidates earlier reviews, even with echo disabled. When ordinary input changes no pixels, readers wake on output or long-poll timeout. Guarded writes also require a matching revision, no synchronized update in progress, and no queued writes. The client pauses keyboard input until the daemon replies. After a rejection or disconnect the user must choose an input target again. A successful reply means only that the input entered the write queue. A PTY cannot atomically deliver text to an application in a specific state. The application can still change state before reading the keys. Use a single writer and handle approvals and passwords in the original terminal.

## Results that changed the design

| Question | Measurements | Decision and caveats |
|---|---|---|
| Is switching engines worthwhile for 50 real Bash sessions? | [Two interleaved runs with static builds](../bench/engines.md) measured daemon PSS only. With empty scrollback, Alacritty (A) used 12.30–12.43 MiB and Ghostty (G) 16.94–17.00 MiB. After the first line scrolled off each screen, A used 129.27–129.40 MiB and G 21.07–21.12 MiB. With 760 lines verified per session, A used 132.69–132.81 MiB and G 51.73–51.79 MiB. | Optimize scrollback storage first. A's advantage matters more for many short commands that never scroll. CPU frequency varied too much to promise a fixed improvement in tail latency from the long runs. |
| How much do deltas save? | Changing only the status line on a screen with 3,745 runs reduced the reply from 123,464 to 419 bytes. Full-screen changes saved little. With 8 readers holding the same revision, PSS showed no clear increase after warmup. Holding different revisions cost about 5 MiB more. | Keep optional row deltas. For screens that change color everywhere on every frame, test a more compact style table and encoding first. Each slow reader can still retain a separate revision. |
| Should calls across the FFI be batched? | In the [export experiment](../research/ghostty-export/README.md), the static build's median times for per-cell iteration, an extra batch buffer, and a fast path for simple rows were 454, 492, and 222 µs on ASCII screens. On mixed screens they were 376, 423, and 411 µs. | This overturned our Phase 1 assumption that batching should come first. Keep simple iteration. If simple rows dominate and export becomes a bottleneck, try an ASCII-only path that avoids copying an intermediate array. |
| Should the daemon compress scrollback? | In a [standalone compression experiment with 36 processes](../research/history/README.md), all 12 comparisons produced equivalent full VT state. Compressing about 12,000 lines saved 8.6 MiB of PSS. The first look back took 3.56 ms and a repeat took 0.064 ms. Reflowing to a narrower window decompressed every page and raised the time from 54 to 141 ms. The CPU was near 400 MHz before the test. | Keep compression out of the PTY hot loop. If memory pressure warrants it, let the session owner try incremental compression while idle. Compression must run separately from parsing and rendering on the same instance. |
| Can a hidden window skip all updates? | We enlarged 8 instances with empty scrollback to 400×200 and shrank them back to 80×24. PSS was about 27 MiB after reading the large frames. Triggering only synchronized updates produced a similar result. A separate test released the allocator's free pages and brought PSS to about 6.4 MiB. | A high memory watermark alone says little about leaks. Synchronized updates cost resources even without clients. The main implementation leaves glibc's allocator trimming policy unchanged. |

[Interleaved follow-up tests on one core](../bench/engines.md) separated parsing from reading frames. Each workload used eight pairs of runs, with CPU samples around 400 MHz. Median paired ratios of G to A for daemon CPU cost were 0.363 for plain text, 0.575 for in-place Chinese redraws, 1.225 for OSC 8 links, and 2.33 for full ASCII frame export without sharing. Higher throughput for hidden sessions does not imply faster foreground frame extraction. See the benchmark methodology for the original timings and version changes before the follow-up.

Ghostty uses internal storage targets of 8,000 physical lines and 10,000,000 bytes. Clients can scroll back at most 4,000 lines. Ghostty evicts whole pages. In one 80×5 test, writing 1,200 lines with a physical limit of 1,000 left only 623 lines. We raised the internal target as a result. Reflow, complex attributes, and very narrow windows can still cause early eviction, so retaining any particular 4,000 logical records is never guaranteed.

## Protocol and platform limits

In [45 recordings and reduced cases checked against xterm 407](../research/replay/README.md), both engines produced identical final visible text and cursor positions for 37 recordings. For each engine, we fed the entire recording at once and in chunks of 1, 7, 128, or 4096 bytes. The complete final frame, all accessible scrollback pages, and the replies matched across chunk sizes. Differences between engines included pending wrap at the end of a line, selective erasure, the DEC graphics character set, and column changes. We fixed overlaps and omissions when A exported half a double-width character, along with missing spaces inside rows after deleting columns. An empty array of zero-width characters no longer splits links and colored underlines into one run per character. These fixes affect only the viewport. Both upstream engines remain unchanged.

**Open issues**

1. With mode 40 enabled, G honors DECCOLM and can switch to 80 or 132 columns in one write. The kernel still reports a 105-column PTY to the application. Forcing the width back afterward corrupts content already laid out. We need either an upstream API to reject the request explicitly or a coordinated resize that the window, engine, and PTY can all accept. Verifying the solution in real applications is the main prerequisite for changing the default engine.
2. When 16,384 combining marks were appended to one cell, A exported them all and G retained 64. The baseline budget limits neither the engine's own memory nor the current full frame. Use the service only in trusted environments. A global memory budget across processes, isolation from malicious input, and multi-day stress results remain outstanding.
3. The service exports only a subset of modes. If mutually exclusive mouse protocols are enabled in succession, an array of booleans loses their order. Encode the Kitty keyboard protocol, SGR pixel mouse reporting, `modifyOtherKeys`, and similar features where the engine knows the active state. The default engine now does this for [pixel mouse reports](#mode-1016-and-osc-99). The input paths of Windows ConPTY and macOS need more testing on real computers.
4. The [1.1.0 release notes](https://lib.ghostty.org/vt/release-notes.html) cover reflow fixes for complex graphemes and links. Apply the [stability contract](https://lib.ghostty.org/vt/stability.html) to the pinned headers and the library actually linked. The Rust core needs no additional Cargo dependencies. Ghostty's MIT license does not cover all statically linked components. [Their notices](../licenses/libghostty-vt.txt) ship with every package. Review them for each new version of libghostty-vt or Zig. Keep local shared library paths out of packages.

**Criteria for adoption.** Keep a single owner per session, immutable viewports, cancellable readers, and guarded input. Defer shared memory, cross-engine migration, and dual parsing. If cross-platform dependencies become impractical to maintain, or if input-to-pixel tracing shows that extracting G's render state consistently blocks other sessions, keep A and address the large increments in scrollback allocation first. If both engines miss the tail latency target, test spreading busy sessions across a few independent reactors. The current design keeps PTY handling, parsing, and readers together without dedicating several threads to each session.

### Mode 1016 and OSC 99

`alacritty_terminal` implements neither. [The protocol layer](../src/screen/protocol.rs) of the default engine adds both.

**SGR pixel mouse, mode 1016.** The last encoding a program chooses among 1005, 1006 and 1016 counts, and `CSI ? 1016 $ p` answers `CSI ? 1016 ; 1 $ y` or `; 2 $ y`. The service always reports cells of 9 by 19 pixels (`CELL` in [`terminal.rs`](../shared/terminal.rs)), in the size of the PTY and in the reply to `CSI 14 t`. Every window converts the pointer to these pixels, counting from 1. So an observer with another font or a remote window cannot shift the position. A press on the second cell of the second row sends for example `ESC [ < 0 ; 15 ; 27 M`. Motion inside one of these pixels sends nothing. An older desktop falls back to cell reports of the first xterm protocol. The optional Ghostty engine exports the mode too, but this path is untested.

**Notifications, OSC 99.** [`notices.rs`](../src/screen/notices.rs) joins the chunks and answers. It supports:

| Key | Support |
|---|---|
| `i`, `d`, `e` | identifiers up to 128 characters, chunks, Base64 for each chunk |
| `p` | `title`, `body`, `close`, `alive`, `?` |
| `a` | `report`. A click always selects the pane, so `focus` cannot be turned off. |
| `c`, `o`, `u` | close reports, when to show, urgency |
| others | ignored: icons, sounds, buttons, names, types and expiry |

```text
ESC ] 99 ; i=q : p=? ; ST             the program asks
ESC ] 99 ; i=q : p=? ; a=focus,report : c=1 : o=always,unfocused,invisible : p=title,body,close,alive,? : u=0,1,2 ST
ESC ] 99 ; i=a ; ST                   the user opened notification a
ESC ] 99 ; i=a : p=close ; ST         it is gone
```

The spaces are only for reading. At most 8 unfinished and 64 shown notifications and 4 KiB for each part are kept. A session can send 10 a minute. The text becomes one line without controls and characters that change its direction. The service hands a notification to the window that controls the session if that window supports them. Otherwise it marks an alert. `alive` lists at most 1 KiB of identifiers, the newest first, and questions go unanswered while 16 KiB of replies wait. Reports go only to the process group that was in the foreground when the notification arrived, and never to an interactive shell.

## Terminal and process lifetimes can differ

Two Phase 6 counterexamples reproduced on both engines. Both fixes are in the [shared PTY layer](../src/session.rs).

**File redirection.** The test program redirected all three standard streams to files or the null device and continued working for 750 ms. Previously, EOF or EIO on the master caused the service to drop it. SIGHUP terminated some jobs, and even jobs that ignored HUP were killed after about 300 ms. The service now keeps the master open, stops reading and writing, and waits for the session leader to exit or the user to close the session. It still handles synchronized update timeouts while waiting. If the leader exits first, descendants still get only 300 ms to drain output so the service cannot wait indefinitely. Once all slave handles close, reopening the same device cannot resume I/O. An explicit `close` ends the job. Descendants that leave the session may escape cleanup.

**Long Chinese input.** During review, a 4,507-byte input in Linux canonical mode echoed the final two characters, yet the file contained only 4,095 bytes and ended partway through a Chinese character. See the [canonical line limit in termios](https://man7.org/linux/man-pages/man3/termios.3.html). When a single request contains a line longer than 4,095 bytes, including any application paste markers, the backend now checks `ICANON`. In canonical mode it rejects the entire request and asks the user to shorten the line or use a file. After a rejection, a test successfully wrote 4,095 bytes unchanged followed by a newline. Raw mode still transferred all 4,507 bytes in one request. The check covers only segments separated by CR or LF within that request. It cannot account for existing line contents, escaping, special terminators, or mode changes. Multiple writes can still hit the kernel line limit. Success for guarded input means the daemon queued it. The application may still have received only part of it or never executed it.

```sh
cargo build --locked --release --features ghostty
GLADTERM_ENGINE=alacritty /usr/bin/python3 -m unittest -v tests.test_daemon
GLADTERM_ENGINE=ghostty /usr/bin/python3 -m unittest -v tests.test_daemon
```

All 20 [daemon black-box tests](../tests/test_daemon.py) passed on each engine. Two of the 4 new tests verify that redirected output finishes writing and that explicit close reaps the process. The other two check actual file contents after a long line is rejected and after long input is accepted in raw mode.
