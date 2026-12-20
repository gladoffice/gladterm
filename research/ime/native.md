# Switching from a Chinese draft back to the terminal

Use the [Linux input guide](../../docs/ime.md) for prerequisites and the X11 and Wayland commands. These tests run a private input method and a private terminal service. Never point them at your desktop session.

## How to check the current desktop

On X11 the input method can still be choosing a candidate even when the editor has no highlighted preedit text. Switching views at that moment could deliver the next Space or Return to a shell. The [desktop input code](../../native-ui/src/platform/input.rs) checks the focused input context before handing off keystrokes.

- With Fcitx5 inactive, a shortcut or click can complete directly. If the check times out or the context is unknown, follow the prompt to confirm with **Esc**. **F6** cancels a pending handoff.
- With Rime and inline preedit enabled, finish choosing the candidate and then repeat the shortcut. GladTerm only takes this path once the window has displayed preedit text and the controller reports both Rime and the inline setting.
- With hidden preedit, finish choosing the candidate and press **Esc** when prompted. A mouse click can overtake a key still on its way back from the input method.

The [X11 driver](native.py) sends Latin keystrokes with XTest and reads the resulting text from the clipboard or terminal. The terminal checks use a raw PTY. The Chat checks run the bundled [length adapter](../../plugins/length.chat.lua) in Bash, so they need no external service. A local draft must stay off the terminal until the user sends it.

| Command from the repository root | Expected result |
| --- | --- |
| `research/ime/native.sh --on-the-spot startup` | Fcitx5 starts responding after the window gets focus. The same terminal accepts a Chinese candidate. |
| `research/ime/native.sh flow` | Only committed characters reach the raw PTY. |
| `research/ime/native.sh focus` | Losing focus keeps uncommitted pinyin out of the PTY. The next confirmed candidate reaches it. |
| `research/ime/native.sh --on-the-spot windows` | Drag a terminal tab into a new window. Type `中文` there and `你好` in the original window. Each PTY receives only its own text. |
| `research/ime/native.sh --on-the-spot boundaries` | An explicit paste sends two bracketed lines. An immediate Return sends nothing. |
| `research/ime/native.sh --on-the-spot inline-switch` | A pending candidate stays in Chat. After the commit, the user can change tabs and type Chinese at the original prompt. |
| `research/ime/native.sh sessions` | Opening Sessions and canceling a detach preserve the draft. |
| `research/ime/native.sh tab` | The draft survives a new tab and the return to Chat. |
| `research/ime/native.sh pane` | Only the next fresh keystroke reaches the other shell. |
| `research/ime/native.sh --on-the-spot split` | Composing survives a resize of two real, side-by-side panes. |
| `research/ime/native.sh --on-the-spot history` | A Chinese query recalls the matching draft without sending it. |
| `research/ime/native.sh --on-the-spot chat-send` | Pressing the paused Send button during composition sends nothing. Enter then submits one confirmed message. |
| `research/ime/native.sh control-queued` | A delayed F6 and Space keep the candidate in the original draft. |
| `research/ime/native.sh mouse` | Clicking Terminal while composing leaves the candidate in Chat. |
| `research/ime/native.sh pending` | Switching to Terminal waits for confirmation. |
| `research/ime/native.sh cancel` | Canceling the candidate keeps the existing draft intact. |

Run `sessions`, `tab` and `pending` again with `--on-the-spot` and `windows` without it to cover both XIM configurations. The startup and queued cases suspend only the test’s own Fcitx5 process. The application never changes the user's input method settings.

## Earlier experiments

The following measurements used Ubuntu 26.04, GPUI 0.3.0, GTK 3, Fcitx 5.1.19, fcitx5-gtk 5.1.6, fcitx5-rime 5.1.13, X11 and llvmpipe. References to Reader and its forms describe the retired prototype.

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

The [original reset experiment](https://github.com/gladoffice/gladterm/blob/v1.0.0-alpha.0.dev.5/research/ime/build-reset.sh) compiled a separate copy of the X11 backend with two probes. The comparison below describes the prototype that used a Reader draft. The current application uses neither the reset binary nor the Reader plugin.

[GPUI’s X11 integration](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#867) calls `reset_ime` on focus loss and in other cases. Just before forwarding the test keyboard’s F6 `KeyPress` to XIM, the probe also requests `reset_ic` if the platform reports no active composition. A second probe in the IME callback prints the number of preedit bytes in the reset reply. Sending the reset before forwarding F6 keeps the request ahead of the Space that follows. The application neither waits for the reply nor adds a blocking delay.

The test used default Fcitx5 XIM with Rime. The original PTY had received `xy你好` and the confirmed local draft contained `ab你好`. We then typed `nihao` in the draft without selecting a candidate. In the queued case, the script used a pidfd to suspend the isolated IME, sent F6 and Space, then resumed it. In the regular case, it pressed F6, waited for the terminal to appear, then pressed Space.

| Window | Input timing | Final contents of the raw PTY file in the original experiment |
| --- | --- | --- |
| Main build | Queued | `xy你好你好`, reproducing the error |
| Reset probe | Regular | `xy你好` followed by one plain space |
| Reset probe | Queued | `xy你好` followed by one plain space |

Both probe runs received a reset reply with zero preedit bytes. Returning to the draft and copying yielded `ab你好`. The committed text survived, but the reply offered no way to recover the unconfirmed pinyin.

Keycode 72 belongs to the private Xvfb setup. It cannot express user intent or cover mouse clicks, programmatic switches, commits already returned by the server, other IMEs, or Wayland. **The main build does not use this reset.** The next priority is a separate platform input context for each target, with an explicit choice to cancel composition or stay in the original field. For now, finish selecting a candidate or press Esc before switching.
