# Should Ghostty export cells in batches?

**Keep the current per-cell implementation.** Moving the loop into C required preserving UTF-8 data across cells. Median export time rose for all four inputs. Reading a whole row of raw cells directly was much faster for plain ASCII rows with no styling or grapheme changes. If production profiles show that these rows account for much of the cost, optimize them separately and keep per-cell export for everything else. If rich text dominates or most rows stay the same, investigate skipping unchanged rows first.

## Reproducing the benchmark

Run these commands from the repository root on Linux x86_64 with Rust 1.94, cc, curl, GNU tar, and zstd. The measurements used CPU 2. Adjust the affinity to suit your machine. The Arch packages require compatible versions of glibc and libstdc++.

```bash
scripts/fetch-ghostty-arch.sh
GHOSTTY_VT_DIR="$PWD/target/vt/arch/usr" taskset -c 2 research/ghostty-export/run.sh
```

The benchmark used Arch's [libghostty-vt 1.1.0-1](https://archive.archlinux.org/packages/l/libghostty-vt-1.1.0-1-x86_64.pkg.tar.zst), Highway 1.4.0-1, and simdutf 9.3.3-1. The download script pins the file checksums. We verified all three package signatures on the test machine using archlinux-keyring 20261204-1 from the same Arch repository. The shared library may differ from a Zig source build in its baseline CPU, linking options, and SIMD dependencies.

## Comparison method

All three variants use the same 120×40 libghostty-vt instance and C adapter. After parsing a fixed input, the benchmark repeatedly updates the render state from the unchanged grid and exports every row. The timings cover sampling the render state, reading rows and cells, and writing the result to a single reusable vector in Rust. This includes each cell's display width, style, foreground and background RGB values, and UTF-8 text, plus each row's wrap flag.

Before timing each workload, the benchmark checks that all three exports match byte for byte. It excludes the PTY, input parsing, merging `Run` values, allocating color strings, JSON, IPC, and the GUI. The fixed streams are synthetic microbenchmark inputs. Their mix of characters may differ from real TUI output.

