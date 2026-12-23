# Check Chinese input on Linux

Run these checks as a regular user from a [built checkout](../native-ui/README.md). Each launcher creates a temporary home and Xvfb display. The composition tests run Fcitx5 with Rime on a private session bus. Do not run the Python files directly in your desktop session.

Install Xvfb, xauth, xdotool, xwininfo, xclip, dbus-run-session, Fcitx5 with Rime and the Luna Pinyin schema. The tests use the system Python with Pillow, NumPy and the [desktop test dependencies](../native-ui/README.md). For Wayland, add Sway with the wlroots X11 backend and wl-clipboard. Keep these tools on PATH.

## X11

```sh
research/ime/native.sh --on-the-spot startup
research/ime/native.sh flow
research/ime/native.sh focus
research/ime/native.sh --on-the-spot boundaries
research/ime/native.sh --on-the-spot inline-switch
research/ime/native.sh --on-the-spot chat-send
research/ime/native.sh control-queued
research/ime/native.sh sessions
research/ime/native.sh --on-the-spot sessions
research/ime/native.sh tab
research/ime/native.sh --on-the-spot tab
research/ime/native.sh pane
research/ime/native.sh --on-the-spot split
research/ime/native.sh --on-the-spot picture
native-ui/tests/run.sh native-ui/tests/ime_paste.py
```

The startup check pauses the test's private Fcitx5 until the terminal has focus, then requires a confirmed `你好` on the same connection. No test changes your desktop's input method. Chat runs the included [length adapter](../plugins/length.chat.lua) locally. The Send test clicks during composition and checks that only a later, deliberate Enter submits a single message.

The picture case types on a picture in the Editor. The candidate window must follow the caret, and a canceled composition must leave no ink behind.

The [XIM cases](../research/ime/native.md) check committing Chinese, changing tabs without an extra Escape after a commit, keeping a pending candidate in the original pane, and resizing the draft during composition. The Sessions and tab cases check both hidden and inline XIM candidates. Hidden XIM defers the switch until Escape confirms the handoff. Inline XIM refuses the switch while composing so the user can repeat the shortcut after committing the candidate. The separate clipboard case uses a raw PTY with bracketed paste enabled. It expects two Chinese lines with a single LF between them, no implicit Enter and a normal next keystroke. That case runs without XIM.

## Native Wayland

```sh
native-ui/tests/run.sh native-ui/tests/ime_wayland.py
```

The test drives a nested Sway compositor through its X11 host window. Xwayland is disabled. Neither Fcitx5 nor GladTerm receives an X11 display. A raw PTY records the input. Editing pinyin with Backspace must produce no intermediate bytes, choosing a candidate must deliver exactly `你好`, and switching to the US keyboard must allow immediate typing. The test then pastes two Chinese lines through the Wayland clipboard and checks the paste delimiters and next key. Using only the keyboard, it opens a second shell, checks its working directory, switches back, commits Chinese in Sessions search and copies the result. Closing the dock must return keyboard input to the original PTY without sending the search text.

These software-rendered tests do not establish candidate placement on a scaled physical display or compatibility with other compositors, IBus, Japanese or Korean input engines.
