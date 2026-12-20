# Choosing a native GUI for GladTerm with reproducible experiments

These standalone experiments test windows and fonts using a synthetic 24×80 ASCII table with working controls for links. They run without a PTY. The main experiments cover session management, input safety, and interaction with real applications.

## Recommendation

Keep three kinds of data in the host application. The terminal grid describes the screen, a semantic document describes structured content, and a draft holds local input. Try GPUI first for the native Rust client. Draw the grid directly, use native components for controls, and virtualize free-form documents by block. Keep GPUI entities, view lifecycles, font objects, and Rust traits out of the public plugin API.

Keep GTK as a Linux baseline for input methods, software rendering, and correctness. The final choice depends on frame times, graphics memory use, Chinese input, and accessibility on physical hardware.

### Why the same text needs two rendering paths

1. **Live grid.** Columns, rows, pixel dimensions, and terminal modes determine the geometry the PTY sees. Give each run an explicit starting column and batch adjacent single-cell characters with the same attributes. Preserve terminal cell spans when wide characters, variable-width fallback fonts, combining sequences, or ligatures could cross a boundary. Split or clip runs as needed. Position each new run at its starting column so errors cannot accumulate. Use the same cell geometry for hit testing, selection, and the cursor. A click on the second cell of a wide character belongs to its first cell. Font size, character count, UTF-16 length, and natural layout width cannot reliably tell you the terminal column. No single reflow strategy preserves all ligatures, right-to-left text, and graphics protocols.
2. **Semantic document.** Plugins describe blocks with source ranges, accessible names, and action IDs. The host shapes text, breaks lines, lays out buttons, and handles hit testing. Each button has its own event target. Copying the source text excludes button labels. When a view spans lines, hides content, or reorders it, positions may have a many-to-many mapping or no inverse mapping at all. A click without an unambiguous source position can trigger only a document action. The host cannot turn it into TUI mouse input. Anchor scrolling to a block ID and an offset within it. Remeasure heights when the font, DPI, or width changes. Discard blocks and actions when they become invalid or their source scrolls out of terminal history. GPUI’s [ListState](https://docs.rs/crate/gpui/0.3.0/source/src/elements/list.rs) supports splicing, overdraw, and dynamic heights, with tests for scroll anchoring. It looks promising for variable-height lists. This experiment did not test virtualization at 100,000 blocks.
3. **Input.** The client owns the draft. Display preedit text locally while the input method editor (IME) composes it. Only committed text enters the draft or passes through to the terminal. When the IME consumes Enter, Esc, or an arrow key, skip global shortcuts for that key. On a transfer of control, view change, disconnect, or plugin unload, cancel composition or wait for the user to confirm. An old candidate must never reach the new foreground program. GPUI’s [EntityInputHandler](https://docs.rs/crate/gpui/0.3.0/source/src/input.rs) uses UTF-16 code units for ranges. [TextRun](https://docs.rs/crate/gpui/0.3.0/source/src/text_system.rs) uses UTF-8 bytes. Convert explicitly between the two and keep both separate from terminal columns. The [XIM probe](src/ime.rs) replaces the entire preedit string and appends committed text. It lacks selection and partial replacement.

GPUI’s [apply_force_width_to_layout](https://docs.rs/crate/gpui/0.3.0/source/src/text_system/line_layout.rs#958) decides when to advance using shaped glyph positions and a half-cell threshold. It has no knowledge of the placeholder cell that follows a wide glyph in a VT grid. Shaping a whole line once with `force_width` can therefore misplace everything that follows.

[Zed’s terminal_element.rs](https://github.com/zed-industries/zed/blob/main/crates/terminal_view/src/terminal_element.rs) skips wide-cell placeholders, batches contiguous columns by style and row, and draws rectangles for block elements. It also draws IME preedit text and positions the cursor separately. These techniques are worth adopting. The [terminal_view manifest](https://github.com/zed-industries/zed/blob/main/crates/terminal_view/Cargo.toml) lists dependencies on the workspace, editor, project, theme, and settings crates and declares GPL-3.0-or-later. Implement the small rendering layer independently and leave the full crate in Zed.

## Comparing the options

| Option | Verified implementation | Decision and reasons to reconsider |
| --- | --- | --- |
| GPUI 0.3.0 | [gpui_platform](https://docs.rs/crate/gpui_platform/0.3.0/source/src/gpui_platform.rs) selects the platform. Linux builds can enable X11 and Wayland independently. The [Linux graphics context](https://docs.rs/crate/gpui_renderer_wgpu/0.3.0/source/src/wgpu_context.rs) uses wgpu with Vulkan and GL support. The [text system](https://docs.rs/crate/gpui_renderer_wgpu/0.3.0/source/src/cosmic_text_system.rs) handles fonts, fallback, and shaping. GPUI supports custom `Element` implementations and `canvas`. | Suitable for both the grid and controls. Consider a platform toolkit or a separate renderer if extended testing on real devices reveals IME failures, unrecoverable driver errors, or excessive resource use on low-end hardware. |
| GPUI Kit, Component, and Shell 0.13.0 | [Kit](https://docs.rs/crate/gpui-kit/0.13.0/source/Cargo.toml), [Component](https://docs.rs/crate/gpui-component/0.13.0/source/Cargo.toml), and [Shell](https://docs.rs/crate/gpui-shell/0.13.0/source/Cargo.toml) default to a separate package, gpui-pre 0.3.16, under Apache-2.0. Shell includes QuickJS, components, and a webview by default. | Rust types from the two packages are incompatible even when their names match. Consider the input component once the dependencies align and multiline Chinese input, selection, and accessibility work reliably. Keep the full scripted UI stack optional for the terminal. |
| GTK 3 + Pango | Tested GtkBox, GtkLabel, GtkButton, the frame clock, and Pango. GTK supports [GtkIMContext](https://docs.gtk.org/gtk3/class.IMContext.html). [VTE](https://gnome.pages.gitlab.gnome.org/vte/gtk3/class.Terminal.html) also offers PTY, search, selection, and hyperlink APIs. | A mature Linux baseline. Giving the VTE widget ownership of VT state complicates sharing a single interpretation of the stream across a headless daemon and multiple clients. GTK could lead for a local Linux app that prioritizes system controls and IME support. Cross-platform delivery still needs packaging, DPI, and native interaction tests on each OS. Review the [GTK license](https://github.com/GNOME/gtk/blob/gtk-3-24/COPYING), part of the LGPL family, before distribution. |
| iced_widget 0.14.2 | MIT. [text_editor](https://docs.rs/crate/iced_widget/0.14.2/source/src/text_editor.rs) handles preedit, cursor rectangles, IME commits, and editing actions. | A second Rust option if GPUI version changes or text input become costly to maintain. It still needs a custom grid and tests for platform input integration. Untested. |
| Blitz DOM 0.3.0-beta.6 | MIT or Apache-2.0. The [manifest](https://docs.rs/crate/blitz-dom/0.3.0-beta.6/source/Cargo.toml) lists Stylo, Taffy, Parley, optional AccessKit, and custom widgets. [IME events](https://docs.rs/crate/blitz-dom/0.3.0-beta.6/source/src/events/ime.rs) follow the focused node. | Try a separate document panel if desktop documents need complex CSS or DOM widgets. This adds work for styling, resource loading policies, and focus management across views. Untested. |
| hui 0.1.0-alpha.6 on crates.io | The [input state](https://docs.rs/crate/hui/0.1.0-alpha.6/source/src/input.rs) still has a TODO for text input. The [manifest](https://docs.rs/crate/hui/0.1.0-alpha.6/source/Cargo.toml) declares GPL-3.0-or-later. | Skip this option. Several projects share the name hui. This review covers only griffi-gh/hui. |

Two design ideas from Shell are worth reusing. [SpecArena](https://docs.rs/crate/gpui-shell/0.13.0/source/src/spec.rs) records descriptions, freezes a snapshot, and reuses successful results on redraw. [Policy](https://docs.rs/crate/gpui-shell/0.13.0/source/src/policy.rs) follows calls and asynchronous continuations.

Embedding Shell directly carries a performance risk. The [QuickJS watchdog](https://docs.rs/crate/gpui-shell/0.13.0/source/src/engine/quickjs/sandbox.rs#774) allows 2 seconds for rendering and layout, 5 seconds for events, and 10 seconds for module loading. Even if interrupts work, a malicious or unexpectedly slow script could block many frames. Have plugins generate snapshots in a separate execution environment. The host should render only the latest valid snapshot that matches the current source. Running arbitrary Rust widgets, writing directly to the system clipboard, and sending input automatically require more trust than submitting text blocks.

### Versions, issues, and licensing

The official [GPUI repository](https://github.com/zed-industries/gpui) is still pre-1.0. The [release notes](https://github.com/zed-industries/gpui/blob/main/RELEASE_NOTES.md) cover platform crate renames, font feature type changes, and glyph handling fixes. Fixes listed under Unreleased may be missing from the locked version.

An [X11 Chinese input issue](https://github.com/zed-industries/zed/issues/60578) suggests a useful long-running test. The [X11 code in 0.3.0](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#789) explicitly clears XIM state after an error and falls back to key events. Test what happens when the IME service exits mid-session, restarts, or loses and regains focus. GPUI also has a [bidirectional text tracking issue](https://github.com/zed-industries/gpui/issues/262). These reports identify risks. Whether they reproduce locally is still unknown.

On Linux X11, `cargo tree --locked --prefix none --format '{p} {l}'` produced 422 distinct package and version pairs, including the probe, build dependencies, and macros. GPUI itself uses Apache-2.0. The chain zed-font-kit → dirs → dirs-sys pulls in option-ext 0.2.0 under MPL-2.0. Other declarations include Unicode-3.0, BSD, and Zlib. Following [Mozilla FAQ Q8 and Q11](https://www.mozilla.org/en-US/MPL/2.0/FAQ/), check source availability for MPL files separately. Assess the choice of a permissive license for the project’s own source independently of obligations for redistributing binaries. This review leaves target platforms, system libraries, embedded fonts, assets, and modified versions for a full compliance audit.

## Reproducing the experiments

On Linux x86_64, install Rust 1.100.1, a C compiler, pkg-config, and the GTK 3 and libxkbcommon-x11 development packages. Install DejaVu Sans Mono, Noto CJK, and Noto Color Emoji. The scripts need Mesa’s `lvp_icd.json`, Xvfb, xauth, dbus-run-session, xwininfo, xprop, xdotool, xclip, and Python 3. Input tests also require [Fcitx5 and Rime](../ime/README.md). Screenshots use ImageMagick’s `import`. The launcher uses a temporary HOME, a private Xvfb display, and a separate session bus.

```bash
cd research/gui
cargo +1.100.1 build --release --locked -j3
cc -Wall -Wextra -Wno-unused-parameter -Werror -O2 gtk.c -o target/gtk-probe $(pkg-config --cflags --libs gtk+-3.0)
./run.sh target/gtk-probe target/release/gpui-probe
PROBE_SCREEN="$PWD/ime-local.png" ./run.sh --ime target/release/gpui-probe
```

Run `target/release/gpui-probe inline` directly to open a native window. Click **Copy** on any row to copy its link. Click **Run** to expand the button and shift the text beside it to the right. The window closes when measurement finishes. Other modes are `rows`, `grid`, and `cells`.

For hardware GPU tests, run the program directly in an X11 session on the target machine. Record the `gpu` output, DPI, fonts, and driver. The automated script explicitly requests software rendering. The probe prints the text it receives, so use only public test strings.

We encountered three issues during setup.

- The release build failed on Rust 1.99.0 because `trim_prefix_suffix` and `drop_guard` were unstable. To investigate window behavior, we temporarily enabled those features in the affected local debug dependencies. The release performance figures exclude that debug build. Use the toolchain above.
- The test machine had the `libxkbcommon-x11.so.0` runtime library but lacked the linker name supplied by the development package. We added a `.so` symlink to the same library in a private temporary directory and set `LIBRARY_PATH`, leaving system directories untouched. The temporary filesystem also hit a user quota. Use a regular disk for the build.
- EGL reported missing DRI3 under Xvfb. Read the device report alongside the results table. These runs did not measure resident GPU resources, device loss, monitor refresh, or physical key-to-pixel latency.

## Measurement method

The window measured 980×640 and used 16px DejaVu Sans Mono. Each frame updated the four-digit counter at the start of every 80-byte ASCII row. Both implementations warmed up for 10 callbacks, then calculated nearest-rank percentiles over 60 consecutive callback intervals. GPUI recorded timestamps on entry to `Render`. GTK recorded them on entry to the frame clock tick.

CPU time is the sum of Linux user and system ticks across all process threads divided by ticks per second. Proportional set size (PSS) comes from `smaps_rollup`. It apportions shared pages and includes in-process software rendering. The separate X server, IME, and system services fall outside the measurement.

| Mode | Work per frame |
| --- | --- |
| rows | One text control per row |
| inline | Split each row at byte 34 and insert a working **Copy** button between the two pieces |
| grid | Draw 24 ASCII runs on one GPUI canvas with a fixed 10px advance |
| cells | Create 1,920 child divs in GPUI, one per ASCII character, to measure per-cell component overhead |

In `inline` mode, the [driver](run.py) clicks **Copy** on the first row and checks that the system clipboard matches the first URL exactly. In every mode it clicks **Run** and verifies that the adjacent text’s layout coordinates move right. A separate IME test switches to a real input method, types `nihao` followed by Space, and checks the text committed to the window.

The frameworks have different default frame pacing. GPUI rebuilds its element tree every frame, while GTK reuses widgets. GTK can also reuse static suffixes, though dynamic content still needs updating. Software rasterization and CPU frequency scaling affect the measurements. The difference between `inline` and `rows` includes text splitting, text cache hits, and button interaction costs. These short runs cannot resolve differences smaller than one refresh interval or predict how the frameworks rank on a hardware GPU.

## Observations

**Glyph widths.** We measured the x-coordinate of the trailing `x` after shaping. The reference layout assigns one column each to `A`, `B`, and `e` with a combining acute accent, and two columns each to the Chinese character and the emoji clusters in this sample. These widths define the test geometry. CLIs and Unicode versions may differ. The width of `A` sets the cell width in each system, 10px for Pango and 9.633px for GPUI. GPUI’s forced layout uses the latter width. All values below are in pixels.

| Input | Pango expected | Pango natural | GPUI expected | GPUI natural | GPUI forced |
| --- | ---: | ---: | ---: | ---: | ---: |
| ABx | 20 | 20 | 19.266 | 19.266 | 19.266 |
| A中x | 30 | 26 | 28.898 | 25.633 | 19.266 |
| Aéx | 20 | 20 | 19.266 | 19.266 | 19.266 |
| A🙂x | 30 | 30 | 28.898 | 29.555 | 19.266 |
| A👩‍💻x | 30 | 30 | 28.898 | 29.555 | 19.266 |

For `A中x`, forcing the width placed the `x` a full cell too early. Treating the cell width as the glyph advance fails as early as the second character. A monospaced family cannot enforce its metrics on every fallback font.

**Chinese input successes and failures.** Both debug and release builds of GPUI received `你好` from Rime. The screenshot shows the release build. This run observed only the final commit, leaving candidate window placement and preedit styling unverified.

When we started Rime with a fresh configuration, opened the GPUI window, and focused it immediately, the window sometimes received the pinyin one letter at a time. We temporarily enabled X11 and zed_xim debug logs. In one failed run, the client sent `ResetIc` and `CreateIc` with `input_method_id` set to 0 before `ConnectReply` arrived. It then reported `XIMClientError` and received only ASCII. [GPUI’s FocusIn and enable_ime code](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#823) checks only whether the object exists. The [XIM connection callbacks](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/xim_handler.rs) set the input method ID after `OpenReply`. The sequence strongly suggests a race. The [desktop client](../../vendor/zed-xim/src/x11rb.rs) now checks the handshake phase before sending these requests. Run the [early focus check](../../docs/ime.md#x11) on the current desktop without the prototype’s focus delay.

In the successful control run, we waited for the dictionary, moved the pointer outside the new window, and then focused it. The logs showed `ConnectReply` arriving before the client obtained a context. The script’s 6-second focus delay isolates startup conditions. Set `PROBE_FOCUS_DELAY=0` to try early focus. Scheduling affects the outcome. Keep this delay out of the application. Instead, create the input context (IC) when the connection signals readiness and show users when the IME is unavailable. IME service restarts, repeated focus changes, Wayland, and hardware GPUs still need separate tests.

**Standalone release builds.** The test machine ran Ubuntu 26.04 on an i7-12700H with Rust 1.100.1 at opt-level 2, GTK 3.24.52, Pango 1.57.0, GPUI 0.3.0, and Mesa 26.0.8 llvmpipe with LLVM 21.1.8. We prefixed the first `run.sh` command above with `taskset -c 0,2,4,6` and set `LP_NUM_THREADS` to 3. Each mode ran in its own process on the same Xvfb display, in table order. `CLK_TCK` was 100.

| Window | p50 (ms) | p95 (ms) | CPU over 60 intervals (s) | Initial PSS (KiB) | Final PSS (KiB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| GTK rows | 16.645 | 17.380 | 0.41 | 28876 | 29026 |
| GTK inline | 16.605 | 17.346 | 0.48 | 28798 | 28998 |
| GPUI rows | 47.998 | 64.019 | 4.83 | 114626 | 145112 |
| GPUI inline | 47.998 | 63.151 | 4.94 | 99924 | 131616 |
| GPUI grid | 48.004 | 64.031 | 4.24 | 99148 | 130824 |
| GPUI cells | 95.994 | 112.027 | 6.85 | 112849 | 145397 |

Both toolkits passed the clipboard check. Clicking **Run** moved the start of the sample text on the right from 276 to 406px in GTK and from 277 to 403px in GPUI. Adding 24 buttons produced no detectable increase in the median interval. The cost of 1,920 child divs was already apparent, and a real terminal may have many more rows and columns. Prefer batched grid drawing.

PSS differed between the first GPUI window and subsequent processes. Sampled CPU frequency fell from about 1.8GHz to 400MHz during the run. The sample size, framework caches, and frequency scaling make it difficult to draw conclusions about memory savings from inline buttons or GTK’s relative speed on a hardware GPU. Account for the cost of software rasterization when choosing how to start on systems without hardware acceleration.

Before choosing a toolkit, alternate between implementations over several runs with the same power state, visible content, and refresh rate. Compare presentation times on real GPUs, graphics memory use, idle wakeups, and key-to-pixel latency. Test Chinese IME restarts, focus changes between the address bar and the TUI, 125% scaling, mixed character widths, right-to-left text, partial redraws, scroll anchoring in long documents, and screen reader order. If GPUI falls short on correctness or resource use across platforms, the same data boundaries allow a fresh look at native toolkits while keeping the PTY and plugin models intact.
