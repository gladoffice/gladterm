"""Manage isolated indexes from Settings, then search the same files."""

import json
import os
import subprocess as sp
from pathlib import Path

import classic
from accessibility import accessibility_bus, descendants
from crash import serve, shell, window
from editor import keys
from file_index import find, open_scope
from flow import count, paste, return_to_main, title, wait
from settings_files import wait_for_form

import gi  # isort: skip

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib


def spoken(text):
    """Whether a screen reader finds this text in a window."""
    while GLib.MainContext.default().iteration(False):
        pass
    try:
        nodes = descendants(Atspi.get_desktop(0))
        return any(text in (node.get_name() or "") for node in nodes)
    except GLib.Error as error:
        # A page can change while the tree is read.
        if error.domain != "atspi_error":
            raise
        return False


def exercise():
    home = Path.home()
    root = home / "my workspace"
    excluded = root / "notes"
    excluded.mkdir(parents=True)
    file = root / "窗口.rs"
    file.write_text("body stays on disk")
    private = excluded / "example.txt"
    private.write_text("other content")
    state = home / ".local/state/gladterm"
    names = state / "name-index"
    contents = state / "content-index"
    policy = state / "index-manager/policy.json"

    def automatic():
        return policy.exists() and json.loads(policy.read_text())["automatic"]

    def open_settings(wid, search=False):
        keys("ctrl+comma")
        title(wid, "Settings")
        if search:
            keys("ctrl+f")
            paste("Excluded folders")
            keys("Return")
        else:
            keys("ctrl+0")
        wait_for_form("10")
        wait(
            "folder controls",
            lambda: count(classic.CONTROL, (220, 180, 932, 650)) > 3000,
        )

    with serve() as (_, api):
        shell(api)
        with window(1) as wid:
            title(wid, "Session 1")
            open_settings(wid)
            assert not (policy.exists() or names.exists() or contents.exists())
            paste(str(root))
            keys("alt+b")
            wait("build name index", lambda: any(names.glob("*.paths")))
            (snapshot,) = names.glob("*.paths")
            assert b"example.txt" in snapshot.read_bytes()
            keys("alt+2", "alt+b", "Escape")
            assert not contents.exists()
            keys("alt+b", "Tab", "Return")
            wait("approve content index", lambda: any(contents.glob("*.paths")))
            (fingerprints,) = contents.glob("*.paths")
            assert file.read_bytes() not in fingerprints.read_bytes()

            def files():
                """The number of files in the content index, after its format."""
                return int.from_bytes(fingerprints.read_bytes()[8:16], "little")

            assert files() == 2

            keys("alt+a")
            wait("enable automatic updates", automatic)
            keys("alt+a")
            wait("disable automatic updates", lambda: not automatic())

            sp.run(
                ["xclip", "-selection", "clipboard", "-i"],
                input=str(excluded).encode(),
                check=True,
            )
            keys("alt+v", "Tab", "Return")
            wait(
                "exclude folder and rebuild parent",
                lambda: (
                    json.loads(policy.read_text())["excluded"] == [str(excluded)]
                    and fingerprints.exists()
                    and files() == 1
                    and snapshot.exists()
                    and b"example.txt" not in snapshot.read_bytes()
                ),
            )
            assert file.name.encode() in snapshot.read_bytes()
            wait(
                "selected content index",
                lambda: count(classic.SELECTED, (220, 400, 932, 680)) > 5000,
            )
            # Each refusal says its own reason and does not blame the state directory.
            link = home / "link"
            link.symlink_to(root)
            for folder, reason in (
                (excluded, f"{excluded} is excluded. Remove it from Excluded folders"),
                (link, "Choose the folder itself, not a link to it."),
            ):
                paste(str(folder))
                keys("alt+1", "alt+b")
                wait(reason, lambda reason=reason: spoken(reason))
                assert not spoken("Check your state directory")
            keys("Escape")
            return_to_main(wid)
            open_scope(wid, root)
            keys("alt+x")
            find("body stays", file)
            keys("Escape")
            title(wid, "Session 1")

            open_settings(wid, search=True)
            paste(str(root))
            keys("alt+2", "alt+d")
            wait("delete only the content index", lambda: not fingerprints.exists())
            assert snapshot.exists()
            keys("alt+1", "alt+d")
            wait("delete the name index", lambda: not snapshot.exists())
            assert file.read_text() == "body stays on disk"
            assert private.read_text() == "other content"
            keys("Escape")
            return_to_main(wid)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    bus = accessibility_bus()
    Atspi.init()
    try:
        exercise()
    finally:
        Atspi.exit()
        bus.down()
