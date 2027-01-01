"""Explore real files and Git commits on the isolated GPUI desktop."""

import json
import subprocess as sp
import unittest
from contextlib import chdir, contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory

import classic
from crash import title, window
from editor import check_draft, clipboard, keys, set_clipboard
from flow import (
    ROOT,
    Desktop,
    capture,
    click,
    count,
    dividers,
    drag,
    editor_at_right,
    forget_searches,
    move_divider,
    screen,
    wait,
    x,
)

ADDED = classic.mix(classic.BACKGROUND, (63, 185, 80), 20)
REMOVED = classic.mix(classic.BACKGROUND, (248, 81, 73), 20)


# The tests click at places in a dock of this width, not of the usual 220.
FILES_WIDTH = 252


def text_at(bounds):
    # Text has a light foreground. An unpainted or empty row is dark.
    return screen().crop(bounds).getextrema()[1][1] > 120


def colored(bounds):
    """Red text, such as a keyword. Its pixels are blended."""
    colors = screen().crop(bounds).getcolors(10000)
    return any(red > 200 and red - green > 90 for _, (red, green, _) in colors)


def open_files():
    """Open Files in the empty left dock and drag it to FILES_WIDTH."""
    keys("ctrl+shift+b")
    wait("src folder", src_folder)
    move_divider(220, FILES_WIDTH)
    wait("wider Files", lambda: FILES_WIDTH in dividers())


def open_row(x, row):
    """Open a file from Files and go to Editor. A click alone stays in Files.

    The first Editor moves to the right dock.
    """
    lines = dividers()
    click(x, file_row(row))
    keys("Return")
    if len(lines) == 1 and x < lines[0]:
        editor_at_right()


def file_row(index):
    # Row centers below the dock tabs, navigation controls and address field.
    return 178 + index * 21


def file_visible(index):
    y = file_row(index)
    return text_at((49, y - 8, 124, y + 8))


def src_folder(offset=0):
    # The green src icon distinguishes the project tree from terminal output.
    y = file_row(0)
    bounds = (26 + offset, y - 8, 42 + offset, y + 8)
    return count((76, 175, 80), bounds) > 20


def collapse_folders():
    click(200, 103)


def hex_address():
    # The first byte is selected in a newly opened Hex editor.
    return count(classic.ACCENT, (640, 136, 675, 161)) > 150


def check_hex(expected):
    keys("ctrl+Home", "shift+End", "ctrl+c")
    wait("selected first row of bytes", lambda: clipboard() == expected)


def copy_row(xpos, ypos, text):
    set_clipboard("unchanged")
    click(xpos, ypos)
    wait(f"copied {text!r}", lambda: clipboard() == text)


def added_row():
    # Locate an actual green '+' line in the rendered patch, not the header.
    image = screen()
    return next(
        (y + 8 for y in range(728, 835) if image.getpixel((4, y)) == ADDED),
        None,
    )


def committed_row(find=added_row):
    """The details of a commit take a part of this low pane. Scroll the patch."""
    x("mousemove", 450, 815, "click", "--repeat", 5, 5)
    x("mousemove", 450, 470)  # Keep the hover color off the patch.
    found = find()
    x("sleep", 0.3)  # A late frame can still move the rows.
    return found if found == find() else None


def capture_view(name):
    # Leave the selected item inside the window so its tooltip doesn't hide it.
    x("mousemove", 450, 470)
    capture(name)


