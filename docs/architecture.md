# GladTerm architecture decisions and roadmap

> The [architecture overview](conclusions.md) summarizes the decisions from each phase and where they apply. This report preserves the measurements and initial assessment from phase one. [Phase two on engines and the frame protocol](vt.md) tested the engine replacement boundary and revised the assumptions about bulk export. [Phase three on the client](client.md) covers native client integration and the remaining input method blockers.

**Decision.** Continue development. A Rust service owns the single terminal state for each session. Keep the raw grid usable on its own. Let plugins rearrange content in an optional free-form view and use interfaces the original application explicitly supports as needed. The next round should address the risks of replacing the engine and GUI. Defer the marketplace, remote control and support for multiple runtimes.

**Feasibility.** Users can read, select and prepare input for an unmodified application in a different interface while keeping the same live PTY. Terminal observation alone cannot give a GUI enough information to reconstruct internal messages, edit in both directions in real time or handle tool approvals accurately for arbitrary TUIs. For Claude, the most promising approach combines official integration interfaces with an optional alternative view and access to the original screen. Screen recognition alone is a poor foundation for a full agent client.

This report uses **Implemented** for behavior available in the main prototype, **Measured** for results observed in the stated environments and **Recommendation** for engineering judgments. Unmeasured conclusions carry no product guarantees. The [project README](../README.md) and individual reports link to the source and give full reproduction commands.

## 1. Boundaries that survive a change of library

```text
Original app ⇄ One kernel PTY ⇄ Session · ordered write queue and read task
                                       │ PTY output          ↑ Protocol replies
                                       ▼                     │
                                  Processor + Term ──────────┘
                                  Active screen, alternate screen, scrollback
                                       │ Full viewport on demand
                            Unix socket in a private local directory
                                       │
          ┌────────────────────────────┴────────────────────┐
          ▼                                                 ▼
Raw grid · keyboard, mouse, IME             Reader · coalesce consecutive snapshots
          │                                                 ⇅
          │                                    Trusted worker · return paragraphs
          │                                                 │
          │                                 Local draft ← explicit transform request
          │                                                 │
          └──→ Session input queue ← review original screen, click once, check version
```

**Implemented.** One process hosts multiple sessions on a single-threaded Tokio reactor. One task per session owns the PTY master. Control requests borrow it briefly through a weak reference, so no raw descriptor remains available for reuse after exit. The terminal and parser stay on the same thread. Each read takes at most 16 KiB, then the task yields. Write readiness is independent of read readiness. Device replies and user input share a FIFO. A short write removes only the bytes written. The service parses control requests into Rust enums.

Closing a client leaves the session running. After the application exits, the final screen remains available until an explicit `close` releases the session. On a requested shutdown the service stops clients first, then closes the PTYs and waits for the tasks to finish.

A separate local process lets the application keep running through GUI crashes, updates and shutdowns. The costs include IPC, multiple copies of display data and a service to manage. If the product ultimately needs only a single window and no detachment, one process could retain the same single owner of terminal state. The prototype has no trait, engine registry or cross-platform service framework for that hypothetical case.

### Invariants and failed shortcuts

| Constraint | What went wrong in experiments |
|---|---|
| All application output goes through one interpreter in order. The display can skip frames. | A cursor position query in [a real Bash session](../research/middleware/README.md) should have returned column 12. Appending six characters after a URL before parsing changed the answer to column 18. Absolute positioning then overwrote the button text. Splitting a read just after `http` also caused a missed match. |
| Parsing and query replies continue with no window open. | In the [multiplexing experiments](../research/mux/README.md), two parsers with identical sample grids produced different screens from the same suffix when one parser had already consumed half a CSI sequence. Replaying the last 8 MiB from a clean sequence boundary could still lose the title. |
| A version describes only the state observed so far. | In the [synchronized update regression test](../tests/test_daemon.py), the application was waiting for a choice while the grid still showed the previous prompt. Even with matching versions, the service must reject enhanced paste until the update ends or times out. Without echo, two writers can both write successfully against the same version. |
| Treat grid columns, graphemes, string indices and pixel coordinates separately. | One grapheme can span several columns. Two width rules placed the same URL at different starting columns. Even with a forced fixed width, [GPUI](../research/gui/README.md) placed the `x` in `A中x` one cell too early. |
| Plugin output changes only client state that can be discarded. | In the [runtime tests](../research/runtime/README.md), a Lua script could catch an instruction hook error, and earlier writes survived a Wasm trap. Stopping the instance can remove its display output. The host cannot retract input already sent to the application. |
| The editor owns its draft. The application decides permissions. | Two real GNU Readline inputs produced the same grid, cursor and paste mode. After submission, one began with `A` and the other with `B`. Both the Claude theme picker and the Codex login screen enabled bracketed paste. [Reproduce the experiments](../research/harness/README.md). |

