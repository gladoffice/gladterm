# Variable-height rows in the GPUI Reader

**Keep the GPUI 0.3.0 `List`.** In both rounds with 200 paragraphs, laying out paragraphs on demand reduced GUI CPU time and screen update latency when repeatedly rewriting the first paragraph. Both implementations passed the same interaction checks. The results for scroll latency and memory use overlap, so neither has a clear advantage on those measures.

## Layout and input

[Reader](../../native-ui/src/reader.rs) holds the entire visible document returned by the plugin. Each paragraph has its own line height, spacing, background, and font. Copy ranges split paragraphs into runs. Plain text, links, buttons, and trailing text wrap together in a flex layout. Copying a link copies only its visible text.

Clicks and drag selections use text coordinates from the current layout. A selection stores paragraph numbers and UTF-8 byte offsets within each paragraph. Copying across paragraphs reads the text from the document, skipping buttons. Even if scrolling unmounts the start of the selection, the original text remains available.

- Reader never generates terminal coordinates. Selecting, copying, quoting, transforming text, and inserting local line breaks all leave the PTY untouched.
- Plugin link ranges count Unicode code points. The host [validates the result](../../native-ui/src/worker.rs) and converts the ranges to byte offsets during layout. Preedit and candidate window callbacks use UTF-16. Cursor movement and deletion in the draft follow grapheme boundaries.
- Document changes invalidate the old selection. Mouse event handlers check whether they still reference the current document to detect stale events. Reader preserves the scroll position by paragraph number and offset within the paragraph. Inserting paragraphs at the top can change what the user sees because the current API has no stable semantic anchors.
- When content changes but the paragraph count stays the same, the list remeasures the heights. When the count changes, Reader resets the list and restores the logical position. GPUI invalidates cached measurements when the available width changes. See `ListState::remeasure_items` and `List::prepaint` in the local Cargo source at `gpui-0.3.0/src/elements/list.rs`. The list measures 100 px ahead. The results apply only to this GPUI version and window.
- The plugin receives the [draft](../../native-ui/src/editor.rs) only when the user clicks **Transform**. The editor discards the result if the text has changed or composition is active when it arrives. On a mouse press during composition, GPUI’s X11 backend may call `unmark_text` first. The local editor then cancels preedit and restores the previously selected text.
- The [input method comparison](../ime/native.md) found that the application still cannot see composition state that the default Fcitx5 XIM setup omits. Typing `nihao` in the draft, pressing F6 before selecting a candidate, and then pressing Space sent `你好` to the PTY. **Select or cancel the candidate before switching.** Pasting requires a separate review and accepts a single printable line of up to 8 KiB. It rejects Unicode format characters, which also excludes some emoji sequences that use a zero-width joiner (ZWJ).

This layout wraps text in runs delimited by buttons and links. A long suffix can move to the next line as a unit, leaving space that a continuous text layout engine could fill. Very long paragraphs and local drafts still undergo shaping in full. Cross-platform accuracy needs separate testing for complex bidirectional text, clicks inside ligatures, and the composition caret.

The list reduces the cost of offscreen controls. The plugin still processes the entire screen snapshot. Switching back to the terminal leaves the draft in window memory. Once a trusted plugin receives a draft for transformation, the host cannot prevent it from saving a copy. For daily use, keep document coordinates and the review rules, compare the editor with mature text controls, and prioritize tests for large pastes, undo, screen readers, and input methods.

## Measurements

The test ran on 2026-12-13 on Linux x86_64 with Rust 1.100.1, a GPUI 0.3.0 release build, Xvfb at 1600 × 1100, a 940 × 866 window, Mesa software Vulkan, and `LP_NUM_THREADS=3`. The server used Alacritty. The one-minute system load average was 14.65 at the start. Processes had no CPU affinity restrictions. Other processes on the shared host can affect timing and the share of memory pages attributed to each process.

The [benchmark](../../bench/reader.py) used `cat` in a real PTY to display a reproducible file containing Chinese and English. On a 100-column, 200-row screen, Lens produced 200 paragraphs and 64 links with Copy buttons among long headings, body text, and added and deleted lines. Both builds shared the plugin, painting code, and selection logic. A used a scroll container that mounted all paragraphs at once. B used a `List` that mounted them on demand. The script opened separate windows in A, B, B, A order. Each measurement included 6 warm-up events followed by 60 timed events. The script waited for a visible change before sending each subsequent event.

