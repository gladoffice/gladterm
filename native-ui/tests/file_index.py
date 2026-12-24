"""Build separate name and content indexes, reopen, edit and remove each."""

import os
from pathlib import Path

from crash import serve, shell, window
from editor import clipboard, keys
from flow import paste, title, wait, x


def open_scope(wid, folder, scope=""):
    keys("ctrl+alt+f")
    title(wid, "File")
    keys("ctrl+l")
    x("type", "--delay", "4", str(folder))
    keys("Tab", "ctrl+a")
    if scope:
        keys(scope)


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
    source = folder / "src"
    source.mkdir()
    original = source / "窗口.rs"
    original.write_text("body stays on disk")
    cache = home / ".local/state/gladterm/name-index"
    contents = cache.with_name("content-index")

    with serve() as (_, api):
        shell(api)
        with window(1) as wid:
            title(wid, "Session 1")
            open_scope(wid, folder, "alt+1")
            find("窗口", original)
            assert not cache.exists()
            keys("alt+b")
            wait("build name index", lambda: any(cache.glob("*.paths")))
            (snapshot,) = cache.glob("*.paths")
            assert b"body stays on disk" not in snapshot.read_bytes()
            assert str(folder).encode() + b"\0" in snapshot.read_bytes()
            keys("Escape")
            title(wid, "Session 1")
            # Search still lists only filenames.
            open_scope(wid, folder)
            keys("alt+x")
            find("*.rs", original)
            renamed = original.rename(source / "new_name.rs")
            find("new_name", renamed)
            assert b"new_name.rs" in snapshot.read_bytes()
            (source / ".ignore").write_text("new_name.rs\n")
            another = source / "new_name.md"
            another.write_text("updated\n在索引中查找中文内容\n")
            find("new_name.md", another)
            assert b"new_name.rs" not in snapshot.read_bytes()

            keys("alt+1")
            find("updated", another)
            keys("alt+b", "Escape")
            title(wid, "File")
            assert not contents.exists()
            keys("alt+b", "y")
            wait("build content index", lambda: any(contents.glob("*.paths")))
            (content_snapshot,) = contents.glob("*.paths")
            assert not content_snapshot.stat().st_mode & 0o077
            assert another.read_bytes() not in content_snapshot.read_bytes()
            keys("Escape")
            title(wid, "Session 1")
            open_scope(wid, folder)
            keys("alt+x")
            find("查找中文", another)
            another.write_text("rare new phrase\n")
            find("new phrase", another)
            added = source / "second.rs"
            added.write_text("recent addition\n")
            find("recent addition", added)
            keys("Escape")
            title(wid, "Session 1")
            second = home / "other"
            second.mkdir()
            other = second / "other.md"
            other.write_text("separate directory\n")
            open_scope(wid, second)
            keys("alt+b", "y")
            wait(
                "two indexed folders", lambda: len(list(contents.glob("*.paths"))) == 2
            )
            keys("alt+a")
            find("rare new", another)
            find("separate directory", other)
            find("second.rs", added)
            keys("alt+a", "alt+d")
            wait(
                "remove second index", lambda: len(list(contents.glob("*.paths"))) == 1
            )
            keys("Escape")
            title(wid, "Session 1")
            open_scope(wid, folder)
            keys("alt+d")
            wait("remove content index", lambda: not content_snapshot.exists())
            assert snapshot.exists()
            find("rare new", another)
            keys("alt+1", "alt+d")
            wait("remove folder index", lambda: not snapshot.exists())
            find("new_name", another)
            keys("Escape")
            title(wid, "Session 1")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    exercise()