Stopping a restartable plugin, returning to the original screen and restoring the application's internal state are three separate operations. Only the application itself can offer the last one. A production client should always provide an accessible way to enter raw mode without loading extensions. A plugin failure must never redirect keystrokes from an active editor into the shell automatically.

## 2. Choosing a terminal engine

**Implemented.** The prototype uses `alacritty_terminal` 0.26.0 and `vte` 0.15.0. Rust can own `Term` directly and supply the nonblocking PTY and frame export code. A single build provides a stable baseline. The client still needs its own keyboard mapping, IME, mouse and font handling. Some terminal queries also require host policy.

**Measured.** The [standalone engine comparison](../research/engines/README.md) used the same Rust release executable and fixed inputs, rotating the order of the engines. Throughput figures are medians over nine runs in MiB/s with 4096-byte chunks. A separate experiment measured proportional set size (PSS) for the entire process with 50 instances retaining 761 lines of scrollback each. Neither experiment ran an external application or GUI.

| Engine | ASCII | ANSI and Chinese | Redraws with cursor positioning | OSC 8 | PSS with equal scrollback |
|---|---:|---:|---:|---:|---:|
| Alacritty | 76.4 | 71.3 | 58.9 | 72.2 | 156.8 MiB |
| libghostty-vt 1.0.1 | 637.3 | 125.7 | 92.8 | 35.4 | 44.1 MiB |
| zeughaus-wezterm-term 0.1.0 | 20.0 | 18.9 | 5.8 | 23.9 | 25.3 MiB |

All three engines reconstructed the title and code on Claude's actual first screen. Of 45 upstream recordings, 36 produced identical final text and cursor positions across the engines. Differences involved resets, saving the cursor, erasure and insertion. The corpus favors Alacritty and the host skipped some window requests, so these results cannot establish a compatibility rate.

In two recordings, this WezTerm fork produced different results when fed one byte at a time and when fed the entire recording at once. One path for reading rows from the ring buffer triggered a panic. These findings apply only to the fork tested. In a separate reflow test, Alacritty failed to restore the cursor after resizing from 120 to 60 columns and back to 120. Ghostty tracked positions across reflow, but overwriting the original text at a tracked position did not automatically invalidate the anchor.

**Recommendation.** Make **libghostty-vt 1.1 or later with the relevant fixes** the leading candidate for production and keep Alacritty as the working baseline. Ghostty offers paged scrollback, compression, position tracking across reflow and export of complex state, all useful with many concurrent sessions. It also performed well on representative redraws. The Rust bindings in these tests pin 1.0.1, so the numbers apply only to that version.

