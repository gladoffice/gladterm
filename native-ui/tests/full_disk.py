"""A disk without a free byte. The shell works and no saved file gets lost."""

import json
import resource
from time import sleep

from cli import APP, BASH, HOME, main
from crash import window
from flow import screen, title, wait, x
from sessions import close_window

from tests.test_daemon import visible

SETTINGS = HOME / ".config/gladterm/settings.json"
LAYOUT = HOME / ".local/state/gladterm/last-window.json"
# ENOSPC kills nobody, but the limit that stands in for it sends this signal.
START = ["/bin/sh", "-c", "trap '' XFSZ; exec \"$@\"", "sh", APP]


def limit(pid, size):
    resource.prlimit(pid, resource.RLIMIT_FSIZE, (size, resource.RLIM_INFINITY))


def exercise(cli):
    def size():
        settings = json.loads(SETTINGS.read_text())
        return settings.get("font_size")

    def shell_answers(word):
        x("type", f"echo {word}-$((6*7))")
        x("key", "Return")
        wait(
            word,
            lambda: (
                f"{word}-42" in visible(cli.api.call("poll", id=1, after=0, wait=0))
            ),
        )

    shell_answers("before")
    cli.text("settings", "set", "font_size=15")
    wait("saved size", lambda: size() == 15)
    settings = SETTINGS.read_bytes()
    limit(cli.window, 0)
    refused = cli.result("settings", "set", "font_size=17")
    print("On a full disk:", refused.stderr.strip())
    sleep(0.5)
    assert SETTINGS.read_bytes() == settings
    assert refused.returncode, "Said that it saved the setting"
    shell_answers("full")
    cli.json("tab", "new", "--", *BASH)
    cli.json("tab", "new", "--tool", "files")
    shell_answers("tabs")
    limit(cli.window, resource.RLIM_INFINITY)
    cli.text("settings", "set", "font_size=16")
    wait("saved again", lambda: size() == 16)
    shell_answers("after")

    # A window that cannot save its layout keeps the last good one.
    close_window(cli.wid)
    wait("saved layout", LAYOUT.is_file)
    wait(
        "first window closed",
        lambda: not any(s["controlled"] for s in cli.api.call("list")["sessions"]),
    )
    saved = LAYOUT.read_bytes()
    with window(cli=START) as wid:
        title(wid, "Session 1")
        cli.json("tab", "new", "--", *BASH)
        pid = int(x("getwindowpid", wid))
        limit(pid, 0)
        close_window(wid)
        title(wid, "Save failed")
        assert LAYOUT.read_bytes() == saved
        limit(pid, resource.RLIM_INFINITY)
        x("key", "Escape")
        close_window(wid)
        wait("new layout", lambda: LAYOUT.read_bytes() != saved)
    assert len(json.loads(LAYOUT.read_text())["tabs"]) > len(json.loads(saved)["tabs"])


def pictured(cli):
    try:
        exercise(cli)
    except Exception:
        screen().save("native-ui/target/failed-full-disk.png")
        raise


if __name__ == "__main__":
    main(pictured, start=START)
