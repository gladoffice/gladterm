"""Find real project files and navigate to unsaved Editor text via the desktop."""

import re
import unittest
from pathlib import Path

import classic
from builtin_views import ProjectDesktop, text_at
from editor import check_draft, clipboard, keys
from flow import (
    area,
    click,
    dividers,
    double_click,
    editor_at_right,
    paste,
    return_to_main,
    title,
    wait,
    x,
)


def search(wid, folder, query, *toggles):
    keys("ctrl+alt+f")
    title(wid, "File")
    keys("ctrl+l")
    # Queue literal path keystrokes so pasting the query can't replace
    # a folder clipboard request while the search window is still opening.
    x("type", "--delay", "4", str(folder))
    keys("Tab", *toggles, "ctrl+a")
    paste(query)


def jump(wid, file):
    # The search runs on workers. A copy yields the absolute path once the
    # matching result arrives, even if the Editor has no open document yet.
    def selected():
        keys("ctrl+shift+c")
        return clipboard() == str(file.absolute())

    wait("selected matching file", selected)
    # The file opens in the main window. Search stays until it is closed.
    keys("Return", "Escape")
    return_to_main(wid)
    if 574 not in dividers():
        editor_at_right()
    wait("search result in the Editor", lambda: text_at((630, 137, 780, 165)))


class ProjectSearch(ProjectDesktop):
    def test_regex_jumps_to_utf8_offset_and_unsaved_document_supersedes_disk(self):
        original = "fn main() {}\ntoken1\nToken2b\n// 中文 Token34\n"
        self.source.write_text(original)
        with self.project_window() as wid:
            search(wid, Path.cwd(), r"Token\d+", "alt+c", "alt+w", "alt+r")
            jump(wid, self.source)
            keys("shift+End", "ctrl+c")
            wait("whole word on the fourth line", lambda: clipboard() == "Token34")
            paste("LocalDraft")
            keys("ctrl+Home")
            self.assertEqual(self.source.read_text(), original)
            search(wid, Path.cwd(), "LocalDraft")
            jump(wid, self.source)
            keys("shift+End", "ctrl+c")
            wait("unsaved text at search result", lambda: clipboard() == "LocalDraft")
            keys("ctrl+s")
            wait(
                "saved the same document after searching",
                lambda: (
                    self.source.read_text() == original.replace("Token34", "LocalDraft")
                ),
            )
            click(380, 380)

    def test_preview_cancel_apply_and_undo_across_files_with_conflict(self):
        name_only = Path("src/tag5.txt")
        name_only.write_text("unchanged\n")
        second = Path("src/note.txt")
        conflict = Path("edited.txt")
        self.source.write_text("tag7 tag8\n")
        second.write_text("tag3\n")
        conflict.write_text("tag1\n")
        with self.project_window() as wid:
            search(wid, Path.cwd(), r"tag(\d)", "alt+r")

            def found():
                keys("ctrl+shift+c")
                return clipboard() != r"tag(\d)"

            # The query must be pasted before the clipboard changes again.
            wait("first results", found)
            keys("alt+e")
            paste(r"name_$1")

            def preview():
                keys("ctrl+Return", "ctrl+shift+c")
                text = clipboard()
                new = "+ name_7 name_8", "+ name_3", "+ name_1"
                return all(line in text for line in new)

            wait("review of all edits", preview)
            keys("Escape")
            self.assertEqual(self.source.read_text(), "tag7 tag8\n")
            self.assertEqual(second.read_text(), "tag3\n")
            paste("comment")
            keys("ctrl+a")
            paste(r"name_$1")
            wait("second preview", preview)
            conflict.write_text("external edit\n")
            keys("ctrl+shift+Return")
            wait(
                "replacements saved",
                lambda: (
                    self.source.read_text() == "name_7 name_8\n"
                    and second.read_text() == "name_3\n"
                ),
            )
            self.assertEqual(conflict.read_text(), "external edit\n")
            self.assertEqual(name_only.read_text(), "unchanged\n")

            def refused():
                keys("ctrl+shift+c")
                return re.search(r"edited\.txt \S", clipboard())

            wait("reason for the conflict", refused)

            def undo():
                keys("ctrl+z")
                return (
                    self.source.read_text() == "tag7 tag8\n"
                    and second.read_text() == "tag3\n"
                )

            wait("undo saved files", undo)
            self.assertEqual(conflict.read_text(), "external edit\n")
            keys("Escape", "Escape")
            return_to_main(wid)
            click(380, 380)

    def test_a_double_click_on_replace_all_does_not_undo_it(self):
        self.source.write_text("tag7\n")
        with self.project_window() as wid:
            search(wid, Path.cwd(), "tag7")

            def found():
                keys("ctrl+shift+c")
                return clipboard() != "tag7"

            wait("results", found)
            keys("alt+e")
            paste("name_7")

            def preview():
                keys("ctrl+Return", "ctrl+shift+c")
                return "+ name_7" in clipboard()

            wait("review", preview)
            left, top, right, bottom = wait(
                "Replace all", lambda: area(classic.ACCENT, (46, 60, 894, 400))
            )
            double_click((left + right) // 2, (top + bottom) // 2, 300)
            self.assertEqual(self.source.read_text(), "name_7\n")
            keys("Escape", "Escape")
            return_to_main(wid)
            click(380, 380)

    def test_default_search_lists_names_then_contents_and_can_hide_contents(self):
        target = Path("src/name_and_body.txt")
        target.write_text("just a file name\n")
        self.source.write_text("// name_and_body\n")
        with self.project_window() as wid:
            search(wid, Path.cwd(), "name_and_body")

            def copied(path):
                keys("ctrl+shift+c")
                return clipboard() == str(path.absolute())

            wait("filename first", lambda: copied(target))

            def next_result(path):
                keys("Down")
                return copied(path)

            wait("second result is matching text", lambda: next_result(self.source))
            keys("alt+1")
            wait("only filenames", lambda: copied(target))
            self.assertTrue(next_result(target))
            keys("alt+1")
            wait("matching text restored", lambda: next_result(self.source))
            jump(wid, self.source)
            keys("shift+End", "ctrl+c")
            wait("selected matching line", lambda: clipboard() == "name_and_body")
            click(380, 380)

    def test_filename_glob_respects_selected_folder_and_opens_result(self):
        target = Path("src/note.md")
        target.write_text("In the selected folder\n")
        Path("other.md").write_text("Outside the selected folder\n")
        with self.project_window() as wid:
            search(wid, target.absolute().parent, "*.md", "alt+1")
            jump(wid, target)
            check_draft(target.read_text())
            click(380, 380)


if __name__ == "__main__":
    unittest.main(verbosity=2)
