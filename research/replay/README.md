# Tracing nine replay differences to terminal behavior

This follow-up to the [three-engine replay](../engines/README.md) compares two backends integrated into GladTerm. A uses alacritty_terminal 0.26.0 and vte 0.15.0. G uses libghostty-vt 1.1.0. W refers only to the previously tested zeughaus-wezterm-term 0.1.0. We traced W's behavior in the source without rebuilding it or extrapolating to other WezTerm versions.

**Update.** The two backends now share the code around their engines. DECCOLM no longer changes the width of G, and the text and cursor agree in 40 of 45 recordings. `decaln_reset`, `erase_in_line`, `saved_cursor`, `saved_cursor_alt` and `selective_erasure` still differ. [What still differs](../../docs/vt.md#protocol-and-platform-limits) lists the reasons. The rest of this page describes the earlier state.

**Results.** With real PTYs, A and G agreed on the final visible text and cursor in 37 of 45 recordings. The same eight recordings as in the first round showed text differences. Only three showed cursor differences. Changing just the underscores in the prompt resolved both cases with `saved_cursor` in the name. Changing just the initial column count resolved both vttest text differences.

Two findings have more direct consequences for users. G can change its grid width while the application continues drawing at the original PTY width. A exported overlapping text after erasing half of a Chinese character. We fixed the latter and retested it. The results below distinguish the first run from the individual cases we reran after fixes.

For each of 45 recordings on both backends, all four chunk sizes produced the same full frame, scrollback pages, and reply bytes as feeding that engine the whole recording at once. Live I/O, timing, and memory pressure may still affect the results. The corpus also favors Alacritty.

## Reproducing the results

Run from the repository root on Linux x86_64 with Rust, Python 3, a C toolchain, and the dependencies used by GladTerm's Ghostty build. Skip the first two steps if you already have a release binary with both engines. We used the Arch Linux packages for the 1.1.0 shared library, Highway 1.4.0, and simdutf 9.3.3. For that build, we exported `GHOSTTY_VT_DIR=$PWD/target/vt/arch/usr` and added its `lib` subdirectory to `LD_LIBRARY_PATH`. The commands below build the same version from source by default. We did not compare the two distributions' binaries. The last step requires Xvfb, xauth, xterm, and working X fonts.

```sh
scripts/build_ghostty.py
cargo build --locked --release --features ghostty
python3 -m research.replay.compare
ALACRITTY_REF="$(python3 -m research.replay.compare --path)" \
  cargo test --locked --release --features ghostty chunks:: -- --ignored
xvfb-run -a python3 -m research.replay.compare --xterm
```

- [compare.py](compare.py) finds 45 recordings totaling 956,209 bytes in the Alacritty package pinned by Cargo. It opens a fresh session for each recording using the dimensions in `size.json`. [writer.py](writer.py) disables PTY echo and newline translation and writes the original bytes. After the program exits normally, the script compares the full frames returned by `poll`. It joins the text on each line and trims trailing whitespace. It reports differences in the cursor, mode set, scrollback length, soft wraps, and raw run arrays separately. Runs include the starting column, text, foreground, background, style, and column width. Differences in run boundaries count too. For hidden cursors, only visibility matters. GladTerm uses each backend's session settings and scrollback limit, without reconfiguring the host from the recording's `config.json`. Replay does not simulate how the original application would react to terminal replies.
- [chunks.rs](chunks.rs) calls the same `Engine::open` and `Screen::advance` in GladTerm's test process. It feeds each engine either the entire input at once or chunks of 1, 7, 128, or 4096 bytes. It compares the final full frame, every accessible scrollback frame reached by paging to the top, and the bytes queued for device replies. Writes across a PTY can coalesce. This test controls exactly how many bytes the parser receives per call. It flushes synchronized output at the end. Intermediate draws, timer scheduling, application reads, and exhaustive chunk boundaries are outside its scope.
- For reduced cases, a program running in a real PTY requests a cursor position report (CPR), reads back `CSI row;column R`, and uses `TIOCGWINSZ` to read the width visible to the application. In column-switching tests it waits 250 ms, sends `CSI 999 G`, and requests another CPR to measure the parser's effective width at the right edge. This probe changes the final cursor position. Using xterm 407 under Xvfb and exporting text via Media Copy, we independently checked 15 short cases and four original recordings. Printed text cannot establish how glyphs look on screen, and xterm behavior varies from that of other terminals. We enabled `allowWindowOps` for one fixed column-switching case only. Keep it disabled for untrusted output.

[Upstream ref.rs](https://docs.rs/crate/alacritty_terminal/0.26.0/source/tests/ref.rs) constructs a terminal with the recording's scrollback settings, uses a `Mock` that ignores events, and compares the serialized grid after parsing the entire recording. Those 45 cases serve as regression tests for one implementation. Here we compare two real hosts without treating either as universally correct. Grid coordinates below start at zero. CPR rows and columns start at one.

## Why the engines differed

In the first round, A differed from the earlier G in eight recordings and from W in four. Together those comparisons identified nine distinct recordings. We traced the differences using reduced cases, escape sequences in the original recordings, and the code paths in each library.

| Recording | Cause and effect on applications |
|---|---|
| `decaln_reset` | `ESC # 8` fills the screen with `E`. A leaves the cursor in place. G and xterm move it home, as does W's code. After the prompt, A ends at (33,4) and G at (33,1). This screen alignment test says little about ordinary redraws. |
| `deccolm_reset` | With mode 40 disabled, the application requests 132 columns. A still clears the screen and homes the cursor, ending at (33,1). G ignores the request and ends at (33,29). In a 105-column probe with `AB`, the request, then `Z`, xterm displays `ABZ`. The engine's mode policy determines whether earlier content stays visible. |
| `erase_chars_reset` | Only A and W differed. The recording contains `CSI 10; D` and `CSI 4; X`, each with an extra empty parameter. W's single-value parser accepts zero or one parameter and its tokenizer records the semicolon itself. It may therefore ignore both the cursor-left and erase commands. This inference comes from W's source. A, G, and xterm all show `ab  ef` in the reduced case with or without the trailing semicolon. |
| `erase_in_line` | The last column is full and a wrap is pending. A returns immediately for EL0. For EL1 and EL2 it clears cells but keeps the wrap pending. G and xterm cancel it. Each of three `b` characters starts a new line in A. A ends at (0,11) and G at (0,8). |
| `saved_cursor` | The shell prompt contains an underscore after the DEC graphics character set is restored. A maps it to a space. G and W leave `0x5f` unchanged. Replacing only `_` with `-` in the recording makes A and G agree on text. The short case `ESC ( 0 x_x` has no cursor save or restore operations. A and xterm show `│ │` and G shows `│_│`. |
| `saved_cursor_alt` | The recording leaves a wrap pending in the last column of the primary screen, switches screens with mode 1049, then saves and restores the cursor on the alternate screen. A and G both end at (0,13). Only two underscores in the prompt on row 12 differ. Replacing them with `-` resolves the difference. W homes the cursor on entering the alternate screen, which could explain its (0,3). In a separate reduced case, A and G both put all three vertical bars on the next line, while xterm puts the first bar in the last cell of the previous line. Agreement between two engines can still mask differences with others. |
| `selective_erasure` | The recording protects `B` in `ABC`, then issues DEC selective erase commands `CSI ?2J` and `CSI ?2K`. A's vte only matches ordinary ED and EL, so stale text can survive. A leaves two lines of `ABC`. G keeps only `B` on each line, consistent with the single-line xterm probe. Plugins cannot infer from visible text alone that an earlier interaction is still active. |
| `vttest_cursor_movement_1` | The recording starts at 105 columns, enables mode 40, requests 80 columns, then draws a box with relative movements and absolute positioning. Only the right border on row 23 differs. A stays at 105 columns and G switches to 80. The text agrees when both start at 80 columns. |
| `vttest_insert` | This case also requests 80 columns. The top line already contains 80 copies of `A`. The program places `B` in the second cell and inserts 78 asterisks. At 105 columns, 25 copies of `A` remain visible to the right of `B`. At 80 columns, they fall off the edge. A and xterm with the tested defaults retain them. G loses them. The text agrees when both backends start at 80 columns. |

### Source code and upstream tests

- [A's Term](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/term/mod.rs) implements `swap_alt`, `deccolm`, `decaln`, `clear_line`, and `write_at_cursor`. [vte's ansi.rs](https://docs.rs/crate/vte/0.15.0/source/src/ansi.rs) maps characters and dispatches CSI sequences with private prefixes. In [W's csi.rs](https://docs.rs/crate/zeughaus-wezterm-escape-parser/0.1.1/source/src/csi.rs), compare `ParseParams for u32` with [vtparse's parameter collection](https://docs.rs/crate/zeughaus-vtparse/0.7.0/source/src/lib.rs). W uses separate functions for [cursor and screen switching](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/terminalstate/mod.rs) and for [the graphics character set and DECALN](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/terminalstate/performer.rs).
- G's [character mapping table](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/charsets.zig#L54-L92) starts remapping at `0x60`. The fields copied by `cursorCopy` during [screen switching](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/Terminal.zig#L5860-L5921) differ from those recorded when [saving the cursor](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/Terminal.zig#L2707-L2757). [Upstream Zig tests](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/Terminal.zig) include `Terminal: decaln reset margins`, `Terminal: saveCursor pending wrap state`, `Terminal: eraseLine resets pending wrap`, `Terminal: eraseLine complete protected requested`, `Terminal: DECCOLM without DEC mode 40`, and `Terminal: mode 1049 alt screen plain`. We reviewed the source without running the full upstream suite.

## Three findings beyond text comparison

### Three measures of width after switching columns

**Measurements.** Starting at 105 columns, the same short test program emitted `CSI ?40 h`, `CSI ?3 h`, and `Z`. It then moved the cursor to the far right and read the device report. The xterm runs bypassed GladTerm's frame protocol.

| Host | PTY width seen by program | CPR column at right edge | Exported grid width |
|---|---:|---:|---:|
| A | 105 | 105 | 105 |
| G | 105 | 132 | 132 |
| xterm 407 with local defaults | 105 | 105 | — |
| xterm 407 with allowWindowOps enabled | 132 | 132 | — |

Replacing the last mode command with `CSI ?3 l` left G's PTY at 105 columns while both the CPR and frame showed 80. Five vttest recordings differed in final width. Three of them, `vttest_origin_mode_1`, `vttest_origin_mode_2`, and `vttest_scroll`, had identical text and cursor positions after trimming trailing whitespace. Ignoring dimensions and modes can overstate compatibility.

**Source review.** [xterm's control sequences](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html) distinguish modes 3 and 40, and its [window policy](https://invisible-island.net/xterm/manpage/xterm.html) has a separate `ColumnMode` setting. G's [stream_terminal.zig](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/stream_terminal.zig#L2143-L2148) calls [deccolm](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/Terminal.zig#L4917-L4954) directly. Ignoring XTWINOPS resize callbacks in the host leaves this path active. [Upstream discussion 14540](https://github.com/ghostty-org/ghostty/discussions/14540) raises the same issue for multiplexers.

For fixed panes, first negotiate column switching or add an engine policy that lets the terminal clear the screen and home the cursor independently of resizing. If applications can control the width, the session owner must resize the PTY in sync, use the new grid for hit testing, and publish a new full frame to clients. Restoring the old width after reading a chunk cannot recover characters already wrapped, overwritten, or pushed off the right edge within that chunk. G remains a candidate backend until this trade-off is tested. Transparent substitution across arbitrary applications is still unproven.

### Erasing half a wide character and preserving column positions

**Measurements and fix.** Following [Ghostty's multi-cell EL cases](https://ghostty.org/docs/vt/csi/el), we wrote `AB橋DE` to an 8×4 PTY, erased one half of the wide character, and wrote `X`. Neither case appears in the 45 recordings.

| Subsequent bytes | A before the fix | A after the fix, G, and xterm |
|---|---|---|
| `CSI 4 G`, `CSI 0 K`, `X` | `橋` occupied cells 3 and 4, and `X` also occupied cell 4 | `AB X`, cursor (4,0) |
| `CSI 3 G`, `CSI 1 K`, `X` | Cell 4 was skipped, shifting `DE` one column left | `  X DE`, cursor (3,0) |

[Alacritty issue 3726](https://github.com/alacritty/alacritty/issues/3726) discusses corruption when overwriting wide characters. Although `write_at_cursor` checks adjacent cells, `clear_line` had already removed the flags from one half of the pair. By the time the write arrived, the pair was no longer recognizable. GladTerm's [screen.rs](../../src/screen.rs) now exports a double-width character only for a complete leading and trailing cell pair. A stray half becomes a blank in its original column. We reran only the two affected real PTY cases after this fix. It resolves overlapping text and lost columns on export while leaving the upstream grid unchanged. Other combinations of insertion, deletion, and reflow could still leave stray cells.

### Does clearing the screen add lines to scrollback?

**Measurements.** Final scrollback length differed in 10 of 45 recordings. We found 0 differences in mode sets and 1 recording with different wrap flags. These counts can overlap. In a separate test, we printed `output` and a prompt on the next line, sent `CSI H CSI 2 J`, then scrolled to the top to read the actual text.

| Context at screen clear | Lines available in A | Lines available in G |
|---|---:|---:|
| No markers | 2 | 0 |
| OSC 133 A and B mark the prompt and the start of input | 2 | 2 |
| An additional OSC 133 C marks the start of command execution | 2 | 0 |

On A's primary screen, `clear_viewport` moves content into scrollback. G checks the prompt state in [eraseDisplay](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/Terminal.zig#L4492-L4565). The probe isolates one cause of differences. Resizing, scrolling regions, and other factors may also contribute to the ten recordings. Clearing the screen offers no guarantee that records are erased. The UI should distinguish scrollback from current output. Plugins must never treat past text or prompt markers that applications can emit as user approval.

**Run differences on the first pass.** Ten recordings differed in their raw run arrays. Eight also differed in text. In the other two, `hyperlinks` and `colored_underline`, A split some identically styled ASCII text into one run per character. For example, A exported `foo` as three runs and G as one. [Cell::zerowidth](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/term/cell.rs) can return a present but empty slice when a hyperlink or colored underline occupies `CellExtra`. GladTerm now handles both absent and empty slices. We reran those two recordings separately. The complete `lines` arrays now match across backends, with 14 and 26 runs respectively. The common frame format omits the original OSC 8 target and underline color. Avoid inferring a hidden URL from the displayed text.
