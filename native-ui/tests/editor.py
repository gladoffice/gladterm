"""Run native-ui/tests/run.sh native-ui/tests/editor.py on an isolated X display."""

import subprocess as sp
from time import monotonic, sleep


def xdo(*args):
    return sp.check_output(["xdotool", *map(str, args)], text=True, timeout=15).strip()


def wait_for(what, condition):
    limit = monotonic() + 10
    while not (value := condition()):
        if monotonic() > limit:
            raise TimeoutError(what)
        sleep(0.08)
    return value


def keys(*names):
    xdo("key", "--delay", 80, *names)


def clipboard():
    # The X11 owner may still be updating its targets after the key event.
    def read():
        result = sp.run(
            ["xclip", "-selection", "clipboard", "-o"],
            check=False,
            capture_output=True,
            timeout=4,
        )
        return result if result.returncode == 0 else None

    return wait_for("X11 clipboard", read).stdout.decode()


def check_draft(expected):
    keys("ctrl+a", "ctrl+c")
    wait_for(f"copied draft {expected!r}", lambda: clipboard() == expected)
