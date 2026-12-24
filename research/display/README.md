# GPU acceleration, compositor timing, and background activity in the native client

Can a physical GPU speed up GPUI? How long does it take a PTY write to reach the screen? When you switch workspaces, does the hidden client stop parsing and rendering? The code for these experiments stays in the research directory, outside the terminal runtime.

**Keep evaluating GPUI and prioritize multiple sessions in one client.** With four shells running throughout, going from one GUI process to four increased their combined proportional set size (PSS) by about 135 MiB. Switching workspaces saved drawing work, but GPU allocations stayed resident. Whether plugins went idle depended on visibility notifications. On an Intel Iris Xe with 120 Hz PTY output and keyboard focus in Reader, the median interval between visible changes was 16.90 ms and p95 was 39.49 ms. The median time to first see a new frame was 28.05 ms. We still need to test physical displays, sustained frame rates, and real input latency.

## Reproducing the experiments on a private desktop

Run the commands from the repository root on Linux with Intel i915, Mesa, and read/write access to a render node. Build release versions of `gladtermd` and `gladterm-ui` using the repository instructions. You also need system Python 3 and NumPy, a C compiler, pkg-config, Wayland client development packages, wayland-scanner, curl, Sway, Xwayland, and Mesa's `intel` and `lvp` Vulkan ICDs. For the GTK comparison, add GTK3 and PyGObject. Install grim for screenshots. The second compositor also requires wlr-randr and wtype.

```sh
research/display/build.sh
taskset -c 0,2,4,6 research/display/run.py wayland intel
taskset -c 0,2,4,6 research/display/run.py wayland intel --focus
taskset -c 0,2,4,6 research/display/run.py wayland lvp
taskset -c 0,2,4,6 research/display/run.py x11 intel
taskset -c 0,2,4,6 research/display/run.py wayland gtk
taskset -c 0,2,4,6 research/display/run.py wayland intel --windows
```

