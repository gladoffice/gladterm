"""Build a folder index, search from a fresh panel and refresh after a rename."""

import os
from pathlib import Path

from crash import serve, shell, window
from editor import clipboard, keys
from flow import paste, title, wait


def names(wid, folder):
    keys("ctrl+alt+f")
    title(wid, "Project search")
    keys("alt+1", "ctrl+l")
    paste(str(folder))
    keys("Return", "ctrl+a")


def find(query, path):
    keys("ctrl+a")
    paste(query)

    def copied():
        keys("ctrl+shift+c")
        return clipboard() == str(path)

    wait("copy matching file path", copied)


def exercise():
    home = Path.home()
    folder = home / "sample"
    folder.mkdir()
    original = folder / "窗口.rs"
    original.write_text("body stays on disk")
    cache = home / ".local/state/gladterm/name-index"

    with serve() as (_, api):
        shell(api)
        with window(1) as wid:
            title(wid, "Session 1")
            names(wid, folder)
            find("窗口", original)
            assert not cache.exists()
            keys("alt+b")
            wait("build name index", lambda: any(cache.glob("*.paths")))
            (snapshot,) = cache.glob("*.paths")
            assert b"body stays on disk" not in snapshot.read_bytes()
            assert str(folder).encode() + b"\0" in snapshot.read_bytes()
            keys("Escape")
            title(wid, "Session 1")
            names(wid, folder)
            keys("alt+x")
            find("*.rs", original)
            renamed = original.rename(folder / "new_name.rs")
            find("new_name", renamed)
            keys("alt+b")
            wait("refresh saved names", lambda: b"new_name.rs" in snapshot.read_bytes())
            keys("alt+d")
            wait("remove folder index", lambda: not snapshot.exists())
            find("new_name", renamed)
            keys("Escape")
            title(wid, "Session 1")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    exercise()