class ProjectDesktop(Desktop):
    def setUp(self):
        project = Path(self.enterContext(TemporaryDirectory(dir=Path.home())))
        (project / "hello").mkdir()
        self.enterContext(chdir(project / "hello"))
        Path("src").mkdir()
        self.source = Path("src/main.rs")
        self.source.write_text(
            "fn greeting(name: &str) -> String {\n\n"
            '    format!("你好，{name}")\n'
            "}\n\n"
            "fn main() {\n"
            '    let message = greeting("GladTerm");\n'
            '    println!("{message}");\n'
            "}\n"
        )
        Path("src/z.bin").write_bytes(b"\x00\xffGlad!!" + bytes(range(128)))
        self.received = Path.home() / "received"
        self.addCleanup(self.received.unlink, missing_ok=True)

    @contextmanager
    def project_window(self):
        self.start(
            "sh",
            "-ec",
            r"""
            cd "$1"
            printf '\033[36m$ ls src\033[0m\n'
            ls -1 src
            if test -d .git; then
                printf '\n\033[36m$ git status --short\033[0m\n'
                git status --short
                printf '\n\033[36m$ git log --oneline\033[0m\n'
                git -c log.decorate=false log --oneline
            fi
            stty raw -echo
            printf '\n\rready > '
            exec tee "$HOME/received"
            """,
            "sh",
            str(Path.cwd()),
        )
        wait("raw terminal", lambda: self.received.exists() and "ready" in self.raw())
        forget_searches()
        with window(self.sid) as wid:
            try:
                wait("initial terminal", lambda: text_at((15, 60, 110, 97)))
                open_files()
                click(142, file_row(0))
                wait("second child", lambda: file_visible(2))
                yield wid
                self.assertEqual(self.received.read_bytes(), b"")
                x("key", "q")
                wait(
                    "original terminal still accepts keys",
                    lambda: self.received.read_bytes() == b"q",
                )
            except Exception:
                screen().save(ROOT / "native-ui/target/failed-builtin-views.png")
                raise


