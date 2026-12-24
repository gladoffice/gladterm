"""Use the menus at the end of the Files and Editor toolbars."""

import os
import subprocess as sp
import unittest
from pathlib import Path
from unittest.mock import patch

import classic
from builtin_views import (
    ProjectDesktop,
    file_row,
    file_visible,
    hex_address,
    open_row,
    text_at,
)
from editor import check_draft, clipboard, keys
from file_browser import address, choose
from flow import click, count, screen, wait, x
from PIL import Image

FILES, EDITOR = (231, 103), (920, 110)
# The padding at the right edge of each popup, beside its rows.
FILES_POPUP, EDITOR_POPUP = (241, 150), (929, 180)


def hover(button):
    x("mousemove", *button)


def shown(popup):
    return screen().getpixel(popup) == classic.TOOLBAR


def tree_text():
    return "hello/\n└── src/\n    ├── main.rs\n    └── z.bin"


class PaneMenus(ProjectDesktop):
    def test_hover_copies_the_tree_without_taking_the_keyboard(self):
        Path(".gitignore").write_text("target/\n")
        Path("target").mkdir()
        Path("target/app").touch()
        expected = "hello/\n├── src/\n│   ├── main.rs\n│   └── z.bin\n└── .gitignore"
        with self.project_window():
            click(380, 380)
            hover(FILES)
            wait("Files menu", lambda: shown(FILES_POPUP))
            # Leave the button diagonally and stay in the popup.
            x("mousemove", 215, 119, "mousemove", 150, 140, "sleep", 0.5)
            self.assertTrue(shown(FILES_POPUP))
            x("click", 1, "mousemove", 1200, 980)
            wait("copied tree", lambda: clipboard() == expected)
            wait("notice above the tree", lambda: text_at((12, 170, 200, 190)))
            hover(FILES)
            wait("Files menu again", lambda: shown(FILES_POPUP))
            x("mousemove", 480, 395)
            wait("menu closed on leaving", lambda: not shown(FILES_POPUP))
            # The next key belongs to the terminal, see project_window.

    def test_keyboard_opens_moves_and_closes_the_files_menu(self):
        with self.project_window():
            keys("alt+m")
            wait("Files menu", lambda: shown(FILES_POPUP))
            keys("Escape")
            wait("closed by Escape", lambda: not shown(FILES_POPUP))
            keys("alt+m", "Down", "Return")
            wait("copied tree", lambda: clipboard() == tree_text())
            keys("alt+m", "Down", "Down", "Return")
            wait("collapsed", lambda: not file_visible(2))
            keys("alt+m", "Down", "Return")
            wait("still collapsed", lambda: clipboard() == tree_text())
            click(370, 340)

    def test_a_menu_stays_free_of_the_tooltip_of_its_button(self):
        with self.project_window():
            popup = (183, 111)
            # Click Create before its tooltip appears, then rest on it.
            x("mousemove", 480, 395, "mousemove", 175, 103, "sleep", 0.1, "click", 1)
            wait("Create menu", lambda: shown(popup))
            x("sleep", 1.2)
            self.assertTrue(shown(popup))
            keys("Escape")
            wait("closed by Escape", lambda: not shown(popup))
            click(380, 380)

    def test_folder_menu_copies_one_folder(self):
        with self.project_window():
            choose(0, "tree", folder=True)
            wait(
                "copied folder",
                lambda: clipboard() == "src/\n├── main.rs\n└── z.bin",
            )
            click(370, 340)

    def test_show_in_files_reveals_nested_ignored_and_outside_files(self):
        folder = Path("src/a/b")
        folder.mkdir(parents=True)
        nested = folder / "nested.txt"
        nested.write_text("nested")
        for i in range(60):
            Path(f"src/a/{i:02}.txt").touch()
        Path(".gitignore").write_text("*.txt\n")
        project = Path.cwd().parent / "other"
        (project / "lib").mkdir(parents=True)
        outside = project / "lib/.hidden.rs"
        outside.write_text("fn hidden() {}")
        sp.run(["git", "init", "-q", str(project)], check=True)

        def open_file(path):
            keys("ctrl+shift+k", "ctrl+l")
            sp.run(
                ["xclip", "-selection", "clipboard", "-i"],
                input=str(path).encode(),
                check=True,
            )
            keys("ctrl+v", "Return")
            check_draft(path.read_text())

        def show():
            keys("alt+m")
            wait("Editor menu", lambda: shown(EDITOR_POPUP))
            keys("Down", "Down", "Return")
            wait("Editor menu closed", lambda: not shown(EDITOR_POPUP))

        def selected(path):
            def copied():
                keys("ctrl+shift+c")
                return clipboard() == str(path.resolve())

            wait(f"selected {path}", copied)

        with self.project_window():
            click(142, file_row(0))  # Collapse src.
            wait("collapsed src", lambda: not file_visible(2))
            open_file(nested.resolve())
            show()
            selected(nested)
            wait(
                "selected row on screen",
                lambda: count(classic.SELECTED, (4, 165, 240, 835)) > 1500,
            )
            keys("ctrl+l", "ctrl+c")
            wait("same root", lambda: clipboard() == str(Path.cwd()))
            open_file(outside)
            show()
            selected(outside)
            keys("ctrl+l", "ctrl+c")
            wait("repository root", lambda: clipboard() == str(project.resolve()))
            address(str(Path.cwd()))
            wait("project again", lambda: file_visible(0))
            click(370, 340)

    def test_editor_menu_opens_the_folder_and_returns_focus(self):
        tools = Path.home() / "tools"
        tools.mkdir()
        opened = Path.home() / "folder"
        for name in ("xdg-open", "gio"):
            program = tools / name
            program.write_text('#!/bin/sh\nprintf "%s\\n" "$*" > "$HOME/folder"\n')
            program.chmod(0o755)
        env = {
            "PATH": f"{tools}:{os.environ['PATH']}",
            # No portal in the test. The fallback opens the folder.
            "DBUS_SESSION_BUS_ADDRESS": "unix:path=/nonexistent",
        }
        with patch.dict(os.environ, env), self.project_window():
            open_row(58, 1)
            wait("opened source", lambda: text_at((611, 137, 766, 165)))
            click(380, 380)
            click(*EDITOR)
            wait("Editor menu", lambda: shown(EDITOR_POPUP))
            keys("Up", "Return")
            wait("containing folder", opened.exists)
            self.assertIn(str(self.source.parent.resolve()), opened.read_text())
            click(*EDITOR)
            wait("Editor menu", lambda: shown(EDITOR_POPUP))
            click(*EDITOR)
            wait("closed by the button", lambda: not shown(EDITOR_POPUP))
            click(*EDITOR)
            wait("Editor menu", lambda: shown(EDITOR_POPUP))
            keys("Escape")
            wait("closed by Escape", lambda: not shown(EDITOR_POPUP))
            # Focus is back in the terminal, see project_window.

    def test_only_files_with_two_views_show_a_switch(self):
        Image.new("RGB", (240, 160), "red").save(self.source.with_name("a.png"))

        def switch():
            return count(classic.ACCENT, (820, 90, 880, 130)) > 200

        with self.project_window():
            open_row(58, 1)
            wait("Image is current", switch)
            click(838, 110)
            wait("bytes", lambda: hex_address() and switch())
            open_row(58, 2)
            wait("text without a switch", lambda: not switch())
            check_draft(self.source.read_text())
            open_row(58, 3)
            wait("bytes without a switch", lambda: hex_address() and not switch())
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
