"""Exercise the GPUI source control list against a disposable Git index."""

import os
import subprocess as sp
import unittest
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path
from threading import Event
from time import sleep

import classic
from automation import APP, BASH
from builtin_views import (
    ProjectDesktop,
    added_row,
    committed_row,
    copy_row,
    open_row,
    text_at,
)
from cli import Cli
from crash import window
from editor import check_draft, check_kept_draft, clipboard, keys
from file_browser import dialog_error
from file_edit import paste
from flow import (
    capture,
    child_window,
    click,
    count,
    hold_reader,
    screen,
    wait,
    x,
)
from hosts import local_service
from launch_menu import hover_panes
from workspace import send, title


def git(*args):
    return sp.check_output(["git", *args], text=True, timeout=5)


def held_git():
    """Two functions that make Git wait in a file it reads, and let it go on."""
    held, plain, exclude = (Path(".git", n) for n in ("held", "plain", "info/exclude"))
    os.mkfifo(held)
    plain.touch()
    exclude.parent.mkdir(exist_ok=True)

    def hold():
        os.link(held, ".git/next")
        Path(".git/next").replace(exclude)

    def release():
        with hold_reader(held):
            plain.replace(exclude)

    return hold, release


def staged():
    return git("diff", "--cached", "--name-only") == "src/main.rs\n"


@contextmanager
def clicking(xpos, ypos):
    """Click like a double click that does not end before the block does."""
    done = Event()

    def click_on():
        while not done.wait(0.1):
            x("click", 1)

    x("mousemove", xpos, ypos)
    with ThreadPoolExecutor() as pool:
        clicks = pool.submit(click_on)
        try:
            yield
        finally:
            done.set()
        clicks.result()
    x("mousemove", 1200, 980, "sleep", 0.4)  # The next click is a new one.


def selected_path():
    # The clipboard must not still hold the path that was copied before.
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"-", check=True)
    keys("ctrl+l", "ctrl+c", "Escape")
    for _ in range(20):
        if (path := clipboard()) != "-":
            break
        sleep(0.05)
    return path


def repository_path():
    click(591, 701)
    return selected_path()


