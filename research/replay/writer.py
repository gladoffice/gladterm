"""Run inside the PTY. No shell, no keyboard input and no local echo."""

import os
import select
import sys
import time
import tty

tty.setraw(0)
with open("input", "rb") as source:
    sys.stdout.buffer.write(source.read())

mode = sys.argv[1]
if mode == "record":
    sys.exit()


# Only the small, hand-written probes request a cursor report. Inspect both
# the application-visible window size and the terminal's own answer.
def cursor_report():
    sys.stdout.buffer.write(b"\x1b[6n")
    sys.stdout.buffer.flush()
    reply = b""
    while not reply.endswith(b"R"):
        if not select.select([0], [], [], 2)[0]:
            raise TimeoutError("no cursor report")
        reply += os.read(0, 100)
    return reply


reply = cursor_report()
if mode == "xterm":
    sys.stdout.buffer.write(b"\x1b[0i")
    sys.stdout.buffer.flush()
    # Media Copy goes to a private file through xterm's printerCommand.
    for _ in range(200):
        if os.path.exists("page") and os.path.getsize("page"):
            break
        time.sleep(0.01)

with open("reply", "w") as out:
    if sys.argv[2] == "columns":
        # X11 resizes are asynchronous. Sample after the first response,
        # then move to the right edge to read the parser's effective width.
        time.sleep(0.25)
        sys.stdout.buffer.write(b"\x1b[999G")
        edge = cursor_report()
        print(os.get_terminal_size(0).columns, repr(reply), repr(edge), file=out)
    else:
        print(os.get_terminal_size(0).columns, repr(reply), file=out)
