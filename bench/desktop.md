# Desktop benchmarks

## alpha.1 and a test build of beta.1 on an idle host, January 1, 2027

We compared the published alpha.1 package with a CI build of commit `eb79ec14`, which has all changes of beta.1 that reach the Linux programs. **The results show no clear change in typing delay, processor time or the memory of the service. The window uses about 2.5 MiB more.** Five rounds ran each combination once and swapped the order every round. The computer was otherwise idle: the one-minute load average at the start of a run was between 0.43 and 6.55 on 20 logical CPUs, and below 3 after the first round. Both builds used the same scripts and software rendering.

Each value is the median of five runs, with the lowest and highest run in parentheses.

| Measurement | alpha.1, 50 tabs | beta.1, 50 tabs | alpha.1, 100 tabs | beta.1, 100 tabs |
|---|---:|---:|---:|---:|
| Key to pixel, all other tabs idle, p50 | 17.9 ms (14.3–19.1) | 18.2 ms (13.7–18.8) | 17.4 ms (14.2–18.2) | 18.5 ms (14.2–19.1) |
| Key to pixel, all other tabs idle, p95 | 25.8 ms (21.2–27.8) | 26.6 ms (21.1–27.3) | 24.6 ms (20.6–25.6) | 26.6 ms (21.2–28.2) |
| Key to pixel, 12 hidden tabs redrawing, p50 | 17.4 ms (16.1–18.3) | 18.2 ms (14.0–19.1) | 17.9 ms (14.5–19.0) | 17.8 ms (17.4–20.3) |
| Key to pixel, 12 hidden tabs redrawing, p95 | 24.2 ms (23.7–26.9) | 26.2 ms (20.9–27.0) | 26.8 ms (21.1–28.0) | 26.6 ms (25.3–27.7) |
| Window CPU, 12 hidden tabs redrawing | 29.9% (22.0–30.9) | 29.0% (15.0–32.1) | 29.2% (15.5–31.6) | 29.8% (26.5–32.3) |
| Service CPU, 12 hidden tabs redrawing | 6.8% (4.0–7.2) | 6.6% (2.5–7.3) | 6.4% (2.7–7.4) | 6.4% (5.8–7.6) |
| Window memory | 176 MiB (176–177) | 179 MiB (177–179) | 180 MiB (179–180) | 182 MiB (182–183) |
| Service memory | 96 MiB (96–96) | 97 MiB (97–97) | 187 MiB (187–187) | 187 MiB (187–187) |

With every tab idle, the window and the service each used less than 1% of one logical CPU in all 20 runs. Going from 50 to 100 tabs adds about 3.5 MiB to the window and 90 MiB to the service.

The service uses much more memory than in the table for dev.8 below, because alpha.1 made Ghostty the default terminal engine. It reserves about 1.8 MiB for each terminal from the start. The [engine comparison](engines.md) shows the other side: with filled scrollback, it needs less than Alacritty.

Memory is proportional set size (PSS). CPU is a percentage of one logical CPU. The machine and the test wrapper were the same as below: a Core i7-12700H, a 1600×1100 Xvfb desktop and Mesa software Vulkan. A run with a hardware GPU is still missing.

## dev.8 and an alpha.1 test build, December 23, 2026

We compared the published dev.8 package with a CI build of commit `bf504571`, which has almost all changes of alpha.1. **The results show no speedup and no clear slowdown. Memory grew.** Five rounds ran each benchmark once per build and swapped the order every round. The host was shared with other work. The one-minute load average at the start of a run was between 1.04 and 10.81 on 20 logical CPUs. Both builds used the same benchmark scripts and software rendering.

Each value is the median of the five runs, with the lowest and highest run in parentheses. A startup run reports the median of five launches after one warm-up. The typing rows show the p50 or p95 of the keys in a run.

