"""Icon, list and detail views of the Files pane."""

import json
import os
import unittest
from pathlib import Path
from time import sleep, time

from builtin_views import (
    ProjectDesktop,
    capture_view,
    file_row,
    file_visible,
    src_folder,
    text_at,
)
from editor import clipboard, keys
from file_browser import address
from flow import at_rest, capture, click, count, screen, wait, x
from PIL import Image, ImageChops

VIEW = (127, 103)
# The title row of the detail view moves its entries down.
TITLES = 180
ROW = 203
# Right ends of the text in two columns of the narrow pane.
SIZE, LINKS = 184, 244
SETTINGS = Path.home() / ".config/gladterm/settings.json"


def view(row):
    click(*VIEW)
    wait("view menu", lambda: text_at((141, 120, 241, 145)))
    keys(*["Down"] * row, "Return")


def names():
    """All listed entries in the order of the screen."""
    keys("ctrl+a", "alt+c")
    sleep(0.1)
    return clipboard().splitlines()


def listed(what, expected):
    def matches():
        found = names()
        return found == expected

    try:
        wait(what, matches)
    except TimeoutError:
        raise AssertionError(f"{what}: {names()}") from None
    keys("Escape")


def box(color, bounds):
    """The corners of everything drawn in this color."""
    shot = screen().crop(bounds)
    apart = ImageChops.difference(shot, Image.new("RGB", shot.size, color))
    return apart.convert("L").point(lambda n: 0 if n else 255).getbbox()


def saved():
    return json.loads(SETTINGS.read_text()).get("files", {})


