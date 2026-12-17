"""Drive the GPUI file editors against real files in a private project."""

import os
import subprocess as sp
import unittest
from pathlib import Path

from builtin_views import (
    ProjectDesktop,
    capture_view,
    check_hex,
    file_row,
    hex_address,
    menu,
    text_at,
)
from crash import title
from editor import check_draft, clipboard, keys
from flow import click, count, screen, wait


def toolbar():
    return screen().crop((887, 91, 934, 115))


def error_message():
    return text_at((589, 840, 922, 862))


def paste(text):
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=text.encode(), check=True)
    keys("ctrl+a", "ctrl+v")


class FileEdit(ProjectDesktop):
    def edit(self, row, ready):
        click(58, file_row(row))
        wait("file editor", ready)
        self.clean = toolbar()

    def edit_code(self):
        self.edit(1, lambda: count((136, 200, 255), (612, 122, 818, 145)))

    def done(self):
        wait("editor finished saving", lambda: toolbar() == self.clean)
        click(380, 380)

    def discard(self):
        dirty = toolbar()
        click(907, 104)  # Discard
        wait("discard confirmation", lambda: toolbar() != dirty)
        click(830, 104)  # Discard edits
        wait(
            "discarded changes",
            lambda: text_at((611, 126, 807, 152)) and not error_message(),
        )
        click(670, 140)
        check_draft(self.source.read_text())
        click(380, 380)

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
            check_draft(updated)
            keys("ctrl+End", "a", "ctrl+s")
            wait(
                "editing continues after save",
                lambda: self.source.read_text() == updated + "a",
            )
            self.done()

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
            keys("Right")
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
            check_hex("00 41 47 6C 61 64 21 21")
            self.done()

    def save_guarded_file(self):
        wait("unsaved edit warning", error_message)
        keys("ctrl+s")  # The editor must regain keyboard focus.
        wait("protected edits saved", lambda: self.source.read_text() == "fn kept() {}")
        check_draft("fn kept() {}")
        self.done()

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

    def test_switching_to_hex_retains_dirty_code_and_detects_conflicting_save(self):
        original = self.source.read_bytes()
        with self.project_window():
            self.edit_code()
            paste("fn local() {}")
            click(380, 380)
            menu("x")
            wait("Hex opens the saved bytes", hex_address)
            keys("4", "1", "ctrl+s")
            updated = b"A" + original[1:]
            wait("saved Hex", lambda: self.source.read_bytes() == updated)
            click(604, 68)
            wait(
                "Code restored",
                lambda: text_at((611, 126, 766, 152)) and not hex_address(),
            )
            check_draft("fn local() {}")
            keys("ctrl+s")
            wait("Code detects changed file", error_message)
            self.assertEqual(self.source.read_bytes(), updated)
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


if __name__ == "__main__":
    unittest.main(verbosity=2)
