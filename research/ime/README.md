# When a Chinese input method commits text

**Switching views before you choose a candidate can cause the input method to commit the pinyin.** A terminal grid that forwards every GTK `commit` to the PTY can send unconfirmed text to the foreground application. We reproduced and fixed this in [Grid](../../ui/grid.py). Acceptance tests for other UI frameworks should cover focus changes too.

![Fcitx5 candidates and pinyin in Grid, with the local editor below](rime.png)

In this test window, the `你好` to the left of the cursor is a real PTY echo. The `ni hao` on a white background and the candidate window belong to a second composition. Below them is a separate native GTK editor. The widget test used the actual Grid, a release build of `gladtermd`, the system `cat`, and a synchronous test client. It did not cover main window shortcuts, plugins, or queuing on the UI thread.

## Reproducing the test

Run these commands from the repository root on Ubuntu 26.04. In addition to the main prototype's PyGObject, GTK3, and Cairo dependencies, install `xvfb`, `xauth`, `xdotool`, `dbus-daemon`, `fcitx5`, `fcitx5-frontend-gtk3`, `fcitx5-rime`, `rime-data-luna-pinyin`, and Chinese fonts. You can leave your login session's input method unchanged.

```sh
cargo build --release --locked
research/ime/isolated.sh /usr/bin/python3 -m research.ime.check --screenshot /tmp/rime.png
research/ime/isolated.sh /usr/bin/python3 -m research.ime.window
```

[isolated.sh](isolated.sh) starts Xvfb and Fcitx5 with a temporary `HOME`, private Xauthority, and isolated D-Bus. Candidates come from a fresh Luna Pinyin dictionary with no user history. On the first run, `fcitx5-remote -n` showed `rime` one second after the switch, yet `nihao` reached the PTY verbatim. Rime was still building the dictionary. The script now waits for this version of Rime to create its user configuration before typing. If startup times out on a slower machine, check the dictionary and Fcitx logs first.

[check.py](check.py) sends Latin letters and control keys through XTest. It neither injects Chinese characters nor simulates `commit`. The child runs `stty raw -echo` and then `exec /bin/cat` to prevent the terminal line discipline from echoing input twice. We tested Fcitx 5.1.19, GTK3 input module 5.1.6, fcitx5-rime 5.1.13, and librime 1.16.1.

| Action | Observed result |
| --- | --- |
| Focus Grid and type `nihao` | The preedit shows `ni hao`. The PTY receives no bytes. |
| Press Space | The PTY receives six bytes, `e4bda0e5a5bd`, and echoes `你好`. The cursor after `raw> ` moves from column 5 to 9 (zero-based). |
| Type `ni` and press Esc | The preedit disappears. Esc stays local. |
| Type `nihao` and switch to TextView | Before the fix, the PTY received `b'ni hao'`. After the fix, it receives no bytes. |
| Type `nihao` in TextView and press Space | The buffer stays empty during composition. After selection, the local draft reads `你好`. The PTY receives no bytes. |
| Type `nihao` again and switch back to Grid | With the default TextView behavior, the local draft becomes `你好ni hao`. The PTY stays unchanged. |

## Main window and two-step paste

[window.py](window.py) runs [Window](../../ui/app.py), the Reader plugin, and the daemon in the same isolated environment. A small foreground program enables bracketed paste on a real PTY and displays each byte it receives in hexadecimal. This lets the test distinguish keystrokes, raw pinyin, selected text, paste delimiters, and carriage returns, and detect events arriving out of order.

1. Press Ctrl+Shift+V while composing in Grid. Before the fix, the foreground program received `example paste` from the clipboard while the preedit was still visible. Now the window keeps the preedit and asks you to choose a candidate or press Esc. No bytes reach the program, even after you press F6 to switch to Reader. Click the local editor and select the candidate to get `你好`.
2. Type `nihao` again. Before selecting a candidate, click **Review paste** or **Transform**. In both cases, the main window asks you to finish composing or press Esc. The editor keeps focus, the draft stays unchanged, and the PTY receives no input.
3. Press F6 to switch away and back. GTK has now changed the draft to `你好ni hao`. The foreground program still has no input. Open the paste review. The scroll area shows the short draft including the pinyin, and **Cancel** has focus. Press Enter to return to the original grid. The program still receives no input.
4. Reopen Reader, review the draft, and click **Paste once**. The foreground program receives only `\x1b[200~你好ni hao\x1b[201~`, with no carriage return. The review gives you a chance to correct the draft. The application cannot tell which pinyin to remove.

On one run, the editor was still hidden 350 ms after switching to Reader. The test passed in isolation after we changed it to wait for the widget to map. We took no further timings and drew no conclusions about the latency distribution.

## How it works and what remains untested

[GTK's key filtering contract](https://docs.gtk.org/gtk3/method.IMContext.filter_keypress.html) requires applications to stop propagating events consumed by the input method. [GTK's commit signal](https://docs.gtk.org/gtk3/signal.IMContext.commit.html) carries text. [TextView's preedit-changed signal](https://docs.gtk.org/gtk3/signal.TextView.preedit-changed.html) lets the application observe composition. The Fcitx GTK module calls its preedit commit function in both [focus_out](https://github.com/fcitx/fcitx5-gtk/blob/5.1.6/gtk3/fcitximcontext.cpp#L890-L924) and [reset](https://github.com/fcitx/fcitx5-gtk/blob/5.1.6/gtk3/fcitximcontext.cpp#L1187-L1201). Grid therefore revokes editing rights before calling `reset` and `focus_out`, even if that discards an unfinished composition. TextView may keep unconfirmed pinyin in the draft, so users need to see the final draft and explicitly confirm it before sending.

**Suggested acceptance tests** include window focus loss, session changes, plugin crashes, selecting a candidate with Enter, the first shortcut after closing the candidate window, and switching processes during composition. This experiment did not establish which view receives asynchronous input method events when focus returns immediately after a blur. It also left Wayland, IBus, Japanese and Korean input methods, macOS, and Windows untested. Other frontends need their own tests for these native IME events.
