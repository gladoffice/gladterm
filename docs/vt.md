# Phase 2 · Choosing a terminal engine in live sessions

**Decision.** All packages contain libghostty-vt 1.1 and Alacritty, and libghostty is the default. **Terminal engine** in Settings (`terminal_engine` in `settings.json`) chooses the engine of new sessions. Windows and commands such as `gladterm open` and `gladterm run` send it with each `spawn` request, so one service can run sessions of both kinds, and a session keeps its engine until it ends. For `gladterm terminal new` the service reads the settings of its own profile. Without a setting or with an unknown name, as from an older window, the service uses its default, which only `gladterm serve --engine NAME` changes. `gladterm terminal get --json` names the engine of a session.

libghostty needs Zig, which a script downloads, so it is the Cargo feature `ghostty` and off by default. `cargo build` works with the Rust toolchain alone. Such a build runs every session with Alacritty, whatever the settings say. Settings always offers both.

**What drove the decision.** Both engines support the current Bash, Vim, Claude theme selection, input review, and failure recovery workflows. Memory use after repeated scrolling in live sessions, CJK cell widths, and handling of terminal control sequences matter more for GladTerm than raw byte throughput. Ghostty has an advantage on the first two. A common frame format cannot hide all differences, particularly when an application changes the column count. [Packages for every platform](#build-for-other-targets) contain both engines.

## Reproducing the results

Run from the repository root on Linux with [Rust](../rust-toolchain.toml), a C compiler, curl, Python 3.12 or later, and pip. The first build downloads pinned upstream sources, dependencies, and Zig 0.17.1 into `target/vt`. If you already have the matching Zig version, set `ZIG` to the absolute path of its executable. The script corrects one line of the Zig that it downloads. Windows ARM64 needs that correction, so leave `ZIG` unset there. See the [README](../README.md) for GTK and Xvfb dependencies.

```sh
scripts/build_ghostty.py
cargo build --locked --release --features ghostty
cargo test --locked --release --features ghostty
ALACRITTY_REF="$(python3 -m research.replay.compare --path)" \
  cargo test --locked --release --features ghostty chunks:: -- --ignored
python3 -m research.replay.compare
GLADTERM_CLAUDE="$(command -v claude)" GLADTERM_ENGINE=alacritty tests/run.sh
GLADTERM_CLAUDE="$(command -v claude)" GLADTERM_ENGINE=libghostty tests/run.sh
./gladterm serve
```

The [source build](../scripts/build_ghostty.py) links a static library. We also [tested the Arch shared library](../scripts/fetch-ghostty-arch.sh) of the same version on this machine. To use it, run that script and prefix the Cargo commands above with `GHOSTTY_VT_DIR="$PWD/target/vt/arch/usr"`. This embeds an absolute local library path and is suitable only for local experiments. Timings from different packaging configurations are not directly comparable. The default `cargo build --release --locked` requires neither Zig nor an external C library and skips research dependency downloads.

## Build for other targets

`scripts/build_ghostty.py TARGET` takes a Rust target and writes to `target/vt/TARGET`, where [build.rs](../build.rs) finds it. A second call does nothing until the script changes. `--jobs` limits the processes. The checksums of the sources and of Zig for each host are in the script. The CPU baseline is the oldest one of the target, which needs nothing beyond what Rust's needs. The SIMD code chooses faster instructions at run time.

| Rust target | Build on | Upstream support |
|---|---|---|
| `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` | Linux. For the other CPU set `OBJCOPY=llvm-objcopy`. | Tier 1, built and tested |
| `x86_64-apple-darwin`, `aarch64-apple-darwin` for macOS 11 | macOS | Tier 1 from macOS 14, built but not tested for 11 to 13 |
| `x86_64-pc-windows-msvc` | Windows with Visual Studio Build Tools | Tier 1 only for the GNU ABI. Upstream's CI also tests this static MSVC library, but links it with Zig. |
| `aarch64-pc-windows-msvc` | Windows with Visual Studio Build Tools | None. The GNU ABI is built but not tested. |

The tiers are those of `PACKAGING-LIBGHOSTTY.md` in the 1.1.0 source. The GNU static library does not work with Microsoft's linker, for which upstream [recommends the DLL](https://lib.ghostty.org/vt/installing.html#installing-windows). GladTerm builds the library for the MSVC ABI instead. Build for macOS on a Mac. On another system the build skips a step of upstream, and Zig's slower memory functions replace those of macOS.

**Safe build.** The library is built with `ReleaseSafe`. It checks bounds and overflow and stops the service at such an error, where `ReleaseFast` would go on with damaged memory. In six interleaved rounds on a busy computer, 19 MB of plain text took 0.62 s of processor time instead of 0.46 s, against 1.00 s with Alacritty. Colors and full-screen redraws showed no clear difference between the three.

## What belongs in the core

- [Screen](../src/screen.rs) handles one batch of bytes at a time, synchronized update deadlines, sizing, scrollback, and visible frames. [Session](../src/session.rs) owns the PTY, process, ordered input and terminal replies, timers, revisions, and exit handling. The hot path uses one dynamic dispatch per read batch. Plugins stay outside the session loop. Each session drives one parser.
- [One emulator](../src/screen.rs) serves both engines. It is generic over the small trait [`Vt`](../src/screen/vt.rs), so a read costs one dynamic dispatch and a cell none. The [scanner](../src/screen/protocol.rs), [reports](../src/screen/reports.rs), [notices](../src/screen/notices.rs), [pictures](../src/screen/graphics.rs), [numbered rows](../src/screen/output.rs), search, screenshots and frames know nothing about the engine. An engine parses text and commands, hands out rows as neutral cells and follows one marked row while others scroll.
- [Alacritty](../src/screen/alacritty.rs) finds a row again by the address of its first cell. [Ghostty](../src/ghostty.rs) uses tracked grid references of the public API. They do not follow rows that a command moves inside the scroll region. The Rust layer computes these moves and asks the library for the margins with DECRQSS.
- The [C layer](../native/ghostty.c) wraps library handles and borrowed iterators. It copies rows into flat cells with their styles and releases handles on drop. The plugin ABI exposes neither Zig internals nor Rust traits. Rust reads two records of the C layout, `Info` and `Cell`. Both compilers check their sizes and offsets.
- **Synchronized updates.** DECSET 2026 can arrive in the same `read` between an editable prompt and a permission menu. The scanner keeps the bytes of an update until it ends or 150 ms have passed, so neither engine sees the mode. During the update the service exposes only the earlier frame and blocks guarded pastes. Long work on one read or one update takes turns of about 10 ms with other sessions. Until all of it is parsed, clients keep the frame before it, and commands that read or write the terminal wait. Commands that type also wait for the end of an open update. A client without a frame waits for the whole screen. On exit, flushing output, recording exit status, and advancing the revision must happen without an intervening `await`. A review reproduced two different frames exported under one revision during the child exit grace period. A dedicated regression test now covers this case.
- **Limits.** One character keeps at most 32 combining marks. An OSC that never ends stops at 64 KiB. Both limits sit before the engines. A program can come back to a character and add more. For that, the Alacritty adapter counts the marks in the cell, and Ghostty stops at 64.
- **Terminal grid.** The desktop [draws](../native-ui/src/grid/blocks.rs) lines, frames, blocks, shades, Braille patterns, prompt segments and Git branch symbols itself, up to the edges of their cell. Adjacent cells share device-pixel boundaries. Combining sequences, wide characters and all other symbols use the configured font stack. Selecting and copying always uses the original text.
- **Frame deltas.** Both GUIs request `delta:true` on a dedicated `poll` connection. Metadata always contains absolute values. In the row array, `null` reuses that row from the previous frame and an empty array clears it. With `row_refs:true`, a number refers to a zero-based row of the previous frame. The daemon checks the exact row contents before sending a reference. The desktop reuses glyph layouts for unchanged and moved rows, paints selection and cursor colors separately, and drops cached layouts when the pane is hidden. The connection's baseline must match the session, `after` revision, and dimensions. Initial reads, reconnects, size changes, stale revisions, and missing baselines all require a full frame when new content is available. Each connection holds at most one baseline and releases it on replacement, when deltas are disabled, or on disconnect. If the next request is still incomplete 2 seconds after the server sends a reply, it releases the baseline but keeps any bytes already read. Even after that timeout, an unchanged revision returns only the sequence number. The next change triggers a full frame. Frames exceeding 4,096 runs or 256 KiB of text capacity are ineligible as baselines. `Session` uses a weak reference to share a frame across readers of the same revision. Freeing objects may leave resident pages in the allocator. The service still scans the entire visible screen and compares it row by row. Direct export of dirty rows from the parser remains unimplemented.
- **Pictures.** Both engines show them in the same way. The picture storage of Ghostty stays off. The [service](../src/screen/graphics.rs) checks the size, stores what the program sent and moves the cursor. The [desktop](../native-ui/src/grid/pictures.rs) decodes it in a background task of its own, so PTY output, drawing and input do not wait for a decoder. Only opening a session decodes its pictures before the first frame. Both use one [SIXEL reader](../shared/sixel.rs).
  - *SIXEL* pictures live in grid cells with private characters. Scrolling, margins, erasing and later text therefore need no extra rules. The cursor goes to the row where the last band starts, as on a VT340. Mode 8452 leaves it to the right. Mode 80 draws at the top left without scrolling. Every picture has its own 1,024 colors. An unused pixel shows the cell background. The service answers DA1 with `62;4;22`, and XTSMGRAPHICS with its fixed limits. Pictures that no cell shows are freed when the terminal is idle, when scrollback is cleared or when room is needed. That search reads the whole history, so each piece of output causes at most one. After that, the oldest pictures make room.
  - *Placeholders* (U+10EEEE) are read from the cells of each exported frame. Neighboring cells join into one rectangle. Search, copied text and the command line see spaces.
  - *Animations* are stored as steps, and each step reaches a window once. The time since the last command tells the frame, so the service has no timer and a window that reconnects continues at the right place. Painting a visible animation starts one timer for its next frame. A picture takes at most 1,024 steps, and the animations of one terminal can paint 32 Mi pixels in total. After that, or without room, a program gets `ENOSPC`.
  - *Limits.* A side has at most 8,192 pixels. SIXEL data that paints the same pixels again and again is refused. Relative placements and transfers through files or shared memory return `ENOTSUP`. A new width while a full-screen program runs can tear a SIXEL picture in the hidden scrollback. Prompt marks and pictures of Kitty and iTerm2 stay with their text if their row is certain, and are dropped otherwise. That is so on Windows, with modes 47 and 1047 instead of 1049, with text below the cursor when the program starts, and more than 1,000 rows above it. With Ghostty a narrower window also tears SIXEL pictures in the visible scrollback, because its API can change only cells on the screen.
- **Search snapshots.** The service returns logical lines and their distances above the live viewport on a `transcript` request. Each entry in the snapshot’s `wraps` array gives the zero-based logical line index and UTF-8 byte offset of a continuation row. This lets a client jump to a match after a wide character without inferring the terminal’s wrapping from the search font.
- **New sizes on Windows.** ConPTY has a screen of its own without a history. After a new size it leaves its top row in place, adds empty rows below and draws every row again from the first. An engine that filled a taller screen from the history would let it draw over those rows. So on Windows the screen keeps the same top row as ConPTY, also after a full-screen program ends. If the top row was the end of a wrapped line, a wider window can show that part again in the history. [A test](../tests/windows/test_service.py) compares the rows with the screen of the console host after each new size.
- **Keys and identity.** Programs can ask for [enhanced keys](../shared/input.rs) with the Kitty protocol or modifyOtherKeys. Level 1 of the latter leaves keys alone that already have a code, as in xterm. Both engines answer `CSI > c` with `CSI > 0 ; 2600 ; 1 c`, because Emacs asks for the background color only from a certain version on.
- **132 columns.** The window decides about the width. `CSI ? 3 h` and `CSI ? 3 l` only clear the screen, and only after a program set mode 40. Without it they do nothing, as in xterm.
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

These measurements predate the shared emulator. Clients can scroll back at most 4,000 lines with both engines. Ghostty evicts whole pages, so it keeps one page more than that. The page of a narrow window has more rows, and the target follows the width. Its byte limit is 32 MB, enough for 4,000 rows of 400 columns. A test fills the history at 2, 7, 80 and 400 columns with plain and some colorful rows. Wide rows with a different color in every cell can still leave the history of Ghostty early.

## Protocol and platform limits

In [45 recordings and reduced cases](../research/replay/README.md), both engines now produce the same final text and cursor for 40 recordings. The other five are differences between the libraries, listed below. For each engine, we fed the entire recording at once and in chunks of 1, 7, 128, or 4096 bytes. The complete final frame, all accessible scrollback pages, and the replies matched across chunk sizes. [A second test](../src/screen/fuzz.rs) sends the same random commands to both engines and compares every frame, reply and event. It names the few steps that cause a difference. A third sends broken and hostile output, resizes between any two bytes and checks every cell. Set `SEEDS=600` for longer runs of these two.

Ghostty gives each half of a flag two columns. The Rust layer hands it the private characters U+10F000 to U+10F019 of one column in their place and turns them back when it reads rows, so a flag takes 2 columns with both engines.

**What still differs.** Only the libraries decide about these. In most cases Ghostty matches xterm.

| Topic | Alacritty | Ghostty |
|---|---|---|
| Emoji of several characters, after a program sets mode 2027 | the width of each character, like `wcwidth` | 2 columns |
| Emoji selector after a digit, `#` or `*`, as in keycaps | kept | dropped |
| Cursor after IL and DL | keeps its column | first column |
| Erasing with a wrap pending | keeps the wrap or the last character | erases and forgets the wrap |
| Tab, IND and RI with a wrap pending | wraps later | stays on the row |
| CUU and CUD | ignore the margins | stop at them |
| Origin mode | CPR and CHA are wrong | relative to the margins |
| `CSI 21 m` | cancels bold | double underline |
| `CSI ? J`, `CSI ? K` | nothing | spares protected characters |
| `ESC # 8` | keeps the cursor | moves it home |
| `_` in DEC graphics | blank, like xterm | underscore |
| REP after a combining mark | repeats the mark | repeats the letter |
| Shorter window on the alternate screen | keeps the upper rows | keeps the lower rows if they have text |
| Another height with a wrap pending above the last row | rows come from the history and go at the bottom | a taller window adds empty rows, a shorter one moves rows to the history |
| Shorter window with one or no rows in the history, after a scrolled view | keeps the prompt | can move the prompt to the history and the cursor to the first row |
| Taller window during a full-screen program, with the cursor of the shell above its last row | brings rows of the shell back | adds empty rows below them |
| Narrower and wider again with the cursor to the right of the text on its row | keeps the lines apart | can join the line with the next one |
| Entering the alternate screen | fills it with the current background | leaves it blank |
| `CSI 1 J` with the cursor on the second row | keeps the first row | clears it |
| Insert mode (IRM) that moves or cuts a wide character | can lose the character beside it | exact |
| Overwriting a wide character that wrapped to its row | keeps the empty cell above in copied text | forgets it |
| DECSTR, 47, 1047, margins 69, 2027, DA3 | no support | support |
| OSC 21 | no support | sets and resets colors, never answers |
| OSC 8 with 2,047 to 4,096 bytes, or some 3,000 different links close together | keeps every link | keeps the text without some links |
| `ESC c` | keeps replaced colors | restores them |

**Open issues**

1. The baseline budget limits neither the memory of an engine nor the current full frame. A global memory budget across processes, isolation from malicious input, and multi-day stress results remain outstanding.
2. The input paths of Windows ConPTY and macOS need more testing on real computers.
3. The service answers neither XTGETTCAP nor DECRQSS and does not name its engine in reply to XTVERSION. Programs that look for the name of a terminal would expect the abilities of the Ghostty app.
4. The [1.1.0 release notes](https://lib.ghostty.org/vt/release-notes.html) cover reflow fixes for complex graphemes and links. Apply the [stability contract](https://lib.ghostty.org/vt/stability.html) to the pinned headers and the library actually linked. Ghostty's MIT license does not cover all statically linked components. [Their notices](../licenses/libghostty-vt.txt) ship with every package. Review them for each new version of libghostty-vt or Zig. Keep local shared library paths out of packages.

**Criteria for adoption.** Keep a single owner per session, immutable viewports, cancellable readers, and guarded input. Defer shared memory, cross-engine migration, and dual parsing. If cross-platform dependencies become impractical to maintain, or if input-to-pixel tracing shows that extracting G's render state consistently blocks other sessions, keep A and address the large increments in scrollback allocation first. If both engines miss the tail latency target, test spreading busy sessions across a few independent reactors. The current design keeps PTY handling, parsing, and readers together without dedicating several threads to each session.

### Mode 1016 and OSC 99

`alacritty_terminal` implements neither. [The protocol layer](../src/screen/protocol.rs) adds both for every engine.

**SGR pixel mouse, mode 1016.** The last encoding a program chooses among 1005, 1006 and 1016 counts, and `CSI ? 1016 $ p` answers `CSI ? 1016 ; 1 $ y` or `; 2 $ y`. The service always reports cells of 9 by 19 pixels (`CELL` in [`terminal.rs`](../shared/terminal.rs)), in the size of the PTY and in the reply to `CSI 14 t`. Every window converts the pointer to these pixels, counting from 1. So an observer with another font or a remote window cannot shift the position. A press on the second cell of the second row sends for example `ESC [ < 0 ; 15 ; 27 M`. Motion inside one of these pixels sends nothing. An older desktop falls back to cell reports of the first xterm protocol.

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
GLADTERM_ENGINE=libghostty /usr/bin/python3 -m unittest -v tests.test_daemon
```

All 20 [daemon black-box tests](../tests/test_daemon.py) passed on each engine. Two of the 4 new tests verify that redirected output finishes writing and that explicit close reaps the process. The other two check actual file contents after a long line is rejected and after long input is accepted in raw mode.
