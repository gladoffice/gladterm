# Switching from a Chinese draft back to the terminal

**Findings.** On the test machine, GPUI handled the full workflow from English and Chinese input through candidate selection, local edits, review, and a single paste. Passing focus straight to the terminal could send input to the wrong place. We reproduced the problem in GTK 3 too.

Two cases matter. An earlier keystroke can still be in the input method editor (IME) and return late. Or the IME can hold pinyin for an unselected candidate without ever showing it to the control. Ordering the handoff helps with delayed keys. Hidden composition requires cooperation from the IME.

![The terminal echoes `xy你好`. Below it, the local draft contains `ab你好` followed by underlined pinyin, with a candidate window open.](native-inline.png)

Both screenshots show the interface before the rename. The first uses Fcitx5 XIM with `UseOnTheSpot=True`. The IME reports the text being composed, and GPUI underlines it. The text enters the draft only when the user presses Space to choose a candidate. The URL and **Copy** button above come from the running Lens plugin.

![With default XIM settings, the candidate window opens below the draft caret. Only the IME popup shows the pinyin.](native-rime.png)

The second screenshot uses the default XIM configuration. At first, the candidate window stayed near the grid cursor even after the draft gained focus. Calling [invalidate_character_coordinates](https://docs.rs/crate/gpui/0.3.0/source/src/window.rs#7688) after drawing the draft updated the IME coordinates. The candidate window moved from approximately (74, 131) within the window to (88, 775), just below the draft caret.

The screenshots come from different builds. The second includes the positioning fix and a hint about canceling candidates. We verified the fix with a separate binary linked from the current source and release dependencies. Correct placement still leaves the pinyin inside the IME, invisible to the application.

## How the MVP hands off input

**Plugin forms.** Build the [link formatting example](../../docs/worker.md#add-a-form-to-a-card-action) with `./native-ui/build.sh --example rust_lens`. Run `research/ime/native.sh form` or `research/ime/native.sh --on-the-spot form`. In both configurations, selecting `中文` in Rime filled only the **Link text** field. Clicking **Add to draft** appended `[中文](<https://example.org/>)` on a new line below `ab你好`. The original PTY still contained only `xy你好`. This test covers submitting after choosing a candidate. Submitting while the IME still holds a hidden candidate remains untested.

**Keyboard shortcuts.** On X11 with `XMODIFIERS=@im=fcitx`, the client queries the Fcitx5 controller’s `State` method asynchronously when a keyboard shortcut requests a view or tab change, such as F6. It never starts the service for a query or checks the IME during ordinary typing. On the private desktop, the controller returned 0 when it could not confirm focus, 1 for `keyboard-us`, and 2 for Rime with or without a pending candidate.

State 1 permits an immediate switch. State 2 permits it only in the tested inline case below. The client waits up to 150 ms. Any other input, loss of focus, or state change cancels the automatic handoff. If the controller is unavailable, the user confirms the switch manually. This relies on Fcitx5 identifying the focused context. Multiple seats and concurrent input method changes remain untested.

**Inline preedit.** Run `research/ime/native.sh --on-the-spot inline-switch`. In a separate X11 window, the test commits `你好` to a real PTY, presses F6 to open the draft, commits `中文`, then types `nihao` again. While the candidate is pending, Ctrl+Shift+T must leave the current tab open without creating a new one. After committing the candidate, the test opens a tab and returns with Ctrl+PageUp. Copying the draft yields `中文你好`. F6 returns to the terminal, where the test enters `中文`. The entire sequence works without Esc. The PTY receives only the initial `xy` and the two direct commits. The separate `--on-the-spot pending` case presses F6 a second time after composition blocked the first attempt.

The shortcut check requires all four conditions.

- The window has previously received nonempty preedit text.
- The current Fcitx5 engine is `rime`.
- The controller reports `UseOnTheSpot` as `True` for XIM.
- No visible text is awaiting commit.

Configuration changes may require an IME restart. The application leaves user settings untouched. This check depends on the tested Rime version reporting preedit to the control. It cannot cover replacing the service at runtime, schemas with different candidate behavior, or concurrent engine changes. Hidden candidates and mouse focus changes with an active IME still require manual confirmation. A click can switch directly when Fcitx5 reports the English keyboard layout.

**Session list.** In `research/ime/native.sh sessions`, the test presses Ctrl+Shift+O while Rime has a candidate pending. Space still commits it to the original draft. Esc completes the handoff. After returning, the test attempts to detach. Neither pressing Ctrl+Shift+W again nor pressing Enter confirms discarding the draft. After cancellation, copying yields `ab你好你好`. The real PTY receives no further input.

**Manual handoff.** A mouse click can overtake a key the IME has yet to return. Other XIM services, input methods whose preedit state is unknown, and mouse switches with an active IME follow the same manual procedure. The draft keeps focus so a selected candidate still goes into the draft. A request to enter Reader from the terminal pauses PTY input. Only an unmodified Esc returned by the IME completes the switch. F6 cancels it. Losing focus or changing state clears the request.

Pasting into the grid requires a confirmation click. Input pauses after a plugin failure or paste. Global IME settings stay unchanged. Windows without an external XIM still switch directly.

**Test results.** With the default settings, we entered `ab你好`, started composing `nihao`, then pressed F6 followed by Space. The terminal received no new bytes. Copying the draft yielded `ab你好你好`. Queuing F6 and Space while the IME process was suspended gave the same result. Canceling the candidate with Esc left only `ab你好`.

Clicking the toolbar initially took focus away from the draft. Once we stopped buttons from taking focus by default, the mouse test also preserved the chosen text. Losing and regaining focus canceled the previous switch request. Typing `x` then yielded `ab你好x`. No stray input reached the original PTY during error recovery, when pressing Enter immediately after a paste, or when Enter arrived late.

These results apply to the sequences tested. Other IMEs may pass through the first Esc, and repeated presses can send an extra Esc to the application. The application cannot recover preedit text it never received, particularly when the platform resets composition before handling a click.

Opening a tab uses the same handoff. With default XIM, we started composing `nihao` in the draft and pressed Ctrl+Shift+T followed by Space. Copying yielded `ab你好你好`. Esc opened the new tab. Returning with Ctrl+PageUp and Esc left the draft intact and added no bytes to the original PTY.

The sections below retain the original direct-switch failures and the platform reset comparison. Running `control-queued` on the current build tests the new handoff. Rebuilding the standalone reset probe also keeps the new handoff. Its test checks that the preedit text disappears while the existing draft stays intact.

## Reproducing the tests

From the repository root, build `target/release/gladtermd` and `native-ui/target/release/gladterm-ui`. Install the [original experiment dependencies](README.md), `python3-pil` with XCB support, `xclip`, `x11-utils`, and Mesa’s software Vulkan implementation.

Launch with [native.sh](native.sh). Each scenario creates a private HOME, Xvfb display, D-Bus session, Fcitx5 instance, and fresh Luna Pinyin dictionary. The script sends only Latin letters and control keys through XTest. To use an idle core, prefix the command with a local CPU affinity setting such as `taskset -c 14`. No desktop login is required.

```sh
research/ime/native.sh flow --screenshot /tmp/grid-to-draft.png
research/ime/native.sh --on-the-spot flow --screenshot /tmp/inline.png
research/ime/native.sh --on-the-spot boundaries
research/ime/native.sh --on-the-spot pending
research/ime/native.sh failure
research/ime/native.sh handoff
research/ime/native.sh early-handoff
research/ime/native.sh gtk-handoff
research/ime/native.sh gtk-early-handoff
research/ime/native.sh gtk-xim-early-handoff
research/ime/native.sh gtk-xim-handoff
research/ime/native.sh gtk-sync-early-handoff
```

The current main window also supports these regression tests. After a switch, the script checks the clipboard and the PTY capture file to verify that the chosen text went to the right place and fresh keystrokes reached the original program.

```sh
research/ime/native.sh latin
research/ime/native.sh unavailable
research/ime/native.sh control-queued
research/ime/native.sh mouse
research/ime/native.sh cancel
research/ime/native.sh refocus
research/ime/native.sh tab
research/ime/native.sh boundaries
research/ime/native.sh pending
```

These scenarios look for failures. The script asserts the expected safety or usability behavior and exits with a nonzero status if it reproduces the problem. Scheduling affects intermittent startup races.

```sh
research/ime/native.sh immediate
research/ime/native.sh warm-focus
research/ime/native.sh focus
```

The [driver](native.py) starts a real window and daemon. The foreground program, `tee`, runs in a PTY configured with `stty raw -echo`. It writes input verbatim to a private file and echoes it to the terminal. The script can then check invisible carriage returns, paste delimiters, and the cursor position after echo independently. To read the draft, the driver sends Ctrl+A and Ctrl+C to the window and reads the X11 clipboard. The GTK control calls `ui.app.run` directly, adding only a window event listener and a log of the active input module.

The test environment used Ubuntu 26.04, GPUI 0.3.0, GTK 3, Fcitx 5.1.19, fcitx5-gtk 5.1.6, fcitx5-rime 5.1.13, X11, and llvmpipe.

## Visible and hidden composition in the prototype

| Action | Observed result |
| --- | --- |
| `flow` — type `xy`, switch to Rime, type `nihao`, and press Space | Only `xy` arrived before candidate selection, followed by `e4bda0e5a5bd`. The terminal echoed `raw> xy你好`. The cursor was at column 11, row 2, both zero-based. |
| Press F6 to open Reader, type `ab`, and choose `你好` again | The local draft contained `ab你好`. Typing `nihao` again and pressing Esc added no bytes to the PTY. |
| Click **Review paste**, then **Paste once** | The PTY received only `ESC[200~ab你好ESC[201~`. The exact bytes were `1b5b3230307e6162e4bda0e5a5bd1b5b3230317e`, with no carriage return. |
| `failure` — trigger a plugin error in another view while composing in the draft | The original grid paused. Pressing Space and Enter sent neither the candidate nor a carriage return to the PTY. F6 resumed input and `z` worked. |
| `boundaries` — press Ctrl+Shift+V during composition with default XIM | The control allowed the paste. The clipboard contents and bracketed paste delimiters reached the PTY. |
| `pending` — with default XIM, type `nihao` in the draft, press F6 before selecting a candidate, then press Space | Focus had already returned to the terminal. The PTY received an extra `你好`, reproducing a commit to the wrong target. |
| `--on-the-spot pending` and `--on-the-spot boundaries` | F6 left focus in place. The terminal blocked clipboard input during composition. After selecting the entire draft and starting composition, clicking **Review paste** canceled the unconfirmed pinyin and preserved the original selection. Only `ab你好` was pasted. |
| `immediate` — map and focus the window as soon as the fresh configuration starts | Rime failed to activate in one run. The Ctrl+Space shortcut intended to switch input methods passed through as a normal keystroke and sent NUL to the PTY. |
| `warm-focus` — wait for dictionary generation, then focus immediately | Candidate selection worked in this run. Other routine scenarios wait for the dictionary, move the pointer outside the window, then delay focus. |
| `focus` — move focus to the X root window during composition, then back | No input arrived while the window lacked focus. After selecting Rime again, typing `nihao ` sent raw ASCII to the PTY. |

Fcitx5’s [default XIM configuration](https://github.com/fcitx/fcitx5/blob/5.1.19/src/frontend/xim/xim.h#L27-L30) disables `UseOnTheSpot`. The [XIM service](https://github.com/fcitx/fcitx5/blob/5.1.19/src/frontend/xim/xim.cpp#L138-L142) uses this setting to choose the input styles it advertises to clients. The [selected style determines whether it delivers preedit text](https://github.com/fcitx/fcitx5/blob/5.1.19/src/frontend/xim/xim.cpp#L250-L273). The difference between the two configurations shows why checking the local mark detects only composition that the IME reports. The script’s `--on-the-spot` flag changes only the temporary test configuration. The product must leave user settings alone.

On [X11 mouse down](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#1251), GPUI ends any known preedit before dispatching the button event. When [Draft](../../native-ui/src/editor.rs) cancels preedit, it therefore needs to preserve the selection underneath. Checking the mark only after the click cannot keep pinyin out of the paste review.

The [earlier window experiment](../gui/README.md) recorded a failure when the client requested an input context before the XIM connection was ready. The cold-start and refocus tests on this client did not capture raw XIM messages, so the cause may differ. A [report of Zed failing to recover after an XIM disconnect](https://github.com/zed-industries/zed/issues/60578) concerns another application version and input method. It provides no direct evidence for this client.

## Delayed Return

**Method.** Enter `ab你好` in the Reader draft, activate the English layout, and briefly suspend the Fcitx5 process launched by the private test shell. The script uses a Linux pidfd to target that exact process and resumes it in `finally`. While the IME is suspended, press Return and click **Terminal**. The regular `handoff` case waits for the IME to resume before requesting control. The `early-handoff` case requests control during the pause. Finally, inspect the raw bytes and type `z` to catch both misdirected keys and dropped subsequent input. The English layout removes the visible candidate window from the test. A key can arrive late even when there is no pinyin.

**Before the change.** On the same machine, GPUI XIM, GTK’s fcitx module, and GTK’s xim module all sent the Return meant for a newline in the draft to the PTY after the IME resumed. The file that contained `xy你好` gained a single byte, `0d`. This test executed no shell command. A foreground application waiting for confirmation could act on that byte.

**After the change.** Switching back to the grid manually first pauses input until the user requests control from the keyboard. Both [GPUI](../../native-ui/src/main.rs) and [GTK](../../ui/app.py) apply this policy conditionally. The GTK control recorded the active module with `grid.im.get_context_id()`. In the first GTK run, the grid retained its Rime state and treated `z` as the start of composition. The script now restores the English layout before checking `z`.

| Scenario | Grid visible while IME suspended | Behavior after the IME resumed |
| --- | --- | --- |
| GPUI `handoff` | Yes | No delayed Return reached the PTY. After control resumed, `z` worked. |
| GPUI `early-handoff` | Yes | No delayed Return reached the PTY. After control resumed, `z` worked. |
| GTK `gtk-handoff`, fcitx | Yes | No delayed Return reached the PTY. After control resumed, `z` worked. |
| GTK `gtk-xim-handoff`, xim | No | No delayed Return reached the PTY. After control resumed, `z` worked. |
| GTK `gtk-xim-early-handoff`, xim | No | The same Return reached the draft first. By its second delivery the terminal had paused. F6 then restored control. No delayed Return reached the PTY and `z` worked. |
| GTK `gtk-early-handoff`, fcitx | Yes | Pausing alone let the delayed Return through. Adding a timestamp check blocked it. |
| GTK `gtk-sync-early-handoff`, fcitx | No | No delayed Return reached the PTY. After control resumed, `z` worked. Only this test set `FCITX_ENABLE_SYNC_MODE=1`. The UI could not finish switching while the IME was suspended. |

Initially, `xdotool key F6` produced Alt+F6 on the private Xvfb display’s US keyboard layout. We spotted the difference with `xev`. Both applications also switched modes for that combination. The script now sends physical keycode 72 for unmodified F6.

In an early asynchronous GTK run, the F6 event that reenabled terminal input had timestamp 313411160. A Return with timestamp 313409966 arrived afterward. The 1,194 ms difference shows an earlier key reaching the control later. It describes event order under an injected delay and cannot estimate real input latency. The same failure occurred with unmodified F6.

**Second adjustment.** GTK saves the GDK timestamp of F6 at handoff and discards older events, accounting for wraparound of the 32-bit millisecond counter. It stops comparing after half a counter cycle. In one run, unmodified F6 had timestamp 313626270 and the late Return had timestamp 313624911. The delayed Return stayed out of the PTY and `z` worked after restoring the English layout. This check relies on the service preserving original timestamps. It cannot cover text commits without timestamps, events with rewritten times, or candidates still inside the IME.

### Why keys arrive late

- The [Fcitx5 GTK 3 module](https://github.com/fcitx/fcitx5-gtk/blob/5.1.6/gtk3/fcitximcontext.cpp#L600-L641) copies the original event on its asynchronous path. If the IME leaves the event unconsumed, the callback returns it to GTK through `gdk_event_put`. The event keeps its original timestamp, but focus may have moved. The [synchronous path](https://github.com/fcitx/fcitx5-gtk/blob/5.1.6/gtk3/fcitximcontext.cpp#L297-L307) can block the UI. The experiment did not measure real-world tail latency.
- The *Filtering Events* and *Synchronizing with the IM Server* sections of the [XIM protocol](https://xorg.freedesktop.org/archive/current/doc/libX11/XIM/xim.html) describe asynchronous forwarding, input context IDs, and `XIM_SYNC`. A reply that waits for earlier requests on the same context to finish could help order the handoff. [GPUI 0.3.0 on X11](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#1534) forwards keys to the IME and dispatches mouse events locally. Its [XIM callback](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/xim_handler.rs#63) hides the previous input context ID from application controls. The `SyncReply` branch in [zed-xim 0.3.0](https://docs.rs/crate/zed-xim/0.3.0/source/src/client.rs#214) also gives the caller no notification. Whether ordinary keys return in order depends on the IME, framework, focus, and error handling.
- **Recommendation.** Give the draft and terminal separate input contexts in the platform input layer. On a focus change, end the old composition and wait for the old context to finish pending requests or discard callbacks for the previous target. Keep the original view visible, pause input, and tell the user how to continue. A fixed delay, key name, current focus, or screen sequence number cannot establish which target owns an event. Test reconnection after a service crash, target changes, committed text already in the queue, and candidates hidden from the application separately. These approaches still need validation at the platform layer.

Twice under load on a single downclocked core, Rime failed to activate despite waiting for the dictionary and delaying focus by two seconds. Neither run reached the intended interaction. Routine GPUI tests now wait six seconds before focusing to distinguish cold-start problems from other failures. This delay applies only to tests.

Each result describes one scenario on specific versions. We did not measure failure rates or cover Wayland input protocols, IBus, IMEs for other languages, real user desktops, macOS, or Windows.

## Can a platform reset clear hidden candidates?

**Separate control for phase six.** The [build script](build-reset.sh) copies the locally cached Apache-2.0 version of gpui_platform_linux 0.3.0 into `native-ui/target`. It adds two probes to that copy alone and builds a separate `gladterm-xim-probe` binary. The original package, main binary, user IME settings, and CLI stay untouched. This experiment requires the environment described above, the repository’s Rust toolchain, and a completed native build.

```sh
research/ime/build-reset.sh
research/ime/native.sh control-queued  # Failed in the prototype. Now tests the new handoff.
research/ime/native.sh reset
research/ime/native.sh reset-queued
```

[GPUI’s X11 integration](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#867) calls `reset_ime` on focus loss and in other cases. Just before forwarding the test keyboard’s F6 `KeyPress` to XIM, the probe also requests `reset_ic` if the platform reports no active composition. A second probe in the IME callback prints the number of preedit bytes in the reset reply. Sending the reset before forwarding F6 keeps the request ahead of the Space that follows. The application neither waits for the reply nor adds a blocking delay.

The test used default Fcitx5 XIM with Rime. The original PTY had received `xy你好` and the confirmed local draft contained `ab你好`. We then typed `nihao` in the draft without selecting a candidate. In the queued case, the script used a pidfd to suspend the isolated IME, sent F6 and Space, then resumed it. In the regular case, it pressed F6, waited for the terminal to appear, then pressed Space.

| Window | Input timing | Final contents of the raw PTY file in the original experiment |
| --- | --- | --- |
| Main build | Queued | `xy你好你好`, reproducing the error |
| Reset probe | Regular | `xy你好` followed by one plain space |
| Reset probe | Queued | `xy你好` followed by one plain space |

Both probe runs received a reset reply with zero preedit bytes. Returning to the draft and copying yielded `ab你好`. The committed text survived, but the reply offered no way to recover the unconfirmed pinyin.

Keycode 72 belongs to the private Xvfb setup. It cannot express user intent or cover mouse clicks, programmatic switches, commits already returned by the server, other IMEs, or Wayland. **The main build does not use this reset.** The next priority is a separate platform input context for each target, with an explicit choice to cancel composition or stay in the original field. For now, finish selecting a candidate or press Esc before switching.
