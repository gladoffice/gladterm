"""Search while its saved inputs or a terminal take long to answer."""

import json
import os
from pathlib import Path
from time import sleep

import slow_start
from crash import serve, shell, window
from editor import clipboard, keys
from flow import paste, title, wait, x
from search_memory import copy
from workspace import send

from tests.test_daemon import visible

FILE = Path.home() / ".local/state/gladterm/search.json"


def field():
    copy("-")
    keys("ctrl+a", "ctrl+c")
    return clipboard()


def saved(section):
    return json.loads(FILE.read_text())[section]


def answer(text):
    """Let the read of the file end, and have a normal file from then on."""
    pipe = os.open(FILE, os.O_WRONLY)
    normal = FILE.with_suffix(".new")
    normal.write_text(text)
    normal.replace(FILE)
    os.write(pipe, text.encode())
    os.close(pipe)


def late_memory(typed=""):
    """The window opens at once. Remembered inputs appear or give way."""
    text = json.dumps({"terminal": {"query": "remembered", "case": True}})
    query = typed or "remembered"
    FILE.parent.mkdir(parents=True, exist_ok=True)
    FILE.unlink(missing_ok=True)
    os.mkfifo(FILE)
    with window(1) as wid:
        title(wid, "Session 1")
        x("key", "ctrl+alt+p")
        title(wid, "Find")
        if typed:
            x("type", typed)
            sleep(1.5)
            wait("the typed text", lambda: field() == typed)
        answer(text)
        wait("the text", lambda: field() == query)
        x("key", "End")
        x("type", "x")
        wait("saved text", lambda: saved("terminal")["query"] == f"{query}x")
        # What nobody touched stays in the file.
        assert saved("terminal")["case"]
        x("key", "Escape")
        title(wid, "Session 1")


def early_choices():
    """A long paste and an erased text are choices like any other."""
    text = json.dumps({"terminal": {"query": "remembered"}})
    for long in ("many " * 1000, ""):
        FILE.unlink(missing_ok=True)
        os.mkfifo(FILE)
        with window(1) as wid:
            title(wid, "Session 1")
            x("key", "ctrl+alt+p")
            title(wid, "Find")
            if long:
                paste(long)
            else:
                x("type", "a")
                sleep(0.5)
                x("key", "BackSpace")
            sleep(1)
            answer(text)
            sleep(1.5)
            if long:
                wait("the long text", lambda text=long: field() == text)
            else:
                assert saved("terminal")["query"] == ""
            x("key", "Escape")
            title(wid, "Session 1")


def slow_saves():
    """Changes during a save that takes long are saved together after it."""
    with window(1) as wid:
        title(wid, "Session 1")
        x("key", "ctrl+alt+p")
        title(wid, "Find")
        keys("ctrl+a")
        paste("first")
        wait("saved", lambda: saved("terminal")["query"] == "first")
        text = FILE.read_text()
        FILE.unlink()
        os.mkfifo(FILE)
        for letter in "abc":
            x("type", letter)
            sleep(1.5)
        answer(text)
        wait("the last text", lambda: saved("terminal")["query"] == "firstabc")
        x("key", "Escape")
        title(wid, "Session 1")


def quick_command():
    """Keys that arrive before the window exists run what they name."""
    with window(1) as wid:
        title(wid, "Session 1")
        x("key", "--delay", 0, "ctrl+shift+p", "h", "e", "l", "p", "Return")
        title(wid, "Help")


def jump_of_an_older_search(api):
    """A slow terminal does not come forward for a search that has changed."""
    with window(1) as wid:
        title(wid, "Session 1")
        x("key", "ctrl+shift+t")
        wait("second tab", lambda: len(api.call("list")["sessions"]) == 3)
        other = max(s["id"] for s in api.call("list")["sessions"])
        title(wid, f"Session {other}")

        def frame():
            return api.call("poll", id=other, after=0, wait=0)

        send('echo slow"jump"; seq 101')
        wait("scrollback", lambda: frame()["history"] > 40)
        x("key", "ctrl+Page_Up")
        title(wid, "Session 1")
        for change in (False, True):
            x("key", "ctrl+shift+f")
            title(wid, "Find")
            keys("ctrl+a")
            paste("slowjum")
            keys("alt+a")
            sleep(1)
            slow_start.waiting.clear()
            x("key", "Return")
            wait("the terminal is asked to scroll", lambda: slow_start.waiting)
            if change:
                x("type", "p")
            sleep(4)
            shown = 1 if change else other
            assert x("getwindowname", wid) == f"GladTerm · Session {shown}"
            x("key", "Escape")
            title(wid, f"Session {shown}")
            if not change:
                x("key", "ctrl+Page_Up")
                title(wid, "Session 1")
        screen = visible(frame())
        assert "slowjump" in screen, screen


def exercise():
    with serve() as (_, api):
        shell(api)
        late_memory()
        late_memory("chosen")
        shell(api)
        early_choices()
        slow_saves()
        quick_command()
        slow_start.slow_service(b'"scroll"')
        jump_of_an_older_search(api)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    exercise()
    print("Search opened at once and forgot the jump of an older search.")
