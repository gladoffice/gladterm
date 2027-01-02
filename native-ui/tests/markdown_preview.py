"""Read Markdown files as documents and return to their source."""

import json
import os
import shutil
import socket
import unittest
from pathlib import Path

import classic
from builtin_views import ProjectDesktop, capture_view, file_row, open_row
from editor import clipboard, set_clipboard
from flow import click, count, drag, editor_at_right, wait, x
from PIL import Image

SAMPLE = Path(__file__).parent / "data/markdown"
CODE, PREVIEW = 827, 852
PAGE = (600, 140, 930, 840)
RED, BLUE = (255, 0, 0), (0, 0, 255)
SOURCE = """# Title

First *paragraph* **with <b>bold</b>** `code`.

[jump](#the-end) [notes](notes.md)

{filler}
## The end

Last words.
"""


def press(*keys):
    x("key", *keys)


def copied(xpos, ypos, clicks):
    """Select by repeated clicks and return the clipboard."""
    x("mousemove", xpos, ypos, "click", "--repeat", clicks, "--delay", 60, 1)
    press("ctrl+c")
    x("sleep", 0.2)
    return clipboard()


class MarkdownPreview(ProjectDesktop):
    def setUp(self):
        super().setUp()
        for path in Path("src").iterdir():
            path.unlink()
        for path in SAMPLE.iterdir():
            shutil.copy(path, Path("src"))
        frames = [Image.new("RGB", (48, 48), color) for color in (RED, BLUE)]
        frames[0].save(
            "src/animation.gif",
            save_all=True,
            append_images=frames[1:],
            duration=400,
            loop=0,
        )
        filler = "".join(f"Paragraph {n}.\n\n" for n in range(60))
        self.document = Path("src/a.md")
        self.document.write_text(SOURCE.format(filler=filler))
        # Without an owner, reading it fails instead of waiting for a copy.
        set_clipboard("-")

    def open_document(self):
        open_row(58, 1)
        wait("source", lambda: copied(680, 156, 3).strip() == "# Title")
        click(PREVIEW, 110)
        wait("title", lambda: copied(620, 172, 3) == "Title")

    def test_select_copy_follow_links_and_find(self):
        with self.project_window():
            self.open_document()
            wait("word", lambda: copied(680, 231, 2) == "paragraph")
            press("ctrl+a", "ctrl+c")
            wait("source", lambda: clipboard() == self.document.read_text())

            # Drag from the title into the first paragraph.
            drag(597, 179, 930, 231)
            press("ctrl+c")
            wait(
                "text of two blocks",
                lambda: clipboard() == "Title\n\nFirst paragraph with bold code.",
            )

            click(610, 269)  # jump
            wait("end of the document", lambda: copied(620, 800, 3) == "Last words.")
            press("Home")
            wait("title again", lambda: copied(620, 172, 3) == "Title")

            press("ctrl+f")
            x("sleep", 0.4)
            x("type", "Last")
            press("Return", "Escape", "ctrl+c")
            wait("match in the source", lambda: clipboard() == "Last")

            click(PREVIEW, 110)

            def top():
                press("Home")  # The source has the keyboard until the preview is there.
                return copied(620, 172, 3) == "Title"

            wait("preview", top)
            click(655, 269)  # notes
            wait(
                "linked file as source",
                lambda: copied(660, 156, 3).strip() == "# Notes",
            )
            click(380, 380)

    def test_follow_a_file_address(self):
        page = Path("src/my page.txt").resolve()
        page.write_text("the page\n")
        self.document.write_text(
            f"# Title\n\n[page](file://{page.parent}/my%20page.txt)\n"
        )
        with self.project_window():
            self.open_document()
            click(610, 231)
            wait("the page", lambda: copied(660, 156, 3).strip() == "the page")
            click(380, 380)

    def test_lists_inside_table_cells(self):
        self.document.write_text(
            "# Title\n\n<table><tr><td>\n\n- one\n- two\n\n1. three\n\n2. four\n\n"
            "</td></tr></table>\n\n- after\n"
        )
        with self.project_window():
            self.open_document()
            drag(604, 172, 900, 600)
            press("ctrl+c")
            # Opening the document copied the title alone.
            wait("copied blocks", lambda: clipboard() != "Title")
            lines = [line.strip() for line in clipboard().splitlines() if line.strip()]
            cell = ["• one", "• two", "1. three", "2. four"]
            self.assertEqual(lines[:5], ["Title", *cell])
            self.assertIn("after", lines[5])
            self.assertEqual(len(lines), 6)
            click(380, 380)

    def test_follow_edits_and_changes_on_disk(self):
        with self.project_window():
            self.open_document()
            click(CODE, 110)
            x("sleep", 0.3)
            press("ctrl+Home", "End")
            x("type", " one")
            x("sleep", 0.3)
            click(770, 110)  # Save and Discard moved Preview.
            wait("unsaved text", lambda: copied(620, 172, 3) == "Title one")
            press("ctrl+s")
            wait("saved", lambda: self.document.read_text().startswith("# Title one\n"))
            text = self.document.read_text().replace("# Title one", "# Title two")
            self.document.write_text(text)
            wait("text from disk", lambda: copied(620, 172, 3) == "Title two")
            click(380, 380)

    def test_follow_new_and_changed_pictures(self):
        self.document.write_text("# Title\n\n![](chart.png)\n\n![](new.png)\n")

        def write(name, color, height=48):
            Image.new("RGB", (48, height), color).save(f"src/{name}.png")

        write("chart", RED)
        with self.project_window():
            self.open_document()
            wait("old picture", lambda: count(RED, PAGE) > 2000)
            # This rewrites the file in its place, so the folder stays the same.
            write("chart", BLUE)
            wait("changed picture", lambda: count(BLUE, PAGE) > 2000)
            self.assertEqual(count(RED, PAGE), 0)
            write("new", RED, 96)
            wait("new picture", lambda: count(RED, PAGE) > 4000)
            write("next", RED)
            Path("src/next.png").rename("src/chart.png")
            wait("replaced picture", lambda: count(BLUE, PAGE) == 0)
            self.assertGreater(count(RED, PAGE), 6000)
            click(380, 380)

    def test_the_border_of_an_enlarged_picture_keeps_its_color(self):
        self.document.write_text('# Title\n\n<img src="chart.png" width="160">\n')
        Image.new("RGB", (16, 16), RED).save("src/chart.png")
        with self.project_window():
            self.open_document()
            # The text starts a little before PAGE.
            picture = (585, *PAGE[1:])
            wait("enlarged picture", lambda: count(RED, picture) > 20000)
            x("sleep", 0.5)
            capture_view("markdown-enlarged")
            # One row and one column can lie between two pixels of the screen.
            self.assertGreater(count(RED, picture), 158 * 158)
            click(380, 380)

    def test_pictures_of_the_web_are_never_requested(self):
        with socket.create_server(("127.0.0.1", 0)) as server:
            site = f"http://127.0.0.1:{server.getsockname()[1]}"
            Image.new("RGB", (48, 48), RED).save("src/chart.png")
            self.document.write_text(
                f"# Title\n\n![a]({site}/a.png)\n\n<img src='{site}/b.png'>\n\n"
                "![](chart.png)\n"
            )
            with self.project_window():
                self.open_document()
                wait("the local picture", lambda: count(RED, PAGE) > 2000)
                x("sleep", 1)
                click(380, 380)
            server.settimeout(0)
            with self.assertRaises(BlockingIOError):
                server.accept()

    def test_check_tasks(self):
        text = "# Title\n\n- [ ] one\n- [x] two\n"
        self.document.write_text(text)
        edited = "# Title\n\n- [x] one\n- [ ] two\n"
        with self.project_window():
            self.open_document()

            def source():
                press("ctrl+a", "ctrl+c")
                x("sleep", 0.2)
                return clipboard()

            def boxes():
                rows = (222, 241), (253, 272)
                return [count(classic.ACCENT, (598, a, 620, b)) > 60 for a, b in rows]

            wait("the boxes", lambda: source() == text and boxes() == [False, True])
            press("ctrl+l")  # A click brings the keyboard back from the address.
            click(609, 231)
            click(609, 262)
            wait(
                "both changed", lambda: source() == edited and boxes() == [True, False]
            )
            capture_view("markdown-tasks")
            assert self.document.read_text() == text
            press("ctrl+z")
            wait("one step back", lambda: boxes() == [True, True])
            click(609, 262)
            press("ctrl+s")
            wait("saved", lambda: self.document.read_text() == edited)
            click(609, 231)
            wait("another change", lambda: boxes() == [False, False])
            click(879, 104)  # Discard
            wait(
                "a question", lambda: count(classic.ACCENT, (490, 400, 720, 590)) > 700
            )
            press("Tab", "Return")
            wait("discarded", lambda: boxes() == [True, False])
            assert self.document.read_text() == edited
            click(380, 380)

    def test_hostile_document(self):
        document = Path("src/z-hostile.md")
        with document.open("a") as out:
            out.write("https:// " * 50_000 + "\n\n")
            out.write("www.a.b" + "!" * 100_000 + "\n\n")
            out.write("www.a.b " * 20_000 + "\n\n")
            out.write("<table><tr>" + "<td>" * 5_000 + "</tr>")
            out.write("<tr><td>x</td></tr>" * 5_000 + "</table>\n\n")
            out.write("<details>" * 2_000 + "\n\n" + "Hidden.\n\n" * 2_000)
            out.write("</details>" * 2_000 + "\n\n")
            out.write("```\n" + "x" * 1_000_000 + "\n```\n\nLast words.\n")
        with self.project_window():
            open_row(58, 7)
            wait("source", lambda: copied(680, 156, 3).strip() == "<!-- A comment")
            click(PREVIEW, 110)
            wait("logo", lambda: count((0x25, 0x63, 0xEB), PAGE) > 4000)
            wait("title", lambda: copied(620, 172, 3) == "Start")
            capture_view("markdown-hostile")
            press("End")
            wait("end of the document", lambda: copied(620, 800, 3) == "Last words.")
            press("Home")
            wait("title again", lambda: copied(620, 172, 3) == "Start")
            click(380, 380)

    def test_closed_tab_does_not_lend_its_folder(self):
        Path("top.md").write_text("# Top\n")
        with self.project_window():
            for row, title in ((1, "Title"), (8, "Top")):
                x("mousemove", 58, file_row(row), "click", "--repeat", 2, 1)
                if row == 1:
                    editor_at_right()
                x("sleep", 0.8)
                click(PREVIEW, 110)
                x("sleep", 0.6)
                capture_view(f"markdown-tabs-{title}")
            click(760, 600)
            press("ctrl+70")  # Physical F4
            x("sleep", 0.6)
            capture_view("markdown-tabs-closed")
            wait("first document", lambda: copied(620, 172, 3) == "Title")
            click(655, 269)  # notes
            wait(
                "file beside the first document",
                lambda: copied(660, 190, 3).strip() == "# Notes",
            )
            click(380, 380)

    def test_sample(self):
        directory = Path.home() / ".config/gladterm"
        directory.mkdir(parents=True, exist_ok=True)
        for mode in ("light", "dark"):
            (directory / "settings.json").write_text(json.dumps({"appearance": mode}))
            with self.project_window():
                open_row(58, 6)
                x("sleep", 0.6)
                click(PREVIEW, 110)
                logo = {"light": (0x25, 0x63, 0xEB), "dark": (0xFB, 0xBF, 0x24)}[mode]
                wait("logo for the theme", lambda c=logo: count(c, PAGE) > 4000)
                capture_view(f"markdown-{mode}")
                if os.getenv("GLADTERM_CAPTURE"):
                    for page in range(9):
                        x("sleep", 0.8)
                        capture_view(f"markdown-{mode}-{page}")
                        press("Next")
                press("End")
                for color in (RED, BLUE):
                    wait("animation", lambda c=color: count(c, PAGE) > 2000)
                click(380, 380)


if __name__ == "__main__":
    unittest.main()