| Measurement | dev.8 | Test build |
|---|---:|---:|
| Service start to first visible prompt | 332 ms (255–414) | 257 ms (250–337) |
| Key to pixel, 50 idle tabs, p50 | 17.7 ms (16.1–19.5) | 19.1 ms (17.5–19.5) |
| Key to pixel, 50 idle tabs, p95 | 26.5 ms (23.7–28.5) | 26.7 ms (24.2–27.0) |
| Key to pixel, 12 hidden tabs redrawing, p50 | 18.3 ms (16.0–19.1) | 17.4 ms (15.9–18.8) |
| Key to pixel, 12 hidden tabs redrawing, p95 | 26.1 ms (23.5–31.4) | 25.3 ms (23.4–27.2) |
| Window CPU, 50 idle tabs | 0.39% (0.36–0.42) | 0.43% (0.38–0.53) |
| Window memory, 50 tabs | 156 MiB (156–158) | 167 MiB (166–167) |
| Service memory, 50 tabs | 14.6 MiB (14.6–14.6) | 16.7 MiB (16.6–16.7) |

All time and CPU ranges overlap, so the differences in the medians do not show a change. In three later rounds with the packaged test build, both builds took about 250 ms to the first visible prompt.

Memory is proportional set size (PSS). CPU is a percentage of one logical CPU over two seconds. The memory ranges do not overlap. We read `/proc/PID/smaps` for one window with one Bash session, three times per build, to see where the growth is:

| PSS in MiB | dev.8 | Test build |
|---|---:|---:|
| Window: own program file | 34.2–34.8 | 43.0–43.2 |
| Window: heap and other anonymous memory | 52.5–53.0 | 52.8–53.4 |
| Service: own program file | 1.7 | 3.4–3.5 |
| Service: heap and other anonymous memory | 0.7 | 0.7 |

The heap is about the same. Most of the growth is the larger program file, which the system maps from disk. The desktop program grew from 154 to 182 MB and the service from 3.2 to 9.5 MB.

The machine was a Core i7-12700H with Ubuntu 26.04.1. The test wrapper used temporary home directories, a 1600×1100 Xvfb desktop and Mesa software Vulkan. Real displays, graphics cards and macOS were not measured. To repeat a round, run these commands in a checkout of each build:

```sh
native-ui/tests/run.sh bench/launch.py
native-ui/tests/run.sh bench/tabs.py --tabs 50
```

## Finding a single file in 800 projects, December 21, 2026

The [project search benchmark](../native-ui/src/file_index/tests.rs) creates 102,400 real files in 1,600 directories on a temporary filesystem. It searches for one path and one line in roughly 94 MiB of synthetic source. Every query must return exactly one result without skipping a file. The times below cover the search workers, including validation of the saved list. They exclude the search panel and rendering.

| Search | Median of three runs |
|---|---:|
| Filename, live | 382 ms |
| Filename, indexed | 182 ms |
| File contents, live | 1,309 ms |

Building the 2,800,183-byte name index took 1.18 seconds. After a single rename, updating the affected directory and finding the new name took 322 ms. Rebuilding the entire index without searching took 1.15 seconds. These were single measurements on a busy Core i7-12700H with a tmpfs test directory and a nice value of 8. Disk access, network mounts and project structure can change the results. The index stores names only.

Run from the repository root with the desktop toolchain. The test removes its generated projects and index. Use a temporary profile so personal ignore rules do not affect the results.

```bash
cd native-ui
python3 - <<'PYTHON'
import os, subprocess, tempfile
with tempfile.TemporaryDirectory() as home:
    env = dict(os.environ, HOME=home, XDG_STATE_HOME=home)
    for name in ("cargo", "rustup"):
        env.setdefault(name.upper()+"_HOME", os.path.expanduser("~/."+name))
    subprocess.run(["nice", "-n", "8", "cargo", "test", "--release", "--locked",
                    "benchmark_project_search", "--", "--ignored", "--nocapture"],
                   env=env, check=True)
PYTHON
```

## Linux desktop under host contention, December 21, 2026

