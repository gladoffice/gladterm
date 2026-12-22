# How a display change affects the input Bash receives

**Experiment.** Three runs used the same interactive script with Bash 5.3.9, the system Python 3.14.4, and a release build of this repository’s `gladtermd`. In the first, the retired [Lens](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/plugins/lens.py) draft handler converted `/upper alpha` to `ALPHA`. The test pasted the result into Readline using bracketed paste and sent Return separately once `Word> ALPHA` appeared. Bash’s `read -e` read the uppercase string without executing the user’s text.

The script then cleared the screen, printed `https://x |`, requested a cursor position report, and printed the actual reply on the second line. After one more keystroke, it wrote `!` at row 1, column 11. See [XTerm’s DSR, CPR, and CUP definitions](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html) for the protocol.

| Processing | Initial first line | Row and column Bash received | After writing at (1, 11) |
|---|---|---|---|
| Run Lens on the parsed grid | `https://x \|` | 1, 12 | `https://x !` |
| Append `[Copy]` to the link before parsing | `https://x[Copy] \|` | 1, 18 | `https://x[!opy] \|` |
| Apply the same rewrite per chunk, splitting after `http` | `https://x \|` | 1, 12 | `https://x !` |

In the first run, Lens returned the half-open range `[0,9)`. Every row of the grid stayed identical. In the second, changing only the visible characters changed the terminal’s reply to Bash. The absolute coordinates of the vertical bar now landed inside the label. The third run preserved the coordinates but missed the link. A fixed split makes the problem with per-chunk matching reproducible. Matching across chunks would fix only the missed link.

**Design implications.** Keep a single path for raw bytes into the VT parser. Attach controls to text ranges on the parsed screen and give them space only in the GUI layout. Cursor queries, positioned writes, and mouse coordinates all use grid units. Character indices in the display happen to match column offsets in this ASCII example. Wide characters, combining marks, and line wrapping can break that correspondence.

Treat any rewrite of raw output as a separate, trusted filtering capability that can change application behavior. Disabling a filter cannot undo a faulty reply the application has already consumed. The input transformation worked because we knew Readline was reading this draft. Bracketed paste mode alone cannot identify the editing state of an arbitrary application.

## Reproducing the experiment

Run these commands from the repository root on Linux with Bash, `stty`, and the system Python standard library. The script uses a temporary `HOME` and a private Unix socket, then shuts down the daemon on exit. It makes no requests to the example URL.

```sh
cargo build --release --locked
/usr/bin/python3 -m research.middleware.probe
```

Inside a PTY managed by `gladtermd`, the [script](probe.py) uses Python’s `pty.spawn` to start Bash in a second PTY. It coalesces data and sets split points only for test records marked with BEL by the controlled script. Input goes through a real terminal, and all output comparisons use the same relay. It pastes the literal `ALPHA` and checks terminal behavior. The [original script](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/research/middleware/probe.py) also called Lens directly to convert the draft and check the character range. That half is retired with Lens. The [layout study](../layout/README.md) covers button interactions.

The first version timed out waiting for a prompt with a trailing space because the server trims trailing default spaces. The test now waits for the visible `Word>` and buffers only the marked output so Readline can echo input immediately.
