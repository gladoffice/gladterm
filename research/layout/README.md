# Terminal grids, flexible layouts, and mapping input back to the source

**Recommended architecture.** Give each PTY one authoritative VT state machine. A client can keep both a grid view and a document view. In the document view, plugins can turn rows into tables, insert buttons after links, or hide entire sections. The original grid takes focus and handles pointer input when the user interacts with a full-screen application. Switching views alone should leave the PTY size unchanged.

Even perfect recognition cannot solve every input mapping problem. Imagine a row of 20 cells. Collapse 10 into an icon and add a button beside it. A click on the icon cannot identify a unique source cell among the 10, and the button has no source cell at all. Even recording the origin of every glyph may leave no way to map drag selections, pixel-based mouse events, or selections across lines back to the grid. Passing a click straight through to a TUI could accidentally confirm an action while the user is reading.

**Layouts can change freely. Define separately which interactions can reach the application.** When the mapping is uncertain, use the first click only to switch back to the grid. Let the user repeat the action there. In grid view, report events according to the [xterm mouse protocol](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html) and the modes the application has enabled.

The experiments in this directory are independent of the main prototype. They ran only the xterm.js parser, Pango, and real GTK widgets. The discussion of DomTerm, Extraterm, Warp, and Neovim draws on source code and public upstream reports. We did not benchmark those applications as a whole.

## Reproducing the experiments

On Linux, install Node.js, npm, a C compiler, pkg-config, the PangoCairo development package, DejaVu Sans, Noto CJK, PyGObject and GTK3 for the system Python 3, Xvfb, and xauth. Use a private Xvfb server so **Select All** leaves the desktop’s PRIMARY selection alone. One case in the full GTK stress test uses about 45 seconds of process CPU time. You can also specify a row count and strategy for an individual run.

```sh
cd research/layout
npm ci --ignore-scripts --no-audit --no-fund
npm test
cc -std=c17 -O2 -Wall -Wextra -Werror shape.c $(pkg-config --cflags --libs pangocairo) -o /tmp/layout-shape
/tmp/layout-shape
xvfb-run -a env GDK_BACKEND=x11 NO_AT_BRIDGE=1 /usr/bin/python3 anchors.py
# Run one case in isolation.
xvfb-run -a env GTK_THEME=Adwaita GDK_BACKEND=x11 NO_AT_BRIDGE=1 /usr/bin/python3 anchors.py 300 stage30
# This integration test writes to the clipboard. Keep xvfb-run and run from the repository root.
cd ../..
xvfb-run -a env GRID_X11_TEST=1 GTK_THEME=Adwaita GDK_BACKEND=x11 NO_AT_BRIDGE=1 /usr/bin/python3 -m research.layout.lifecycle
```

The tests ran on Ubuntu 26.04 with an i7-12700H, Node 24.21.0, GTK 3.24.52, and Pango 1.57.0. Other builds and tests ran in the background, and CPU frequency varied. The figures indicate orders of magnitude and illustrate failure modes. They cannot predict performance on a user’s GPU, in GPUI, or with different fonts.

## Counterexample 1. Identical text can have different origins

[projection.test.mjs](projection.test.mjs) uses `@xterm/headless 6.0.0` pinned by npm, with the public proposed API enabled. Eight tests send carefully constructed protocol bytes directly to the real parser and inspect its buffer or replies. A passing test reproduces the observed behavior, including bugs.