We tested a local release build after the dev.6 release. The [tab driver](tabs.py) opened one real GPUI window and a private daemon for each run. It injected 100 alternating `x` and Backspace keys per phase and waited for the expected pixels after each key. The three phases used one Bash session, all Bash sessions with idle background tabs, then a foreground Bash session with 12 background shells replaced by writers targeting 30 redraws per second each. Both runs detached every tab except the last and confirmed that the remaining shell accepted input.

**The host was busy and running at low clock speeds.** The 100-tab run started first, with a one-minute system load average of 37.52 on 20 logical CPUs. It reached 48.11 during sampling and ended at 33.35. The 50-tab run started at 30.27 and ended at 21.83. During the latter part of the 100-tab run and throughout the 50-tab run, most two-second samples of Linux `scaling_cur_freq` reported about 400 MHz on every logical CPU. These observations cannot isolate a tab-count effect, a rendering improvement or a regression against earlier builds. The lower busy p95 in the first run does not show that background redraws speed up input.

| Tabs | One tab p95 | Other tabs idle p95 | 12 redrawing p50 | 12 redrawing p95 | 12 redrawing p99 | Frames per writer / duration |
|---:|---:|---:|---:|---:|---:|---:|
| 100 | 212.01 ms | 256.95 ms | 56.16 ms | 72.94 ms | 81.48 ms | 239 / 7.96 s |
| 50 | 75.43 ms | 83.21 ms | 80.25 ms | 154.52 ms | 197.98 ms | 340–341 / 11.35 s |

Memory is proportional set size (PSS) in MiB with every Bash prompt idle. PSS apportions shared pages between processes, so the GUI share can fall as other applications use the same libraries. CPU figures are percentages of a single logical CPU. The idle sample spans two seconds. Busy CPU covers the full redraw interval, including keyboard calibration. The last column combines all 12 writers. The driver and X server are excluded.

| Tabs | GUI PSS | Daemon PSS | Bash PSS | Total PSS | Idle CPU (GUI / daemon) | Busy CPU (GUI / daemon) | Writers CPU |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 100 | 128.3 | 26.2 | 61.0 | 215.5 | 1.29 / 0.11 | 69.48 / 17.97 | 20.59 |
| 50 | 144.1 | 14.5 | 31.0 | 189.6 | 1.26 / 0.24 | 54.83 / 19.22 | 22.92 |

The [startup driver](launch.py) initially exceeded its four-second deadline for seeing the prompt. We extended only that wait to 30 seconds and ran the six-launch sequence. The first launch took 25.0 ms from daemon start to the PTY prompt and 4,086.4 ms to the visible prompt. Across the next five launches, the medians were 31.1 ms to the PTY and 1,374.8 ms to visible pixels (1,153.2–1,467.0 ms). Each launch used a fresh daemon, Bash without profiles, and a new GUI process. The filesystem cache was left intact. The one-minute load average fell from 20.81 to 18.65 during the completed startup sequence.

The machine was a Core i7-12700H running Ubuntu 26.04.1 with the Alacritty backend. The test wrapper uses temporary home directories, a 1600×1100 Xvfb desktop and Mesa software Vulkan with three rendering threads. All 20 logical CPUs were available to the tests. The timings include software rendering and pixel capture. Physical display scanout, input hardware and a normal desktop compositor are outside the measurement.

To exercise the same workloads, build both release binaries and run these commands separately. Use an otherwise idle machine for baseline measurements.

```sh
GLADTERM_ENGINE=alacritty native-ui/tests/run.sh bench/tabs.py --tabs 100
GLADTERM_ENGINE=alacritty native-ui/tests/run.sh bench/tabs.py --tabs 50
GLADTERM_ENGINE=alacritty native-ui/tests/run.sh bench/launch.py
```

## Moving a live tab to another window, December 20, 2026

We moved the same running Bash session to a new window 100 times on a Linux dev.6 candidate. **Both original shells kept their PIDs.** Every new window displayed the next color generated by the shell, released its controller on close and removed its own CLI socket. Closing the final workspace with **Keep running** left both shells available and no window sockets.

