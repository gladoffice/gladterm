# Phase 3 · Choosing a client and routing input

> This page records the Phase 3 implementation and benchmarks. The GPUI client has since switched to built-in Rust plugins and added tabs and XIM focus handoff. See the [native client guide](../native-ui/README.md) for current instructions.

**Recommendation.** Continue developing the Linux MVP primarily in Rust and GPUI. Keep GTK as a baseline and leave the final framework choice open. GPUI already supports a live terminal grid, multiline selection, lists, inline controls, and a local editor in one window. We have to implement input method support, hit testing, and much of the editing behavior ourselves. Software rendering also costs considerably more than in GTK. Prefer GTK on machines that rely mainly on software rendering. We still need to establish whether GPUI meets everyday requirements for latency, Chinese input, and screen reader support.

See [native-ui](../native-ui/README.md) for build instructions. At this stage both clients used the same `gladtermd`, Lens, and Python worker protocol. Run the checks below from the repository root. The X11 interaction tests also need Xvfb, xauth, xdotool, xclip, Pillow, Vim, and Mesa's software Vulkan driver. If Claude Code is missing, only the scenarios that use it are skipped. To select Ghostty, first [build with both engines](vt.md).

```sh
./native-ui/build.sh
GLADTERM_ENGINE=ghostty GLADTERM_CLAUDE="$(command -v claude)" \
  native-ui/tests/run.sh native-ui/tests/flow.py
native-ui/tests/run.sh native-ui/tests/grid.py
native-ui/tests/run.sh native-ui/tests/editor.py
research/ime/native.sh --on-the-spot boundaries
```

## Interaction and invariants

| Original Claude Code 2.1.346 screen | Read-only view after pressing F6 |
|---|---|
| ![Terminal](images/native-claude-grid.png) | ![Theme picker](images/native-claude-reader.png) |

| Live Bash output, inline buttons, and a local draft | Original prompt before the second click |
|---|---|
| ![Reader](images/native-reader.png) | ![Review](images/native-review.png) |

- The [end-to-end tests](../native-ui/tests/flow.py) open a session through `./gladterm`, drive the system keyboard and mouse, and check screen pixels, the system clipboard, terminal frames from a second connection, and files Vim saves to disk. We retook all four screenshots after the rename using Alacritty and GPUI under Xvfb with an isolated `HOME`. In Claude Code, we used only the arrow keys to navigate and switched views while the focused option differed from the selected one. We neither signed in nor submitted anything. The example code comes with the application.
- In Bash, the test clicks **Copy** beside a link and checks the full URL. It transforms `/upper echo preview` locally and checks that the grid stays unchanged until review. After confirmation, Bash shows the draft without executing it. The test closes the window, reconnects to the same session, and evaluates an arithmetic expression. When another controller starts Vim, Reader yields the screen and the client blocks keystrokes until the user takes control. The test enters Chinese text and combining marks, saves, and exits Vim. The local draft survives.
- Separate tests check that stray keystrokes stay out of the shell after a plugin throws an exception, exits, or times out. During review, we suspended the GUI, changed the Bash command line from a second controller, then delivered a stale click and Return. The new command never ran. A [grid test](../native-ui/tests/grid.py) suspended the daemon and pressed Return while an input request was still pending. The key never reached the PTY. These results give no assurance that a client can safely click permission prompts on a user's behalf in an arbitrary TUI.
- The grid positions each run by PTY column. It shapes non-ASCII text and combining characters separately and clips them to their allotted columns. The pixel width of a line is an unreliable guide to terminal columns. Mouse hits map to cells in the grid and to text or controls in Reader. While the user reads, the client keeps keyboard and mouse events local and leaves the PTY size independent of document height. When the user returns to the grid, the client resizes the PTY to the actual window. Both views use the same shell.
- Recovery uses explicit states. **Terminal** forwards keystrokes. **Reader** edits only the local draft. **Review** waits for explicit confirmation. **Sending** waits for the daemon's decision. In **Paused**, the user must choose an input target again. Plugin replies can lag, so review requires a projection of the latest revision and no work in flight. The client can still act before the daemon has parsed the latest batch of output.

## What to cache