The Reader mode, `--interact` and `input.py` are retired with Reader and Lens. Use the [last commit that can run them](https://github.com/gladoffice/gladterm/tree/fae4d21b89de1928aa0c81ed18498dd6f64c340d/research/display). The Reader results below come from those runs. The current script measures only the grid.

[build.sh](build.sh) downloads a pinned version of the public wlr protocol XML and generates C bindings and a capture program in `target/display`. The GUI needs no changes. The device defaults to `/dev/dri/by-path/pci-0000:00:02.0-render`. Use `--render /dev/dri/renderD129` to select the compositor's Intel node.

Each run starts with a fresh `HOME`, `XDG_RUNTIME_DIR`, and environment, isolated from the user's display, input devices, and session bus. Sway uses only its headless backend with the Intel GLES hardware renderer. The X11 experiments start a new Xwayland instance. The C helper receives only the file descriptor that the parent has already connected to the private Wayland display. The script prints results to standard output one line at a time and removes the temporary directory on exit. Use `--screenshot /tmp/gladterm-grid.png` to save a screenshot of the calibrated window.

The Ubuntu 26.04 test host came without Sway. To run the experiment without installing packages, unpack them as shown below. Omit any runtime libraries already on the system. Pass the path only to the experiment process.

```sh
d=$(mktemp -d)
(
    cd "$d"
    apt-get download sway swaybg libwlroots-0.19 libliftoff0 libseat1 libxcb-errors0 grim wlr-randr
    for package in *.deb; do dpkg-deb -x "$package" .; done
)
GLADTERM_WLR="$d/usr" taskset -c 0,2,4,6 research/display/run.py wayland intel
```

We used a second compositor to test protocol differences. We paired wlroots 0.20.2 with [upstream labwc](https://github.com/labwc/labwc/blob/master/src/workspaces.c) including support for [choosing a socket](https://github.com/labwc/labwc/pull/3788) and [sending suspended on workspace changes](https://github.com/labwc/labwc/pull/3787). The 0.20.3 release we inspected locally lacked the workspace suspension call, so it cannot reproduce this setup. With the usual Meson build dependencies and wlroots-0.20 headers, run the build commands in the labwc repository. Then pass the absolute path to the executable to `run.py` from the GladTerm repository root.

```sh
meson setup --wrap-mode=nofallback -Dman-pages=disabled -Dxwayland=disabled \
  -Dsvg=disabled -Dicon=disabled -Dlabnag=disabled -Dnls=disabled \
  -Dsystemd-session=disabled build
ninja -C build -j 1 labwc
```

```sh
taskset -c 0,2,4,6 research/display/run.py wayland intel \
  --labwc /absolute/path/to/labwc/build/labwc
```

We put labwc, its development packages, and the runtime libraries in a temporary directory without installing system packages. If you unpack them yourself, make sure `lib/x86_64-linux-gnu` under the `GLADTERM_WLR` prefix contains the wlroots libraries the dynamic linker needs.

## Trying the desktop on GNOME

[gnome.py](gnome.py) starts GNOME Shell without a monitor in a [bubblewrap](https://github.com/containers/bubblewrap) sandbox. The sandbox has its own home folder, D-Bus, processes and network, and no access to your GPU, keyboard or mouse. GNOME draws in software, so use this to check behavior and not speed. It needs `gnome-shell`, `bubblewrap`, PyGObject, Mesa's `lvp` Vulkan ICD and release builds of the service and the desktop. We used GNOME Shell 50.1.

```sh
mkdir /tmp/home /tmp/shots
cat > /tmp/check.py <<'EOF'
sp.Popen(["gladterm", "open", "--", "/bin/bash", "--norc"])
wait("window", windows)
sleep(2)
write('echo "$((6*7))"\n')
sleep(1)
shot("typed")
print(gladterm("terminal", "read", "--session", 1))
EOF
research/display/gnome.py /tmp/home /tmp/shots /tmp/check.py
```

The first folder becomes the home folder of the session. It has to be empty or come from an earlier run, which leaves the file `.gladterm-gnome-session` in it.

The script can press keys, click, drag, take pictures and list window titles. Coordinates refer to the 1600 × 1100 screen. Look at the pictures. For Chinese text, start `fcitx5` in the script. It takes the place of IBus on the private bus, and GNOME passes the text on to the window.

[drop.py](drop.py) is such a script. It drops a tab into another window and fails if the keys do not follow.

## What the tests measure

- [run.py](run.py) starts a fresh daemon, PTY, and client for each run. The same real process used by [bench/gui.py](../../bench/gui.py) writes to the PTY at 20 or 120 Hz for 4 seconds. Its output includes two URLs, Chinese text, a multicolor progress bar, synchronized update control sequences, and a 9-bit frame number. This repeatable synthetic workload cannot capture the bursts of redraws a real agent produces. The grid exercises the standard rendering path. The retired Reader mode exercised free-form layout with a lens enabled.
- [capture.c](capture.c) reads the compositor's presentation timestamp from the [wlr screencopy ready event](https://wayland.app/protocols/wlr-screencopy-unstable-v1). For each frame it checks that the timestamp falls between the `CLOCK_MONOTONIC` times of the capture request and response. Calibration toggles one bit at a time to locate high-contrast pixels for each bit, then verifies 511, 85, and 0. Sampling transfers only the green channel of the bounding box around those pixels. The run stops if frame numbers or timestamps go backwards, calibration fails, or the final frame never appears.
- `first_seen_ms` measures the time from just before `os.write` for a frame number to the first capture of that frame. `held_ms` measures frame age across all captures, including repeats. `changed_ms` is the interval between distinct frames observed, and `gap_ms` is the interval between samples. The script reports nearest-rank p50 and p95. `visible` counts only distinct frame numbers captured in the window. It cannot tell us how many frames the GUI submitted. Capture affects scheduling and can miss intermediate frames. A separate visible run at the same 120 Hz records CPU and GPU time without reading pixels. A virtual output cannot measure physical display scanout, LCD response, or latency from keyboard interrupt to photon.
- CPU usage is a percentage of one logical core. We divide the change in process time from `/proc/PID/stat` by elapsed wall time. At 100 ticks/s, one tick in 4 seconds is about 0.25%. PSS comes from `smaps_rollup`. Following the [Linux DRM client usage statistics](https://docs.kernel.org/gpu/drm-usage-stats.html), we deduplicate file descriptors by PCI address and `drm-client-id`, then record the change in the GUI's i915 `drm-engine-render` time, along with `drm-resident-system0` and `drm-shared-system0`. The last two measure resident system memory and shared allocations, respectively. They can include imported buffers and shared pages. Never add them directly to PSS. Iris Xe uses unified memory, so these results cannot predict dedicated VRAM use on discrete GPUs. Processes with no i915 client report zero even when the separate compositor uses hardware acceleration.
- For the hidden-window test, the compositor switches to an empty workspace. The script checks that the output region is a solid color before the original PTY writes 480 frames. After switching back, the script must read frame 480 within 4 seconds. `restore_ms` is a single wall-clock sample that includes issuing the command, switching workspaces, resuming the GUI, and reading back pixels. Sway uses `swaymsg`, while labwc uses a virtual keyboard to trigger a private shortcut. This difference makes the timings unsuitable for direct comparison.
- `--windows` keeps four Bash processes and one daemon running, with each window on a separate workspace. It measures PSS and GPU allocations per process with the first window open, with all four open, and after closing the last three. The current prototype uses separate processes for each window. These results cannot predict how much a future single-process implementation could share across windows.
- The retired `--interact` located the first **Copy** button by its pixels, clicked it, and read the private Wayland clipboard. It pressed F5 to check that a new plugin process replaced the old one, then F6 to verify that the plugin exited and that the recalibrated terminal view showed frame 273.

## Grid updates on high refresh rate displays

We ran `research/display/run.py wayland intel --focus --refresh 120` on the same Iris Xe. `--refresh` sets the virtual output's refresh rate, which defaults to 60 Hz. The baseline client made at most one request every 16.67 ms. Visible tabs now use the display interval reported by GPUI, limited to 30–120 Hz with a 60 Hz fallback when the rate is unknown. The client still waits for the daemon when there is no output. Hidden tabs stop polling.

| Focused window, 120 Hz writes for 4 s | Distinct frames / samples | First seen p50 / p95 (ms) | GUI / daemon CPU with capture | GUI / daemon CPU without capture |
|---|---:|---:|---:|---:|
| Fixed 60 Hz | 218 / 384 | 17.20 / 27.89 | 28.92% / 5.98% | 35.25% / 7.00% |
| Match display | 255 / 378 | 16.01 / 24.59 | 31.46% / 8.24% | 54.25% / 9.50% |

These two runs were sequential, with no CPU pinning. Matching the display rate made more of the 480 frames visible at the cost of higher CPU usage during continuous updates. Capture itself affects scheduling. The results do not establish a sustained 120 fps or a comparable gain in keyboard echo latency. We have yet to test physical displays or dragging a window between displays.

## Fixed layout comparison

The test host had an i7-12700H, Intel Iris Xe, Mesa 26.0.8, and GPUI 0.3.0. Under Xvfb, GPUI still reported OpenGL llvmpipe with the Intel ICD selected. Switching to private Xwayland under Sway 1.11 and wlroots 0.19.2 gave us Intel Iris Xe. The software comparison used llvmpipe Vulkan. Check the actual window's `gpu_specs` to confirm the renderer. Environment variables alone are inconclusive. On one startup, Sway reported `BAD_ALLOC` during EGL device enumeration, then successfully initialized the Intel GLES2 renderer.

Build `gpui-probe` using the [first-stage probe instructions](../gui/README.md). Each run below started one process on the same host with the same CPU affinity, `LP_NUM_THREADS=3`, and a 980×640 window. A virtual pointer clicked **Run**. In both runs the adjacent text moved horizontally from 277 to 403 px. We reused the first probe's callback timings with 10 warm-up frames and 60 intervals, excluding the PTY and plugins. The initial runs used the compositor's default cadence. Later end-to-end scripts explicitly requested 60 Hz.

```sh
taskset -c 0,2,4,6 research/display/run.py x11 intel --probe
taskset -c 0,2,4,6 research/display/run.py x11 lvp --probe
```

| 24 rows and 24 inline components | Callback interval p50 / p95 (ms) | Process CPU time (s) | Final PSS (KiB) |
|---|---:|---:|---:|
| Intel | 16.679 / 16.760 | 0.17 | 84,319 |
| llvmpipe | 16.680 / 17.446 | 0.87 | 134,884 |

In these short runs, both medians were close to one refresh interval, while CPU time and memory use differed considerably. In another preliminary run under heavy load, the Intel callback p50 reached 32.211 ms. Concurrent builds, frequency scaling, and driver caches can all affect the results. These numbers alone cannot rank GPUs or frameworks.

## Window visibility and keyboard focus

[Wayland xdg-shell](https://wayland.app/protocols/xdg-shell) introduced `suspended` in version 6. On the private desktop, `wayland-info` reported `xdg_wm_base` v5 for Sway and v6 for labwc. Both used `CLOCK_MONOTONIC` for `wp_presentation`. The [GPUI Wayland client](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/wayland/client.rs) binds up to v6, and the [window implementation](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/wayland/window.rs) relies on `suspended`. The [X11 implementation](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs) checks `mapped` and `FULLY_OBSCURED`. A window can lose keyboard focus while remaining visible. Stopping updates on focus loss alone would leave side-by-side terminals out of date.

After a workspace switch in the GTK comparison on Sway, the Reader GUI still used 77.49% of one core and the plugin used 5.50%. The compositor used less than one CPU tick, and CPU 0 ran at about 400 MHz when sampled. Under labwc the corresponding figures were 53.00%, 3.75%, and less than one tick, with wide frequency swings. The GTK client listens for `map` and `unmap`. Switching workspaces left the daemon subscription active on both compositors.

The first Sway Reader calibration intermittently failed to find the bitmap and passed on a separate rerun. A later preliminary check showed the UI still loading the plugin during the first second. The script now waits for the main content to appear before calibration.

## Wayland interactions

The release build of `gladterm-ui` selected Intel Iris Xe on Sway. With `--interact`, the test started the same 100×40 PTY. A private pointer clicked the first **Copy** button in the document, and `wl-paste` returned `https://example.org`. F5 replaced the worker with one running under a different PID. After F6 the worker exited. The test sent `set 273` to the still-running program and decoded 273 from the terminal pixels. The program had bracketed paste disabled, so Reader showed a read-only status. Copy still worked. This test did not cover a physical keyboard, input methods, or device resets.

### Chinese input and focus changes on Wayland

The retired [input.py](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/research/display/input.py) reused the Sway setup and capture program above to drive the Reader toolbar. The [current input method tests](../../docs/ime.md) cover the desktop today.

We tested on Intel Iris Xe, Mesa 26.0.8, Sway 1.11, a 940×866 virtual output, Fcitx 5.1.19, and fcitx5-rime 5.1.13. The isolated session bus activates no external services. Xwayland is disabled, and wtype sends pinyin and keystrokes. The script checks the GPU device, i915 render counters, window pixels, Wayland events, clipboard, and raw PTY bytes. We used a virtual keyboard and mouse. Physical devices, desktop-wide shortcuts, and other compositors remain untested.

In the raw terminal, Space committed `你好` and F6 opened Reader. While composing `zhongwen`, Ctrl+Shift+T preserved both the draft and the active tab. Pressing the shortcut again after committing the text opened a Bash tab, where the calculation returned 63. After Ctrl+PageUp switched back, copying the draft yielded `draft\u0020中文` (`U+0020` denotes a literal space). F6 returned to the raw terminal for more input. The terminal program received only `xy你好z`. The input method sent both Chinese words as `commit_string` events over `text-input-v3`. The screenshot shows a temporary session with script-generated test content.

`--handoff` tests what happens when a click reaches the window before an earlier keystroke. Even with Fcitx using an English keyboard layout, the compositor sends Return to the input method first. The test pauses its own Fcitx child process, presses Return in the draft, clicks **Terminal**, and resumes Fcitx. In the old version, one `0d` byte reached the raw PTY. The script checks the private compositor log for the exact sequence of events. First the input method receives the key, then the window receives the click, and finally the input method forwards the key to the window. Only the test reads this temporary log.

Allowing all clicks through immediately reproduced the stray carriage return in the raw PTY. Before a mouse-driven switch, the client now checks Fcitx5 asynchronously on the local session bus and waits up to 150 ms. If the input method is unresponsive, the user can still complete the switch manually. A response establishes only that the service can handle requests. Earlier keys may still be pending. Event order needs further testing with other input methods and compositors and without a session bus.

After the fix, a delayed Return stays in the original editor when switching from Reader to Terminal or clicking another tab. F6 cancels a pending switch. After cancellation, typing `a` and copying the draft yields `draft`, a newline, and `a`. Once the input method recovers, pressing Esc once completes a pending switch. Ordinary clicks on **Terminal** and **Review paste** switch immediately without an extra Esc.

Input stays paused after **Paste once**. Pressing Return at this point sends no carriage return to the PTY. Esc resumes input. Over the whole run, the PTY received `zx`, then `ok` enclosed in bracketed paste delimiters, and finally `q`.

`--find` adds a line containing `tail` after the Chinese line so that the default selection differs from the target. Ctrl+Shift+F opens Find. Pressing Esc during composition dismisses only the input method candidates. Entering `你好` again and copying the matching line yields `raw> xy你好`. After F5 refreshes the results and Enter jumps to the match, typing `x` adds only that character to the PTY input. During another composition the window loses keyboard focus. On return, F6 still opens Reader and the uncommitted pinyin stays out of the terminal. The script also checks the compositor's preedit, leave, and enter events.

**One limitation surfaced with the virtual keyboard.** While switching between two raw terminals, we pressed Esc before Fcitx recovered. The target tab never became active after recovery. The protocol log showed the input method forwarding just one key event. This tells us little about physical keyboard behavior. If the input method hangs, wait for it to recover and follow the current on-screen instructions.

An application cannot use [the text-input-v3 done event](https://wayland.app/protocols/text-input-unstable-v3) to tell whether the input method still has keys to forward. Its serial counts application commits. The input method requests [grab_keyboard](https://wayland.app/protocols/input-method-unstable-v2), and a regular window has no corresponding query. [wl_display.sync](https://wayland.app/protocols/wayland#wl_display:request:sync) cannot wait for requests another client has yet to send. On this setup, a subsequent keystroke makes the focus change explicit. We still need to check event ordering with other input methods.

### From keypress to first visible echo

[keys.py](keys.py) runs the virtual keyboard, input handling, and echo on the same private Sway desktop. It requires wtype, the capture program above, access to Linux CPU frequency readings, and GTK3 bindings for the system Python. `--refresh` sets the compositor output's refresh rate independently of the application's redraw rate inside the terminal. The example uses fixed copies of two release binaries. If no concurrent builds are running in the repository, you can skip the copy and omit `--bin-dir`.

```sh
mkdir "$d/release"
cp native-ui/target/release/gladterm-ui target/release/gladtermd "$d/release/"
GLADTERM_WLR="$d/usr" taskset -c 16-19 research/display/keys.py --refresh 60 --bin-dir "$d/release"
```

- `bash` types and deletes one character in a clean interactive Bash session. `echo` and `flood` run [the same echo program](../../bench/keystroke.py), which shows each keystroke on the first row of a raw PTY. `flood` also rewrites rows 10 through 38 at 120 Hz, with 70 digits per row. The program timestamps each key read and records the frame count after writing the echo. Both the input method and Reader are disabled.
- For each mode, the script calibrates two images of the prompt region, with and without `x`. A single wtype process then alternates between `x` and Backspace, pressing each 50 times. A fixed random seed sets delays of 210 to 270 ms between keys. The script records the compositor timestamp when the green channel of the entire region first matches the expected image. A missing change or an unrecognized image fails the run. The script also measures the time from the keypress to the last unchanged sample, counting zero if that sample predates the keypress. The precise moment of change between samples is unknown.
- Timing starts at the client debug timestamp when wtype submits a virtual key-down request. On this host, libwayland-client 1.24.0 displays milliseconds derived from the low 32 bits of the real-time clock in microseconds. The script measures the clock offset at the start and end, aligns the log with `CLOCK_MONOTONIC`, and fails if drift exceeds 1 ms. It also checks the number and order of keys, the bytes received by the echo program, and the timestamp order. Verify the log format and time base again for other libwayland versions.
- The script uses nearest rank for p50, p95, p99, and the maximum. Capture consumes CPU and GPU time. Measured latency includes input dispatch, the PTY, GPUI, compositing, and the wait for capture. Physical keyboards and displays are outside the measurement. Simply subtracting the sampling interval would give an inaccurate latency estimate.

**One run on a busy host** used the same two release binaries throughout, with Intel Iris Xe, Sway 1.11, a 60 Hz output, a 100×40 grid, and CPUs 16–19. We ran 100 keypresses per workload in the order shown. For each keypress we recorded the first sample showing a change and the last sample with no change. Times are in milliseconds.

| Workload | First change p50 / p95 / p99 / max | Last unchanged p50 / p95 | Sample interval p95 | Count over 50 ms |
|---|---:|---:|---:|---:|
| Bash | 60.70 / 91.50 / 107.54 / 117.09 | 15.95 / 41.96 | 51.28 | 72 |
| Raw echo | 25.42 / 50.15 / 54.93 / 58.32 | 6.40 / 17.09 | 23.10 | 6 |
| Raw echo + 120.02 Hz redraw | 74.96 / 122.59 / 142.97 / 202.72 | 47.37 / 91.44 | 49.35 | 92 |

All three runs showed all 100 expected image changes. Raw echo latency (p50 / p95) was 4.15 / 15.95 ms from keypress to program read and 19.70 / 38.54 ms from read to first visible change. With continuous redraws, the corresponding times were 17.23 / 41.80 ms and 56.98 / 99.62 ms. Percentiles from separate stages cannot be added. Under heavy load, even the last unchanged sample reached 91.44 ms at p95. The long tail of echo latency during redraws warrants investigation, especially after the program reads the key.

**Limits and outliers.** Median sampled frequencies on CPU 16 were 400, 400, and 399 MHz, in order. The one-minute system load averages at the end of each run were 16.40, 12.77, and 13.26. We did not control other workloads, so we cannot attribute all the variation to redraws or estimate everyday latency at normal CPU frequencies. An early run under heavy load matched 100 keypresses to 100 changes, yet one echo became visible only after the next keypress. The script now reports `overlap` separately to retain these outliers. During another trial the daemon was rebuilt. Using fixed copies now keeps results from different versions separate.

Rerunning `native-ui/tests/run.sh bench/keystroke.py gpui` revealed another issue under heavy load. After the window maps, Xvfb can first show a solid color, then draw the unfocused prompt. Keyboard focus subsequently changes 17 pixels in the 9×19 cursor. The old calibration captured an empty line after a fixed one-second wait and could end up waiting forever for that exact image to return. GPUI calibration on Xvfb now waits for the focused cursor to appear. That experiment used software rendering and a different capture clock, so its data stays separate from the table above.

## Input echo in GladTerm and WezTerm

On the same Iris Xe, we added standalone `wezterm-gui` from WezTerm 20240203-110809-5046fc22 to the test. A temporary configuration enabled Wayland and OpenGL, hid the tab bar, and adjusted padding to match the 940×866 window and 100×40 grid. We verified that the i915 render counter increased in both applications. GladTerm used the standard grid with Chat closed. The commands below produced eight runs of 50 keypresses each, with every expected change captured. Here 120 Hz refers to the application's redraw rate, measured at 119.94 to 120.04 Hz. The compositor stayed at 60 Hz.

```sh
taskset -c 0,2,4,6 research/display/keys.py --pairs 25 --mode bash flood
taskset -c 0,2,4,6 research/display/keys.py --wezterm --pairs 25 --mode bash flood
taskset -c 0,2,4,6 research/display/keys.py --wezterm --pairs 25 --mode bash flood
taskset -c 0,2,4,6 research/display/keys.py --pairs 25 --mode bash flood
```

| Run order | Bash first echo p50 / p95 (ms) | Echo during 120 Hz redraw p50 / p95 (ms) | Sample interval during redraw p95 (ms) | Bash GUI + separate daemon PSS (KiB) |
|---|---:|---:|---:|---:|
| GladTerm ① | 11.75 / 19.06 | 26.59 / 51.96 | 17.20 | 90,004 + 1,892 |
| WezTerm ① | 24.67 / 33.17 | 27.18 / 47.90 | 17.08 | 80,755 |
| WezTerm ② | 28.08 / 56.21 | 45.97 / 78.03 | 32.53 | 80,624 |
| GladTerm ② | 16.01 / 40.73 | 55.40 / 91.85 | 35.67 | 91,304 + 1,857 |

In both rounds, GladTerm showed faster echo in plain Bash and WezTerm had lower p95 latency during continuous redraws. During redraws, the difference in p95 was smaller than either application's p95 sampling interval. In table order, the median sampled frequencies for CPU 0 during redraws were 812, 821, 538, and 500 MHz. In the last GladTerm run, the p95 from keypress to program read was 20.04 ms. The p95 from read to first captured echo was 73.56 ms, including compositing and capture wait time. Investigating echo queuing under load takes priority. Two rounds cannot establish which renderer is generally faster.

PSS is a snapshot at the end of each run, excluding the shell, compositor, and separately tracked GPU allocations. WezTerm ran without a separate daemon in this test.

**Software rendering comparison.** We used Xvfb on the same host with the same CPU affinity and 100 keypresses per run. Both terminals used the same grid, with 940×866 and 918×738 windows respectively. The plain terminal runs used a release build from before the interaction fixes. Bash echo p95 was 24.67 and 32.86 ms for GladTerm and 77.55 and 73.68 ms for WezTerm. During redraws the respective values were 89.53 and 89.41 ms for GladTerm and 131.41 and 156.23 ms for WezTerm. These software rendering results cannot predict the relative performance with hardware acceleration.

```sh
taskset -c 0,2,4,6 native-ui/tests/run.sh bench/keystroke.py gpui wezterm wezterm gpui
GLADTERM_CLAUDE="$(command -v claude)" taskset -c 0,2,4,6 native-ui/tests/run.sh native-ui/tests/claude_chat.py --measure
```

**Chat input field.** The second command used one GladTerm window after the interaction fixes and one session of unmodified Claude Code 2.1.347, with a temporary `HOME` and a fixed response streamed locally. After two rounds of Markdown conversation, we measured 100 keypresses in Chat and then 100 in the original terminal view. Echo latency p50 / p95 was 48.96 / 75.22 ms in Chat and 51.06 / 89.02 ms in the original view. Both views were already warm. Their GUI PSS values of 151,686 and 151,690 KiB cannot tell us how much memory opening Chat for the first time adds. This test covered local editing echo only. We did not measure time to first model token or reflow in long conversations, or compare the views on a physical GPU.

## Markdown layout during streaming replies

Run this command from `native-ui`, adjusting the CPU number to one available on your machine.

```sh
taskset -c 4 cargo test --release --locked --target-dir target --bin gladterm-ui chat_projection_cost -- --ignored --nocapture
```

The [benchmark](../../native-ui/src/worker/rich/tests.rs) creates 24 message cards with 7 text blocks each, including Chinese headings, bold text, inline code, and tables. Each iteration changes only the last line and alternates which implementation runs first. After 10 warm-up iterations, it collects 400 samples per implementation.

| Release build on the same Linux host | p50 (ms) | p95 (ms) |
| --- | ---: | ---: |
| Reparse all messages | 0.855 | 1.065 |
| Reuse unchanged messages from the last iteration | 0.269 | 0.329 |

The cache holds only the previous iteration's message blocks and layout results. Evicted cards drop out before the next iteration. Comparing content and copying lines still takes time, so the benefit shrinks when a single long message changes continuously. These timings cover only rich text line generation. They exclude the PTY, Lua, event reads, GPU drawing, and compositing. They cannot predict end-to-end input latency or frame rate.

## Cost of extra windows with four shells

We measured a release build with a `List` that supports variable row heights. It ran on native Wayland under Sway with an Intel GPU, a 940×866 window, the default Alacritty engine, and a plain terminal without plugins. All memory figures are in KiB.

| Open GUIs | Total GUI PSS | Resident i915 memory per window | Compositor PSS | gladtermd PSS | Total Bash PSS |
|---|---:|---:|---:|---:|---:|
| 1 | 90,801 | 75,632 | 52,537 | 2,962 | 3,034 |
| 4 | 229,295 | 75,632–75,760 | 43,196 | 3,065 | 3,030 |
| Back to 1 | 90,804 | 75,632 | 52,599 | 3,129 | 3,034 |

Each of the three extra GUIs added about 45.1 MiB to total GUI process PSS on average. The four processes had PSS values of 63,445, 55,196, 55,332, and 55,322 KiB, respectively. As more processes share the same pages, the PSS attributed to the first process and the compositor changes. Each group of i915 clients also reported 14,416 KiB in shared allocations. The first process's PSS returned close to its initial value shortly after three windows closed. Such a short test cannot rule out long-term leaks.

## 100 tabs in one window

This test uses a daemon with Ghostty, the native GPUI client, and wtype. Each tab runs an independent Bash session in a 100×40 grid. With a temporary `HOME`, the script opens and closes tabs using real shortcuts. At each sampling point, it types an arithmetic expression and checks PTY output, visible changes, and session control. At the end it detaches 99 tabs, leaving all Bash processes running. Add `--refresh 120` to set the compositor refresh rate.

```sh
/usr/bin/python3 research/display/run.py wayland intel --tabs --screenshot /tmp/gladterm-tabs.png
```

The table shows one run on a private 60 Hz Sway desktop with Intel Iris Xe and Mesa 26.0.8. Memory figures are in KiB.

| Tabs / running Bash processes | GUI threads / FDs | GUI PSS | Daemon PSS | Total Bash PSS | Resident i915 memory for GUI |
|---|---:|---:|---:|---:|---:|
| 1 / 1 | 37 / 49 | 94,539 | 3,885 | 833 | 75,760 |
| 50 / 50 | 37 / 147 | 98,536 | 19,363 | 31,899 | 75,760 |
| 100 / 100 | 37 / 247 | 101,125 | 34,753 | 62,122 | 75,760 |
| 1 / 100 | 37 / 49 | 102,489 | 34,881 | 62,122 | 75,760 |

At 120 Hz, all four samples again showed 75,760 KiB of resident i915 memory, with 36 GUI threads and a GUI PSS of 103,532 KiB at 100 tabs. Both runs reported 14,416 KiB of shared i915 allocations. The integrated GPU shares system memory, so these numbers must stay separate from PSS. Only the foreground tab was visible, with a small amount of ASCII text. The results support keeping multiple sessions in one window. They cannot predict performance with 100 simultaneously visible panes, many different fonts, separate windows, or a physical display. After detaching the tabs, the file descriptor count fell immediately while GUI PSS remained high.

## From PTY write to composited output

This release build supported variable row heights in `List` and predated the later XIM prompt and cursor position adjustments. We ran each configuration once at 100×40, 940×866, 60 Hz, with no scaling. The order was hardware rendering on Sway, hardware rendering on labwc, software rendering on Sway, then hardware rendering through Xwayland on Sway.

Both sampling and workload processes were pinned to CPUs 0, 2, 4, and 6. Other tasks were running on the host, including XIM experiments on other cores in the second half. Sampling CPU 0 every 250 ms cannot represent all four cores available to the process. The tables give the median MHz for each phase to help identify the effects of frequency scaling. Other processes starting and exiting can also affect the PSS attributed to shared libraries.

**The input devices differed between runs.** The native Wayland clients below initially had only a virtual pointer and no persistent keyboard. A later section compares runs with and without a keyboard in the same process. Xwayland handles X11 window focus through a different path, which makes these results unsuitable for ranking protocol speed.

### Sampling the compositor

Each run wrote 80 or 480 frames. First seen, frame age, and change interval show p50 / p95 in milliseconds. The last column gives the p95 sampling interval in milliseconds. First seen includes only captured frames and can understate how long an old frame remains visible.

| Environment and view | Hz | MHz | Distinct frames / samples | First seen | Frame age | Change interval | Sample interval p95 |
|---|---:|---:|---:|---:|---:|---:|---:|
| Sway · Intel · Grid | 20 | 689 | 80 / 243 | 15.15 / 22.59 | 31.45 / 54.25 | 49.29 / 65.41 | 17.10 |
| Sway · Intel · Grid | 120 | 599 | 105 / 241 | 27.14 / 36.53 | 36.25 / 59.93 | 33.20 / 49.92 | 17.07 |
| Sway · Intel · Reader | 20 | 596 | 79 / 238 | 46.58 / 65.21 | 63.46 / 94.10 | 49.35 / 82.65 | 18.88 |
| Sway · Intel · Reader | 120 | 799 | 105 / 240 | 29.09 / 44.87 | 40.49 / 64.95 | 32.92 / 49.63 | 17.78 |
| Sway · Software · Grid | 20 | 1999 | 80 / 246 | 14.68 / 28.85 | 32.17 / 54.12 | 48.54 / 65.36 | 16.96 |
| Sway · Software · Grid | 120 | 1484 | 99 / 249 | 24.11 / 35.53 | 36.07 / 63.45 | 48.29 / 48.63 | 16.32 |
| Sway · Software · Reader | 20 | 1301 | 80 / 248 | 44.22 / 57.42 | 58.83 / 88.18 | 48.46 / 80.96 | 16.33 |
| Sway · Software · Reader | 120 | 1018 | 99 / 248 | 27.11 / 37.87 | 39.56 / 64.28 | 37.60 / 48.63 | 16.32 |
| labwc · Intel · Reader | 20 | 2542 | 80 / 248 | 44.28 / 61.60 | 60.21 / 91.40 | 48.45 / 80.95 | 16.33 |
| labwc · Intel · Reader | 120 | 1580 | 100 / 248 | 26.20 / 34.28 | 37.13 / 61.30 | 32.49 / 48.56 | 16.34 |
| Xwayland · Intel · Reader | 20 | 2040 | 80 / 248 | 18.64 / 31.66 | 36.01 / 60.72 | 48.61 / 64.92 | 16.45 |
| Xwayland · Intel · Reader | 120 | 1110 | 233 / 240 | 22.72 / 32.90 | 23.03 / 34.05 | 16.35 / 17.42 | 16.68 |

At 20 Hz, median time to first capture was 44–47 ms across the three Wayland Reader setups and about 15 ms for the grid. At 120 Hz, native Wayland yielded about 100 distinct frame numbers in 4 seconds. Samples were about 16 ms apart, yet the image often changed only every second or third sample. Faster input coalesces some intermediate frames. Since first-seen latency covers only the frames that appear, it can be lower at 120 Hz than at 20 Hz. The 233 distinct frame numbers on Xwayland show that the same plugin and backend can approach 60 Hz under some presentation conditions.

### Visible windows without pixel capture

Each run lasted 4 seconds at 120 Hz. CPU columns show percentages of one core. Render time is the time in milliseconds that the GUI kept the i915 render engine busy. The last two columns are in KiB.

| Environment and view | MHz | GUI | Plugin | gladtermd | CLI | Compositor | Render (ms) | GUI PSS | Resident i915 memory |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Sway · Intel · Grid | 800 | 13.00 | — | 4.75 | 2.25 | 2.25 | 60.25 | 91,783 | 75,632 |
| Sway · Intel · Reader | 880 | 18.25 | 2.75 | 4.50 | 2.75 | 2.25 | 54.58 | 66,551 | 73,580 |
| Sway · Software · Grid | 1322 | 26.75 | — | 1.75 | 1.50 | 2.00 | 0.00 | 120,263 | 0 |
| Sway · Software · Reader | 2000 | 28.25 | 1.5 | 2.00 | 1.25 | 1.75 | 0.00 | 108,804 | 0 |
| labwc · Intel · Reader | 1982 | 7.25 | 1.0 | 2.00 | 1.00 | 1.00 | 47.91 | 88,020 | 73,580 |
| Xwayland · Intel · Reader | 523 | 31.50 | 2.75 | 4.50 | 2.50 | 5.25 | 130.61 | 69,691 | 72,020 |

The separate Xwayland process used another 2.00% of one core and 45,505 KiB of PSS. Reader plugin PSS was about 6.7–7.4 MiB. Over 4 idle seconds, each of the six GUIs used zero or one CPU tick, and every plugin used zero ticks. Capture has a cost. With hardware rendering on Sway in grid mode, compositor CPU usage rose from 2.25% without pixel capture to 9.96% during sampling. The median CPU 0 frequency also differed between those periods. Software rendering clearly used more memory. Frequency scaling makes it hard to isolate the speedup from GPU acceleration or the cost of a single button.

### Switching to another workspace

The workload stayed at 120 Hz. CPU columns give percentages of one core. Render time is in milliseconds over 4 seconds, and resident memory is in KiB. All six configurations displayed frame 480 after switching back.

| Environment and view | MHz | GUI | Plugin | gladtermd | Render (ms) | Resident i915 memory | Restore (ms) |
|---|---:|---:|---:|---:|---:|---:|---:|
| Sway · Intel · Grid | 823 | 2.50 | — | 4.25 | 0.00 | 75,632 | 21.31 |
| Sway · Intel · Reader | 564 | 5.75 | 4.5 | 7.25 | 0.00 | 73,580 | 31.28 |
| Sway · Software · Grid | 1994 | 1.00 | — | 2.00 | 0.00 | 0 | 17.93 |
| Sway · Software · Reader | 2264 | 1.50 | 1.0 | 2.00 | 0.00 | 0 | 19.00 |
| labwc · Intel · Reader | 627 | 0.00 | 0.0 | 2.25 | 0.00 | 73,580 | 70.74 |
| Xwayland · Intel · Reader | 1310 | 0.25 | 0.0 | 0.75 | 1.66 | 72,020 | 68.07 |

**What the results mean.** With Sway and xdg-shell v5, both native Wayland paths stopped submitting significant GPU work, though the GUI and plugin still used CPU. With labwc and v6, the GUI and plugin each used less than one tick, consistent with [View pausing polling on suspension](../../native-ui/src/wire.rs). The compositor and wlroots versions differed too, so the protocol version alone cannot explain the entire gap. Resident memory barely changed when Reader was hidden in any of the three hardware configurations.

GladTerm should stop subscriptions for tabs it knows are hidden. The window system can provide only part of that information. When it is unclear whether another window obscures the terminal, be conservative and let users pause updates manually. On resume, fetch the latest view first and never replay past automation actions.

### How keyboard focus changes the Wayland frame rate results

Native Wayland showed only about 100 distinct frames across the grid and Reader, hardware and software rendering, and both compositors. Looking at [GPUI's default WindowOptions](https://docs.rs/crate/gpui/0.3.0/source/src/platform.rs) and [FramePacer](https://docs.rs/crate/gpui/0.3.0/source/src/window.rs), we found that `inactive_frame_interval` defaults to 33,333 µs. GPUI can defer frames when the view is inactive and input is infrequent. The [Wayland event handler](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/wayland/client.rs) changes the window's `active` state on `wl_keyboard.enter` and `leave`. A private desktop with only a virtual pointer can display a window without ever sending a keyboard enter event.

To separate keyboard focus from the rendering path, we added a comparison that requires wtype. For each mode, both phases used **the same release build running in one process, PTY, workload, GPU, and Sway session**. We first sampled at 120 Hz, switched to an empty workspace, created a persistent virtual keyboard, and switched back. After verifying that the compositor had sent `wl_keyboard.enter`, we measured at 20 and 120 Hz. Both phases used `WAYLAND_DEBUG=server`, with logs confined to a private temporary directory. The timings include logging overhead. A keyboard value of “No” means the sample predates the persistent virtual keyboard. In every case we verified the window contents from composited pixels.

```sh
taskset -c 0,2,4,6 research/display/run.py wayland intel --focus
```

| View | Keyboard | Hz | Median CPU 0 MHz | Distinct frames / samples | First seen p50 / p95 (ms) | Change interval p50 / p95 (ms) |
|---|---|---:|---:|---:|---:|---:|
| Grid | No | 120 | 494 | 105 / 225 | 31.94 / 55.96 | 35.06 / 53.77 |
| Grid | Yes | 20 | 586 | 80 / 239 | 19.08 / 25.17 | 49.46 / 65.79 |
| Grid | Yes | 120 | 556 | 177 / 230 | 26.82 / 43.78 | 16.84 / 37.52 |
| Reader | No | 120 | 699 | 105 / 242 | 27.25 / 42.39 | 32.99 / 49.29 |
| Reader | Yes | 20 | 622 | 80 / 239 | 31.89 / 55.30 | 49.80 / 67.10 |
| Reader | Yes | 120 | 569 | 165 / 234 | 28.05 / 44.21 | 16.90 / 39.49 |

Keeping keyboard focus also has a cost. During the 120 Hz period without pixel capture, the grid GUI used 34.75% of one core and the Reader GUI used 52.75%. The Reader plugin used another 4.50%. Median CPU 0 frequency was 500 MHz for both, and i915 render time was 148.63 ms for the grid and 159.78 ms for Reader. A GTK benchmark ran concurrently at the start. Other tasks were still running on other cores later. We ran each configuration once, left CPU frequency unlocked, and did not isolate the effect of switching workspaces.

**Revised conclusion.** Throttling while the window lacked keyboard focus likely explains much of the initial gap. Inferring a Wayland ceiling of 30 fps from the runs without a keyboard would underestimate foreground performance. With focus, Reader's median interval between changes was close to one refresh cycle. Even so, p95 reached 39.49 ms and we saw just 165 distinct frames in 4 seconds. This falls short of demonstrating a steady 60 fps.

The design should distinguish three states. A window can be in the foreground, visible without focus, or known to be hidden. The next step is to alternate among these states on a physical display with a fixed CPU frequency and compare frame pacing. Record timings at each stage from polling the daemon through the plugin response, UI invalidation, GPU submission, and presentation. If a visible but unfocused TUI stutters noticeably, evaluate changing GPUI's inactive frame interval and measure the power cost.
