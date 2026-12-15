"""Switch the live GPUI window, find a localized command, then reopen the PTY."""

import json
import os
from pathlib import Path
from time import sleep

from crash import serve, shell, window
from flow import ROOT, click, count, screen, wait, x
from tab_titles import paste
from workspace import send, title

from tests.test_daemon import visible


def choose(api, language, xpos, next_id):
    config = Path.home() / ".config/gladterm/ui.json"
    loc = ROOT / "native-ui/locales"
    words = json.loads((loc / f"{language}.json").read_text())

    def session(wid, sid):
        name = words["GladTerm · {} {}"].format(words["Session"], sid)
        wait(f"{language} title {sid}", lambda: x("getwindowname", wid) == name)

    with window(1) as wid:
        x("key", "ctrl+comma")
        wait(
            "settings form",
            lambda: count((104, 213, 165), (110, 150, 810, 760)) > 300,
        )
        click(xpos, 557)
        x("key", "ctrl+s")
        session(wid, 1)
        assert json.loads(config.read_text())["language"] == language
        x("key", "ctrl+comma")
        wait(
            "translated settings",
            lambda: x("getwindowname", wid) == words["GladTerm · Settings"],
        )
        sleep(0.25)
        screen().save(ROOT / f"native-ui/target/settings-{language}.png")
        x("key", "Escape")
        session(wid, 1)
        x("key", "ctrl+shift+x")
        wait(
            "translated palette",
            lambda: x("getwindowname", wid) == words["GladTerm · Command palette"],
        )
        paste(words["New tab"])
        sleep(0.25)
        screen().save(ROOT / f"native-ui/target/commands-{language}.png")
        x("key", "Return")
        session(wid, next_id)
        send("echo $((11*12))")

        def result():
            return visible(api.call("poll", id=next_id, after=0, wait=0))

        wait("unmodified shell and keyboard focus", lambda: "\n132\n" in result())
        assert words["New tab"] not in result()
    return session


def exercise(api):
    shell(api)
    choose(api, "fr", 578, 2)
    choose(api, "zh-CN", 650, 3)
    session = choose(api, "zh-TW", 750, 4)

    with window(1) as wid:
        session(wid, 1)
        x("key", "ctrl+comma")
        wait(
            "settings form", lambda: count((104, 213, 165), (110, 150, 810, 760)) > 300
        )
        click(500, 557)
        x("key", "ctrl+s")
        title(wid, "Session 1")
    print("French, Simplified Chinese, OpenCC Taiwan and English passed.")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        exercise(api)
