# Memory for one GladTerm or WezTerm window

**GladTerm used more memory in all four cases on this machine.** With 20 idle Bash prompts, the window, terminal backend and shells together used 162.2 MiB for GladTerm and 131.3 MiB for WezTerm. With 1,000 rows of scrollback per tab, the totals were 201.6 and 153.0 MiB.

## What counted

Linux proportional set size (PSS) divides resident shared pages among the processes mapping them. The [driver](window_pss.py) reads `Pss` from `/proc/PID/smaps_rollup` and reports KiB. The table shows MiB rounded after summing. The GladTerm terminal includes its window and private `gladtermd`. WezTerm runs its local multiplexer inside `wezterm-gui`. The last two columns add every interactive Bash process to the respective terminal. Both exclude Xvfb and the benchmark driver.

| Tabs | Scrollback rows per tab | GladTerm GUI | gladtermd | GladTerm terminal | WezTerm terminal | GladTerm with Bash | WezTerm with Bash |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 1 | 0 | 141.7 | 2.0 | 143.7 | 107.7 | 144.5 | 108.5 |
| 20 | 0 | 143.0 | 6.4 | 149.4 | 118.3 | 162.2 | 131.3 |
| 1 | 1,000 | 133.7 | 4.3 | 138.0 | 114.9 | 138.8 | 115.7 |
| 20 | 1,000 | 135.4 | 53.1 | 188.4 | 139.7 | 201.6 | 153.0 |

Adding 19 empty tabs increased terminal PSS by 5.6 MiB in GladTerm and 10.6 MiB in WezTerm. That smaller increase left GladTerm with the higher total because the first window cost more. With full scrollback, the increases were 50.4 and 24.8 MiB. Most of GladTerm's increase came from its daemon.

## Reproduce

Use the release binaries for [GladTerm](../README.md) and its [native client](../native-ui/README.md), WezTerm with its CLI, Bash, DejaVu Sans Mono, Xvfb, xauth, xdotool, libXtst and Mesa software drivers. From the repository root run

```sh
native-ui/tests/run.sh bench/window_pss.py
```

The test uses a temporary home and private X display. For each workload it starts one product at a time in a fresh window, samples one tab, opens 19 more with Ctrl+Shift+T, then samples again. Each sample follows four seconds of settling time. Both windows measured 940×866 pixels with the tab bar visible and a 100×40 terminal per tab. Since then, the default fonts and bars of GladTerm changed and with them the grid. The driver now takes the grid of the first GladTerm window and gives WezTerm the same one in a window of the same size. The WezTerm configuration adjusts font size, line height and padding for that.

Each Bash shell starts at a plain prompt or prints numbered lines of 96 ASCII characters before the prompt. Their number leaves 1,000 lines in scrollback for any number of rows. In this run it was 1,039, with 39 of them on screen. After each sample the driver checks the dimensions and reads back the lines and prompt from every tab using GladTerm's transcript and WezTerm's `cli get-text`.

## Scope

This was one run on 2026-12-15 with Ubuntu 26.04.1, an i7-12700H, Mesa 26.0.8 and WezTerm 20240203. The existing GladTerm release builds used the default Alacritty backend and the GPUI client with the command palette prototype, before localization. Rendering used software Vulkan for GladTerm and software OpenGL for WezTerm.

Other processes can change shared-page accounting. The single-tab GladTerm GUI alone differed by 8 MiB between the two fresh launches, so subtracting those rows cannot isolate the cost of scrollback. This comparison covers idle local shells on Xvfb. Hardware rendering, GPU memory, active workloads and separate WezTerm mux servers were outside the test.
