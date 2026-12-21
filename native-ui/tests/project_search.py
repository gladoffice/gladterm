"""Find real project files and navigate to unsaved Editor text via the desktop."""

import unittest
from pathlib import Path

from builtin_views import ProjectDesktop, text_at
from editor import check_draft, clipboard, keys
from flow import click, paste, title, wait, x


def search(wid, folder, query, *toggles):
    keys("ctrl+alt+f")
    title(wid, "Project search")
    keys("ctrl+l")
    paste(str(folder))
    keys("Tab", *toggles, "ctrl+a")
    paste(query)


def jump(wid, file):
    # The search runs on workers. A copy yields the absolute path once the
    # matching result arrives, even if the Editor has no open document yet.
    def selected():
        keys("ctrl+shift+c")
        return clipboard() == str(file.absolute())

    wait("selected matching file", selected)
    keys("Return")
    wait(
        "search result in the Editor",
        lambda: (
            x("getwindowname", wid) != "GladTerm · Project search"
            and text_at((630, 137, 780, 165))
        ),
    )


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