The [grid probe](../native-ui/README.md) repeatedly submitted 2,000 distinct double-width Chinese characters to GPUI. After we replaced and recolored the 50 characters in the top row, GPUI reused the previous frame's layouts for the other 1,950. Changing the font size reduced reuse to zero. Each `ShapedLine` object occupied 2,984 bytes in this build. On a 100×40 screen with a different color in every cell, keeping a second full set of objects could cost about 11.4 MiB for the objects alone. The client therefore reuses only immutable data for unchanged rows and decoded colors, leaving layout caching to GPUI. The canvas still visits visible rows and submits draw commands. **The renderer does not limit GPU redraws to the rectangles that changed.** Profile command submission and frame time before adding a row cache.

The [variable-height list comparison](../research/layout/native.md) used 200 paragraphs and 64 buttons. When only the first paragraph changed, rebuilding the whole page took 31.56 and 31.33 ms at p50 across two runs. With `List`, the corresponding screen updates took 16.74 and 16.40 ms. Both versions could copy a selection spanning 45 paragraphs while scrolling and copy a specific link after zooming. We kept `List`. Neither version consistently led on scroll latency or PSS. The client still shapes a very long paragraph or draft as a whole, and plugins still read all visible text. Dragging a selection across regions once replaced an existing draft. We made selection ownership follow focus and added a regression test.

## Display costs

| Workload | Measurements | Implications |
|---|---|---|
| [Same Bash session, software rendering under Xvfb](../bench/desktop.md) | Keypress to visible echo at p95 was 13.61 / 24.28 ms for GTK and 40.77 / 42.18 ms for GPUI. Client PSS was about 30–34 and 100–142 MiB respectively. | These figures cover both complete applications. Frequent CPU downclocking rules out a fixed performance ratio between frameworks. |
| [Isolated Wayland compositor, Intel Iris Xe](../research/display/README.md) | The producer emitted 120 sequence numbers per second for 4 seconds. In the same Sway session, giving the window keyboard focus raised the number of distinct values captured from 105 to 177 in the grid and from 105 to 165 in Reader. Reader's p50 / p95 interval between visible changes was 16.90 / 39.49 ms. | The first run mistakenly treated an unfocused window as active. GPUI's inactive frame interval affects the result. A sustained 60 fps remains unproven. |
| Switch to another workspace | Under Sway with xdg-shell v5, Reader's GUI and plugin still used about 5.75% and 4.5% of one core. Under labwc v6, both fell below the clock's sampling resolution. On return, both compositors showed the final number, 480. | Compositors may omit visibility changes. Manage subscriptions and resources for hidden tabs explicitly. Even complete occlusion may leave rendering unthrottled. |
| Keep 4 Bash sessions and vary separate GUI processes from 1 → 4 → 1 | Total GUI PSS was about 89 → 224 → 89 MiB. Each process had about 74 MiB resident in i915, including shared allocations. Some memory stayed resident while hidden. | Avoid keeping a window process alive per session. Test sharing a process, device, and fonts next. Integrated GPU residency and PSS overlap and cannot be added together. |

These measurements cover composited frames and device counters. They exclude keyboard hardware, panel scanout, and contention from other desktop applications. A [Wayland screenshot from before the rename](images/native-wayland.png) shows two independent inline **Copy** buttons. On a physical GPU we also tested copying, replacing the plugin subprocess with F5, and pressing F6 to see the latest number on the same PTY. In the first X11 run GTK kept refreshing after an external unmap. After we switched to the underlying `map-event` and `unmap-event`, both the GUI and the plugin used less than one clock tick in 4 seconds. Remapping showed frame 480. The host still needs to cancel subscriptions explicitly for tabs it knows are hidden.

## Release blockers for Chinese input and focus

**MVP update.** Manual XIM handoff in GPUI now requires an explicit request and confirmation with Esc. The draft keeps focus during candidate selection and the grid suspends keyboard input. See the [current controls](../native-ui/README.md) and [reproduction steps](../research/ime/native.md). The rest of this section describes the first prototype and its workarounds.

[Tests with Fcitx5 and Rime, screenshots, and counterexamples](../research/ime/native.md) identified two separate issues.

