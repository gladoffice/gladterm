"""Use active and detached PTY folders for project files and local conversations."""

import json
import os
import subprocess as sp
from pathlib import Path

from crash import window
from editor import clipboard, keys
from file_index import find
from flow import CLI, keep_sessions, paste, title, wait, x
from history_search import copied_result, transcript
from hosts import local_service


def exercise():
    home = Path.home()
    active, detached, moved = (home / name for name in ("active", "detached", "moved"))
    for folder in (active, detached, moved):
        folder.mkdir()
        (folder / "test.rs").write_text("folder_target\n")
    for folder in (active, moved):
        transcript(
            home / f".claude/projects/{folder.name}/chat.jsonl",
            {
                "type": "user",
                "cwd": str(folder),
                "sessionId": folder.name,
                "message": {
                    "role": "user",
                    "content": f"conversation in {folder.name}",
                },
            },
        )

    def at(folder):
        # The first Enter only closes the menu.
        keys("ctrl+l", "ctrl+c", "Return", "Return")
        return clipboard() == str(folder)

    def choose(row):
        keys("alt+Down", "sleep", 0.6)  # The service lists its sessions.
        keys(*["Down"] * row, "Return")

    def searches_all():
        saved = home / ".local/state/gladterm/search.json"
        return json.loads(saved.read_text())["conversations"]["all"]

    bash = ["--", "/bin/bash", "--noprofile", "--norc", "-i"]
    with (
        local_service() as api,
        window(cli=[CLI[0], "open", "--cd", active, *bash]) as wid,
    ):
        title(wid, "Session 1")
        keys("ctrl+alt+f")
        title(wid, "File")
        keys("ctrl+l")
        paste(str(moved))
        keys("Return")
        choose(1)
        wait("active terminal folder", lambda: at(active))
        find("folder_target", active / "test.rs")

        # The second session is started after Search opens and never attached.
        shell = api.call(
            "spawn",
            argv=[
                "/bin/bash",
                "-c",
                (
                    'while [[ ! -e "$HOME/change" ]]; do sleep .1; done; '
                    'cd "$HOME/moved" && exec /bin/bash --noprofile --norc -i'
                ),
            ],
            cwd=str(detached),
            cols=100,
            rows=40,
        )
        assert shell["id"] == 2
        choose(4)  # After the active terminal, Choose folder and Session 1.
        wait("detached terminal folder", lambda: at(detached))
        find("folder_target", detached / "test.rs")
        (home / "change").touch()
        wait("live folder after cd", lambda: at(moved))
        find("folder_target", moved / "test.rs")
        assert [s["controlled"] for s in api.call("list")["sessions"]] == [True, False]
        keys("ctrl+Tab")
        title(wid, "AI conversations")
        wait("a scope of its own, first taken from Files", lambda: at(active))
        keys("Escape")
        title(wid, "Session 1")
        keys("ctrl+shift+w")
        wait("no terminal tabs", lambda: x("getwindowname", wid) == "GladTerm")

        keys("ctrl+alt+a")
        title(wid, "AI conversations")
        choose(5)  # All is the first row here.
        wait("session folder with no tabs", lambda: at(moved))
        keys("ctrl+a")
        paste("conversation in")
        copied_result("conversation in moved")

        # A manual path pins the folder and stops following the detached PTY.
        keys("ctrl+l")
        paste(str(active))
        keys("Return")
        copied_result("conversation in active")
        keys("ctrl+shift+Tab")
        title(wid, "File")
        wait("remembered session", lambda: at(moved))
        keys("ctrl+Tab")
        title(wid, "AI conversations")
        wait("remembered folder", lambda: at(active))

        # All takes the place of the path. Its row clears it, and so does Ctrl+L.
        for leave in (lambda: choose(1), lambda: keys("ctrl+l", "Return")):
            choose(1)
            wait("all projects", searches_all)
            leave()
            wait("one folder again", lambda: not searches_all())
            wait("the last folder", lambda: at(active))

        # The checked session stays in its folder.
        choose(5)
        wait("followed again", lambda: at(moved))
        choose(5)
        (home / "later").mkdir()
        command = (
            CLI[0],
            "terminal",
            "send",
            "cd ~/later",
            "--enter",
            "--session",
            "2",
        )
        sp.run(command, check=True, timeout=30)
        keys("sleep", 2)
        assert at(moved), "the folder still follows the session"
        assert not any(s["controlled"] for s in api.call("list")["sessions"])

        # A searched folder is a recent one, below All, the terminal, Choose
        # folder and both sessions. A wrong path is not.
        kept = home / "kept"
        kept.mkdir()
        for folder in (kept, home / "missing"):
            keys("ctrl+l")
            paste(str(folder))
            keys("Return", "sleep", 0.6)
        choose(6)
        wait("recent folder", lambda: at(kept))


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    keep_sessions()
    exercise()
    print("Project search followed local folders and preserved detached PTY ownership.")
