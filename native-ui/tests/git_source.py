"""Exercise the GPUI source control list against a disposable Git index."""

import subprocess as sp
import unittest

import classic
from builtin_views import ProjectDesktop, added_row, copy_row, file_row, text_at
from editor import check_draft
from flow import capture, click, count, screen, wait, x


def git(*args):
    return sp.check_output(["git", *args], text=True, timeout=5)


class SourceControl(ProjectDesktop):
    def setUp(self):
        super().setUp()
        git("init", "-qb", "main")
        git("config", "user.name", "Demo")
        git("config", "user.email", "demo@example.org")
        self.source.write_text("fn base() {}\n")
        git("add", "src/main.rs")
        git("commit", "-qm", "base")
        self.source.write_text("fn staged() {}\n")

    def open_list(self):
        x("key", "ctrl+shift+g")
        wait("project commit", lambda: text_at((49, 677, 95, 708)))
        click(286, 658)  # Source Control
        wait("working file", self.list_ready)

    @staticmethod
    def list_ready():
        image = screen()
        return (
            image.getpixel((180, 698)) == classic.BACKGROUND
            and image.crop((35, 751, 106, 767)).getextrema()[1][1] > 120
            and image.crop((912, 751, 928, 767)).getextrema()[1][1] > 120
        )

    def test_stage_one_hunk_and_remove_it_from_the_index(self):
        base = "".join(f"line {n}\n" for n in range(28))
        self.source.write_text(base)
        git("commit", "-qam", "two regions")
        first = base.replace("line 0", "opening")
        both = first.replace("line 26", "closing")
        self.source.write_text(both)
        with self.project_window():
            self.open_list()
            for expected in [first, base]:
                click(65, 759)
                wait(
                    "hunk action",
                    lambda: count(classic.SELECTED, (8, 756, 110, 781)) > 250,
                )
                click(48, 768)
                wait(
                    "only the chosen hunk changed",
                    lambda expected=expected: git("show", ":src/main.rs") == expected,
                )
                wait("returned to files", self.list_ready)
            self.assertEqual(self.source.read_text(), both)
            click(380, 380)

    def test_create_and_switch_local_branch(self):
        self.source.write_text("fn base() {}\n")
        with self.project_window():
            self.open_list()
            for creating in [True, False]:
                click(309, 658)
                wait(
                    "branch list",
                    lambda: count(classic.SELECTED, (820, 680, 934, 706)) > 500,
                )
                if creating:
                    click(874, 690)
                else:
                    click(45, 719)
                wait("branch dialog", lambda: text_at((311, 394, 612, 477)))
                if creating:
                    x("type", "topic")
                    x("key", "Return")
                else:
                    x("key", "Tab", "Return")
                expected = "topic" if creating else "main"
                wait(
                    "branch changed",
                    lambda expected=expected: (
                        git("branch", "--show-current").strip() == expected
                    ),
                )
                wait("changes reloaded", self.list_ready)
            self.assertEqual(git("status", "--short"), "?? src/z.bin\n")
            click(380, 380)

    def test_blame_opens_the_commit_responsible_for_a_line(self):
        with self.project_window():
            click(142, file_row(1))
            wait("opened source", lambda: text_at((611, 137, 766, 165)))
            click(380, 380)
            x("key", "ctrl+shift+g")
            wait("project commit", lambda: text_at((49, 677, 95, 708)))
            click(400, 658)
            wait("line from HEAD", lambda: text_at((254, 677, 330, 702)))
            click(64, 688)
            copy_row(52, wait("first commit", added_row), "+fn base() {}")
            click(380, 380)

    def test_stage_refuses_unsaved_edits(self):
        with self.project_window():
            click(142, file_row(1))
            wait("opened source", lambda: text_at((611, 137, 766, 165)))
            click(670, 150)
            x("key", "ctrl+a", "x")
            check_draft("x")
            click(380, 380)
            self.open_list()
            click(918, 759)

            def error():
                colors = screen().crop((4, 840, 280, 862)).getcolors(10000)
                return sum(n for n, (r, _, b) in colors if r > 240 and r - b > 60) > 10

            wait("save or discard warning in Git", error)
            self.assertEqual(git("diff", "--cached"), "")
            self.assertEqual(self.source.read_text(), "fn staged() {}\n")
            click(670, 150)
            check_draft("x")
            click(380, 380)

    def test_stage_the_reviewed_patch_from_its_toolbar(self):
        with self.project_window():
            self.open_list()
            click(65, 759)
            copy_row(52, wait("working change", added_row), "+fn staged() {}")
            click(840, 658)
            wait(
                "reviewed path staged",
                lambda: git("diff", "--cached", "--name-only") == "src/main.rs\n",
            )
            click(380, 380)

    def test_preview_unstage_and_commit(self):
        with self.project_window():
            self.open_list()
            capture("source-control")
            click(65, 759)
            copy_row(52, wait("working change", added_row), "+fn staged() {}")
            click(286, 658)  # Back
            wait("changed file", lambda: text_at((35, 751, 106, 767)))
            click(918, 759)  # Stage only src/main.rs
            wait(
                "only this path staged",
                lambda: git("diff", "--cached", "--name-only") == "src/main.rs\n",
            )
            wait("staged changes group", lambda: text_at((90, 726, 116, 741)))
            click(918, 759)  # Unstage
            wait("index clean", lambda: git("diff", "--cached") == "")
            self.assertEqual(self.source.read_text(), "fn staged() {}\n")
            wait("unstaged changes", lambda: not text_at((90, 726, 116, 741)))
            click(918, 759)
            wait(
                "staged again",
                lambda: git("diff", "--cached", "--name-only") == "src/main.rs\n",
            )
            wait("staged file", lambda: text_at((90, 726, 116, 741)))
            click(75, 698)
            x("type", "Keep this change")
            click(868, 698)  # Commit staged
            wait("commit confirmation", lambda: text_at((311, 394, 612, 477)))
            capture("confirm-git")
            x("key", "Tab", "Return")
            wait(
                "commit message",
                lambda: git("log", "-1", "--format=%s") == "Keep this change\n",
            )
            self.assertEqual(git("status", "--short"), "?? src/z.bin\n")
            click(380, 380)


if __name__ == "__main__":
    unittest.main(verbosity=2)
