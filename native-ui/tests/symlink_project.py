"""Preview and trash a file after opening a project through a symlink."""

import os
import subprocess as sp
from contextlib import closing
from pathlib import Path

from builtin_views import file_row, file_visible, text_at
from crash import window
from file_moves import review_trash
from flow import CLI, ROOT, Connection, click, screen, wait, x

from tests.processes import wait_for_service


def exercise(api, source):
    wait(
        "interactive shell",
        lambda: "bracketed" in api.call("poll", id=1, after=0, wait=0)["modes"],
    )
    x("key", "ctrl+shift+b")
    wait("file in the linked project", lambda: file_visible(0))
    click(92, file_row(0))
    wait("opened source", lambda: text_at((290, 137, 440, 165)))
    review_trash(0)
    x("key", "Tab", "Return")  # Move to Trash
    wait("file in Trash", lambda: not source.exists())
    trashed = Path.home() / ".local/share/Trash/files" / source.name
    assert trashed.read_text() == "fn linked() {}\n"


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    home = Path.home()
    (home / "real").mkdir()
    source = home / "real/main.rs"
    source.write_text("fn linked() {}\n")
    link = home / "link"
    link.symlink_to("real")
    control = home / f"gladterm-{os.getuid()}/control"
    env = dict(os.environ, SHELL="/bin/bash")
    with sp.Popen([CLI[0], "serve"], cwd=home, env=env) as daemon:
        try:
            wait_for_service(daemon, control)
            with (
                closing(Connection(str(control))) as api,
                window(cli=[CLI[0], "open", "--cd", link]),
            ):
                try:
                    exercise(api, source)
                except Exception:
                    screen().save(ROOT / "native-ui/target/failed-symlink-project.png")
                    raise
        finally:
            daemon.terminate()
    print("Previewed and trashed a file in a symlinked project.")