| Operation | Local observation | Implication for the API |
|---|---|---|
| Write `中é👩‍💻 ` followed by a URL colored with SGR. | The prefix spans 18 UTF-8 bytes and 9 UTF-16 code units. The URL starts at zero-based column 6 with the default Unicode 6 tables and column 8 with the Unicode 11 addon. | Regex offsets cannot serve directly as column numbers. Plugins need the column ranges returned by the engine. |
| Write `https://host/path` at a width of 12 columns. Repeat using CUP to move to the next row before writing the path. | The two rows look identical in both runs. Only natural wrapping sets `isWrapped`. | A full preceding row alone is insufficient reason to join lines. Multiline URLs drawn with absolute positioning need application cooperation, or the detector must accept some missed matches. See a [similar upstream case](https://github.com/xtermjs/xterm.js/issues/5793). |
| Write `hello中` and `hello\u0020中` (`U+0020` denotes a literal space) at a width of 6 columns. | Both soft-wrap. The last cell of the first row is empty in one case and contains an explicit space in the other. Converting to fixed-width strings makes them identical. Trimming also loses the distinction. | Skip only the padding cell left by a wide character. Preserve real spaces across soft wraps. |
| Mark a row containing a URL, send a carriage return, clear the row, and rewrite it. | The marker survives even though the text now points to a different address. The engine disposes of it only when the row falls out of the limited scrollback buffer. | A marker tracks a row. An action attached to it must also check for content changes. |
| Write the label `docs` with two different OSC 8 targets, then switch to an alternate screen with identical content. | The visible string and row number stay the same. | Cached text cannot verify a hidden URI or screen identity. The test only checks that the labels match. The [source](https://github.com/xtermjs/xterm.js/blob/6.0.0/src/common/InputHandler.ts#L3008-L3046) shows that the URI is stored separately. |
| Fill the cursor row with `https://site.edu`, shrink from 16 columns to 8, then restore the width. | With `reflowCursorLine=false`, only `https://` remains. Enabling the option preserves the original text. | Sending a resize on a GUI view switch can prevent a return to the original screen. See the [origin of the option](https://github.com/xtermjs/xterm.js/issues/5213) and a [later report](https://github.com/xtermjs/xterm.js/issues/6130). |
| Replay a byte stream containing a cursor position query (CPR). | Reading the screen produces no reply. Parsing the stream again sends another cursor position report. | Reconnect clients with state snapshots. Rendering history must never resend protocol replies, notifications, or automation actions. |
| Try every split point for two chunks of `A個B` and `👩‍💻`. | Splitting at `E5 80∣8B` drops `個`. Splitting at `E2 80∣8D` drops the joiner. | We initially suspected column conversion. Reducing the input traced the bug to [this version’s UTF-8 decoder](https://github.com/xtermjs/xterm.js/blob/6.0.0/src/common/input/TextDecoder.ts#L155-L167), which masks continuation bytes before checking for zero. [Upstream merged a fix](https://github.com/xtermjs/xterm.js/pull/6004). This result applies to the tested release. |

Engine tests should cover every byte boundary. Writing only complete characters or substituting a single decoded string for PTY bytes bypasses the last case. Even identical width tables cannot guarantee that emoji occupy the same number of columns across fonts, TUIs, and remote libraries.

## Counterexample 2. Inline objects can participate in layout without persistent widgets

[shape.c](shape.c) uses Pango’s shape attribute to place a 64 px object after a URL. The start of the trailing text moved from 211 to 275 px. Limiting the line width to 275 px moved its y coordinate from 3 to 24. A hit at the object’s center mapped exactly to UTF-8 byte index 30. The probe rejected a click outside the layout. The logical rectangle for a Hebrew character had a width of −11 px, ruling out a monotonically increasing table of x coordinates. The [Pango hit-testing API](https://docs.gtk.org/Pango/method.Layout.xy_to_index.html) returns a byte index and the leading or trailing edge within a grapheme. Check its return value because it also supplies a nearby position for out-of-bounds clicks.

The benchmark rotated the order of the four conditions below. After 20 warm-up rounds, it collected 301 samples per condition. Each sample queried the dimensions of 30 rows, rewriting dirty rows with mixed Chinese and English text and a frame number. Rich text rows also included one object. Timing used a monotonic clock and excluded painting, event callbacks, accessibility, window composition, and GPU operations.

| Dirty rows | Plain text p50 / p95 | With object p50 / p95 |
|---|---|---|
| 30 | 1073 / 1672 μs | 1275 / 2036 μs |
| 1 | 37 / 67 μs | 42 / 75 μs |

**Interpretation.** Avoiding repeated layout work matters more than removing one object. The placeholder tests only measurement and hit detection. A real button still needs keyboard focus, painting, an accessible name, and action routing.

[anchors.py](anchors.py) uses a real 720 × 480 `Gtk.TextView` with `Gtk.TextChildAnchor` and `Gtk.Button`. Each row contains a link, Chinese text, and a literal U+FFFC. Each condition ran once in a fresh process, with a baseline taken after the empty window settled. CPU time includes construction, insertion, and subsequent GTK event processing. The event loop ran for at least 100 ms of wall time. Idle sleep contributed no CPU time. PSS came from the process’s `smaps_rollup` and excludes the X server.

The CPU timer stopped before selecting all and reading the text, clearing the buffer, running garbage collection, and processing events again. We explored the strategies in separate rounds without repeat samples to estimate variance.

| Rows | Strategy | CPU ms | ΔPSS after loading (KiB) | ΔPSS after clearing (KiB) |
|---|---|---:|---:|---:|
| 30 | plain | 46.5 | 2142 | 2226 |
| 30 | buttons | 72.3 | 2659 | 2786 |
| 30 | stage | 67.3 | 2643 | 2794 |
| 300 | plain | 74.5 | 2196 | 2320 |
| 300 | buttons | 487.1 | 5174 | 5348 |
| 300 | stage | 427.3 | 5365 | 5525 |
| 300 | top30 | 324.3 | 2706 | 2421 |
| 300 | stage30 | 68.8 | 2548 | 2723 |
| 1500 | plain | 245.9 | 2539 | 2863 |
| 1500 | buttons | 44940.5 | 22165 | 22603 |
| 1500 | stage | 9923.3 | 17617 | 17973 |
| 1500 | top30 | 937.0 | 2893 | 3078 |
| 1500 | stage30 | 134.6 | 2816 | 3158 |

`plain` appends plain text one row at a time. `buttons` appends each row and immediately mounts its button. `stage` builds a detached buffer first, then attaches it to the view and mounts the buttons in a batch. `top30` and `stage30` use the `buttons` and `stage` strategies respectively, mounting buttons only for the first 30 rows. They approximate the effect of keeping fewer widgets mounted. Neither dynamically mounts or unmounts widgets during scrolling. Batching also contributes to the speed advantage of `stage30` over `plain`, so the comparison cannot isolate the cost of a single button.

The [GTK 3.24.52 source](https://github.com/GNOME/gtk/blob/3.24.52/gtk/gtktextview.c#L4192-L4232) iterates over child widgets and validates anchor layout during size allocation. This is consistent with the slowdown at high anchor counts, though it cannot explain all of the elapsed time on its own. The test verified that the horizontal distance between iterators on either side of the first button equaled its allocated width. Reading the selection with [get_text](https://docs.gtk.org/gtk3/method.TextBuffer.get_text.html) preserved the original U+FFFC and excluded anchors. Stripping every U+FFFC would corrupt the original text.

After clearing the buffer, the child count fell to zero and the first anchor was deleted, but PSS did not fall with it. This observation can neither establish nor rule out a leak. That would require checking live objects and memory trends over repeated load and unload cycles in the same process.

**Decision.** In the prototype, keep a few native widgets in visible content and store only data in scrollback. For production, favor inline objects from the text layout engine, controls created on demand, and hit regions confined to the viewport. Prefer native widgets for their lower accessibility implementation cost if they can match the latency and resident memory of this approach during continuous scrolling, session switching, and frequent updates on target systems.

## Integration check

[lifecycle.py](lifecycle.py) calls the main prototype’s `plugins.lens.handle` and `ui.document.Document.render` directly. In a private Xvfb session, it replaced the text 1,000 times. Each revision included three new URLs preceded by Chinese characters, combining marks, emoji, and a literal U+FFFC. Every revision had three active child widgets. Clearing the buffer left zero.

At revisions 1, 100, 500, and 1,000, selecting all returned text identical to the source. Emitting the `clicked` signal on a real button put a URL from the current revision on the clipboard each time. At the last three checkpoints, a Python weak reference to the first revision’s button had expired.

Process PSS at those checkpoints was 41,099, 41,114, 47,456, and 38,515 KiB respectively, and 38,515 KiB after clearing. Total process CPU time was 6.61 seconds. PSS varies with other users of shared libraries. The short run showed no monotonic increase but cannot rule out a leak. This check bypassed IPC and the PTY, the event queue may have coalesced paints, and the test did not simulate a physical pointer. It measures neither actual frame rate nor end-to-end interaction.

The prototype expresses link ranges as Unicode scalar offsets in plugin output, limited to the visible screen. The start or end of the string may contain only part of a URL that crosses the screen boundary. A selection in the text view can copy the visible text exactly, but this gives no guarantee of recovering the original PTY bytes or a hidden OSC 8 target.

## Source comparisons

The versions below come from the source trees we reviewed. Branch links can change as projects evolve. License notes cover only the listed repositories or files. We did not audit transitive dependencies or port source code from these applications.

- **xterm.js 6.0.0.** The [link provider](https://github.com/xtermjs/xterm.js/blob/6.0.0/addons/addon-web-links/src/WebLinkProvider.ts#L104-L197) scans a local window across soft wraps, converts match offsets to columns cell by cell, and handles early wrapping of wide characters. The [marker implementation](https://github.com/xtermjs/xterm.js/blob/6.0.0/src/common/buffer/Buffer.ts#L627-L658) tracks trimming, insertion, and deletion. The [reflow tests](https://github.com/xtermjs/xterm.js/blob/6.0.0/src/common/buffer/Buffer.test.ts#L385-L624) cover markers and wide characters. It is a useful browser client or reference for differential protocol testing. Flexible layout needs additional work. [MIT license](https://github.com/xtermjs/xterm.js/blob/6.0.0/LICENSE).
- **DomTerm.** The master branch identified itself as 3.2.0 on 2026-11-22. [Cursor movement](https://github.com/PerBothner/DomTerm/blob/master/hlib/terminal.js#L2028-L2070) traverses DOM nodes. [Line wrapping](https://github.com/PerBothner/DomTerm/blob/master/hlib/terminal.js#L7694-L7730) distinguishes fixed columns from variable-width content. [Mouse handling](https://github.com/PerBothner/DomTerm/blob/master/hlib/terminal.js#L4543-L4570) temporarily borrows the cursor cache to approximate positions. DomTerm demonstrates both the feasibility of a single DOM document and the long-term cost of tying protocol semantics to layout. Reconsider the DOM approach if most content comes from a cooperating REPL. The [root license file includes BSD 3-Clause](https://github.com/PerBothner/DomTerm/blob/master/COPYING).
- **Extraterm.** The master branch identified itself as 0.82.0 on 2026-12-12. [Command boundary handling](https://github.com/sedwards2009/extraterm/blob/master/main/src/terminal/Terminal.ts#L1613-L1678) and [terminal frame detachment](https://github.com/sedwards2009/extraterm/blob/master/main/src/terminal/Terminal.ts#L987-L1011) allow history blocks to live independently of the active emulator. The [extension registry](https://github.com/sedwards2009/extraterm/blob/master/main/src/extension/BlockRegistry.ts) matches declarations to factories. [Autolink](https://github.com/sedwards2009/extraterm/blob/master/extensions/Autolink/src/Autolink.ts) subscribes separately to screen and history updates and rescans one row at a time, which limits detection of multiline URLs. Its block API is a useful model. Prefer [shell integration](https://wezterm.org/shell-integration.html) for command boundaries. [MIT license](https://github.com/sedwards2009/extraterm/blob/master/LICENSE.txt).
- **Neovim v0.11.5.** [Inline virtual text](https://github.com/neovim/neovim/blob/v0.11.5/src/nvim/drawline.c#L895-L985) affects column widths, horizontal clipping, and priority handling. Independent decoration ranges and explicit rules for which side owns a boundary are worth adopting. An editor can know the intent of each edit. A terminal sees only the cells left after an overwrite. In a later version, [a mismatch between wrapped height and painted output](https://github.com/neovim/neovim/issues/42182) caused cursor and scrolling errors. Hit testing, painting, and height measurement must share one layout result. [Apache 2.0 and Vim terms both apply](https://github.com/neovim/neovim/blob/v0.11.5/LICENSE.txt).
- **Warp.** On master as of 2026-12-12, [grid resizing](https://github.com/warpdotdev/warp/blob/master/crates/warp_terminal/src/model/grid/resize.rs#L57-L82) skips reflow on the alternate screen and for certain interactive programs that are still running, keeping intermediate frames out of scrollback. [Block layout](https://github.com/warpdotdev/warp/blob/master/app/src/terminal/block_list_element.rs#L3209-L3330) passes height updates twice, and the [height index](https://github.com/warpdotdev/warp/blob/master/app/src/terminal/model/blocks.rs#L2341-L2448) has a path that rebuilds it from scratch. This matches parts of a [report of latency in long-running sessions](https://github.com/warpdotdev/warp/issues/15262). We did not reproduce the reported leak or latency. Use an incrementally updated tree of cumulative heights to avoid recomputing all of scrollback every frame. The [licensing notes](https://github.com/warpdotdev/warp#licensing) limit MIT coverage to two UI crates. The terminal and application logic fall under the AGPL. GladTerm draws only on the architecture.

## Requirements for a production plugin API

1. **Source ranges and invalidation.** The host gives the plugin immutable visible text and a mapping from UTF-8 byte ranges to source cell ranges. Each source reference includes the session, screen, content revision, row, and half-open column range. Matching text alone cannot establish that an action is still valid. If the engine cannot keep source references stable across reflow, discard old actions and rebuild them from the new snapshot. The prototype can invalidate the whole screen. In production, limit invalidation to dirty regions and adjacent soft-wrapped rows so unrelated updates do not keep interrupting selections.
2. **Projection and hit testing.** Text retains its source. Inserted objects record their left and right boundaries, and collapsed blocks keep lists of original ranges. The layout engine produces the final geometry for both painting and hit testing. Changes to zoom, font, width, folding, or the set of plugins invalidate that geometry. Styles can stack. When multiple plugins replace the same range, define a deterministic order and report conflicts explicitly. Handle hits on controls within the GUI. Give the grid priority for applications using the alternate screen or mouse reporting.
3. **Selection and quoting.** Keep visible plain text, original ranges, and link targets separate. Copy what the user sees by default and clearly label quotes from the source. Once the source range is gone, allow copying only from an existing snapshot. Never turn a selection into a PTY operation automatically when visual order differs from source order. These mappings cannot reveal permission state, focus, or input buffers that the application has not exposed.
4. **Lifecycle.** Build rich layouts only for visible content. Reclaim geometry, widgets, and callbacks as content leaves the viewport. Release block indexes and private plugin data when trimming history. Scrolling off the screen says nothing about whether an operation has finished. Reconnecting, reloading plugins, and scrolling through history may recompute projections but must never trigger live side effects. OSC markers in TTY output provide semantic hints and cannot serve as trusted authorization signals.
5. **Open questions.** Run regression tests for keyboard and mouse input, screen readers, IME preedit, and selections on real high-DPI displays with right-to-left graphemes and emoji font fallback. During a drag selection, trigger redraws, window reflow, plugin removal, and mouse mode changes. Verify that stale actions never reach a new program. If an application supplies its own continuous, addressable semantic model, reconsider mapping some high-level actions back to it.
