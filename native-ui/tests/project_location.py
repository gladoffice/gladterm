"""Use active and detached PTY folders for project files and local conversations."""

import os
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
        keys("ctrl+l", "ctrl+c", "Return")
        return clipboard() == str(folder)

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
        keys("Return", "alt+Down", "Home", "Down", "Return")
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
        keys("alt+Down", "Home", "Down", "Down", "Down", "Return")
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
        keys("alt+Down", "Home", "Down", "Down", "Down", "Down", "Return")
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
        assert not any(s["controlled"] for s in api.call("list")["sessions"])


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    keep_sessions()
    exercise()
    print("Project search followed local folders and preserved detached PTY ownership.")
