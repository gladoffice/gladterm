"""Run native-ui/tests/run.sh native-ui/tests/editor.py on an isolated X display."""

import subprocess as sp
from time import monotonic, sleep


def xdo(*args):
    return sp.check_output(["xdotool", *map(str, args)], text=True, timeout=60).strip()


def wait_for(what, condition):
    limit = monotonic() + 30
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
            timeout=15,
        )
        return result if result.returncode == 0 else None

    return wait_for("X11 clipboard", read).stdout.decode()


def set_clipboard(text):
    """Put text into the clipboard and wait until other programs get it.

    xclip can return before a busy X server knows it. A key or click after that
    could be too early and use the content from before.
    """
    command = ["xclip", "-selection", "clipboard", "-i"]
    sp.run(command, input=text.encode(), check=True)
    wait_for("prepared clipboard", lambda: clipboard() == text)


def check_draft(expected):
    # A window that just opened can miss the first keys. Copying again is harmless.
    def copied():
        keys("ctrl+a", "ctrl+c")
        limit = monotonic() + 3
        while clipboard() != expected:
            if monotonic() > limit:
                return False
            sleep(0.08)
        return True

    wait_for(f"copied draft {expected!r}", copied)


def check_kept_draft(expected):
    """Like check_draft for a text that the clipboard already holds.

    Without another content first, the old copy would pass for the draft. No
    paste may be on its way, since it would insert this content.
    """
    set_clipboard("unchanged")
    check_draft(expected)


def check_changed_draft(expected):
    """Wait for a text that a hook puts into the field a moment later."""

    def copied():
        keys("ctrl+a", "ctrl+c")
        sleep(0.1)
        return clipboard() == expected

    wait_for(f"changed draft {expected!r}", copied)