The [stability policy](https://libghostty.org/vt/stability.html) and [release notes](https://libghostty.org/vt/release-notes.html) make different commitments about the C ABI, snapshots and fixes. Evaluate a thin wrapper over the official C ABI that retrieves visible rows in batches, crossing the boundary once per batch. Per-cell calls would add a round trip for every cell. If packaging, visible row extraction, replies to the application or input on target platforms fall short, keep the Rust engine and contribute scrollback improvements upstream.

**Reasons to wait.** The parsing benchmark excludes export, host processing and final rendering. Ghostty fell behind on link-heavy workloads. In the 1600-line test, its page budget left only 795 lines of scrollback, which would inflate its apparent advantage in a direct comparison of memory under full load. Full compression reduced resident memory. The cost of the first scroll into cold history and the fidelity of compressed attributes remain untested.

The WezTerm fork used less memory, but 50 objects added 50 threads in the experiment. Its asynchronous write queue and dependency footprint also make resource limits harder to control. A custom VT implementation would turn many known edge cases into long-term maintenance obligations. Forking an entire repository would bring along platform windowing code, configuration, updates and licensing obligations. For now, the simplest way to control costs is to reuse an engine library and maintain our own session and UI code.

## 3. Rendering and input contracts

### The grid and free-form layout

**Implemented.** Each grid run carries a starting column, display text, foreground and background colors, style and column span. Wide characters and characters with combining marks get separate runs. Each new run starts at its assigned grid column. Buttons appear only in Reader. Lens joins visible text across soft wraps and returns paragraphs with ranges the user can copy. GTK's [TextChildAnchor](https://docs.gtk.org/gtk3/method.TextView.add_child_at_anchor.html) participates in line breaking and hit testing. Reading the selected text leaves button labels out of the result. Reader never sends mouse coordinates from reflowed text back to the PTY. The grid takes priority when the application switches to the alternate screen or captures the mouse.

**Measured.** In the [layout study](../research/layout/README.md), inserting a 64 px object shifted the following text and caused a line break. Inserting 1500 real buttons paragraph by paragraph took about 44.94 seconds of CPU time. Building the buffer offscreen first and attaching buttons to just 30 items took about 135 ms, still too slow to rebuild every frame. The main window now builds the buffer first and updates only changed paragraphs without anchors. After 1000 URL replacements, clearing the view brought the live button count down to zero. Other memory leaks remain possible.

**Next steps.** Keep two coordinate systems. In grid mode, changes to colors, glyphs, markers, menus and hit testing must respect the original column spans. Free-form layout can reorder, collapse and replace content. To map an arbitrary document selection back to its source, store the source row identity, column range, version and current content for each block. One block may have several disjoint sources. Decorations and generated headings may have none.

A quotation keeps an immutable copy of the text selected at the time. Revalidate the source before jumping to it, replacing it or performing a contextual action. Soft wrapping, resizing, switching between primary and alternate screens, scrollback eviction and partial overwrites can all invalidate a mapping. Neither a screen row number nor a text hash provides a permanent identity.

The prototype supports copying and quoting displayed text. Plugins have no write access to the grid or reverse mapping to source text. A link at the end of the viewport may be only partially visible, and the export omits the underlying URI of an OSC 8 link. The same document model could accommodate semantic messages, Markdown, formulas, charts and tool cards. Wait for a second real caller to establish what actions and source information they need. Gestures may invoke only registered, permitted actions. Start with document blocks and bounded drawing commands. Keep native widget objects and the ability to execute arbitrary web content out of external scripts.

### Input and real CLI harnesses

**Implemented.** Grid handles the keyboard, mouse, IME and raw paste. The client owns the Reader draft. A plugin receives it only when the user clicks **Transform**, and the result remains a draft. Review shuts down the plugin and shows the grid alongside the full scrollable draft, with focus on the cancel button. A second explicit click sends a single line of text according to the protocol without appending Enter. A viewport change cancels review. The service checks the version and synchronization state again before accepting the input.

Once bytes reach the PTY, the client cannot retract them. An application can treat even a single character as confirmation. This path is unsuitable for login, authorization or automation.

**Measured.** In the [IME experiments](../research/ime/README.md), Fcitx5 Rime committed text on focus loss. Before the fix, unconfirmed pinyin reached the PTY. Grid now revokes permission to send before resetting the input method on focus loss. It also rejects paste during composition. `Gtk.TextView` may still append pinyin to the local draft when it loses focus. In the two-step review experiment, pressing Enter to cancel sent no bytes. The application received the bracketed text only after an explicit click on **Paste once**. The experiments did not establish which input context owns delayed callbacks on every platform.

**Claude results.** Unmodified Claude Code 2.1.346 ran with an isolated `HOME`. The raw byte stream used many CSI horizontal absolute positioning sequences between words. The grid reconstructed the title. The theme picker and its built-in JavaScript diff appeared in a read-only document. Arrow keys moved only the highlighted choice. The official settings hooks reported `Setup` and `SessionStart` with `--init-only`. A separate read-only TypeScript mod passed official validation and strict type checking. Its startup hook read an empty value while the prompt was unbound. The experiment involved no login, access to user credentials, inference or real tool permission handling. In-session editing remains unverified.

**Recommendation.** First test [official Claude Mods](https://code.claude.com/docs/en/plugins/mods/overview), explicitly enabled by the user, as a minimal trusted bridge. Start with read-only access and then try explicit insertion. Treat the original input field as authoritative. Distinguish an unbound prompt, a refusal, no response, an empty draft and a completed write. The official [MessageDisplay](https://code.claude.com/docs/en/hooks#messagedisplay) and tool hooks could supply more semantic information. Measure how long they block. Keep the ordinary terminal available when the user leaves mods disabled or an organization disallows them.

Codex app-server completed a local handshake and `thread/list` with an empty `HOME`, establishing only that the structured interface was available. T3 Code's SDK and app-server integrations suit a different type of session. They cannot take over the internal state of an arbitrary application already running in a PTY. See the [original CLI and interface source study](../research/harness/README.md).

The generic layer can support local editing, selecting text to quote, searching local draft history, templates and transformations. Application history recall, image attachments, model selection, slash commands, expanding tool details and exact synchronization with the original input field depend on the specific application. Terminal output can imitate any visible prompt, so it cannot establish identity or authorization. Users run the CLI themselves. Distribution plans that involve bundling, hosting or subscriptions require a separate check of the [official terms](https://code.claude.com/docs/en/legal-and-compliance). The prototype neither extracted authentication material nor impersonated another client.

### Chat inside an existing Linux shell

[Inline launch](agents.md#bash-and-zsh-shortcuts) leaves the shell as the session leader. A foreground launcher registers a temporary event source on the shell's daemon socket. The daemon checks the session instance, the peer's session ID and its foreground process group. Only one event source can belong to a terminal at a time. No agent process, event directory or polling task is created for an unused shortcut.

The daemon watches a Linux process descriptor across `exec`. For Claude Code it follows the original process. For Codex and ACP it follows the supervising helper. A full or delta frame describes the active event source so a window can reattach in the middle of a conversation. Each launch has its own private event directory. On exit, the daemon removes it and wakes observers. The terminal and scrollback survive. A suspended job still owns its event source until it exits. Resume it with `fg` before starting another managed agent in that pane.

The desktop drops the old event subscription and pending actions when the source changes. Native sends still require the expected foreground target, screen and journal revision. ACP sends use the helper's private connection, with diagnostics on the shell PTY. Exiting that helper restores the terminal input settings. Losing the connection during submission never triggers an automatic resend.

## 4. A minimal extension interface

**Implemented.** The [Worker interface](worker.md) has two events. One returns a complete, disposable description of the display. The other performs a draft transformation on explicit request. For display updates, the client keeps at most one request in flight and the latest pending screen. The resulting view can briefly lag behind. Copy acts on the text the user sees. Actions involving the PTY require a check against the current screen. Closing the worker destroys the instance and its event sources.

With plugins disabled, the client starts no Worker, builds no logical lines and runs no matching rules. It still loads GTK and the Reader code. The grid and IPC also have fixed costs.

**Measured.** For a 15,360 B prefix scan, the [runtime comparison](../research/runtime/README.md) found a large difference between 128 calls, one per line, and a single call per frame. Times are medians for a full pass in µs.

| Mechanism | Per line | Per frame | Assessment |
|---|---:|---:|---|
| Native Rust | 4.54 | 1.30 | Suits fixed actions, precompiled rules and shared indexes. |
| Lua 5.4 | 100.30 | 5.58 | Promising for trusted configuration. A hook whose errors `pcall` can catch provides no isolation. |
| Wasmi | 188.05 | 162.56 | Resource limits can be measured. Compare the bytecode algorithm with its native counterpart. |
| Rust subprocess, binary protocol | 1518 | 21.52 | Process boundaries can be inexpensive when calls cover enough work. |
| Node subprocess, binary protocol | 1873 | 23.29 | Viable for a long-lived process. Account for cold starts and memory separately. |
| Node subprocess, JSON | 2387 | 210.45 | Limit message size and frequency first. |
| Current GLib + Python Worker | 24611 | 669.36 | Useful for quickly testing process isolation. Avoid calls per line or character. |

The implementations use different scanning primitives, so the results compare specific code paths and cannot rank languages. For the actual Lens with 40 lines and 5 URLs, the median process round trip including transformation was about 1.36–1.51 ms before rendering. Combined PSS for 8 idle Python processes was about 52 MiB. With 64 Lua subscriptions and only 1 match, a shared prefix filter reduced time from 213.27 µs to 5.45 µs. When all matched, it increased time from 228.24 µs to 324.98 µs. Use this filter only for stateless rules that explicitly declare their conditions.

**Recommendation.** Publish a language-independent data protocol and specify when processing runs. Apply the same UI constraints to built-in Lens and external scripts. Start with workers launched on demand for trusted developers and a small set of declarative matching rules. Avoid embedding separate JS, Lua and Wasm environments in every session.

If distribution of untrusted modules becomes necessary, evaluate Wasm with no default imports for files, networking, clocks, processes or terminal writes. Limit memory and computation and keep the host isolated from the service. If measurements show that writing configuration accounts for most development effort, consider adding trusted Lua to an existing process. Keep plugin languages, Rust dynamic linking ABIs and GPUI versions out of the long-term contract.

### Which hooks to expose

These are proposed boundaries. Implementation so far covers only the current API and isolated experiments.

| When | Allow | Defer or reject |
|---|---|---|
| Before launch and after exit | User-specified session settings and controlled process events | Letting output select a local executable path or trigger loading scripts from a repository |
| After IME processing and before encoding | Trusted synchronous local shortcuts, paste checks and explicit draft transformations | Waiting for a remote plugin on every key or forwarding the Enter that selected an IME candidate |
| On raw byte arrival and during parsing | Explicitly authorized diagnostic sampling and parser extensions registered for specific protocols | Inserting asynchronous callbacks into the parser or promising lossless reversal of arbitrary byte filtering |
| After a state update | Read-only snapshots of dirty row ranges, semantic adapters and decorations with source information | Inferring user intent or actual authorization from screen text |
| During layout and interaction | Submitting blocks, styles and controls that support hit testing. The host performs named actions such as copy and quote. | Direct access to rendering objects, arbitrary system calls or using coordinates from reflowed content as grid coordinates |
| After an action and between plugins | Permission-based subscriptions to typed live events, with a clear distinction between current state and past events | Triggering automation from old history, the first frame after reconnecting or repeated appearances of the same screen |

If an application genuinely needs byte rewriting, use an explicit filter mode that changes session semantics and starts when the application launches. Transparent recovery cannot be guaranteed in that mode. For live automation events that require processing every occurrence, stop the subscription under backpressure and tell the user. Display snapshots can be coalesced and need a separate drop policy.

The prototype does not yet compose multiple plugins. Resolve the first real conflict with one input owner, one document layout owner and multiple decorators that can coexist. Defer building a cross-process middleware dependency graph.

### Reliability and security

Local scripts are trusted code. To contain accidental failures, the prototype isolates standard streams, limits messages to 1 MiB and subprocess virtual address space to 256 MiB, and uses timeouts of 1 s for cold starts and 350 ms for warm calls. On failure it kills the process group and reaps processes asynchronously. A blocked main thread can delay timers.

Scripts still have access to the environment, files accessible to the same UID, the network and sockets. Descendants that leave the process group may survive. A plugin's view can also deceive the user. The host or the original application must draw trusted permission prompts. The ordinary terminal disables OSC 52 to prevent applications from reading or writing the system clipboard directly. The screen may still contain secrets. Raw byte recording is off by default. Before release, isolate extension working directories and inherited environments. Test permission revocation, process trees, logs, IPC and resource exhaustion.

## 5. The cost of running many sessions

**Idle memory.** [Alacritty storage](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/grid/storage.rs) grows by at least 1,000 rows. The daemon compares session revisions one minute apart and yields between quiet grids. For up to one viewport of history it moves complete rows and both cursors into a grid with 32 spare rows. This preserves the scroll position and lets a short burst resume without allocating a large batch. The live terminal and parser stay in place. Full histories can release all spare rows with [Grid::truncate](https://docs.rs/alacritty_terminal/0.26.0/alacritty_terminal/grid/struct.Grid.html#method.truncate). See [measurements and resume cost](../bench/daemon.md#quiet-scrollback) for the limits of this policy.

**Test environment.** The shared development machine ran Ubuntu 26.04.1 on an i7-12700H with roughly 64 GB of RAM. Builds ran concurrently and CPU frequency varied considerably, sometimes dropping to about 400 MHz. PSS apportions shared pages across processes. Kernel buffers, swapped pages and graphics memory require separate accounting. The conditions rule out precise speed rankings across groups. Each row describes an independent experiment. Adding the results would misrepresent a fully loaded machine.

| Workload | Observation | Implication |
|---|---|---|
| [50 idle Bash sessions at 100×40](../bench/daemon.md) | Daemon PSS was 12,345 KiB. Applications used another 33,000 KiB. No measurable increase in daemon CPU time over three seconds. | Keeping idle PTYs open is cheap. Models, indexing and active UIs have separate costs. |
| [50 sessions at 100×30 logging from row 5](../research/mux/README.md) | At 25 lines per session, PSS was 9.08 MiB. At 26 lines it reached 125.62 MiB. | The first scroll allocates at least 1,000 lines. Lowering the scrollback limit while keeping it above zero leaves that allocation intact. |
| [Separate experiment allocating 32 lines at a time](../research/mux/history.sh) | At first scroll, 126.30 → 13.28 MiB. With full scrollback, 126.31 → 129.56 MiB. Clearing scrollback repeatedly increased CPU usage. | Drop this patch. Separate growth and reclamation policies and evaluate compression of cold scrollback. |
| [50 Bash sessions producing about 25 MiB of output in total](../research/mux/README.md) | Service PSS was 32.32 MiB for tmux, 82.44 MiB for WezTerm and 125.78 MiB for GladTerm. | Scrollback storage is a clear weakness. Measure complete multiplexers and standalone engines separately. |
| [10 rounds of 50 sessions each](../bench/daemon.md) | Closing the sessions emptied the list and brought the file descriptor count from 111 back to 11. In round 10, PSS was 54,118 KiB with glibc and 21,921 KiB with jemalloc. | Descriptor cleanup and memory retained by the allocator are separate issues. A short test cannot rule out long-term leaks. |
| [Visible snapshot of 39×96 cells](../bench/daemon.md) | ASCII took 5,253 B, Chinese took 65,585 B and changing color at every cell took 123,424 B. | JSON is easy to inspect. Splitting each wide character into its own run adds overhead. |
| [Real keystroke to pixel](../bench/gui.md) | With 1 shell, 50 shells and 40 shells plus 10 background redraws, p95 was 18.28, 18.65 and 18.10 ms respectively. | Frame pacing was evident. This sample showed no clear additional stalls. |
| [120 Hz output for 4 seconds](../bench/gui.md) | Grid samples captured 238/480 frame numbers and Reader captured 127/480. The p95 age of visible frames at first observation was 33.79 and 132.68 ms respectively. | Rebuilding a whole rich document for every TUI redraw is impractical. Missed frame samples do not imply missed PTY bytes during parsing. |

**Estimate.** At the measured worst case of 123,424 B per frame, 10 visible viewports and 60 snapshots per second would require about 70.6 MiB/s of encoding before accounting for object allocation and decoding. This calculation illustrates a risk. Actual throughput remains unmeasured.

Start by sending only changed rows as continuous text and spans, deduplicating styles. Track progress separately for each subscriber. If a reader falls behind, send the full current viewport so the reader cannot block the PTY. Before considering shared memory, use the existing corpus to verify that reconstructing from deltas matches full frames.

**Scheduling.** The service exports no frames without clients. Once the window is unmapped, the client stops issuing new `poll` requests. A pending request can still finish. Some window managers keep obscured windows mapped. A production GUI should share window, renderer and font resources across sessions. Hidden sessions should continue parsing and replying while layout and display-only plugins pause.

With 49 PTYs saturated and one sending device status report (DSR) requests, the p95 round-trip latency for `gladtermd` was 18.411 ms and the maximum was 105.793 ms. If input tail latency exceeds the budget under the same load, assign sessions to a small fixed set of threads. Avoid running 50 GUI instances for 50 PTYs or transferring each byte across threads.

**Reuse.** Supporting tmux makes sense for existing remote sessions. Useful precedents include WezTerm's transmission of dirty rows and tmux's mechanism for pausing slow readers. The size leases, byte replay and service upgrades in tty7 each address distinct problems. For Rex, only the public protocol and documentation were available for review. See the [multiplexer source study](../research/mux/README.md).

Keep a single controller for terminal size and a single input writer. Start with read-only attachment. A private socket restricted to the same user cannot enforce these permissions on its own. Each window should have its own scroll offset, selection and input method state. The experiment still shares the offset. A remote version needs authentication, authorization, version negotiation, resource budgets and credential isolation. After a disconnect, never automatically resend input whose delivery is uncertain.

## 6. Choosing a GUI

**Implemented.** The main client uses the system's GTK 3, Pango, Cairo and PyGObject. Native text widgets, input method integration and repeatable offscreen window tests made it possible to validate the entire terminal path independently. The client embeds no browser. The Python drawing loop and JSON bridge already have measurable costs, so the high-performance cross-platform design should leave room for other implementations.

**Candidate.** A custom grid in Rust and GPUI alongside a native document view virtualized by block still merits investigation. A standalone window experiment demonstrated real buttons, displacement of the surrounding text and XIM commits. It also exposed a failure where taking focus before the handshake completed left only ASCII input working. The [experiments, run instructions and source review](../research/gui/README.md) distinguish the synthetic UI from the main prototype.

Avoid transplanting Zed's terminal view or extension host directly. Both depend on the editor and workspace, and the relevant crates carry GPL terms. GPUI itself has a different license from those modules. Kit, Component and Shell may also depend on a different version.

**Trade-offs.** For the fixed grid, batch glyph runs and background rectangles, draw the cursor and update only damaged regions. Creating a UI node per character offers no benefit to users. Mount only the document blocks in the viewport and a few prefetched blocks. Prioritize native selection, copying, accessible names and IME support.

If GPUI falls short on real hardware for input methods, accessibility, low-end graphics or driver recovery, test a custom grid in iced or native system components next. Only a genuine need for CSS document compatibility would justify a separate trial of Blitz or a restricted WebView. Keep the terminal itself outside the browser. The experiments did not compare Electron with native frameworks at feature parity for memory use.

**Standalone release builds.** At 24 rows by 80 columns, both GTK and GPUI copied the entire URL. After a click, the text to the right shifted by 130 pixels in GTK and 126 in GPUI. Under Xvfb with llvmpipe software rendering and four logical CPUs, the GTK window with inline buttons had a p50 callback interval of 16.61 ms and ended at about 28 MiB PSS. The GPUI equivalent measured 48.00 ms and about 129 MiB. In GPUI the custom grid took about 48.00 ms between callbacks, while 1920 individual cell `div` elements took about 95.99 ms.

The two frameworks invoke callbacks at different points and reuse UI elements differently. With no hardware acceleration, low resource use in GPUI is far from certain. These figures cannot predict performance rankings on a physical GPU. See the [GUI benchmarks](../bench/gui.md) for measurements of the main GTK and Python window.

## 7. What to keep developing

| Code | Current role and value | Scope of the next change, when needed |
|---|---|---|
| [session.rs](../src/session.rs) | **Keep.** Linux PTYs, controlling terminals, lifecycle, asynchronous flow control, device replies and synchronization timeouts. | One task retains exclusive ownership of the PTY. On macOS, validate `ioctl`, exit, process groups and input first. On Windows, implement ConPTY pipes, asynchronous shutdown and input encoding separately. Wait for a second implementation before abstracting the platform. |
| [screen.rs](../src/screen.rs) | **Keep frame semantics and tests.** This module concentrates engine-specific code, exports the grid by column and excludes hidden text from the screen. | Switching engines also requires moving the `Scroll` and query handling out of `session.rs`. Preserve the meanings of size, cursor, column spans and wrapping. Replace color and full-frame encoding incrementally. |
| [main.rs](../src/main.rs) and [wire.py](../ui/wire.py) | **Keep the local control path.** Separate commands from screen reads so slow readers leave the PTY loop free. | The line-oriented JSON protocol is for local experiments only. Start by replacing full-screen polling, reusing rows on the client and adding read-only observers with independent viewports. There is no network service. |
| [Grid](../ui/grid.py), [Reader](../ui/document.py) and [Window](../ui/app.py) | **Keep using these on Linux and as a behavioral baseline elsewhere.** Real selections, anchors, IME composition, focus loss, cancellation and fallback paths are testable. | Prioritize partial redraws and virtualization while keeping raw mode available. A Rust migration should preserve acceptance behavior without reproducing every GTK widget and signal. |
| [Worker](../ui/worker.py) and [Lens](../plugins/lens.py) | **Prototype for trusted developers.** Reuse the process boundary, single in-flight snapshot, explicit draft transformations and disposable proposals. | The interface lacks an independent third-party sandbox, plugin composition and an installation marketplace. The first-run picker matching rules are examples only and cannot establish identity. |
| [tests](../tests) and [bench](../bench) | **High priority to retain.** Anchor changes to the same programs, files and visible results. | When replacing the client, update widget locators and keep the real PTYs, original applications and pixel and byte comparisons. |
| [research](../research) | **Independent experiments.** Candidate engines, runtimes, GUIs and temporary patches all build separately. | Keep these out of default dependencies and releases. Use the conclusions, regression samples and testing methods to guide the final implementation. |

### Local protocol quick reference

In the [sample client](../ui/wire.py), `Connection(path).call("poll", id=1, after=0, wait=0)` returns a full viewport. Each connection handles one request and response at a time in order, using newline-delimited UTF-8 JSON. A request can be at most 1 MiB including the newline. Failures return `error`. For ordinary input, `ok` means the service queued the input. The application may still be waiting to read it.

The `spawn` command requires an `argv` array, `cols` and `rows`. It returns `id` and `pid`. The other commands are `list`, `close`, `resize`, `scroll` and `input`. For `scroll`, a positive `delta` moves into scrollback. For `input`, `data` is a byte array and `expected` is an optional screen sequence number. Use two connections for concurrent input and long polling from one client. The service disconnects if a write to the connection takes more than five seconds.

For `poll`, set `after` to the previous `seq` and specify `wait` in milliseconds, capped at 1000. An unchanged screen returns only `seq`. Each run is an array containing, in order, the starting column, text, foreground and background colors in `#rrggbb` format, style bits and the number of columns occupied. Style bits are 1 for bold, 2 for italic, 4 for underline and 8 for strikethrough. The `cursor` field holds a zero-based column and row or `null`. The `wraps` field lists the zero-based indices of rows that continue onto the next line. The `modes` field exports only the subset the current client handles.

The final screen remains readable after exit. The sequence number changes with output batches, scrolling, resizing, exit and accepted nonempty user input. It cannot identify application events. [Phase two](vt.md) describes the optional row delta protocol.

### Open issues

1. **Protocol coverage.** Normal interaction has been verified with only a limited set of TUIs. Querying the background immediately after setting a custom color with OSC 11 still returns the default. Dynamic color queries need to reflect the state at parse time. Support remains incomplete for the Kitty keyboard protocol, images, link semantics, cursor shape, bidirectional text, color emoji and the full set of terminal modes. In the grid benchmark, drawing 2000 distinct Chinese characters took about 269 ms of main-thread CPU time on the first frame and about 13 ms on subsequent frames. Caching helps only after warm-up. Regression tests must cover fonts, DPI and input methods.
2. **Resources.** Limits are 1000 lines of scrollback, 256 KiB for the input and reply queue and 128 entries in the client command queue. Consumption or teardown releases resources. There are no quotas on total sessions or connections. An OSC sequence keeps at most about 80 KiB, and the rest is dropped up to its terminator. Many combining characters in a single cell, objects retained by plugins and high-water marks in the allocator can all push memory use above estimates based on line counts. A full queue returns an error. Overflow of protocol replies ends the session. Hard memory isolation for untrusted input and stability over several days remain unverified.
3. **Process cleanup.** Tests found that the first version passed an extra PTY slave descriptor to the application and failed to reap the initial process promptly when descendants kept the PTY open. The prototype now uses owned descriptors with `CLOEXEC` and waits concurrently for the initial process and final output. After the initial process exits, it allows 300 ms for remaining output before closing the master. Late output may be cut off. Explicit closure cannot guarantee that detached descendants terminate. A service failure can still affect all sessions in that process.
4. **Interaction consistency.** The same parsed screen can correspond to different internal application states. Races remain possible after a paste enters the queue. Live views may lag, text changes may clear selections and the reading position may reset. If the application cannot be identified, only generic paragraphs or the grid remain available. Drafts have no history recovery, and the original application does not mirror each character typed in the GUI. There is no automatic confirmation path.
5. **Trust and licensing.** For the Linux target, the main package's lockfile resolved to 44 packages including the main package. All 43 dependencies offered an MIT or Apache option. `unicode-ident` also requires Unicode-3.0. The main package passed the RustSec advisory check, which excluded system libraries and separate experiments. Review GTK/PyGObject, fonts, MPL files in GPUI's transitive dependencies and components linked through Zig for the intended distribution method. No GPL application modules were copied into the core. The repository license remains the user's decision. See the [engine licenses](../research/engines/README.md), [client dependencies](../research/gui/README.md) and [plugin host dependencies](../research/runtime/README.md). This engineering review leaves a separate release review outstanding.

## 8. Three decisions for the next phase

The following are proposed exit criteria. This round makes no claim to have met them.

1. **Settle the VT and snapshot boundary.** Replace the engine implementation within the existing Session, pin a patched revision of libghostty-vt and alternate runs with the existing backend on the same real sessions. For each of the 45 recordings, trace any differences to effects visible to the application. Measure bulk row extraction, the first scroll into long history, link-heavy workloads and malformed input. Switch the default engine only if interaction and protocol regression tests pass, memory use across 50 sessions still shows a substantial advantage with the same retained content, and packaging remains maintainable.
2. **Choose the client.** Feed the same frames to a minimal custom GPUI grid and use the existing GTK client as the baseline. Fix power settings and display refresh rates on target machines running Linux with Wayland and X11, macOS and Windows. Measure idle wakeups, CPU and GPU memory use, and input-to-pixel latency at p95 and p99. Test hidden window behavior, Chinese candidate selection and focus loss. Run separate acceptance tests for sustained full load, device recovery, window scaling and screen readers. Resolve the software rendering and XIM failures before committing to a framework.
3. **Define a maintainable application integration contract.** In an environment with normal user authorization and official mod support, first verify the source of actual assistant text, draft insertion, refusal and behavior across version changes. Then validate the common parts with a second application. Permission interactions must stay visible in the original application. If a path requires guessing whether a user confirmed, reading credentials or recreating a private harness, drop that interaction and keep the read-only enhancements.

Resolve these three questions before deciding whether to add more rendering primitives, remote control or third-party runtimes. Let verified application needs guide extension points. The most valuable reusable pieces are independent session ownership, a replaceable viewport representation, regression tests with real applications and a way back to the raw terminal.