1. **Delayed keystrokes.** The input method was still handling Enter in the draft when a mouse click moved focus to the terminal. Resuming the input method let Enter reach the PTY. Under XIM we began pausing after a mouse or asynchronous switch back to the terminal and requiring F6 to take control. GTK's fcitx module could even deliver F6 before the older Enter. Rejecting older keys by their original GDK event timestamps fixed this reproduction. GPUI relies on event order along a single keyboard input path.
2. **Invisible candidates.** Some default Fcitx5 XIM configurations omit preedit information. Typing `nihao` in the draft, pressing F6, then pressing Space could still send `你好` to the terminal. Configurations with inline preedit passed this test. Before switching, select the text in the current field or press Esc to cancel candidate selection. Immediate focus on cold start, reconnecting after focus loss, and input method crashes remain open cases.

The [XIM protocol](https://xorg.freedesktop.org/archive/current/doc/libX11/XIM/xim.html) supports asynchronous forwarding and synchronous operations. [GPUI key events](https://docs.rs/crate/gpui/0.3.0/source/src/interactive.rs) reach the application without the original input context ID. The platform layer should preserve that context and finish the previous composition in order. A fixed timeout or discarding the next Enter cannot ensure a correct handoff. If the framework cannot support this handoff, accessibility, and device recovery, try a system editor control or another native client while keeping the session service and plugin contract.

## Scope of delivery

The Rust service and client build independently. The terminal and document protocols expose no GPUI types. At this stage plugins ran on demand as separate Python processes with the user's permissions. We tested on Linux under X11 and Wayland. Coverage excluded macOS, Windows, remote networks, screen readers, actual device resets, and resume from sleep. Work can continue on the state machine, row data, plugin processes, invalidation rules, and hardware tests. Window management, input method protocols, cross-platform packaging, and resource sharing across viewports all need further work.

## Draft recovery fixes from code review

An independent review found two ways to lose access to a draft in GPUI. Selecting the entire draft, dragging a selection in the document, then quoting it overwrote the old selection. In a separate case, a clean Bash exit left the final screen readable but permanently hid the draft because the session was read-only.

Selecting document text now collapses the old draft selection. Quoting inserts text at the current caret. Both clients show **Copy draft** in the toolbar whenever the editor is hidden and the draft contains text. Copying leaves the projection and pause state alone, sends no keystrokes, and keeps the program in its current state. Only an explicit user action puts text on the system clipboard. Closing the window or crashing the client still loses local text.

The [GPUI editor test](../native-ui/tests/editor.py) leaves the whole draft selected, drags across three paragraphs, quotes them, and checks that the original text and the quote are both present. The [GPUI](../native-ui/tests/flow.py) and [GTK](../tests/test_window.py) window tests exit Bash with Ctrl+D, recover the draft through the system clipboard, and check that the text never reached the terminal. The GPUI test also recovers the same draft after F5 loads a script that throws an exception.

## Disconnections and daemon restarts

[![After the tunnel drops, the installed client keeps the last frame and offers Copy draft and Reconnect in the toolbar](images/native-disconnected.png)](images/native-disconnected.png)

```sh
native-ui/tests/run.sh native-ui/tests/crash.py
# Set up the OpenSSH fixture first. See the remote control guide.
native-ui/tests/run.sh native-ui/tests/remote.py
```

The [isolated window test](../native-ui/tests/crash.py) starts a dedicated daemon for two Bash sessions, writes an unsent draft in Reader, and kills the daemon. Both shells exit and the test process reaps them. The Unix socket file remains. After confirming that the private daemon has exited, the test removes its own socket path, starts a new daemon at the same address, and gives a new Bash session the same ID. The old window's F5 reconnect request is rejected. Neither F6 nor typing reaches the new session, and **Copy draft** still retrieves the original text. An arithmetic expression entered in a newly connected window returns 56.

When only the connection drops, GPUI enters **Disconnected**, keeps the last frame and local draft, and suspends terminal input. Restore the original connection path, then press F5 or click **Reconnect**. Both the service instance and the session must match. Input already sent may have taken effect, so the client never resends it automatically. If the daemon itself crashes, the old PTY is lost. Open a fresh session list.

The [remote control test](remote.md) reconnected the original window to Bash over a temporary SSH tunnel. In another run, we opened the Rust test log in the installed client, clicked the second match in the [search window](images/native-find.png), and checked that the copied text matched the entire log line. We disconnected, re-established the loopback tunnel, clicked **Reconnect**, and evaluated an expression using a variable set before the interruption. The result was 42. The screenshot above shows the disconnected window from that run.