The test ran on a Core i7-12700H with Ubuntu 26.04.1, Alacritty, a 1600×1100 Xvfb desktop and Mesa software Vulkan with three rendering threads. Memory figures below are proportional set size (PSS) in MiB. The GUI total includes all three components, rounded independently. The last column gives idle CPU as a percentage of one logical core.

| State | GUI anonymous | GUI shared memory | GUI file-backed | GUI total | Daemon total | CPU % (GUI / daemon) |
|---|---:|---:|---:|---:|---:|---:|
| One window | 63.6 | 22.1 | 35.0 | 120.8 | 1.6 | 1.61 / 0.15 |
| With full scrollback | 63.8 | 22.2 | 34.8 | 120.8 | 11.9 | 1.46 / 0.14 |
| Two windows | 76.3 | 44.0 | 51.5 | 171.8 | 15.2 | 2.65 / 0.30 |
| Two windows and Settings | 88.8 | 56.3 | 97.9 | 243.0 | 16.1 | 3.52 / 0.30 |
| After 1 cycle | 88.7 | 30.7 | 97.7 | 217.1 | 16.3 | 1.38 / 0.13 |
| After 10 cycles | 103.0 | 30.8 | 40.7 | 174.4 | 15.2 | 1.68 / 0.14 |
| After 50 cycles | 103.3 | 30.8 | 100.4 | 234.5 | 16.2 | 1.33 / 0.12 |
| After 100 cycles | 103.4 | 30.8 | 56.9 | 191.1 | 15.2 | 1.44 / 0.13 |

The GUI kept more memory after the first few cycles. Its combined anonymous and shared-memory PSS reached 133.73 MiB after 10 cycles, 134.11 MiB after 50 and 134.13 MiB after 100. The two shells together used 1.3–1.4 MiB. At each single-window sample the GUI had 30 threads and 34 file descriptors, and the daemon had 17 descriptors.

Other builds and GPUI tests ran concurrently. PSS apportions shared pages between processes, so the file-backed share can change substantially as other programs map or release the same libraries. The GUI's resident set size, which counts shared pages in full, was 269.7 MiB after 10 cycles and 268.9 MiB after 100.

### Reproducing the window test

Build both release binaries as described in the [README](../README.md). Run the [window driver](window_cycles.py) in its own Xvfb desktop. The command below uses four logical CPUs. Choose available CPUs on your machine or leave out `taskset`.

```sh
taskset -c 16-19 native-ui/tests/run.sh bench/window_cycles.py --cycles 100
```

The driver starts an isolated daemon, two Bash sessions and one workspace. It fills the first shell's 4,000 lines of scrollback with `seq 1 5000` and keeps them throughout the test. Each cycle reconnects the second shell from **Sessions**, drags the tab to **New window**, and checks that the new window has its own CLI control socket. A function defined in the first cycle increments a counter in Bash, clears the second shell's display and scrollback, then draws a new color. The driver checks the actual pixels in the moved window.

It opens and closes **Settings**, closes the second window with **Keep running**, and hides **Sessions**. Both original shell PIDs must survive. The second controller and its socket must disappear before the next cycle. The driver checks socket removal directly, before CLI discovery could remove a stale file.

