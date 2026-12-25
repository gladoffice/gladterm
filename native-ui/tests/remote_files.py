"""Open a desktop SFTP location and use it as the file search root."""

import os
import unittest
from pathlib import Path

import classic
from builtin_views import ProjectDesktop, src_folder, text_at
from editor import clipboard, keys
from flow import click, paste, screen, title, wait
from project_search import jump


def exercise(desktop, folder, backing):
    target = folder / "test.rs"
    original = backing / target.name
    original.write_text("fn main() {}\n// remote_target\n")
    desktop.source.write_text("// remote_target\n")
    with desktop.project_window() as wid:
        click(28, 143)
        wait(
            "mounted folder row",
            # The label can be a path of any letters. Left of it is only the menu.
            lambda: (
                screen().getpixel((18, 290)) == classic.TOOLBAR
                and text_at((25, 282, 200, 298))
            ),
        )
        keys("Down", "End", "Return")
        # The host has a row of its own above the address.
        wait(
            "mounted project",
            lambda: text_at((49, 198, 124, 214)) and not src_folder(),
        )
        keys("ctrl+l", "ctrl+c")
        wait("mounted folder address", lambda: clipboard() == str(folder))
        keys("Escape", "ctrl+alt+f")
        title(wid, "File")
        paste("remote_target")
        jump(wid, target)
        keys("shift+End", "ctrl+c")
        wait("matched text", lambda: clipboard() == "remote_target")
        paste("changed_on_mount")
        keys("ctrl+s")
        wait("saved", lambda: "changed_on_mount" in original.read_text())
        desktop.assertEqual(desktop.source.read_text(), "// remote_target\n")
        click(380, 380)


class MountedFolders(ProjectDesktop):
    def test_select_search_and_edit_mounted_folder(self):
        # The private desktop has a GVfs tree with real files. No credentials,
        # external hosts or system mounts are needed to run this case.
        gvfs = Path(os.environ["XDG_RUNTIME_DIR"]) / "gvfs"
        folder = gvfs / "sftp:host=workstation,user=dev"
        folder.mkdir(parents=True)
        exercise(self, folder, folder)


if __name__ == "__main__":
    unittest.main(verbosity=2)
