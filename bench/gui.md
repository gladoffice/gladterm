# GUI benchmarks from terminal output to visible glyphs

## Reproducing the tests

Run these commands from the repository root on Linux. Install the GTK client dependencies, NumPy for the system Python, Xvfb and xauth. [run.sh](../native-ui/tests/run.sh) starts an Xvfb with a temporary HOME, and the script refuses to run without it. It creates a private `gladtermd` and PTY for each group. It shuts them down after each group. CPUs 12–15 are the four efficiency cores on the test machine. Adjust the CPU list for your machine or omit `taskset`.

```sh
cargo build --locked --release
native-ui/tests/run.sh bench/gui.py
taskset -c 12-15 native-ui/tests/run.sh bench/gui.py --controls
```

The [driver](gui.py) runs `/usr/bin/python3 -m ui.app SOCKET ID`. The Reader results below come from a retired mode that added `--plugin plugins/lens.py --rich`. Use the [last commit that can run it](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/bench/gui.py) to repeat them. A separate Python program in the PTY refreshes 12 rows of a 100×40 screen per frame. Each 919-byte frame contains ten colored progress bars with Chinese labels, two URLs, an increasing frame number and synchronized update sequences. The plain terminal ran without a plugin process. Reader created two inline buttons. The workload is synthetic, and the test uses the real GTK client, grid, plugin and interprocess communication.

**Visible updates.** The first row displays the frame number as nine binary digits, each a 0 or 1. The script sets one bit at a time to locate the pixel with the strongest glyph contrast for each bit in the Xvfb root window. It checks the calibration with 511, 85 and 0. Each sample captures only the rectangle around those pixels, followed by a 3 ms sleep. Over 4 s the script counts distinct frame numbers and checks that they never decrease. It waits another 300 ms to verify that the final frame appears, excluding that check from the count. The daemon, asynchronous plugin and GTK can all coalesce updates. Frames can also be in flight when sampling ends, and the observer can miss frames. The count is a lower bound on visible updates. Gaps do not tell us how much PTY output was lost.

**Timing.** The producer reads `monotonic` just before each PTY write and gives the driver the timestamps at the end of each run. *Age at first sample* measures the time from just before the write to completion of the first sample showing that frame. *Age on screen* measures the current frame's age at every sample with a nonzero frame number, so it captures frames that linger. Percentiles use the zero-based index `floor((n-1)p)` in sorted order. The first measure misses frames coalesced away entirely. The second cannot compensate for long periods when the sampler gets no CPU time. Both include the sampling delay and X11 readback. They exclude keyboard input, physical display scanout, GPU compositing, remote networking and IME processing.

**Resources.** Tests ran on Ubuntu 26.04.1 with an i7-12700H, Python 3.14.4, a Rust release build and software rendering on a 1600×1100 Xvfb display. CPU usage comes from changes in user and kernel time in each Linux process's `stat` file. One logical core is 100%. Over 4 s, one clock tick represents 0.25 percentage points. A value of 0 means the tick count stayed constant. PSS is the proportional share of resident memory from `smaps_rollup` at the end of each phase. The driver and Xvfb compete for CPU time but are excluded from the totals. Other processes affect how shared GTK and font library pages count toward PSS, so subtracting two readings gives an unreliable estimate of plugin overhead.

## Main experiment

This run used no CPU affinity or frequency lock. The initial one-minute load average was 10.97, with other builds and GUI experiments running concurrently. The grid ran first, then Reader. Each ran idle, at 20 Hz and at 120 Hz, in that order. Both passed the final frame check.