- **per-cell** calls the same `gladtermvt_cell` as the main implementation. Rust reads and copies one cell before requesting the next.
- **batch** moves the loop into C, crossing the Rust/C boundary once per row. The UTF-8 buffer in `gladtermvt_cell` is valid only for the current cell, so this variant makes an extra copy into a separate buffer for the row. For these known inputs, the benchmark reserves an average of 16 bytes per column and aborts on overflow. The main prototype grows its UTF-8 buffer on demand.
- **batch-ASCII** tries the [raw cell view](https://lib.ghostty.org/vt/guide-rendering.html) for rows without styles or combining characters. It reads each cell's public content tag, width, and code point. Any special cell or non-ASCII character sends the entire row through batch. The implementation uses the row's styled/grapheme flags and leaves private bit fields untouched. Before adopting it, verify hidden text, partial overwrites, background erasure, reflow, and wide-character boundaries. The experimental code accepts only the script's fixed inputs.

Each workload runs for 16 rounds. Each variant exports 32 consecutive frames per round, and the order rotates. The table shows the median [minimum, maximum] time per frame in µs for the 15 rounds after warm-up. Repeated frequency samples on the i7-12700H showed about 400 MHz while other logical CPUs built the library from source. With this much variation, the results cannot predict absolute times at normal clock speeds or establish whether small differences are repeatable.

| Content of 40 rows | per-cell | batch | batch-ASCII |
| --- | ---: | ---: | ---: |
| Short commands, mostly blank | 1608 [1292, 1625] | 1751 [1475, 1873] | 735 [434, 768] |
| 108 ASCII characters per row | 1893 [1725, 4177] | 2122 [1917, 3196] | 871 [541, 1458] |
| SGR, Chinese, combining characters, emoji | 1727 [1336, 2768] | 1876 [1684, 3825] | 1920 [1693, 3581] |
| True color, hidden text, background erasure | 1727 [1635, 1881] | 1908 [1739, 2345] | 1923 [1709, 2166] |

### Static library built from the same release

The second run used the project's standard static build from the official 1.1.0 source with Zig 0.17.1, ReleaseFast, the baseline CPU target, and SIMD enabled. The inputs, sampling method, and affinity to logical CPU 2 stayed the same. Frequency samples at the start and end were both about 1.6 GHz while a separate shared library build was still running. Both tables show the same relative trends. The different CPU conditions make it impossible to attribute the absolute differences to the libraries or linking methods.

```bash
scripts/build_ghostty.py
env -u GHOSTTY_VT_DIR taskset -c 2 research/ghostty-export/run.sh
```

| Content of 40 rows | per-cell | batch | batch-ASCII |
| --- | ---: | ---: | ---: |
| Short commands, mostly blank | 412 [377, 667] | 428 [405, 716] | 188 [155, 292] |
| 108 ASCII characters per row | 454 [422, 475] | 492 [465, 634] | 222 [208, 288] |
| SGR, Chinese, combining characters, emoji | 393 [246, 773] | 433 [278, 516] | 433 [278, 910] |
| True color, hidden text, background erasure | 376 [280, 402] | 423 [376, 532] | 411 [381, 868] |

**The benchmark covers a simple batching strategy.** Having Zig write graphemes directly into the caller's row buffer could eliminate a copy. That would require retrying when the buffer fills and managing ownership across cells. This benchmark tested neither that design nor reuse of individual rows from a previous frame. Even with fewer FFI calls per row, color resolution and grapheme conversion still go through libghostty's public C API.

## Where does memory go after a large window closes?

```bash
# Run on Linux with glibc after building the official static library.
env -u GHOSTTY_VT_DIR taskset -c 2 research/ghostty-export/retention.sh
```

[Ghostty's cache documentation](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/render.zig#L281-L289) warns about resident memory after large frames. [Shrinking the window height](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/render.zig#L1098-L1114) frees the storage for each row beyond the new height, though some capacity can remain. The process's resident memory also includes free pages that the allocator retains.

The [experiment](retention.c) used the official 1.1.0 static library, glibc 2.43, and the same C adapter. Three separate processes each held 8 instances with scrollback disabled. Every sample verified that scrollback remained empty. Each instance first captured an 80×24 frame, resized to 400×200, and filled the screen with bold blue ASCII text.

- The first group skipped frame capture at the larger size.
- The second explicitly requested one large frame.
- The third made no large frame request. After filling the screen, the program sent DECSET 2026 and DECRST 2026 once each.

All three groups then cleared the screen, resized to 80×24, wrote the same marker, and verified that it appeared. When rebuilding the render state, the experiment kept the original terminal and rechecked the dimensions and the first cell. It used no PTY, GUI, Rust strings, or client caches for incremental updates.

The table reports each process's proportional set size (PSS) in KiB at each stage. The last two columns show [glibc allocation statistics](https://man7.org/linux/man-pages/man3/mallinfo.3.html) and terminal page usage for the group that explicitly requested a large frame. The glibc value, `mallinfo2().uordblks + hblkhd`, reflects the allocator's view. The terminal library reports the sum of `resident_bytes` for the primary and alternate screens. Some of those pages may be untouched, and the total excludes `RenderState`. The measures overlap and cannot be added together. The experiment calls [malloc_trim(0)](https://man7.org/linux/man-pages/man3/malloc_trim.3.html) to measure how much free memory the process can return.

| Stage | No large frame | Explicit large frame | Sync only | glibc allocated, explicit | Terminal pages, explicit |
| --- | ---: | ---: | ---: | ---: | ---: |
| 80×24 | 2,806 | 2,866 | 2,862 | 1,093 | 3,104 |
| 400×200 | 8,040 | 35,176 | 35,175 | 38,897 | 6,208 |
| Back to 80×24 | 3,044 | 27,336 | 27,335 | 5,196 | 3,104 |
| trim | 3,044 | 6,520 | 6,519 | 5,196 | 3,104 |
| Rebuild RenderState only | 3,044 | 6,360 | 6,359 | 1,100 | 3,104 |
| Trim again | 3,044 | 3,168 | 3,167 | 1,100 | 3,104 |
| Close all instances | 2,980 | 3,104 | 3,103 | 38 | 0 |
| Final trim | 2,016 | 2,104 | 2,103 | 38 | 0 |

**PSS alone overstated how much memory was still in use.** The first trim cut PSS by about 20.3 MiB while the number of bytes glibc reported as allocated stayed flat. Rebuilding the render state then freed 4 MiB of allocated memory. The sync-only group cost nearly as much as the explicit capture group. The [official rendering guide](https://lib.ghostty.org/vt/guide-rendering.html) requires capturing the current contents as soon as a hold begins, so the adapter updates `RenderState` in that callback even without readers. To avoid this cost for unobserved sessions, we would first need to decide how a client joining during a hold waits for a safe frame.

**Keep the terminal state of idle sessions.** If the render cache needs to be reclaimed, consider rebuilding it only under memory pressure and outside an active synchronized update. Measure the latency of the next frame first. Avoid calling trim on every frame. Each mode went through a single resize cycle, too little to estimate a long-term leak rate. Other platforms and allocators remain untested.
