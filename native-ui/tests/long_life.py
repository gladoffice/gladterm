"""Open and close many tabs, splits and windows. The window keeps nothing of them."""

import os
from pathlib import Path
from time import sleep

from cli import BASH, main
from flow import screen, wait, x

from tests.test_daemon import visible


class Process:
    def __init__(self, pid):
        self.path = Path(f"/proc/{pid}")

    def counts(self):
        names = []
        for entry in (self.path / "fd").iterdir():
            try:
                names.append(os.readlink(entry).split(":")[0])
            except FileNotFoundError:
                continue
        # Epoll, pipe and timer handles come and go with the worker threads.
        kept = [name for name in names if not name.startswith(("anon", "pipe"))]
        return {
            "files": len(kept),
            "threads": len(list((self.path / "task").iterdir())),
            "children": len(
                (self.path / f"task/{self.path.name}/children").read_text().split()
            ),
        }

    def memory(self):
        """The memory in KiB that belongs to this process alone."""
        text = (self.path / "smaps_rollup").read_text()
        return int(text.split("Private_Dirty:")[1].split()[0])


def leftovers():
    folders = Path(os.environ["XDG_RUNTIME_DIR"]), Path(os.environ["TMPDIR"])
    return {str(path) for folder in folders for path in folder.iterdir()}


def exercise(cli):
    window = Process(cli.window)

    def round(count):
        for _ in range(count):
            first = cli.json("tab", "new", "--", *BASH)["tab"]
            cli.json("pane", "split", "right", "--tab", first, "--", *BASH)
            cli.json("tab", "new", "--tool", "files")
            cli.text("tab", "close", "--others", "--end", "--tab", 1)
        made = cli.json("window", "new", "--", *BASH)
        cli.text("window", "close", "--end", "--window", made["window"])
        wait("one session", lambda: len(cli.api.call("list")["sessions"]) == 1)
        # Ask while it closes. That once failed.
        wait("one window", lambda: len(cli.json("window", "list")["windows"]) == 1)
        # Idle worker threads end after some seconds.
        sleep(12)
        return window.counts(), window.memory()

    round(3)
    files = leftovers()
    before, memory = round(3)
    after, later = round(12)
    print(before, after, memory, later)
    assert leftovers() == files, leftovers() - files
    assert after["children"] == before["children"], (before, after)
    # A cache or a pool can settle. Growth with each round cannot.
    assert after["files"] <= before["files"] + 3, (before, after)
    assert after["threads"] <= before["threads"] + 6, (before, after)
    assert later - memory < 24 * 1024, f"{memory} -> {later} KiB"
    x("type", "echo same-$((6*7))")
    x("key", "Return")
    wait(
        "the first shell still works",
        lambda: "same-42" in visible(cli.api.call("poll", id=1, after=0, wait=0)),
    )


def pictured(cli):
    try:
        exercise(cli)
    except Exception:
        screen().save("native-ui/target/failed-long-life.png")
        raise


if __name__ == "__main__":
    temporary = Path.home() / "tmp"
    temporary.mkdir()
    os.environ["TMPDIR"] = str(temporary)
    main(pictured)
