"""Remember the inputs of the search window, clear a field and reset everything."""

import json
import os
import subprocess as sp
from pathlib import Path

from crash import serve, shell, window
from editor import clipboard, keys
from flow import click, paste, return_to_main, screen, title, wait
from settings_files import wait_for_form

# The clear button at the end of the query in Terminal, Commands and Help.
CLEAR = (878, 198)


def copy(text):
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=text.encode(), check=True)


def exercise():
    home = Path.home()
    file = home / ".local/state/gladterm/search.json"
    folder = home / "sample"
    folder.mkdir()
    (folder / "note.rs").write_text("NeedleOne\n")

    def saved(section, **expected):
        def matches():
            if not file.exists():
                return False
            fields = json.loads(file.read_text())[section]
            return all(fields[name] == value for name, value in expected.items())

        wait(f"saved {section}", matches)

    def selected(text):
        """The field shows this text, and typing would replace it."""

        copy("-")

        def copied():
            keys("ctrl+c")
            return clipboard() == text

        wait(f"remembered {text!r}", copied)

    def search(wid, key, name):
        keys(key)
        title(wid, name)

    def leave(wid):
        keys("Escape")
        title(wid, "Session 1")

    with serve() as (_, api):
        shell(api)
        # With one session there is nothing between it and all of them.
        shell(api)
        with window(1) as wid:
            title(wid, "Session 1")
            search(wid, "ctrl+alt+f", "File")
            keys("ctrl+l")
            paste(str(folder))
            keys("Return", "alt+c", "alt+w")
            paste("NeedleOne")
            keys("alt+e")
            paste("changed")
            place = {"Folder": str(folder)}
            options = {"case": True, "word": True, "regex": False}
            found = {"query": "NeedleOne", "replacement": "changed", **options}
            saved("files", place=place, **found)
            assert file.stat().st_mode & 0o777 == 0o600

            # Text typed in this window goes along to the next section.
            keys("ctrl+Tab")
            title(wid, "AI conversations")
            selected("NeedleOne")
            paste("a prompt")
            keys("alt+a")
            leave(wid)
            saved("conversations", query="a prompt", all=True, case=False)

            search(wid, "ctrl+alt+p", "Find")
            paste("nothing here")
            keys("alt+a")
            leave(wid)
            saved("terminal", query="nothing here", all=True)
            # This shortcut searches the active terminal and changes no scope.
            search(wid, "ctrl+shift+f", "Find")
            selected("nothing here")
            paste("another")
            leave(wid)
            saved("terminal", query="another", all=True)

            search(wid, "ctrl+shift+p", "Command palette")
            paste("split")
            leave(wid)
            # Enter would run an old text at once, so commands start empty.
            search(wid, "ctrl+shift+p", "Command palette")
            copy("no text")
            keys("ctrl+a", "ctrl+c", "sleep", 0.3)
            assert clipboard() == "no text"
            leave(wid)
            assert "commands" not in json.loads(file.read_text())
            search(wid, "ctrl+alt+h", "Help")
            paste("chat")
            # Clearing keeps the keyboard in the field and can be undone.
            click(*CLEAR)
            keys("ctrl+z", "ctrl+a")
            selected("chat")
            click(*CLEAR)
            leave(wid)
            saved("help", query="")

        with window(1) as wid:
            title(wid, "Session 1")
            search(wid, "ctrl+alt+f", "File")
            selected("NeedleOne")
            keys("ctrl+l")
            selected(str(folder))
            keys("Return")

            def result():
                keys("ctrl+shift+c")
                return clipboard() == str(folder / "note.rs")

            wait("same result", result)
            # The remembered replacement does not start the replace mode.
            keys("ctrl+Return", "ctrl+shift+Return", "sleep", 0.5)
            assert (folder / "note.rs").read_text() == "NeedleOne\n"
            keys("ctrl+Tab")
            title(wid, "AI conversations")
            selected("a prompt")
            leave(wid)

            keys("ctrl+comma")
            title(wid, "Settings")
            keys("ctrl+0")
            wait_for_form("10")
            keys("alt+r")
            for section in ("terminal", "files", "conversations"):
                saved(section, query="", case=False, all=False)
            screen().save("native-ui/target/search-reset.png")
            keys("Escape")
            return_to_main(wid)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    exercise()
    print("Search remembered its inputs, cleared a field and forgot everything.")