| Mode | Target Hz | Seen / written | Age at first sample p50 / p95 (ms) | Age on screen p95 (ms) | Longest sampling gap (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Grid | 20 | 80 / 80 | 7.32 / 9.22 | 51.85 | 7.82 |
| Reader | 20 | 80 / 80 | 23.77 / 26.58 | 67.80 | 13.60 |
| Grid | 120 | 238 / 480 | 16.19 / 33.79 | 37.28 | 15.03 |
| Reader | 120 | 127 / 480 | 29.05 / 132.68 | 200.31 | 42.86 |

Each process column reports CPU usage as a percentage of one core, followed by PSS in KiB.

| Mode | Hz | gladtermd | Producer | GUI | Plugin |
| --- | ---: | ---: | ---: | ---: | ---: |
| Grid | 0 | 0 / 1567 | 0 / 11254 | 0 / 49857 | — |
| Grid | 20 | 0.75 / 1570 | 0.25 / 11157 | 5.25 / 46644 | — |
| Grid | 120 | 3.50 / 1575 | 1.75 / 11114 | 20.00 / 48213 | — |
| Reader | 0 | 0 / 1570 | 0 / 11016 | 0 / 30673 | 0 / 6969 |
| Reader | 20 | 1.00 / 1068 | 0.25 / 10959 | 15.75 / 29922 | 0.50 / 6956 |
| Reader | 120 | 6.25 / 1068 | 5.25 / 10970 | 57.50 / 29967 | 2.25 / 6955 |

The [client](../ui/wire.py) submits up to about 60 snapshots per second. At 120 Hz the grid approached that limit. Reader showed only about 32 distinct updates per second, with some frames lingering on screen. The plugin process used only about 2.25% of one core. To identify the bottleneck, we still need separate measurements for serialization, text updates, layout, drawing and scheduling on the main thread.

## Counterexamples and controls

The first [document view](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/ui/document.py) rebuilt the Gtk.TextBuffer and every button on each content change. In the initial test the one-minute load average was 13.70. At 20 / 120 Hz the grid showed 80 / 189 frames and Reader showed 75 / 79. Reader's p95 age at first sample was 146.40 / 132.28 ms and the GUI used 64 / 69.25% of one core. We then tried replacing ordinary paragraphs in place while preserving unchanged links and buttons. The tables above show the results after that change. The grid itself went from 189 to 238 frames across runs, and CPU frequency varied. The differences between runs cannot tell us how much the change helped.

To isolate the cost of rebuilding links, we ran `--controls` in a single Reader process. The current script runs the same variants in the grid. Rich keeps both URLs constant. Churn replaces the first domain with a different number each frame followed by `.example`, keeping the length unchanged. It still shows two buttons and triggers a full rebuild every time. Text capitalizes the first letter of each URL so the plugin's case-sensitive matcher skips both. All three variants have the same frame size, refresh rate and number of changing progress rows. Each wrote 480 frames in the order shown.

| Variant | Frames seen | GUI / worker (% of one core) | Age at first sample p95 (ms) | Age on screen p95 (ms) | Longest sampling gap (ms) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rich | 148 | 58.50 / 2.25 | 128.32 | 156.89 | 32.15 |
| Churn | 44 | 57.75 / 1.00 | 231.36 | 295.60 | 33.12 |
| Text | 56 | 49.00 / 1.75 | 188.16 | 241.18 | 59.67 |
| Text | 65 | 57.75 / 1.75 | 163.37 | 210.01 | 32.75 |
| Churn | 48 | 61.75 / 1.25 | 212.50 | 274.15 | 34.67 |
| Rich | 77 | 66.75 / 2.50 | 138.71 | 167.07 | 25.35 |

**Findings.** Both Churn runs showed fewer distinct frames and higher ages on screen. A separate test of the old implementation showed 63, 61, 60 and 83 frames over four phases with fixed URLs, no links, no links and fixed URLs, respectively. Neither experiment found a consistent benefit from removing two buttons. The priority is to preserve unchanged paragraphs and interactive elements, especially when changing one link would invalidate the entire document and selection. Even the two fixed-URL runs varied from 148 to 77 frames. Results on this shared machine can flag risks but cannot support a speed guarantee or a reliable speedup factor.

**Next steps.** Fix the power policy on the target machine and record CPU frequency, preemption, the GTK frame clock and the cost of each layout pass. Press a real mouse button before a link redraw and release it afterward to check for a lost action or a copy of the wrong target. Compare partial and full-screen changes, long URLs, multiline selections and new output during scrolling. Keep an independent check such as pixel sampling or a high-speed camera to verify when asynchronous submissions actually become visible.

## Keypress to pixel in an interactive Bash session

Run `native-ui/tests/run.sh bench/keys.py` from the repository root. This test also needs xdotool, libXtst and libX11. It starts a release build of gladtermd, a plain terminal window and an interactive Bash shell. It uses `x` and `BackSpace` to capture two reference images of the prompt. Each group alternates the keys for 50 pairs, injecting key presses and releases with XTest. Timing starts just before the XTest call and ends when the pixels in a 170×110 region near the upper left match the expected image. The script sleeps 1 ms between unsuccessful reads and fails after two seconds. It uses the real GTK key handlers and measures through to pixel readback, beyond receipt of the JSON reply.

| Raw grid | Samples | p50 ms | p95 ms | p99 ms | max ms |
|---|---:|---:|---:|---:|---:|
| One Bash shell | 100 | 16.63 | 18.28 | 19.68 | 19.74 |
| 50 Bash shells, all others idle | 100 | 16.64 | 18.65 | 19.27 | 19.52 |
| 40 Bash shells and 10 hidden redraw processes | 100 | 16.68 | 18.10 | 18.83 | 18.92 |

The background workload reuses the 39-row redraw from [daemon.py](daemon.py) with colored Chinese and English text at a target of 30 Hz. In the last group, sampling began about 0.1 s after the scheduled start and ended around 1.77 s, within the four-second workload. The test did not independently count each producer's actual frame rate. The one-minute load average was about 13.38. The groups ran in a fixed order. Sending the next key as soon as the previous one appeared left only one key outstanding and could easily synchronize with the 60 Hz refresh cycle. Percentiles use nearest rank.

The terminal stayed interactive under this load. These measurements cannot resolve submillisecond differences or predict end-to-end latency with dozens of visible sessions, continuous typing or a real GPU. X11 sampling includes X server scheduling and readback. It excludes keyboard hardware, the display panel, desktop compositing and the IME.

This test ran after the switch to rustix-openpty and a separate session module. The refresh experiments above used an earlier PTY initialization method and the incremental document view. The core data format stayed the same, but subtracting timings across workloads and development stages would be misleading.