def enter_path(folder):
    keys("ctrl+l")
    x("type", str(folder))
    keys("Return")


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
        wait("project commit", lambda: text_at((49, 735, 95, 766)))
        click(286, 658)  # Source Control
        wait("working file", self.list_ready)

    @staticmethod
    def list_ready():
        image = screen()
        return (
            image.getpixel((180, 756)) == classic.UI["input"]
            and image.crop((35, 809, 106, 825)).getextrema()[1][1] > 120
            and image.crop((912, 809, 928, 825)).getextrema()[1][1] > 120
        )

    def test_git_without_files_tracks_the_active_shell_and_a_selected_session(self):
        other = Path.cwd().parent / "two"
        git("init", "-qb", "main", str(other))
        with local_service(), window(cli=[APP, "open", "--", *BASH]) as wid:
            title(wid, "Session 1")
            keys("ctrl+shift+g")
            wait("project commit", lambda: text_at((49, 735, 95, 766)))
            # Reading an empty clipboard would end the first wait too early.
            sp.run(["xclip", "-selection", "clipboard"], input=b"-", check=True)

            click(332, 356)
            send("cd ../two")
            wait(
                "Git follows cd without Files", lambda: repository_path() == str(other)
            )
            click(332, 356)
            keys("ctrl+shift+t")
            title(wid, "Session 2")
            send(f"cd {Path.cwd()}")
            wait(
                "Git follows the selected tab",
                lambda: repository_path() == str(Path.cwd()),
            )
            click(591, 701)
            x("sleep", 0.6)  # The service lists its sessions.
            keys("Down", "Down", "Down", "Return")
            wait(
                "Git follows Session 1 in the background",
                lambda: repository_path() == str(other),
            )
            self.assertEqual(x("getwindowname", wid), "GladTerm · Session 2")

    def test_git_can_follow_a_specific_files_pane_in_another_window(self):
        other = Path.cwd().parent / "another"
        git("init", "-qb", "main", str(other))
        # A window that attached to a session takes no commands.
        cli = [APP, "open", "--cd", Path.cwd(), "--", *BASH]
        with local_service(), window(cli=cli) as wid:
            keys("ctrl+shift+b", "ctrl+shift+g")
            wait("project commit", lambda: text_at((49, 735, 95, 766)))
            hover_panes()
            click(380, 164)
            click(260, 73)
            child = child_window(wid, "Files")
            enter_path(other)

            wait(
                "other window is in the second repository",
                lambda: selected_path() == str(other),
            )
            x("windowraise", wid, "windowfocus", wid)
            click(591, 701)
            wait("first repository", lambda: selected_path() == str(Path.cwd()))
            # Only a command follows a certain Files pane.
            cli = Cli(None, wid)
            windows = [w["window"] for w in cli.json("window", "list")["windows"]]
            shown = {
                view["folder"]: (view["view"], window)
                for window in windows
                for view in cli.json("file", "views", "--window", window)["views"]
            }
            number, own = shown[str(other)][0], shown[str(Path.cwd())][1]
            cli.text("git", "follow", "files", "--files", number, "--window", own)
            click(591, 701)
            wait(
                "Git follows Files 2 across windows",
                lambda: selected_path() == str(other),
            )
            x("windowraise", child, "windowfocus", child)
            enter_path(Path.cwd() / "src")
            wait(
                "new folder in Files 2",
                lambda: selected_path() == str(Path.cwd() / "src"),
            )
            x("windowraise", wid, "windowfocus", wid)
            click(591, 701)
            wait(
                "Git received the next folder change",
                lambda: selected_path() == str(Path.cwd()),
            )
            click(380, 380)

    def test_git_auto_switches_between_the_last_used_files_panes(self):
        other = Path.cwd().parent / "another"
        git("init", "-qb", "main", str(other))
        with self.project_window():
            keys("ctrl+shift+g")
            wait("project commit", lambda: text_at((49, 735, 95, 766)))
            wait("same repository", lambda: repository_path() == str(Path.cwd()))
            hover_panes()
            click(220, 122)
            click(260, 73)
            enter_path(other)
            wait("second Files pane", lambda: repository_path() == str(other))
            click(150, 141)
            wait("back to the first tree", lambda: repository_path() == str(Path.cwd()))
            click(810, 141)
            wait("back to the second tree", lambda: repository_path() == str(other))
            click(400, 380)

    def test_git_follows_files_until_a_folder_is_pinned(self):
        other = Path.cwd().parent / "another"
        git("init", "-qb", "main", str(other))
        with self.project_window():
            keys("ctrl+shift+g")
            wait("project commit", lambda: text_at((49, 735, 95, 766)))

            def folder(path):
                click(150, 146)
                enter_path(path)

            folder(other)
            wait(
                "Git follows another Files folder",
                lambda: repository_path() == str(other),
            )
            x("type", str(Path.cwd() / "src"))
            keys("Return")
            wait(
                "Git resolves the repository root",
                lambda: repository_path() == str(Path.cwd()),
            )
            folder(Path.cwd())
            folder(other)
            click(286, 658)
            wait("fixed repository still has its working file", self.list_ready)
            click(918, 817)
            wait(
                "only the chosen repository changed",
                lambda: git("diff", "--cached", "--name-only") == "src/main.rs\n",
            )
            self.assertEqual(git("-C", str(other), "status", "--short"), "")
            click(380, 380)

    def test_commit_draft_keeps_the_reviewed_repository(self):
        other = Path.cwd().parent / "other"
        git("init", "-qb", "main", str(other))
        with self.project_window() as wid:
            self.open_list()
            click(75, 756)
            x("type", "Keep this")
            # A canceled dialog returns the keyboard to the message.
            x("mousemove", 106, 26, "click", 3, "sleep", 0.5, "key", "Down", "Return")
            title(wid, "Rename tab")
            x("key", "Escape")
            wait("dialog closed", lambda: "Rename" not in x("getwindowname", wid))
            x("type", " draft")
            click(150, 146)
            enter_path(other)
            wait(
                "repository switch paused above the draft",
                lambda: (
                    text_at((15, 742, 127, 767))
                    and screen().getpixel((180, 790)) == classic.UI["input"]
                ),
            )
            click(75, 790)
            check_draft("Keep this draft")
            wait("same repository", lambda: repository_path() == str(Path.cwd()))
            click(380, 380)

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
                click(65, 817)
                wait(
                    "hunk action",
                    lambda: count(classic.SELECTED, (8, 814, 110, 836)) > 250,
                )
                click(48, 826)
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
                    lambda: count(classic.SELECTED, (820, 738, 934, 764)) > 500,
                )
                if creating:
                    click(874, 748)
                else:
                    click(45, 777)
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

    def test_switch_branch_with_the_keyboard_asks_first(self):
        self.source.write_text("fn base() {}\n")
        git("branch", "topic")
        with self.project_window():
            self.open_list()
            click(309, 658)
            wait(
                "branch list",
                lambda: count(classic.SELECTED, (820, 738, 934, 764)) > 500,
            )
            for answer in [["Escape"], ["Tab", "Return"]]:
                keys("End", "Return")
                wait("branch dialog", lambda: text_at((311, 394, 612, 477)))
                self.assertEqual(git("branch", "--show-current"), "main\n")
                x("key", *answer)
            wait("branch", lambda: git("branch", "--show-current") == "topic\n")
            wait("changes reloaded", self.list_ready)
            click(380, 380)

    def test_an_open_list_marks_the_branch_that_another_program_chose(self):
        git("branch", "topic")

        def current(top):
            return count(classic.SELECTED, (200, top, 700, top + 16)) > 7000

        with self.project_window():
            self.open_list()
            click(309, 658)
            wait(
                "branch list",
                lambda: count(classic.SELECTED, (820, 738, 934, 764)) > 500,
            )
            wait("main is marked", lambda: current(762) and not current(788))
            git("switch", "-q", "topic")
            wait("topic is marked", lambda: current(788) and not current(762))
            click(380, 380)

    def test_blame_opens_the_commit_responsible_for_a_line(self):
        with self.project_window():
            open_row(142, 1)
            wait("opened source", lambda: text_at((611, 137, 766, 165)))
            click(380, 380)
            x("key", "ctrl+shift+g")
            wait("project commit", lambda: text_at((49, 735, 95, 766)))
            click(400, 658)
            wait("line from HEAD", lambda: text_at((254, 735, 330, 760)))
            click(64, 746)
            copy_row(52, wait("first commit", committed_row), "+fn base() {}")
            click(380, 380)

    def test_stage_refuses_unsaved_edits(self):
        with self.project_window():
            open_row(142, 1)
            wait("opened source", lambda: text_at((611, 137, 766, 165)))
            click(670, 150)
            x("key", "ctrl+a", "x")
            check_draft("x")
            click(380, 380)
            self.open_list()
            click(918, 817)

            def error():
                colors = screen().crop((4, 840, 280, 862)).getcolors(10000)
                return sum(n for n, (r, _, b) in colors if r > 240 and r - b > 60) > 10

            wait("save or discard warning in Git", error)
            self.assertEqual(git("diff", "--cached"), "")
            self.assertEqual(self.source.read_text(), "fn staged() {}\n")
            click(670, 150)
            check_kept_draft("x")
            click(380, 380)

    def test_saving_another_file_keeps_the_open_patch(self):
        other = self.source.with_name("other.rs")
        other.write_text("fn other() {}\n")
        with self.project_window():
            open_row(142, 2)
            wait("opened other file", lambda: text_at((611, 137, 766, 165)))
            click(380, 380)
            self.open_list()
            click(65, 817)
            wait("working change", committed_row)
            click(670, 150)
            paste("fn saved() {}")
            keys("ctrl+s")
            wait("other file saved", lambda: other.read_text() == "fn saved() {}")
            x("sleep", 1)
            self.assertTrue(added_row(), "patch still open")
            click(286, 658)  # Back
            wait("changed files", self.list_ready)
            click(918, 817)
            wait(
                "reloaded list can stage",
                lambda: git("diff", "--cached", "--name-only") == "src/main.rs\n",
            )
            click(380, 380)

    def test_stage_the_reviewed_patch_from_its_toolbar(self):
        with self.project_window():
            self.open_list()
            click(65, 817)
            copy_row(52, wait("working change", committed_row), "+fn staged() {}")
            # The button stands between the name of the file and the branch.
            tools = screen().crop((310, 648, 880, 668)).getchannel("G")
            right = tools.point(lambda v: 255 if v > 115 else 0).getbbox()[2]
            click(310 + right - 6, 658)
            wait(
                "reviewed path staged",
                lambda: git("diff", "--cached", "--name-only") == "src/main.rs\n",
            )
            click(380, 380)

    def test_a_refused_change_loads_what_happened_meanwhile(self):
        hold, release = held_git()
        cli = [APP, "open", "--cd", Path.cwd(), "--", *BASH]
        with local_service(), window(cli=cli) as wid:
            keys("ctrl+shift+b")
            self.open_list()
            commands = Cli(None, wid)

            def view():
                return commands.json("git", "views")["views"][0]

            other = Path("other.txt").resolve()
            other.write_text("a\n")
            hold()
            try:
                click(918, 817)  # Stage
                wait("Git runs", lambda: view()["loading"])
                commands.json("file", "open", other, "--keep")
                commands.json("editor", "insert", "b\n", "--end", "--file", other)
                commands.json("editor", "save", other)
                self.assertTrue(view()["loading"] and view()["visible"])
            finally:
                release()

            def loaded():
                now = view()
                paths = [file["path"] for file in now["files"]]
                return not now["loading"] and "other.txt" in paths

            wait("list with the other file", loaded)
            self.assertEqual(git("diff", "--cached", "--name-only"), "")
            capture("source-control-refused")
            click(380, 380)

    def test_a_commit_confirmed_during_a_refresh_says_why_it_did_not_start(self):
        git("add", "src/main.rs")
        hold, release = held_git()
        cli = [APP, "open", "--cd", Path.cwd(), "--", *BASH]
        with local_service(), window(cli=cli) as wid:
            keys("ctrl+shift+b")
            self.open_list()
            click(75, 756)
            x("type", "Keep this")
            click(868, 756)  # Commit staged
            wait("commit confirmation", lambda: text_at((311, 394, 612, 477)))
            hold()
            commands = Cli(None, wid)
            with sp.Popen([APP, "git", "refresh"], stdout=sp.DEVNULL) as refresh:
                try:
                    wait(
                        "refresh runs",
                        lambda: commands.json("git", "views")["views"][0]["loading"],
                    )
                    self.assertFalse(dialog_error())
                    x("key", "Tab", "Return")
                    wait("reason in the question", dialog_error)
                finally:
                    release()
                refresh.wait(20)
            self.assertEqual(git("log", "-1", "--format=%s"), "base\n")
            x("key", "Escape")
            wait("question closed", lambda: not dialog_error())
            click(75, 756)
            check_draft("Keep this")
            click(380, 380)

    def test_preview_unstage_and_commit(self):
        with self.project_window() as wid:
            self.open_list()
            capture("source-control")
            click(65, 817)
            copy_row(52, wait("working change", committed_row), "+fn staged() {}")
            click(286, 658)  # Back
            wait("changed file", lambda: text_at((35, 809, 106, 825)))
            # Stage only src/main.rs. Unstage then takes the place of the button.
            # However long that takes, a click of the same series must not reach it.
            with clicking(918, 817):
                wait("staged", staged)
                wait("staged changes group", lambda: text_at((90, 784, 116, 799)))
                for _ in range(20):
                    self.assertTrue(staged(), "still staged")
                    sleep(0.05)
            click(918, 817)  # Unstage
            wait("index clean", lambda: git("diff", "--cached") == "")
            self.assertEqual(self.source.read_text(), "fn staged() {}\n")
            wait("unstaged changes", lambda: not text_at((90, 784, 116, 799)))
            sleep(0.4)  # Otherwise this is a double click.
            click(918, 817)
            wait(
                "staged again",
                lambda: git("diff", "--cached", "--name-only") == "src/main.rs\n",
            )
            wait("staged file", lambda: text_at((90, 784, 116, 799)))
            click(75, 756)
            x("type", "Keep this")
            # The palette opens from the message, which then goes on.
            x("key", "ctrl+shift+p")
            title(wid, "Command palette")
            x("key", "Escape")
            title(wid, f"Session {self.sid}")
            x("type", " change")
            box = (8, 778, 200, 800)  # The heading below the message.
            heading = screen().crop(box)
            x("key", "Return")
            wait("taller message", lambda: screen().crop(box) != heading)
            x("key", "BackSpace")
            wait("one row again", lambda: screen().crop(box) == heading)
            click(868, 756)  # Commit staged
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