* **Updates.** The original benchmark sent a cursor-home sequence and one character through the control connection to `cat` in raw mode. The first line alternated between addition and deletion styles. Timing ran from sending the command to detecting the expected background color, including the service, PTY, plugin, and GUI. Since the introduction of exclusive control, the script feeds `cat` through a test-only FIFO. New timings start at the FIFO write and are not directly comparable with the historical results.
* **Scrolling.** XTest injected wheel events in groups of five down and five up. The benchmark measured the time from sampling the original image until pixels in a small region changed. Both containers used a 20 px base wheel step.
* **Sampling.** CPU time came from the GUI process’s `/proc/PID/stat`. It includes software rendering threads and excludes the service, plugin, test tools, and X server. PSS is a snapshot of the GUI process at the end of each measurement. The script sampled pixels about every 1 ms and used the 57th sorted sample for p95. These measurements do not capture physical display response or sustained throughput under saturation.

| Run | Operation | p50 ms | p95 ms | GUI CPU ms/event | GUI PSS KiB |
|---|---|---:|---:|---:|---:|
| A1 | Update | 31.56 | 36.15 | 27.17 | 112515 |
| A1 | Scroll | 30.78 | 34.87 | 29.33 | 107296 |
| B1 | Update | 16.74 | 31.32 | 19.17 | 113733 |
| B1 | Scroll | 16.03 | 18.73 | 15.67 | 113763 |
| B2 | Update | 16.40 | 26.30 | 12.83 | 132205 |
| B2 | Scroll | 16.31 | 30.65 | 19.00 | 129378 |
| A2 | Update | 31.33 | 34.14 | 25.33 | 133510 |
| A2 | Scroll | 15.84 | 19.89 | 13.33 | 109538 |

In all four runs, the test started a drag selection in the first paragraph, scrolled 24 times, then copied. The clipboard held 45 consecutive paragraphs matching the start of the source text. After shrinking the window to 740 × 866, clicking a visible **Copy** button yielded `https://example.org/033` every time.

Both builds also ran the [draft interaction test](../../native-ui/tests/editor.py). It selected and quoted text across three paragraphs and intervening buttons from a real file displayed in Bash. In the draft, it pasted Chinese text, deleted graphemes with combining accents and ZWJs, edited multiple lines, and transformed the text. Editing remained possible after the review rejected a multiline paste. The Bash screen, cursor, and revision stayed unchanged.

**Follow-up regression test.** After the comparison, we found that moving the pointer into the draft area during a drag selection and releasing it there could select the existing draft. In one run, the quote overwrote the draft `keep`. Only the focused editor now receives drag selections. The regression test types `keep` before dragging, releases in the other area, then clicks **Quote** and checks that the original draft remains with the quote immediately after it.

The editor also requests candidate window updates when the actual caret coordinates change. An [isolated X11 screenshot with Fcitx5/Rime](../ime/native-rime.png) shows the candidate window aligned with the draft insertion point. We linked the corrected `List` build separately using the main source tree and existing release dependencies. It passed the editor interaction test again. The table reports timings from before these fixes. We did not repeat the timing measurements afterward.

**Scope of the decision.** The `List` is a suitable default for this Reader with its 200-paragraph limit. Revisit the comparison with the eager container if on-demand layout repeatedly causes jumps, invalidates selections, or noticeably increases tail latency for interactions. Watch for these problems in short documents, on real hardware, and in projections whose heights change frequently. Separate GPU and long-session tests are needed to estimate resource savings on target machines.

## Reproducing the experiment

Follow the [native client guide](../../native-ui/README.md) to build the service and client. Install the X11 test dependencies listed there, plus `python3-numpy` and `patch`. These commands use the temporary toolchain in the repository. They copy the same source into the build directory, apply the [eager layout patch](eager.patch), and reuse the main build’s compiled dependencies. The experiment leaves the main program unchanged.

```bash
export RUSTUP_HOME="$PWD/target/toolchain"
export LIBRARY_PATH="$PWD/native-ui/target/lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
work=native-ui/target/eager-reader
mkdir -p "$work/native-ui"
cp -R native-ui/src "$work/native-ui/"
for manifest in Cargo.toml Cargo.lock; do
    sed 's/^name = "gladterm-ui"$/name = "gladterm-eager"/' "native-ui/$manifest" > "$work/native-ui/$manifest"
done
ln -sfn "$PWD/ui" "$work/ui"
ln -sfn "$PWD/plugins" "$work/plugins"
patch -d "$work" -p1 < research/layout/eager.patch
rustup run 1.100.1 cargo build --manifest-path "$work/native-ui/Cargo.toml" \
    --target-dir "$PWD/native-ui/target" -j4 --release --locked
a=native-ui/target/release/gladterm-eager
b=native-ui/target/release/gladterm-ui
native-ui/tests/run.sh native-ui/tests/editor.py "$a"
native-ui/tests/run.sh native-ui/tests/editor.py "$b"
native-ui/tests/run.sh bench/reader.py "$a" "$b" "$b" "$a"
```