class FileViews(ProjectDesktop):
    def setUp(self):
        super().setUp()
        SETTINGS.unlink(missing_ok=True)
        for i, size in enumerate([500, 5, 70000]):
            file = Path(f"file{i * 5}.txt")
            file.write_bytes(b"a" * size)
            os.utime(file, (1_700_000_000 - i * 10_000_000,) * 2)

    def test_titles_sort_and_choose_columns(self):
        self.source.with_name(".env").touch()
        with self.project_window():
            tree = ["src", ".env", "main.rs", "z.bin"]
            listed("natural order", [*tree, "file0.txt", "file5.txt", "file10.txt"])
            view(3)
            wait("sizes", lambda: text_at((200, ROW + 13, 248, ROW + 29)))
            capture("files-details")
            click(220, TITLES)
            by_size = ["src", ".env", "z.bin", "main.rs"]
            listed("smallest first", [*by_size, "file5.txt", "file0.txt", "file10.txt"])
            click(220, TITLES)
            by_size = ["src", "main.rs", "z.bin", ".env"]
            listed("largest first", [*by_size, "file10.txt", "file0.txt", "file5.txt"])
            keys("ctrl+h")
            by_size.pop()
            listed("no hidden", [*by_size, "file10.txt", "file0.txt", "file5.txt"])
            # Hide the Size column. The order stays.
            x("mousemove", 120, TITLES, "click", 3, "mousemove", 520, 700)
            wait("column menu", lambda: text_at((130, 185, 200, 205)))
            keys("Down", "Right", "Return")
            wait("saved look", lambda: len(saved().get("columns", [])) == 1)
            self.assertEqual(saved()["mode"], "details")
            self.assertEqual(saved()["sort"], "size")
            self.assertTrue(saved()["descending"])
            self.assertFalse(saved()["hidden"])
            listed("same order", [*by_size, "file10.txt", "file0.txt", "file5.txt"])
            capture("files-columns")
            click(370, 340)

    def test_a_narrow_size_column_shows_the_number_of_items(self):
        # Files with as many hard links show the same numbers beside the column.
        for folder, items in (("x", 12), ("y", 34)):
            Path(folder).mkdir()
            links = Path(f"{folder}-links")
            links.touch()
            for item in range(items):
                Path(folder, str(item)).touch()
            away = Path("..", folder)
            away.mkdir()
            for item in range(items - 1):
                (away / str(item)).hardlink_to(links)

        def number(right, row):
            middle = ROW + row * 21
            return screen().crop((right - 26, middle - 8, right, middle + 8))

        def label(row):
            """Something before the two digits."""
            middle = ROW + row * 21
            return text_at((130, middle - 8, SIZE - 26, middle + 8))

        # The rows before them are src, its two files and three others.
        folders, files = (3, 4), (8, 9)
        SETTINGS.parent.mkdir(parents=True, exist_ok=True)
        for language in ("ru", "es"):
            for width in (84, 150):
                columns = [["size", width], ["hard_links", 60]]
                look = {"name_width": 40, "columns": columns}
                SETTINGS.write_text(json.dumps({"language": language, "files": look}))
                with self.subTest(language, width=width), self.project_window():
                    view(3)
                    wait("links", lambda: text_at((LINKS - 26, 360, LINKS, 400)))
                    wait("counts", lambda: text_at((130, 258, SIZE, 274)))
                    at_rest((10, 165, 250, 420))
                    capture(f"files-items-{language}-{width}")
                    for folder, file in zip(folders, files, strict=True):
                        self.assertEqual(label(folder), width == 150)
                        if width == 84:
                            same = number(SIZE, folder).tobytes()
                            self.assertEqual(same, number(LINKS, file).tobytes())
                    click(370, 340)

    def test_a_folder_with_only_hidden_files_is_not_called_empty(self):
        empty, hidden = (Path.cwd().parent / name for name in ("empty", "hidden"))
        empty.mkdir()
        hidden.mkdir()
        (hidden / ".env").touch()
        area = (10, 165, 240, 260)

        def text():
            return screen().crop(area).tobytes()

        with self.project_window():
            keys("ctrl+h")
            wait("saved switch", lambda: saved().get("hidden") is False)
            address(str(empty))
            wait("no rows", lambda: not src_folder() and not file_visible(2))
            wait("text for an empty folder", lambda: text_at(area))
            at_rest(area)
            before = text()
            address(str(hidden))
            wait("another text", lambda: text() != before)
            at_rest(area)
            capture_view("only-hidden-files")
            self.assertNotEqual(text(), before)
            click(370, 340)

    def test_the_keyboard_opens_the_view_menu(self):
        with self.project_window():
            menu = (20, 130, 220, 160)
            keys("End", "alt+v")
            wait("view menu", lambda: text_at(menu))
            capture("files-view-menu")
            # Escape closes only the menu. The keyboard stays in the tree.
            keys("Escape", "alt+c")
            wait("still in the tree", lambda: clipboard() == "file10.txt")
            # Three views, then Sort by with Name and Size.
            keys("alt+v", *["Down"] * 4, "Right", "Down", "Return")
            wait("sorted by size", lambda: saved().get("sort") == "size")
            by_size = ["src", "z.bin", "main.rs"]
            listed("smallest first", [*by_size, "file5.txt", "file0.txt", "file10.txt"])
            click(370, 340)

    def test_icons_open_folders_in_place(self):
        with self.project_window():
            view(1)
            listed("no children", ["src", "file0.txt", "file5.txt", "file10.txt"])
            capture("files-icons")
            # Two icons share a line at this width.
            keys("Home", "Down", "alt+c")
            wait("next line", lambda: clipboard() == "file5.txt")
            keys("Right", "Up", "alt+c")
            wait("previous line", lambda: clipboard() == "file0.txt")
            x("mousemove", 65, 210, "click", 1)
            sleep(0.6)
            keys("alt+c")
            wait("one click selects", lambda: clipboard() == "src")
            x("mousemove", 65, 210, "click", "--repeat", 2, "--delay", 60, 1)
            listed("folder opened", ["main.rs", "z.bin"])
            keys("alt+Left")
            listed("back", ["src", "file0.txt", "file5.txt", "file10.txt"])
            x("mousemove", 100, 600, "keydown", "ctrl", "click", 4, "keyup", "ctrl")
            wait("larger icons", lambda: saved().get("icon_size") == 96)
            click(370, 340)

    def test_large_icons_of_a_theme_show_no_other_files(self):
        head = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">'
        green = '<path fill="#4caf50" d="M0 0h16v16H0z"/>'
        red = Path.home() / "red.png"
        Image.new("RGB", (16, 16), "red").save(red)
        self.addCleanup(red.unlink)
        theme = SETTINGS.parent / "icons/Linked.gladicons"
        theme.parent.mkdir(parents=True, exist_ok=True)
        theme.write_text(
            "GladTerm file icons 1\nLinked\n"
            "[files]\n\tfile\n[extensions]\n[folders]\n\tfolder\n[expanded]\n[icons]\n"
            f'file\t{head}<image width="16" height="16" href="{red}"/></svg>\n'
            f"folder\t{head}{green}</svg>\n"
        )
        self.addCleanup(theme.unlink)
        SETTINGS.write_text('{"file_icons":"user:Linked"}')
        area = (0, 165, 250, 500)
        with self.project_window():
            view(1)
            wait("large folder", lambda: count((76, 175, 80), area) > 1000)
            listed("no children", ["src", "file0.txt", "file5.txt", "file10.txt"])
            self.assertEqual(count((255, 0, 0), area), 0)
            click(370, 340)

    def test_columns_resize_move_and_scroll_with_their_titles(self):
        def drag(start, end):
            y = TITLES
            x("mousemove", start, y, "mousedown", 1, "mousemove", start + 12, y)
            x("mousemove", end, y, "mousemove", end, y, "mouseup", 1)

        with self.project_window():
            view(3)
            wait("sizes", lambda: text_at((200, ROW + 13, 248, ROW + 29)))
            drag(168, 108)
            wait("narrow name", lambda: 95 < saved().get("name_width", 170) < 115)
            drag(150, 230)
            wait("moved", lambda: saved().get("columns", [[""]])[0][0] == "modified")
            # The Size title is out of view until the table scrolls sideways.
            title = (205, TITLES - 8, 246, TITLES + 8)
            self.assertFalse(text_at(title))
            x("mousemove", 100, 500, "keydown", "shift")
            x("click", "--repeat", 6, 5, "keyup", "shift")
            wait("titles follow", lambda: text_at(title))
            capture("files-scrolled")
            click(370, 340)

    def test_links_open_their_targets(self):
        Path("folder-link").symlink_to("src")
        with self.project_window():
            tree = ["src", "main.rs", "z.bin"]
            files = ["file0.txt", "file5.txt", "file10.txt", "folder-link"]
            listed("link is listed", [*tree, *files])
            click(90, file_row(6))
            listed("target opened", ["main.rs", "z.bin"])
            click(370, 340)

    def test_typing_jumps_to_names_and_a_filter_hides_the_rest(self):
        Path("tools").mkdir()
        Path("tools/deep.txt").touch()
        with self.project_window():
            x("type", "--delay", "40", "file1")
            keys("alt+c")
            wait("typed name", lambda: clipboard() == "file10.txt")
            sleep(1.1)
            x("type", "f")
            sleep(0.1)
            keys("alt+c")
            wait("next name with this letter", lambda: clipboard() == "file0.txt")
            keys("ctrl+f")
            x("type", "--delay", "40", "MAIN")
            wait("field", lambda: text_at((40, 172, 90, 190)))
            capture("files-filter")
            keys("Return")
            capture("files-match")
            # Selecting everything leaves out the folder that leads to the match.
            # With one row selected, Escape would go back to the terminal.
            wait("only the match", lambda: names() == ["main.rs"])
            keys("ctrl+f", "Escape")
            files = ["file0.txt", "file5.txt", "file10.txt"]
            listed("all names", ["src", "main.rs", "z.bin", "tools", *files])
            # A hidden selection returns with its name.
            keys("End", "ctrl+f")
            x("type", "--delay", "40", "MAIN")
            wait("field again", lambda: text_at((40, 172, 90, 190)))
            keys("Escape", "alt+c")
            wait("selection is back", lambda: clipboard() == "file10.txt")
            click(370, 340)

    def test_a_range_leaves_out_folders_that_lead_to_a_match(self):
        Path("tools").mkdir()
        for name in ("main.txt", "other.txt"):
            Path("tools", name).touch()

        def selected(what, expected):
            def matches():
                keys("alt+c")
                sleep(0.1)
                return clipboard().splitlines() == expected

            wait(what, matches)

        with self.project_window():
            click(142, file_row(3))
            files = ["file0.txt", "file5.txt", "file10.txt"]
            tools = ["tools", "main.txt", "other.txt"]
            listed("open folders", ["src", "main.rs", "z.bin", *tools, *files])
            keys("ctrl+f")
            x("type", "--delay", "40", "main")
            wait("field", lambda: text_at((40, 172, 90, 190)))
            # The rows are src, main.rs, tools and main.txt.
            keys("Return", "Home", "Down")
            selected("one match", ["main.rs"])
            keys("shift+Down")
            selected("past the folder", ["main.rs", "main.txt"])
            keys("shift+Up")
            selected("back again", ["main.rs"])
            keys("shift+End")
            selected("all matches", ["main.rs", "main.txt"])
            keys("shift+Home")
            selected("not the first folder", ["main.rs"])
            keys("ctrl+f", "Escape")
            click(370, 340)

    def test_duplicate_and_properties(self):
        with self.project_window():
            keys("End", "Up", "Up", "ctrl+d")
            copy = Path("file0 copy.txt")
            wait("copy", copy.exists)
            self.assertEqual(copy.read_bytes(), Path("file0.txt").read_bytes())
            sleep(0.4)
            at_rest()
            keys("ctrl+d")
            wait("second copy", Path("file0 copy 2.txt").exists)
            keys("Home", "alt+Return")
            # The dialog has a light border and rows with titles.
            wait("properties", lambda: text_at((240, 400, 300, 440)))
            sleep(0.5)
            capture("files-properties")
            keys("Return")
            x("mousemove", 100, 600, "click", 1)
            wait("free space", lambda: text_at((5, 837, 116, 862)))
            capture("files-free-space")
            click(370, 340)

    def test_a_rectangle_selects_icons(self):
        with self.project_window():
            view(1)
            listed("icons", ["src", "file0.txt", "file5.txt", "file10.txt"])
            x("mousemove", 120, 500, "mousedown", 1, "mousemove", 110, 480)
            x("mousemove", 90, 420, "mousemove", 60, 350)
            sleep(0.3)
            capture("files-band")
            x("mouseup", 1)
            keys("alt+c")
            wait("one icon", lambda: clipboard() == "file5.txt")
            x("mousemove", 120, 500, "mousedown", 1, "mousemove", 110, 480)
            x("mousemove", 200, 420, "mousemove", 60, 200, "mouseup", 1)
            keys("alt+c")
            left = ["src", "file5.txt"]
            wait("left column", lambda: clipboard().splitlines() == left)
            x("mousemove", 120, 500, "mousedown", 1, "mousemove", 130, 480)
            x("mousemove", 160, 420, "mousemove", 200, 200, "mouseup", 1)
            keys("alt+c")
            everything = ["src", "file0.txt", "file5.txt", "file10.txt"]
            wait("both columns", lambda: clipboard().splitlines() == everything)
            click(370, 340)

    def test_pictures_show_previews_and_sort_by_dimensions(self):
        blue, red, green = (20, 60, 230), (230, 30, 20), (20, 200, 60)
        Image.new("RGB", (300, 200), blue).save("large.png")
        Image.new("RGB", (100, 400), green).save("tall.bmp")
        Image.new("RGB", (40, 40), red).save("tiny.png")
        old = time() - 60
        for name in ["large.png", "tall.bmp", "tiny.png"]:
            os.utime(name, (old, old))
        icons = (0, 165, 250, 830)
        with self.project_window():
            view(1)
            wait("preview", lambda: count(blue, icons) > 1000)
            wait("small picture", lambda: count(red, icons) > 200)
            wait("tall picture", lambda: count(green, icons) > 900)
            capture("files-previews")
            # Both share a line and stay in the middle of squares of 64 pixels.
            large, tall = box(blue, icons), box(green, icons)
            self.assertEqual(tall[3] - tall[1], 64)
            self.assertLessEqual(tall[2] - tall[0], 17)
            self.assertAlmostEqual(tall[1] + tall[3], large[1] + large[3], delta=2)
            view(3)
            # Show Dimensions, the second column of the third group.
            x("mousemove", 120, TITLES, "click", 3, "mousemove", 520, 700)
            wait("column menu", lambda: text_at((130, 185, 200, 205)))
            keys("Down", "Down", "Down", "Right", "Down", "Return")
            columns = [["size", 84], ["modified", 150], ["dimensions", 110]]
            wait("column", lambda: saved().get("columns") == columns)
            x("mousemove", 100, 500, "keydown", "shift")
            x("click", "--repeat", 12, 5, "keyup", "shift")
            sleep(0.4)
            capture("files-dimensions")
            click(200, TITLES)
            wait("sorted", lambda: saved().get("sort") == "dimensions")
            wait(
                "order of the pictures",
                lambda: (
                    [n for n in names() if n.endswith(".png")]
                    == ["tiny.png", "large.png"]
                ),
            )
            click(370, 340)


if __name__ == "__main__":
    unittest.main(verbosity=2)
