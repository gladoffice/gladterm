"""Work in a window while the network folder in Files does not answer.

On Linux a window starts with one background thread for each processor. The
terminals use them too. When a folder holds them all, more must start.
"""

import os
from contextlib import suppress
from pathlib import Path
from time import sleep

from cli import APP, HOME, main
from flow import screen, wait, x
from history_search import transcript
from PIL import ImageChops

from tests.dead_mount import dead_mount
from tests.test_daemon import visible

SESSION = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01"


def exercise(cli):
    terminal = cli.active()
    notes = HOME / "notes.txt"
    notes.write_text("notes\n")
    words = 0

    def workers():
        count = 0
        for name in Path(f"/proc/{cli.window}/task").glob("*/comm"):
            with suppress(OSError):  # The thread has ended.
                count += name.read_text().startswith("Worker-")
        return count

    def check_work():
        """`cat` repeats a line, the window draws it and a local file is saved."""
        nonlocal words
        words += 1
        word = f"word{words}" * 4  # It fits in a row beside both docks.
        cli.text("pane", "focus", "--pane", terminal)
        sleep(0.3)
        before = screen()
        x("type", word)
        x("key", "Return")
        wait(
            f"{word} from cat",
            lambda: (
                visible(cli.api.call("poll", id=1, after=0, wait=0)).count(word) == 2
            ),
            timeout=10,
        )

        def drawn():
            # The middle of the window, between Files and the Editor.
            change = ImageChops.difference(before, screen()).crop((300, 60, 700, 800))
            return sum(change.convert("L").histogram()[64:]) > 400

        wait(f"{word} in the window", drawn, timeout=10)
        cli.json("editor", "insert", f"{word}\n", "--end", "--file", notes)
        cli.json("editor", "save", notes)
        assert notes.read_text().endswith(f"{word}\n")

    with dead_mount(HOME / "share") as share:
        try:
            cli.json("dock", "new", "editor", "--to", "right")
            cli.json("file", "open", notes, "--keep")
            cli.json("editor", "show", notes)
            cli.json("dock", "show", "files")
            cli.json("dock", "resize", "left", "--size", 240)
            cli.json("file", "folder", f"{share.path}/project")
            wait("folder on the mount", lambda: share.listed)
            cli.text("pane", "focus", "--pane", terminal)
            x("type", "cat")
            x("key", "Return")
            check_work()

            share.dead = True
            for _ in range(6):
                cli.text("dock", "hide", "left")
                cli.text("dock", "show", "files")
                check_work()
            assert share.waiting.is_set(), "Nobody asked the folder"
            wait("more threads", lambda: workers() > 2)
            sleep(12)
            check_work()  # Also after a quiet time.

            before = share.listed
            share.revive()
            wait("folder read again", lambda: share.listed > before)
            check_work()

            # Only the folder can tell where `..` leads. Agents record the real path.
            row = {
                "type": "user",
                "cwd": f"{share.path}/project",
                "sessionId": SESSION,
                "timestamp": "2026-01-03T11:01:00Z",
                "message": {"role": "user", "content": "Which color is the sea?"},
            }
            transcript(HOME / f".claude/projects/demo/{SESSION}.jsonl", row)
            folder = f"{share.path}/project/../project"
            found = cli.json("agent", "conversations", "--directory", folder)
            assert [c["conversation"] for c in found["conversations"]] == [SESSION]
        finally:
            share.revive()


if __name__ == "__main__":
    cpus = sorted(os.sched_getaffinity(0))[:2]
    main(exercise, start=("taskset", "-c", ",".join(map(str, cpus)), APP))
    print("The terminal worked while a network folder did not answer")
