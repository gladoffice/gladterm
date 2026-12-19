# Desktop benchmarks

## Linux pre-alpha, December 19, 2026

We measured the Linux source build before the dev.4 release fixes on a Core i7-12700H, with Alacritty, Xvfb and software Vulkan. Each row is a separate run. The [tab driver](tabs.py) times 100 alternating keystrokes and Backspaces per phase until the expected pixels appear. It measures proportional set size (PSS) with all Bash prompts idle. For the last phase, 12 background shells switch to programs that redraw 30 times per second while typing continues in another tab.

| Tabs | One tab p95 | Other tabs idle p95 | 12 redrawing p95 | Window PSS | Daemon PSS | Shells PSS |
|---:|---:|---:|---:|---:|---:|---:|
| 50 | 28.24 ms | 27.48 ms | 24.61 ms | 156.8 MiB | 14.5 MiB | 31.2 MiB |
| 100 | 31.02 ms | 26.11 ms | 26.77 ms | 159.6 MiB | 27.0 MiB | 61.3 MiB |

Each writer produced 119 frames in 3.95 seconds with 50 tabs and 122 frames in 4.07 seconds with 100 tabs. Both runs detached all but the last tab and verified that the last shell still accepted input. The [December 18 measurements](#linux-preview-with-50-and-100-terminals) used packaged previews. Build differences and run-to-run variation limit comparisons. These numbers include software rendering and screen capture. Results on a physical display will vary.

For the [startup test](launch.py), each run started a fresh daemon, launched Bash without profile files and opened a new GPUI window. We detected a colored prompt in the PTY and then in a full Xvfb screenshot. The first run took 12.5 ms and 1,315.1 ms respectively. Over the next five launches with warm filesystem caches, median times from daemon launch were 18.4 ms to the PTY prompt and 587.2 ms to the visible prompt (472.8–707.2 ms). This test used the dev.4 candidate while a package was being compressed.

Build both release binaries as described in the [README](../README.md). Run each command separately on an otherwise idle machine.

```sh
native-ui/tests/run.sh bench/tabs.py --tabs 50
native-ui/tests/run.sh bench/tabs.py --tabs 100
native-ui/tests/run.sh bench/launch.py
```

## Historical GTK and GPUI comparison

The original experiment below used a previous checkout with Reader and its plugin. Current builds use Terminal and Chat.

### Reproducing the benchmark

From the repository root, follow the [build instructions](../README.md) to create release builds of `gladtermd` and `gladterm-ui`. On Linux you also need GTK 3 bindings and NumPy for the system Python, Xvfb, xauth, dbus-run-session, xdotool, libXtst, and Mesa's `lvp_icd.json`. The driver creates a private Xvfb display, temporary `HOME`, and session bus. It runs each client once by default. Pass client names in the desired order to repeat runs. If your CPU topology differs, choose other cores or omit `taskset`.

```bash
taskset -c 0,2,4,6 /usr/bin/python3 bench/desktop.py gtk gpui gpui gtk
```

The [driver](desktop.py) repeats the same steps on both uninstrumented clients. Each gets a fresh `gladtermd` using the default engine and one 100×40 PTY on a 1600×1100 Xvfb display. GPUI uses software Vulkan with three llvmpipe threads. The clients differ in font size, padding, and rendering. This compares the overall cost of each client under software rendering. It cannot isolate the effects of framework, language, caching strategy, or widget implementation.

1. Start interactive Bash and capture two reference screenshots, one at an empty prompt and one after typing `x`. Use XTest to inject 100 keystrokes, alternating `x` and `BackSpace`. Wait a random 0–35 ms before each press to reduce synchronization with the refresh cycle. Time each key from just before injection until the top-left 170×110 region exactly matches the expected image, polling every 1 ms. Only one key is in flight at a time. Percentiles use the nearest-rank method.
2. Have Bash clear the screen and `exec` the [same workload](gui.py) for each client. Test the raw grid first, then Reader in the same window. Measure each view at idle, 20 Hz, and 120 Hz for 4 s each. Sample pixels about every 3 ms. Read the nine-bit frame number from the displayed glyphs to count distinct visible frames and measure each frame's age from just before the PTY write to pixel readback. The workload includes Chinese text, two links, and ten colored progress bars. Only Reader shows copy buttons for the links. See the [first-phase methodology](gui.md) for measurement and percentile definitions.
3. Press F6 to switch between the two views. Use the first Reader launch only for calibration and to verify that the plugin subprocess is running. Time six round trips with XTest, matching actual pixels for the same static frame in the grid and Reader. Each switch into Reader starts a fresh worker.
4. Keep Reader open and test two ways of hiding the window in turn, covering it completely with another X window and unmapping it. Write 480 frames in each case and verify that the last frame is readable when the window reappears. Restore time includes XSync and pixel polling. X11 distinguishes these events. [GPUI](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs) treats unmapped or `FULLY_OBSCURED` windows as hidden. The [GTK client](../ui/app.py) responds to window map and unmap events. GPUI's source also notes that compositing window managers rarely report complete occlusion. The Xvfb occlusion results may differ on a user's desktop.

CPU measurements come from process statistics in `/proc`. One logical core is 100%, and one clock tick over 4 s corresponds to 0.25 percentage points. Proportional set size (PSS) measures resident memory at the end of each phase, apportioning shared pages. CPU and PSS exclude the X server, benchmark driver, and desktop services. The test also excludes keyboard hardware, physical display scanout, the compositor, and input methods.

## Results

The test ran on an i7-12700H with Ubuntu 26.04 and a 1600×1100 Xvfb display. The GTK 3 window measured 964×890. The GPUI 0.3.0 window measured 940×866, reported Mesa 26.0.8 and llvmpipe LLVM 21.1.8, and used Reader with a variable-height `List`. Both clients requested row deltas from the same version of the Alacritty daemon.

The results cover one 213-second interleaved test. Sampling `scaling_cur_freq` once per second on each of four cores gave 856 readings, with a minimum of 397 MHz, a median of 573.5 MHz, and a maximum of 3226 MHz. One-minute load averages at window startup were 6.14, 8.59, 8.35, and 9.89. Other work ran concurrently on separate cores. A graphics test also shared these cores late in the GTK ② Reader run. CPU frequencies were unlocked. Use these results to estimate orders of magnitude and identify counterexamples.

### Interaction

| Run | Bash p50 / p95 / p99 / max (ms) | Median F6 to grid / to Reader (ms) |
| --- | ---: | ---: |
| GTK ① | 5.59 / 13.61 / 17.04 / 17.74 | 16.08 / 95.14 |
| GPUI ① | 30.49 / 40.77 / 43.09 / 43.09 | 25.64 / 171.16 |
| GPUI ② | 32.28 / 42.18 / 53.32 / 54.08 | 34.10 / 210.10 |
| GTK ② | 17.89 / 24.28 / 25.73 / 32.8 | 42.33 / 338.35 |

GTK had lower Bash p95 latency in both rounds in this environment. Entering Reader includes starting Python, loading the plugin, generating the document, and drawing the first screen. GTK timings varied severalfold across the two rounds, so the results cannot rank the clients on view switching. Future tests should time each stage separately. Plugins should start only when enabled, even if preloading would improve these timings.

### Redraws

The program wrote 80 frames at 20 Hz and 480 at 120 Hz. Visible frame counts are lower bounds from sampling. All final frames passed a separate check. Age at first observation counts only the first sample of each observed frame. Age across all samples also captures frames that remain on screen for a long time. The CPU and PSS columns cover only the GUI process.

| Run | View | Hz | Visible frames | Age at first observation p50 / p95 (ms) | Age across samples p95 (ms) | Max sample gap (ms) | CPU (% of one core) | PSS (MiB) |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| GTK ① | grid | 20 | 80 | 9.91 / 27.95 | 56.74 | 22.39 | 9 | 29.6 |
| GTK ① | grid | 120 | 203 | 25.8 / 64.83 | 75.06 | 31.37 | 33 | 33.6 |
| GTK ① | reader | 20 | 80 | 28.76 / 31.82 | 73.37 | 8.11 | 16.25 | 32.1 |
| GTK ① | reader | 120 | 140 | 34.02 / 85.33 | 107.37 | 16.87 | 63.25 | 32.1 |
| GPUI ① | grid | 20 | 80 | 39.71 / 57.01 | 86.45 | 17.17 | 79 | 114.8 |
| GPUI ① | grid | 120 | 133 | 43.77 / 57.58 | 77.43 | 19 | 126 | 137.7 |
| GPUI ① | reader | 20 | 77 | 49.78 / 96.33 | 124.41 | 20.88 | 114.75 | 142.4 |
| GPUI ① | reader | 120 | 116 | 51.24 / 82.87 | 99 | 18.46 | 129 | 142.5 |
| GPUI ② | grid | 20 | 74 | 56.76 / 151.16 | 166.78 | 78.75 | 97.5 | 110.7 |
| GPUI ② | grid | 120 | 106 | 52.81 / 120.79 | 146.08 | 37.67 | 119 | 124.8 |
| GPUI ② | reader | 20 | 74 | 68.16 / 122.12 | 144.86 | 65.82 | 112.25 | 104.0 |
| GPUI ② | reader | 120 | 94 | 58.86 / 98.66 | 147.85 | 112.28 | 132.25 | 101.1 |
| GTK ② | grid | 20 | 80 | 26.45 / 33.18 | 69.87 | 24.63 | 17.25 | 32.0 |
| GTK ② | grid | 120 | 202 | 36.11 / 65.54 | 77.72 | 25.81 | 39.25 | 32.1 |
| GTK ② | reader | 20 | 79 | 45.11 / 114.19 | 127.17 | 24.09 | 47 | 34.0 |
| GTK ② | reader | 120 | 131 | 42.56 / 72.33 | 94.28 | 18.32 | 66.5 | 34.0 |

Across the four runs with visible redraws, `gladtermd` used 0.75–7.75% of one core and the PTY workload used 0.25–4.25%. Only Reader launched the plugin, which used 1–4% of one core and about 6.7–7.2 MiB of PSS. At idle, the GTK window used 0–0.25% of one core and GPUI used 0.5–1%. Neither the daemon nor the plugin accumulated a full tick of CPU time. In GPUI ②, the longest sampling gap reached 112 ms, enough to miss several updates. Visible frame counts cannot tell us the actual frame submission rate.

### Hiding and restoring the window

The GTK figures in this table predate the window mapping fix. Each phase ran Reader at 120 Hz. Restore time ends when X11 can read back frame 480 again. CPU figures are percentages of one logical core.

| Run | Action | GUI CPU (%) | Plugin CPU (%) | gladtermd CPU (%) | Restore time (ms) |
| --- | --- | ---: | ---: | ---: | ---: |
| GTK ① | Covered | 59.75 | 2.75 | 5 | 8.89 |
| GTK ① | Unmapped | 43.5 | 3.5 | 5.75 | 17.89 |
| GPUI ① | Covered | 139.25 | 3.75 | 6.75 | 38.42 |
| GPUI ① | Unmapped | 0 | 0 | 2.25 | 96.44 |
| GPUI ② | Covered | 137.5 | 4 | 7.25 | 27.87 |
| GPUI ② | Unmapped | 0 | 0 | 2.25 | 105.48 |
| GTK ② | Covered | 75 | 3.5 | 6.5 | 34.32 |
| GTK ② | Unmapped | 56 | 4 | 7.25 | 40.56 |

**GTK event fix**

GTK's `map` and `unmap` are widget signals. When an external process called `XUnmapWindow` and `XMapWindow`, the window received only `unmap-event` and `map-event`. After connecting to those events, we reran the two hidden workloads separately on the current GTK client. While unmapped, the GUI and plugin each used less than one tick of CPU time. `gladtermd` used 1.75% of a core and restore time was 69.17 ms. When fully covered, the GUI used 22.25%, the plugin used 1%, and restore time was 11.45 ms. A separate experiment in a temporary copy encountered a delay releasing a gvfs mount on shutdown. The driver now sets `GIO_USE_VFS=local`. The post-fix measurements used that setting.

**Why the host still needs to track visibility**

We checked standalone windows with `xwininfo -id ID -events`, `xwininfo -root -tree`, and `xev -id ID -event visibility -event structure`. Both clients subscribed to `VisibilityChange`, and the other window fully covered each of them. Both received unmap, map, and expose notifications. When we simply covered and uncovered each window, only GTK received `FullyObscured` and `Unobscured`. GPUI has code to check for full occlusion, but it may never get the event. The cause remains unclear, and we have yet to test occlusion on Wayland.

The host should pause frame subscriptions for hidden tabs while keeping PTY parsing active in the daemon. Pausing on focus loss alone would also freeze a visible window beside the focused one.

### Limits of the comparison

Keep GTK available for software rendering. GPUI used more CPU and memory in these tests. In particular, a design with a separate graphical window for every background shell would be costly. See the [display benchmarks](../research/display/README.md) for hardware rendering. These tests cover neither dedicated video memory nor monitor refresh.

During a separate two-core investigation of occlusion signals, the glyphs failed to stabilize during bit-by-bit calibration. The script rejected that run as intended. If calibration fails on a slow machine, isolate competing workloads and try again. Never record a failed run as zero latency or zero frames.

## Everyday typing and repeated redraws

The [keystroke driver](keystroke.py) runs with a temporary `HOME`, private Xvfb display, and software rendering. Run it after building the release binaries. To compare an older build, copy the old client to `target/daily/original` in the repository and pass that relative path as the next argument. Both GladTerm builds use the same `gladtermd` for their PTYs. WezTerm uses its own backend. All test windows have 100×40 cells, though their pixel dimensions and renderers differ.

```bash
taskset -c 0,2,4,6 native-ui/tests/run.sh bench/keystroke.py gpui wezterm
```

In each typing scenario, XTest injects 100 keystrokes, alternating `x` and `BackSpace`. The driver waits for the echo region at the upper left of the window to match the expected pixels before sending the next key. It reports p50, p95, p99, and maximum latency in milliseconds.

The first scenario runs Bash. The second echoes the same keys in raw mode while attempting to rewrite the 29 rows below the prompt 120 times per second, with 70 characters per row. The third, for GladTerm only, repeats identical output. After a 1-second warmup, it measures GUI CPU usage over 4 seconds, with 100% representing one logical core.

| Sequential runs on one machine | Bash p95 (ms) | Changing screen p95 (ms) | GUI CPU on identical frames |
|---|---:|---:|---:|
| Original | 35.96 | 116.42 | 76.24% |
| Skip identical frames | 44.98 | 154.52 | 1.50% |
| Skip identical frames, reverse order | 49.09 | 112.10 | 1.50% |
| Original, reverse order | 31.77 | 129.20 | 57.49% |

Both reverse-order runs observed 480 daemon revisions. Only the raw grid checks for identical frames, comparing cursor state, dimensions, scroll position, modes, wrapping, exit status, and visible rows. An identical frame still updates the sequence number used by paste checks. Reader and paste review continue to work as usual.

Skipping identical frames sharply reduced client CPU use. Bash was slower in both rounds, while results for changing screens were mixed. We also tried waking the polling thread early on each keystroke. In the first comparison, p95 on a changing screen was 49.22 ms for the original build and 50.42 ms for the experimental build. We dropped that change.

CPU frequency and software rendering time varied widely on this machine. In the initial measurement, Bash p95 was 22.8 ms on the old build and 40.37 ms on WezTerm 20240203 with software rendering. With CPU frequencies unlocked, these figures cannot rank products or predict latency on a physical display. The next test should use the target GPU and time key injection, PTY echo, frame receipt, and presentation separately.

Another test pinned the revised build, the original build, and WezTerm to CPUs 16–19 and ran them in that order. Bash p95 was 42.68, 72.43, and 118.73 ms, respectively. On a changing screen, p95 was 187.23, 149.06, and 253.78 ms. With repeated identical frames, both GladTerm builds saw 480 revisions. GUI CPU use was 2.75% and 141.73%, respectively. The change in scheduling conditions reversed the Bash results for the two builds.

## The cost of multiple tabs in one window

Run from the repository root with a Ghostty-enabled daemon and the [native client test dependencies](../native-ui/README.md#checks). The [driver](tabs.py) accepts `--ui` and `--daemon` to select binaries for comparison. The application does not load this script during normal use.

```sh
GLADTERM_ENGINE=ghostty taskset -c 0,2,4,6 native-ui/tests/run.sh bench/tabs.py
GLADTERM_ENGINE=ghostty taskset -c 0,2,4,6 native-ui/tests/run.sh bench/tabs.py --styles --tabs 50
```

On an i7-12700H with Xvfb and Mesa software rendering, the driver uses keyboard shortcuts to go from 1 to 50 to 100 interactive Bash sessions. Each PTY is 100×40. The driver waits for the prompt and lets the system settle, measures 2 seconds at idle, and checks foreground keystrokes against the resulting pixels.

It then runs `exec ./paint` in the first 12 Bash shells. Each redraws 39 lines of progress information with Chinese text at 30 Hz while the driver measures echo in the 13th shell. The driver checks the last line from every writer, detaches 99 tabs, and verifies that the remaining shell calculates 77. Detaching preserves the daemon's session records. All 12 writers have exited by then.

| First run (PSS in KiB) | 1 | 50 | 100 | 1 after detaching |
|---|---:|---:|---:|---:|
| GUI threads, original → shared executor | 32 → 30 | 130 → 30 | 230 → 30 | 32 → 30 |
| GUI FDs, unchanged | 32 | 130 | 230 | 32 |
| GUI PSS, original → revised | 142,330 → 142,676 | 149,392 → 148,415 | 153,102 → 151,020 | 156,547 → 156,134 |
| Daemon PSS, original → revised | 3,335 → 3,730 | 19,333 → 19,171 | 35,620 → 34,598 | 36,456 → 35,591 |
| Combined PTY application PSS, revised | 797 | 32,107 | 62,618 | 55,337 |

With 100 idle tabs, the revised GUI and daemon used 0.77% and 0.22% of one core, respectively. The daemon had 1 thread and 411 FDs, including the test observer. In repeat comparisons, the baseline thread count varied by one. The original build still added two threads per tab, while the revised build's thread count stayed flat. File descriptor counts still grew linearly. Closing screen connections on demand would require handling daemon replacement and reused session IDs on reconnect.

**Dense styling**

The second command makes each Bash shell draw 39×96 runs of alternating red and green at startup. After opening the last tab, the driver waits 3.25 seconds for outstanding long polls and the daemon's delta baseline to expire. It then measures idle usage and switches back to the first shell for a calculation.

With 50 tabs, GUI PSS fell from 181,521 to 165,873 KiB and daemon PSS from 76,676 to 43,777 KiB. Combined Bash PSS was 40,320 and 40,303 KiB. The GUI stores short text inline in each style run and shares rows sized to their actual length. The daemon retains RGB bytes, formats colors only when sending them, and releases the previous delta baseline after idle time. Together these changes saved about 47.4 MiB. This test cannot attribute savings to individual changes. Plain prompts showed much smaller savings.

**Sharing adjacent rows in the GPUI client**

A separate Alacritty run compared two GUI builds against the same daemon binary. Each tab contained 39 identical lines of alternating red and green runs. The client now shares the same immutable row when all runs match, including RGB and palette metadata. Wraps remain per line. A tab also drops its window listeners when it closes.

| GUI PSS in KiB | Before, 1 → 50 tabs | After, 1 → 50 tabs |
|---|---:|---:|
| All 20 logical CPUs, previous build first | 180,123 → 193,090 | 179,689 → 191,756 |
| CPUs 0, 2, 4, 6, revised build first | 181,309 → 193,314 | 182,671 → 188,321 |

Reproduce with `native-ui/tests/run.sh bench/tabs.py --styles --tabs 50 --daemon PATH --ui PATH`. For the second pair prefix the command with `taskset -c 0,2,4,6`. Both runs used Xvfb and software Vulkan on a busy machine. All four windows returned to tab 1 and evaluated the same shell expression. Repeated rows favor sharing. Allocator retention, software rendering and concurrent jobs affect the totals. These samples do not establish savings on ordinary prompts or speedups on changing content.

**Typing**

The first three measurements report p95 latency in milliseconds for 100 keystrokes, from XTest injection to the expected pixels. Calibration follows the method above using the 170×80 area around the prompt. The last two columns show process CPU use during typing, where 100% is one logical core.

| Build | 1 tab | 100 tabs | 100 tabs, 12 writers | GUI CPU during redraws | Daemon CPU during redraws |
|---|---:|---:|---:|---:|---:|
| Original ① | 36.83 | 59.49 | 27.88 | 37.27% | 5.19% |
| Revised ① | 59.03 | 55.67 | 51.21 | 58.89% | 9.21% |
| Original ② | 46.38 | 50.63 | 70.74 | 51.45% | 9.59% |
| Revised ② | 46.52 | 59.82 | 58.49 | 50.19% | 7.94% |

CPU frequencies were unlocked. During the second round, tests on other cores affected shared page accounting and power consumption. The two rounds show no consistent speedup or regression. We also tried caching the entire tab bar. With 100 tabs, p95 was 22.60 ms with caching and 22.29 ms without it. We dropped that cache. For GPU measurements, see [100 tabs in one window](../research/display/README.md#100-tabs-in-one-window).

### 100 tabs with GPUI and the default Alacritty daemon

```sh
taskset -c 0,2,4,6,8,10 native-ui/tests/run.sh bench/tabs.py --tabs 100
taskset -c 0,2,4,6,8,10 native-ui/tests/run.sh bench/tabs.py --tabs 100 --styles
```

This test ran on 2026-12-14 on an i7-12700H under Linux with a private Xvfb display and software Vulkan. The daemon build allocated read buffers on demand. The table reports PSS in KiB and FD counts. The plain and styled runs used separate windows. Each styled tab had at least 3,744 runs of alternating colors. In both runs the driver used real keyboard shortcuts to switch tabs, typed a calculation, and verified that Bash returned 77.

| Sessions and workload | Window PSS | Daemon PSS | Combined PTY application PSS | Window FDs | Daemon FDs |
|---|---:|---:|---:|---:|---:|
| 1 plain | 129,718 | 1,967 | 623 | 32 | 15 |
| 50 plain | 134,724 | 13,047 | 30,938 | 130 | 211 |
| 100 plain | 137,548 | 24,086 | 61,555 | 230 | 411 |
| 100 tabs, 99 detached | 142,684 | 24,085 | 53,995 | 32 | 189 |
| 50 densely styled | 152,173 | 19,832 | 39,139 | 130 | 211 |
| 100 densely styled | 165,454 | 31,530 | 77,696 | 230 | 411 |

Each window kept 32 threads throughout, and the daemon stayed single-threaded. Detaching tabs preserved the daemon sessions. The 12 writers had exited, and the window's FD count returned to 32. PSS did not fall as quickly. Over two idle seconds with 100 plain tabs, the window and daemon used 1.28% and 0.21% of one core, respectively. Cold startup affected the first single-tab sample. The window's 24.69% CPU usage in that sample cannot serve as a baseline for estimating steady-state increases.

Each typing run injected 100 foreground keystrokes. From key injection to the first sample matching the expected pixels, p50 / p95 latency was 52.89 / 83.55 ms with one tab, 63.39 / 107.20 ms with 100 tabs, and 53.37 / 68.05 ms with 100 tabs and 12 hidden writers. In the last run, each background program produced 229 frames in 7.62 seconds.

CPU frequency was about 400 MHz at the start and end. Frequencies were unlocked, and other daemon experiments and workloads were running. The shorter times with hidden redraws do not establish that redraws improved responsiveness. Physical displays, input methods, and hardware rendering each need separate measurements.

### Linux preview with 50 and 100 terminals

On December 18, 2026, we compared two Linux x86-64 preview builds on a Core i7-12700H using the default Alacritty backend. Both used private Xvfb displays, software Vulkan and the same Bash command. The earlier preview was built on December 17. The new build includes bundled fonts and separate editor and terminal themes. We ran 50 tabs in the order new, earlier, earlier, new, followed by one 100-tab run on the new build.

To run the same workload from a checkout, point `build` at an extracted preview directory. The [driver](tabs.py) times 100 alternating input and Backspace events per phase, from injection to matching screen pixels. Twelve hidden programs redraw at 30 frames per second each in the last phase.

```sh
for tabs in 50 100; do
    native-ui/tests/run.sh bench/tabs.py --tabs "$tabs" \
        --daemon "$build/target/release/gladtermd" \
        --ui "$build/native-ui/target/release/gladterm-ui"
done
```

| Build and run | Tabs | One tab p95 (ms) | Other tabs idle p95 (ms) | 12 redrawing p95 (ms) | Window PSS (MiB) | Daemon PSS (MiB) | Shells PSS (MiB) |
|---|---:|---:|---:|---:|---:|---:|---:|
| New 1 | 50 | 35.48 | 40.90 | 34.74 | 184.3 | 12.8 | 31.2 |
| Earlier 1 | 50 | 32.64 | 25.58 | 31.63 | 179.9 | 13.1 | 31.3 |
| Earlier 2 | 50 | 24.52 | 24.65 | 37.82 | 179.7 | 13.1 | 31.3 |
| New 2 | 50 | 28.32 | 37.24 | 40.00 | 184.0 | 12.8 | 31.2 |
| New 3 | 100 | 45.87 | 34.30 | 42.36 | 186.5 | 23.7 | 61.0 |

PSS was sampled after opening the listed number of tabs, before background output started. The window and daemon together used about 210 MiB with 100 idle tabs. Their idle CPU use over two seconds was 0.85% and 0.24% of one logical CPU. During the 12 redraw streams they used 50.4% and 11.5%. The other programs are separate processes.

The new build was slower in both 50-tab runs with idle background tabs. Its window used about 4 MiB more memory. The two builds' latency ranges overlapped during redraws. These short runs include scheduling and software rendering on a shared machine. They do not isolate a cause or measure physical GPU performance.

In a separate startup test, each sample launched a new private daemon, started Bash without profile files and opened a fresh desktop window on that session. We timed the prompt in the PTY and the first screenshot containing its colored background. After discarding one warm-up per build, the medians of five launches were 23.4 ms and 886.0 ms for the earlier preview, compared with 23.7 ms and 798.2 ms for the new build. The second number includes screen capture. Filesystem caches were warm and the individual samples overlapped.