class BuiltinViews(ProjectDesktop):
    def test_move_and_reopen_docked_files(self):
        with self.project_window() as wid:
            x(
                "mousemove", 188, 68, "click", 3, "key", "Home", "Return"
            )  # Move Files to the right dock.
            wait("tree moved right", lambda: src_folder(580) and not src_folder())
            click(924, 68)  # Close Files.
            wait("full-width terminal", lambda: self.frame()["cols"] == 112)
            x("key", "ctrl+shift+b")
            wait(
                "expanded tree reopened on the left",
                lambda: src_folder() and file_visible(2),
            )
            open_row(142, 1)
            wait("opened source", lambda: text_at((611, 137, 766, 165)))
            click(380, 380)
            x("key", "ctrl+shift+o")
            title(wid, "Sessions")
            x("key", "Escape", "ctrl+shift+k")
            title(wid, f"Session {self.sid}")
            check_draft(self.source.read_text())
            click(450, 380)

    def test_editor_opens_between_files_and_the_terminal(self):
        with self.project_window():
            columns = self.frame()["cols"]
            click(142, file_row(1))
            wait(
                "Editor beside Files",
                lambda: dividers() == [FILES_WIDTH, FILES_WIDTH + 466],
            )
            wait("source", lambda: text_at((288, 137, 443, 165)))
            self.assertTrue(file_visible(2))
            wait("narrow terminal", lambda: 20 < self.frame()["cols"] < 30)
            capture_view("builtin-editor-beside-files")
            drag(255, 400, 205, 400)
            wait("wider Editor", lambda: text_at((238, 137, 280, 165)))
            click(702, 68)  # Close Editor.
            wait("former width", lambda: self.frame()["cols"] == columns)
            self.assertTrue(src_folder() and file_visible(2))
            click(380, 380)

    def test_theme_follows_docks_and_context_menu(self):
        config = Path.home() / ".config/gladterm/settings.json"
        config.parent.mkdir(parents=True, exist_ok=True)
        theme = {
            "accent": "#c5a5ff",
            "background": "#171420",
            "input": "#171420",
            "toolbar": "#fffaf0",
            "status": "#251f36",
        }
        with config.open("w") as out:
            json.dump(classic.custom(config, theme, theme["input"]), out)
        self.addCleanup(config.unlink)
        with self.project_window():
            open_row(142, 1)
            wait("opened source", lambda: text_at((611, 137, 766, 165)))
            check_draft(self.source.read_text())
            self.assertGreater(count((23, 20, 32), (590, 370, 920, 600)), 70000)
            x("mousemove", 360, 330, "click", 3)
            wait(
                "custom terminal context menu",
                lambda: count((255, 250, 240), (360, 330, 568, 405)) > 8000,
            )
            # The Paste label needs dark ink even when the status bar is dark.
            self.assertLess(screen().crop((374, 372, 435, 395)).getextrema()[0][0], 80)
            x("key", "Escape", "ctrl+shift+g")
            dock, accent = (bytes.fromhex(theme[k][1:]) for k in ("status", "accent"))
            selected = classic.mix(dock, accent, 18)
            wait(
                "selected Git tab in the themed dock",
                lambda: count(selected, (0, 600, 100, 700)) > 900,
            )
            click(380, 380)

    def test_file_tree_highlight_refresh_and_hex(self):
        with self.project_window():
            open_row(142, 1)
            # tree-sitter colors the actual function name blue.
            wait(
                "Rust highlighting",
                lambda: count(classic.FUNCTION, (612, 136, 818, 159)),
            )
            capture_view("builtin-code")
            collapse_folders()
            wait("collapsed src folder", lambda: not file_visible(2))
            # The editor survives collapsing the tree.
            click(670, 150)
            check_draft(self.source.read_text())
            click(142, file_row(0))
            wait("reopened src folder", lambda: file_visible(2))
            self.source.write_text("fn changed() {}\n\t// 中文\n")
            click(892, 110)
            wait("new line after refresh", lambda: text_at((638, 161, 737, 183)))
            click(670, 150)
            check_draft(self.source.read_text())
            open_row(142, 2)
            wait("automatic binary view", hex_address)
            capture_view("builtin-hex")
            check_hex("00 FF 47 6C 61 64 21 21")
            click(380, 380)

    def test_git_merge_graph_and_changed_file_navigation(self):
        def git(*args):
            sp.run(
                [
                    "git",
                    "-c",
                    "user.name=Demo",
                    "-c",
                    "user.email=demo@example.org",
                    *args,
                ],
                check=True,
                timeout=5,
            )

        git("init", "-qb", "main")
        self.source.write_text("fn base() {}\n")
        git("add", "src/main.rs")
        git("commit", "-qm", "base")
        git("switch", "-qc", "topic")
        self.source.write_text("fn topic() {}\n")
        git("commit", "-qam", "edit")
        git("switch", "-q", "main")
        git("merge", "--no-ff", "-qm", "merge", "topic")
        with self.project_window():
            x("key", "ctrl+shift+g")
            wait(
                "two colored merge rails",
                lambda: (
                    count((112, 182, 255), (1, 733, 21, 836)) > 30
                    and count((209, 161, 255), (22, 758, 37, 836)) > 20
                ),
            )
            click(96, 759)
            wait("first-parent diff", committed_row)
            head = sp.check_output(["git", "rev-parse", "HEAD"], text=True).strip()
            copy_row(200, 739, head)  # Commit, above the patch
            x("mousemove", 936, 826, "mousedown", 1)
            x("mousemove", 936, 805, "mousemove", 936, 785, "mouseup", 1)
            x("mousemove", 450, 470)
            wait("patch bar moved the patch", lambda: not added_row())
            copy_row(200, 739, head)  # The details stayed.
            click(65, 852)  # File changes
            wait(
                "commit message instead of patch",
                lambda: text_at((6, 737, 95, 766)) and not added_row(),
            )
            x("mousemove", 450, 780, "click", "--repeat", 9, 5)
            click(58, 822)  # src/main.rs, below the details
            wait("jumped to file patch", committed_row)
            click(20, 852)  # Side-by-side diff

            def replacement_row():
                image = screen()
                return next(
                    (
                        y + 8
                        for y in range(728, 835)
                        if image.getpixel((4, y)) == REMOVED
                        and image.getpixel((640, y)) == ADDED
                    ),
                    None,
                )

            y = wait(
                "both sides of the edit on one row",
                lambda: committed_row(replacement_row),
            )
            copy_row(52, y, "-fn base() {}")
            copy_row(550, y, "+fn topic() {}")
            click(380, 380)

    def test_hidden_directions_show_in_editor_and_diff_and_copy_unchanged(self):
        hidden = "if (user \u202e\u2066) { // \u05e9\u05dc\u05d5\u05dd"
        shown = hidden.replace("\u202e", "\u21c4").replace("\u2066", "\u21c4")
        self.source.write_text("\n")
        user = ("-c", "user.name=Demo", "-c", "user.email=demo@example.org")
        for command in (["init", "-q"], ["add", "."], ["commit", "-qm", "base"]):
            sp.run(["git", *user, *command], check=True, timeout=5)

        def line():
            return screen().crop((620, 160, 930, 180)).tobytes()

        self.source.write_text(f"\n{shown}\n")
        with self.project_window():
            open_row(142, 1)
            wait("opened source", lambda: text_at((620, 160, 930, 180)))
            click(700, 400)
            # The change mark and the colors arrive after the text.
            wait("change mark", lambda: count((82, 199, 123), (630, 160, 635, 180)))
            wait("keyword color", lambda: colored((640, 160, 660, 180)))

            def settled():
                before = line()
                x("sleep", 1)
                return before if line() == before else None

            expected = wait("finished line", settled)
            self.source.write_text(f"\n{hidden.replace(' ', '')}\n")
            wait("file read again", lambda: line() != expected)
            self.source.write_text(f"\n{hidden}\n")
            wait("the same marks", lambda: line() == expected)
            capture_view("hidden-directions")
            check_draft(f"\n{hidden}\n")
            click(380, 380)
            x("key", "ctrl+shift+g")
            click(95, 658)  # Worktree
            x("mousemove", 450, 470)
            y = wait("working diff", committed_row)
            copy_row(52, y, f"+{hidden}")
            click(380, 380)

    def test_file_history_commit_diff_and_working_changes(self):
        def git(*args):
            sp.run(
                [
                    "git",
                    "-c",
                    "user.name=Demo",
                    "-c",
                    "user.email=demo@example.org",
                    *args,
                ],
                check=True,
                timeout=5,
            )

        git("init", "--quiet")
        for name in ("initial", "committed"):
            self.source.write_text(f"fn {name}() {{}}\n")
            git("add", "src/main.rs")
            git("commit", "-qm", name)
        Path("other").write_text("another file\n")
        git("add", "other")
        git("commit", "-qm", "unrelated")
        self.source.write_text("fn working() {}\n")
        with self.project_window():
            open_row(142, 1)
            wait("opened source", lambda: text_at((611, 137, 766, 165)))
            click(380, 380)
            x("key", "ctrl+shift+g")
            first, second = (10, 738, 215, 780), (10, 788, 215, 833)
            wait("project commits", lambda: text_at(first) and text_at(second))
            newest = screen().crop(first).tobytes()
            click(245, 658)  # File
            wait(
                "the newest commit of the file",
                lambda: text_at(second) and screen().crop(first).tobytes() != newest,
            )
            click(96, 759)
            y = wait("committed patch", committed_row)
            capture_view("builtin-diff")
            copy_row(52, y, "+fn committed() {}")
            click(95, 658)  # Worktree
            x("mousemove", 450, 470)  # Keep the hover tooltip off the patch.
            wait(
                "working diff",
                lambda: (
                    count(classic.SELECTED, (70, 647, 129, 668)) > 300
                    and committed_row()
                ),
            )
            copy_row(52, added_row(), "+fn working() {}")
            click(30, 658)  # History
            wait(
                "file commits restored",
                lambda: (
                    count(classic.SELECTED, (8, 647, 62, 668)) > 200
                    and text_at(second)
                    and not added_row()
                ),
            )
            click(96, 812)
            copy_row(52, wait("initial patch", committed_row), "+fn initial() {}")
            click(380, 380)


if __name__ == "__main__":
    unittest.main(verbosity=2)
