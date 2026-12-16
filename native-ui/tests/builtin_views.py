"""Explore real files and Git commits on the isolated GPUI desktop."""

import json
import subprocess as sp
import unittest
from contextlib import chdir, contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory

from crash import window
from editor import clipboard
from flow import ROOT, Desktop, capture, click, count, screen, wait, x


def menu(key):
    x("key", "ctrl+shift+l")
    x("key", key)


def text_at(bounds):
    # Text has a light foreground. An unpainted or empty row is dark.
    return screen().crop(bounds).getextrema()[1][1] > 120


def file_row(index):
    # Row centers below the dock tabs, navigation controls and address field.
    return 181 + index * 27


def file_visible(index):
    y = file_row(index)
    return text_at((49, y - 10, 124, y + 10))


def hex_address():
    # Hex draws at the left margin, before the text preview's line numbers.
    return text_at((589, 124, 604, 142))


def copy_row(xpos, ypos, text):
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"unchanged", check=True)
    click(xpos, ypos)
    wait(f"copied {text!r}", lambda: clipboard() == text)


def added_row():
    # Locate an actual green '+' line in the rendered patch, not the header.
    image = screen()
    return next(
        (y + 8 for y in range(122, 500) if image.getpixel((585, y)) == (20, 45, 44)),
        None,
    )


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
        with window(self.sid) as wid:
            try:
                wait("initial terminal", lambda: text_at((15, 60, 110, 97)))
                menu("f")
                # Wait for the green src icon, not the terminal behind the dock.
                y = file_row(0)
                wait(
                    "src folder",
                    lambda: count((76, 175, 80), (26, y - 8, 42, y + 8)) > 20,
                )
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
    def test_theme_follows_docks_and_context_menu(self):
        config = Path.home() / ".config/gladterm/ui.json"
        config.parent.mkdir(parents=True, exist_ok=True)
        theme = {
            "accent": "#c5a5ff",
            "background": "#171420",
            "toolbar": "#fffaf0",
            "status": "#251f36",
        }
        with config.open("x") as out:
            json.dump({"theme": theme}, out)
        self.addCleanup(config.unlink)
        with self.project_window():
            click(142, file_row(1))
            wait("opened source", lambda: text_at((638, 124, 766, 142)))
            copy_row(670, 132, "fn greeting(name: &str) -> String {")
            self.assertGreater(count((23, 20, 32), (590, 370, 920, 600)), 70000)
            x("mousemove", 360, 330, "click", 3)
            wait(
                "custom terminal context menu",
                lambda: count((255, 250, 240), (360, 330, 568, 405)) > 8000,
            )
            # The Paste label needs dark ink even when the status bar is dark.
            self.assertLess(screen().crop((374, 372, 435, 395)).getextrema()[0][0], 80)
            x("key", "Escape", "ctrl+shift+m")
            wait(
                "selected Inbox tab in the themed dock",
                lambda: count((69, 57, 94), (48, 52, 99, 86)) > 900,
            )

    def test_file_tree_highlight_refresh_and_hex(self):
        with self.project_window():
            click(142, file_row(1))
            # tree-sitter colors the actual function name blue.
            wait(
                "Rust highlighting",
                lambda: count((136, 200, 255), (612, 122, 818, 145)),
            )
            capture_view("builtin-code")
            click(204, 104)
            wait("collapsed src folder", lambda: not file_visible(2))
            # The loaded file and its preview survive collapsing the tree.
            copy_row(670, 132, "fn greeting(name: &str) -> String {")
            click(142, file_row(0))
            wait("reopened src folder", lambda: file_visible(2))
            self.source.write_text("fn changed() {}\n\t// 中文\n")
            click(903, 104)
            wait("new line after refresh", lambda: text_at((638, 145, 737, 163)))
            copy_row(665, 154, "\t// 中文")
            menu("x")
            wait("hex address", hex_address)
            copy_row(667, 132, "00000000  66 6e 20 63 68 61 6e 67  fn chang")
            x("mousemove", 646, 68, "click", 2)  # Middle-click the Hex tab.
            wait(
                "text view restored",
                lambda: not hex_address() and text_at((638, 145, 737, 163)),
            )
            copy_row(669, 132, "fn changed() {}")
            click(142, file_row(2))
            wait("automatic binary view", hex_address)
            capture_view("builtin-hex")
            copy_row(667, 132, "00000000  00 ff 47 6c 61 64 21 21  ..Glad!!")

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
            click(142, file_row(1))
            wait("opened source", lambda: text_at((638, 124, 766, 142)))
            menu("h")
            third = (10, 230, 215, 270)
            wait("three project commits", lambda: text_at(third))
            click(85, 104)
            wait(
                "just two file commits",
                lambda: not text_at(third) and text_at((10, 179, 215, 215)),
            )
            click(96, 142)
            y = wait("committed patch", added_row)
            capture_view("builtin-diff")
            copy_row(663, y, "+fn committed() {}")
            click(720, 104)
            x("mousemove", 902, 450)  # Clear the hover color in the content area.
            # The activated Working button distinguishes both same-sized diffs.
            wait(
                "working diff",
                lambda: count((28, 62, 84), (690, 92, 750, 118)) > 300 and added_row(),
            )
            copy_row(663, added_row(), "+fn working() {}")


if __name__ == "__main__":
    unittest.main(verbosity=2)