The driver allows eight seconds to settle at startup and two seconds before later samples, then records idle CPU over three seconds. Measurements exclude Xvfb and the driver. The median cycle took 4.296 seconds after the first iteration, including simulated mouse gestures, key presses and waits for visible results. Sampling time is excluded.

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
GLADTERM_ENGINE=alacritty native-ui/tests/run.sh bench/tabs.py --tabs 50
GLADTERM_ENGINE=alacritty native-ui/tests/run.sh bench/tabs.py --tabs 100
GLADTERM_ENGINE=alacritty native-ui/tests/run.sh bench/launch.py
```

## Historical GTK and GPUI comparison

The original experiment below used a previous checkout with Reader and its plugin. Current builds use Terminal and Chat, and the current [driver](desktop.py) covers only the keyboard, terminal and hidden-window steps. To repeat the Reader steps, check out the [last commit that can run them](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/bench/desktop.py).

### Reproducing the benchmark

From the repository root, follow the [build instructions](../README.md) to create release builds of `gladtermd` and `gladterm-ui`. On Linux you also need GTK 3 bindings and NumPy for the system Python, Xvfb, xauth, xdotool, libXtst, and Mesa's `lvp_icd.json`. Like all drivers with a window, this one runs inside [run.sh](../native-ui/tests/run.sh), which creates a private Xvfb display and a temporary `HOME`. It runs each client once by default. Pass client names in the desired order to repeat runs. If your CPU topology differs, choose other cores or omit `taskset`.

```bash
taskset -c 0,2,4,6 native-ui/tests/run.sh bench/desktop.py gtk gpui gpui gtk
```

The [driver at that commit](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/bench/desktop.py) repeats the same steps on both uninstrumented clients. Each gets a fresh `gladtermd` using the default engine and one 100×40 PTY on a 1600×1100 Xvfb display. GPUI uses software Vulkan with three llvmpipe threads. The clients differ in font size, padding, and rendering. This compares the overall cost of each client under software rendering. It cannot isolate the effects of framework, language, caching strategy, or widget implementation.

1. Start interactive Bash and capture two reference screenshots, one at an empty prompt and one after typing `x`. Use XTest to inject 100 keystrokes, alternating `x` and `BackSpace`. Wait a random 0–35 ms before each press to reduce synchronization with the refresh cycle. Time each key from just before injection until the top-left 170×110 region exactly matches the expected image, polling every 1 ms. Only one key is in flight at a time. Percentiles use the nearest-rank method.
2. Have Bash clear the screen and `exec` the [same workload](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/bench/gui.py) for each client. Test the raw grid first, then Reader in the same window. Measure each view at idle, 20 Hz, and 120 Hz for 4 s each. Sample pixels about every 3 ms. Read the nine-bit frame number from the displayed glyphs to count distinct visible frames and measure each frame's age from just before the PTY write to pixel readback. The workload includes Chinese text, two links, and ten colored progress bars. Only Reader shows copy buttons for the links. See the [first-phase methodology](gui.md) for measurement and percentile definitions.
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

The [keystroke driver](keystroke.py) runs with a temporary `HOME`, private Xvfb display, and software rendering. Run it after building the release binaries. To compare an older build, copy the old client to `target/daily/original` in the repository and pass that relative path as the next argument. Both GladTerm builds use the same `gladtermd` for their PTYs. WezTerm uses its own backend. The windows have 100×40 cells, though their pixel dimensions and renderers differ. For the results below, the driver did not check the size in the test with identical redraws. It does now.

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
GLADTERM_ENGINE=libghostty taskset -c 0,2,4,6 native-ui/tests/run.sh bench/tabs.py
GLADTERM_ENGINE=libghostty taskset -c 0,2,4,6 native-ui/tests/run.sh bench/tabs.py --styles --tabs 50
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

Reproduce with `GLADTERM_ENGINE=alacritty native-ui/tests/run.sh bench/tabs.py --styles --tabs 50 --daemon PATH --ui PATH`. For the second pair prefix the command with `taskset -c 0,2,4,6`. Both runs used Xvfb and software Vulkan on a busy machine. All four windows returned to tab 1 and evaluated the same shell expression. Repeated rows favor sharing. Allocator retention, software rendering and concurrent jobs affect the totals. These samples do not establish savings on ordinary prompts or speedups on changing content.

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
GLADTERM_ENGINE=alacritty taskset -c 0,2,4,6,8,10 native-ui/tests/run.sh bench/tabs.py --tabs 100
GLADTERM_ENGINE=alacritty taskset -c 0,2,4,6,8,10 native-ui/tests/run.sh bench/tabs.py --tabs 100 --styles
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
    GLADTERM_ENGINE=alacritty native-ui/tests/run.sh bench/tabs.py --tabs "$tabs" \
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
