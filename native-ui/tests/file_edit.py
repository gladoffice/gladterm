"""Drive the GPUI file editors against real files in a private project."""

import os
import subprocess as sp
import unittest
from pathlib import Path

from builtin_views import (
    ProjectDesktop,
    capture_view,
    copy_row,
    file_row,
    hex_address,
    text_at,
)
from crash import title
from editor import check_draft, clipboard, keys
from flow import click, count, screen, wait


def toolbar():
    return screen().crop((887, 91, 934, 115))


def preview():
    # Edit has the selected button background only when a file is loaded.
    return count((28, 62, 84), (790, 91, 820, 116)) > 250


def error_message():
    return text_at((589, 840, 922, 862))


def paste(text):
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=text.encode(), check=True)
    keys("ctrl+a", "ctrl+v")


class FileEdit(ProjectDesktop):
    def edit(self, row, ready):
        click(58, file_row(row))
        wait("file preview", ready)
        click(810, 104)  # Edit
        wait("editor toolbar", lambda: not preview())
        self.clean = toolbar()

    def edit_code(self):
        self.edit(1, lambda: count((136, 200, 255), (612, 122, 818, 145)))

    def done(self):
        wait("editor finished saving", lambda: toolbar() == self.clean)
        click(907, 104)
        wait("preview reloaded", preview)

    def discard(self):
        dirty = toolbar()
        click(907, 104)  # Discard
        wait("discard confirmation", lambda: toolbar() != dirty)
        click(830, 104)  # Discard edits
        wait("preview reloaded", preview)

    def test_code_paste_undo_save(self):
        original = self.source.read_text()
        updated = 'fn hello() {\n    println!("你好，世界");\n}\n'
        with self.project_window():
            self.edit_code()
            paste(updated)
            keys("ctrl+z")
            check_draft(original)
            keys("ctrl+y")
            wait(
                "highlighted function",
                lambda: count((136, 200, 255), (585, 124, 830, 172)),
            )
            capture_view("edit-code")
            self.assertEqual(self.source.read_text(), original)
            keys("ctrl+s")
            wait("saved Unicode code", lambda: self.source.read_text() == updated)
            self.done()
            copy_row(670, 154, updated.splitlines()[1])

    def test_reselecting_code_tab_keeps_input_in_the_editor(self):
        with self.project_window():
            self.edit_code()
            click(604, 68)  # Code dock tab
            keys("ctrl+a", "k", "ctrl+s")
            wait("editor receives input", lambda: self.source.read_text() == "k")
            self.done()

    def test_hex_overwrite_undo_save(self):
        path = Path("src/z.bin")
        original = path.read_bytes()
        with self.project_window():
            self.edit(2, hex_address)
            wait(
                "selected first byte",
                lambda: count((56, 189, 248), (640, 122, 675, 149)) > 150,
            )
            click(679, 133)
            keys("4", "1", "ctrl+z", "ctrl+c")
            wait("undo restores the entire byte", lambda: clipboard() == "FF")
            keys("ctrl+y", "shift+Right", "ctrl+c")
            wait("two selected bytes", lambda: clipboard() == "41 47")
            capture_view("edit-hex")
            self.assertEqual(path.read_bytes(), original)
            keys("ctrl+s")
            wait(
                "one overwritten byte",
                lambda: path.read_bytes() == b"\x00A" + original[2:],
            )
            self.done()
            copy_row(667, 132, "00000000  00 41 47 6c 61 64 21 21  .AGlad!!")

    def save_guarded_file(self):
        wait("unsaved edit warning", error_message)
        keys("ctrl+s")  # The editor must regain keyboard focus.
        wait("protected edits saved", lambda: self.source.read_text() == "fn kept() {}")
        self.done()
        copy_row(670, 132, "fn kept() {}")

    def test_dirty_file_survives_file_change_and_last_tab_close(self):
        with self.project_window():
            self.edit_code()
            paste("fn kept() {}")
            click(58, file_row(2))  # A different file
            wait("blocked file change", error_message)
            click(185, 31)  # Last tab's close button
            self.save_guarded_file()

    def test_dirty_file_survives_end_all(self):
        with self.project_window() as wid:
            self.edit_code()
            paste("fn kept() {}")
            click(407, 323)  # Use terminal shortcuts while the draft is open.
            keys("ctrl+shift+o")
            title(wid, "Sessions")
            keys("alt+Delete")
            title(wid, "End all")
            keys("y")
            title(wid, f"Session {self.sid}")
            self.save_guarded_file()

    def test_save_refuses_to_drop_extended_attributes(self):
        original = self.source.read_bytes()
        os.setxattr(self.source, "user.review", b"keep")
        with self.project_window():
            self.edit_code()
            keys("ctrl+a", "a", "b", "ctrl+s")
            wait("metadata warning", error_message)
            self.assertEqual(self.source.read_bytes(), original)
            self.assertEqual(os.getxattr(self.source, "user.review"), b"keep")
            check_draft("ab")
            self.discard()

    def test_external_change_preserves_both_versions_until_discard(self):
        with self.project_window():
            self.edit_code()
            paste("fn local() {}")
            keys("Return")
            self.source.write_text("fn external() {}\n")
            keys("ctrl+s")
            wait("save conflict", error_message)
            check_draft("fn local() {}\n")
            self.assertEqual(self.source.read_text(), "fn external() {}\n")
            self.discard()
            copy_row(670, 132, "fn external() {}")


if __name__ == "__main__":
    unittest.main(verbosity=2)
