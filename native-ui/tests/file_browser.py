"""Navigate a real project with the GPUI Files dock in an isolated HOME."""

import os
import shutil
import subprocess as sp
import unittest
from pathlib import Path
from time import sleep
from unittest.mock import patch

import classic
from builtin_views import (
    FILES_WIDTH,
    ProjectDesktop,
    capture_view,
    check_hex,
    file_row,
    file_visible,
    hex_address,
    open_row,
    src_folder,
    text_at,
)
from cli import FAILED, Cli
from crash import title, window
from editor import check_draft, check_kept_draft, clipboard, keys
from file_edit import paste
from flow import (
    CLI,
    at_rest,
    click,
    confirm_paste,
    count,
    dividers,
    editor_at_right,
    move_divider,
    review,
    screen,
    terminal_active,
    wait,
    x,
)
from hosts import local_service
from launch_menu import stack_editor_on_files
from primary import put

from tests.test_daemon import visible


def dialog_error():
    """Pink text in a dialog. The blended edges of a yellow warning have less blue."""
    area = screen().crop((240, 380, 700, 545))
    return (
        sum(n for n, (r, g, b) in area.getcolors(100000) if r - g > 60 and b > g) > 20
    )


# Below the last row: the padding and border of the menu, and 6 to the window.
MARGIN = 11


def choose(row, command, *, folder=False):
    y = file_row(row)
    groups = [
        ["open", "cd", "external", "reveal", "bookmark"]
        if folder
        else ["open", "external", "reveal", "related", "bookmark"],
        ["path", "relative", "name", *(["tree"] if folder else [])],
        ["new", "mkdir"],
        ["cut", "copy", "paste"],
        ["rename", "duplicate", "move", "compress"],
        ["trash"],
        ["checksums", "properties"],
    ]

    def opened():
        return screen().getpixel((160, y + 8)) == classic.TOOLBAR

    x("mousemove", 152, y, "click", 3, "mousemove", 520, y)
    wait("file menu", opened)
    height = 32 * sum(map(len, groups)) + 9 * (len(groups) - 1)
    # A menu that does not fit below the pointer moves up.
    top = min(y + 5, 866 - MARGIN - height)
    for group in groups:
        if command in group:
            click(181, top + 16 + 32 * group.index(command))
            break
        top += 32 * len(group) + 9
    else:
        raise ValueError(command)
    wait("file menu closed", lambda: not opened())


ROOT = [
    "cd",
    "external",
    "reveal",
    "bookmark",
    "path",
    "name",
    "tree",
    "new",
    "mkdir",
    "cut",
    "copy",
    "paste",
    "rename",
    "duplicate",
    "move",
    "compress",
    "trash",
    "checksums",
    "properties",
]

ADDRESS_AND_TERMINAL = (58, 130, 184, 154), (270, 60, 345, 120)


def root_menu():
    click(232, 143)  # Folder actions


def choose_root(command, show=root_menu):
    show()
    x("sleep", 0.3)
    # Paste can be off, and the arrow keys skip it. Count from the other end after it.
    steps = ROOT.index(command)
    if steps < ROOT.index("paste"):
        move = ["Down"] * (steps + 1)
    else:
        move = ["Up"] * (len(ROOT) - steps)
    keys(*move, "Return")


def copy_path(row, path):
    def copied():
        # The row can still show the old entry after a move or rename.
        choose(row, "path", folder=path.is_dir())
        sleep(0.1)
        return clipboard() == str(path)

    wait("absolute path in clipboard", copied)


def address(path):
    click(150, 143)
    paste(path)
    keys("Return")


def folders():
    click(28, 143)  # The button before the path.


def follow(number):
    folders()
    # Sessions join the open menu once the service has listed them. This point is
    # between the number and the path, which can be long.
    y = 285 + 32 * (number - 1)
    wait("session in the menu", lambda: screen().getpixel((50, y)) == classic.TOOLBAR)
    click(150, y)


def files_view(wid):
    return Cli(None, wid).json("file", "views")["views"][0]


def follow_active():
    folders()
    keys("Down", "Return")


class FileBrowser(ProjectDesktop):
    def test_set_root_changes_only_the_file_tree(self):
        with self.project_window():
            choose(0, "open", folder=True)
            wait(
                "src contents at the root", lambda: file_visible(1) and not src_folder()
            )
            keys("ctrl+l", "ctrl+a", "ctrl+c")
            wait(
                "root address", lambda: clipboard() == str(self.source.parent.resolve())
            )
            keys("alt+Left")
            wait("previous folder", src_folder)
            click(370, 340)

    def test_blank_space_menu_targets_the_root_even_with_a_selection(self):
        def blank(command):
            choose_root(command, lambda: x("mousemove", 114, 370, "click", 3))

        with self.project_window():
            choose(1, "copy")
            blank("paste")
            copied = Path("main.rs")
            wait("pasted next to src", copied.exists)
            self.assertEqual(copied.read_bytes(), self.source.read_bytes())
            blank("mkdir")
            paste("empty")
            keys("Return")
            wait("folder in the root", Path("empty").is_dir)
            address("empty")
            wait("empty folder", lambda: not file_visible(2))
            blank("new")
            paste("example.txt")
            keys("Return")
            wait("file inside the empty folder", Path("empty/example.txt").is_file)
            click(830, 340)  # The terminal is to the right of Editor.

    def test_folder_actions_change_the_root_and_follow_it(self):
        root = Path.cwd()
        parent = root.parent

        def shows(path):
            def copied():
                choose_root("path")
                sleep(0.1)
                return clipboard() == str(path)

            wait(f"root {path}", copied)

        def address_and_terminal():
            image = screen()
            return [image.crop(b).tobytes() for b in ADDRESS_AND_TERMINAL]

        def moved(before):
            """The dialog is gone and Files went on, which closes its menu."""
            path, terminal = address_and_terminal()
            return terminal == before[1] and path != before[0]

        with self.project_window():
            shows(root)
            choose_root(
                "name", lambda: x("mousemove", 232, 143, "click", 3)
            )  # The right button opens it too.
            wait("copied name", lambda: clipboard() == root.name)
            choose_root("duplicate")
            copy = parent / f"{root.name} copy"
            wait("copy beside the root", lambda: (copy / "src/main.rs").is_file())
            address(str(copy))
            shows(copy)
            # Nothing is selected in a folder that was just opened. These keys
            # then never remove or copy the whole folder.
            click(114, 370)  # Leave the address.
            keys("Delete", "F2", "ctrl+x", "ctrl+c", "ctrl+d", "ctrl+m")
            x("sleep", 0.5)
            self.assertEqual(clipboard(), str(copy))
            self.assertEqual([p.name for p in parent.glob("*copy*")], [copy.name])
            self.assertTrue(src_folder(), "no dialog over the window")
            keys("ctrl+v")  # Nothing was cut or copied.
            x("sleep", 0.5)
            self.assertTrue(src_folder(), "no notice above the tree")
            before = address_and_terminal()
            choose_root("rename")
            x("sleep", 0.3)
            paste("renamed")
            keys("Return")
            renamed = parent / "renamed"
            wait("renamed root", renamed.is_dir)
            wait("Files at the renamed root", lambda: moved(before))
            shows(renamed)
            before = address_and_terminal()
            choose_root("trash")
            x("sleep", 0.3)
            keys("Tab", "Return")
            wait("root in Trash", lambda: not renamed.exists())
            wait("Files at the parent", lambda: moved(before))
            shows(parent)
            self.assertTrue(root.is_dir())
            address("/")
            shows(Path("/"))
            click(370, 340)

    def test_clipped_addresses_follow_the_end_and_show_the_full_path_on_hover(self):
        def tooltip():
            return (
                count(
                    classic.mix(classic.TOOLBAR, classic.ACCENT, 10),
                    (155, 145, 370, 176),
                )
                > 1200
            )

        with self.project_window():
            open_row(58, 1)
            wait("editor code", lambda: text_at((630, 145, 741, 160)))
            click(380, 380)
            x("mousemove", 150, 143)
            wait("clipped path tooltip", tooltip)
            x("mousemove", 480, 395)
            wait("tooltip dismissed", lambda: not tooltip())
            for y, area, path in [
                (143, (142, 132, 184, 151), Path.cwd()),
                (108, (615, 101, 818, 119), self.source.resolve()),
            ]:
                click(area[0] + 12, y)
                # The menu of folders leaves these keys to the path. The caret
                # moves the text a little, so compare only with the caret.
                keys("End")
                x("sleep", 0.3)
                end = screen().crop(area)
                keys("Home")
                wait(
                    "Home reveals the path prefix",
                    lambda area=area, end=end: screen().crop(area) != end,
                )
                keys("End")
                wait(
                    "End returns to the filename",
                    lambda area=area, end=end: screen().crop(area) == end,
                )
                keys("ctrl+a", "ctrl+c")
                wait("full address copied", lambda path=path: clipboard() == str(path))
                click(380, 380)
            address("/")
            wait(
                "short address",
                lambda: not src_folder() and not text_at((120, 131, 184, 152)),
            )
            click(380, 380)
            x("mousemove", 150, 143, "sleep", 1)
            self.assertFalse(tooltip())

    def test_address_menu_clipboard_and_rename_preserve_the_field(self):
        def menu():
            x("mousemove", 140, 143, "click", 3, "mousemove", 540, 230)
            wait(
                "address menu", lambda: screen().getpixel((152, 153)) == classic.TOOLBAR
            )

        with self.project_window():
            click(140, 143)
            paste("one二")
            keys("ctrl+a")
            put("clipboard", "old")
            menu()
            click(172, 196)
            wait("copy selected text", lambda: clipboard() == "one二")
            put("clipboard", "new")
            menu()
            click(172, 228)
            check_draft("new")
            put("clipboard", "unchanged")
            menu()
            keys("Home", "Return")
            wait("cut selected text", lambda: clipboard() == "new")
            put("clipboard", "clean")
            keys("End")  # Text that Cut left would stay before the next one.
            menu()
            keys("Down", "Return")
            wait(
                "address menu closed",
                lambda: screen().getpixel((152, 153)) != classic.TOOLBAR,
            )
            check_kept_draft("clean")
            keys("Escape")
            choose(1, "rename")
            keys("ctrl+a")
            put("clipboard", "renamed.rs")
            x("mousemove", 330, 440, "click", 3, "mousemove", 800, 600)
            wait(
                "rename menu", lambda: screen().getpixel((342, 450)) == classic.TOOLBAR
            )
            click(362, 525)
            check_draft("renamed.rs")
            self.assertTrue(self.source.exists())
            keys("Return")
            wait("renamed using pasted name", Path("src/renamed.rs").exists)
            click(380, 380)

    def test_keyboard_selection_paths_and_menu_shortcuts(self):
        with self.project_window():
            keys("Down", "ctrl+shift+c")
            wait(
                "selected file path", lambda: clipboard() == str(self.source.resolve())
            )
            keys("ctrl+alt+c")
            wait("relative file path", lambda: clipboard() == "src/main.rs")
            keys("alt+c")
            wait("file name", lambda: clipboard() == "main.rs")
            x("mousemove", 152, file_row(0), "click", 3, "mousemove", 530, 180)
            wait(
                "folder menu", lambda: screen().getpixel((160, 186)) == classic.TOOLBAR
            )
            keys("alt+c")
            wait("right-clicked folder name", lambda: clipboard() == "src")
            keys("Down", "Return")
            wait("keyboard opened source", lambda: text_at((320, 143, 485, 159)))
            check_draft(self.source.read_text())
            click(830, 340)  # The terminal is to the right of Editor.

    def test_a_click_previews_a_file_and_leaves_the_keyboard_in_files(self):
        original = self.source.read_text()

        def opened(left=611):
            # The terminal has text in the same place, but not in this color.
            return count(classic.FUNCTION, (left, 137, left + 155, 165)) > 0

        def trash():
            return count(classic.ACCENT, (500, 430, 700, 600)) > 800

        with self.project_window():
            click(58, file_row(1))
            wait("preview in a new Editor beside Files", lambda: opened(289))
            keys("alt+c")
            wait("name of the selected file", lambda: clipboard() == "main.rs")
            # Text selects names. It never reaches the document.
            keys("z", "alt+c")
            wait("typing selects in Files", lambda: clipboard() == "z.bin")
            editor_at_right()
            click(58, file_row(1))
            keys("Delete")
            wait("Delete asks about the file", trash)
            keys("Escape")
            wait("canceled", lambda: not trash())
            keys("Return")
            check_draft(original)
            click(58, file_row(2))
            wait("another preview", hex_address)
            x("mousemove", 58, file_row(1), "click", "--repeat", 2, "--delay", 90, 1)
            wait("double click", opened)
            check_kept_draft(original)
            self.assertEqual(self.source.read_text(), original)
            click(370, 340)

    def test_a_click_keeps_files_in_front_of_an_editor_in_the_same_stack(self):
        with self.project_window():
            stack_editor_on_files()
            wait("Editor covers Files", lambda: not src_folder())
            click(28, 68)
            wait("Files in front", src_folder)
            click(58, file_row(1))
            sleep(0.5)
            self.assertTrue(src_folder())
            keys("alt+c")
            wait("Files has the keyboard", lambda: clipboard() == "main.rs")
            keys("Return")
            wait("Editor in front", lambda: not src_folder())
            check_draft(self.source.read_text())
            click(370, 340)

    def test_folder_menu_fits_and_wheel_does_not_shift_commands(self):
        with self.project_window():
            y = file_row(0)
            height = 21 * 32 + 6 * 9
            top = min(y + 5, 866 - MARGIN - height)
            last = top + height - 26, top + height - 2
            x("mousemove", 152, y, "click", 3, "mousemove", 540, y)
            # Its shortcut is right of the text in the status bar.
            wait("last command visible", lambda: text_at((404, last[0], 489, last[1])))
            before = screen()
            # Check both sides of the divider in the popup.
            self.assertTrue(text_at((403, top + 7, 489, top + 27)))
            self.assertNotEqual(before.getpixel((320, top + 164)), classic.TOOLBAR)
            box = (157, top, 497, top + height)
            x("mousemove", 299, top + 205, "click", 5, "mousemove", 540, y)
            wait(
                "no scrolling or scrollbar",
                lambda: screen().crop(box) == before.crop(box),
            )
            keys("End", *["Up"] * 4, "Return", "ctrl+c")
            wait(
                "moved across divider to Move to",
                lambda: clipboard() == str(Path.cwd()),
            )
            keys("Escape")
            click(370, 340)

    def test_new_folder_and_file_shortcuts_preserve_name_editing(self):
        target = self.source.parent / "notes"
        with self.project_window():
            keys("ctrl+shift+n")
            x("type", "notes")
            check_kept_draft("notes")
            keys("Return")
            wait("new folder shown", lambda: target.is_dir() and file_visible(3))
            click(74, file_row(1))
            keys("ctrl+n")
            paste("todo.txt")
            keys("Return")
            created = target / "todo.txt"
            wait("new text file", created.exists)
            paste("edited")
            keys("ctrl+s")
            wait("saved the new file", lambda: created.read_text() == "edited")
            click(830, 340)  # The terminal is to the right of Editor.

    def test_short_window_keeps_keyboard_selection_visible(self):
        with self.project_window() as wid:
            x("windowsize", wid, 940, 400)
            wait(
                "resized window",
                lambda: "HEIGHT=400" in x("getwindowgeometry", "--shell", wid),
            )
            x("mousemove", 150, file_row(0), "click", 3, "mousemove", 520, 290)
            keys("End")
            wait(
                "bottom action highlighted",
                lambda: screen().getpixel((372, 380)) == classic.SELECTED,
            )
            keys("Home", "Return")
            wait(
                "folder opened",
                lambda: file_visible(1) and not src_folder() and not file_visible(2),
            )
            copy_name = self.source.name
            keys("Home", "alt+c")
            wait("folder contents selectable", lambda: clipboard() == copy_name)
            click(370, 310)

    def test_file_details_follow_selection(self):
        self.source.chmod(0o640)
        for i in range(22):
            self.source.with_name(f"sample-{i:02}.txt").touch()
        with self.project_window():
            permission = (5, 837, 116, 862)
            size = (190, 837, 248, 862)
            wait("folder permissions", lambda: text_at(permission))
            self.assertFalse(text_at(size))
            open_row(58, 1)
            wait("file size", lambda: text_at(size))
            self.assertTrue(text_at(permission))
            # The last row stays usable above the details strip after opening a file.
            click(68, file_row(24))
            wait("z.bin opens from the bottom row", hex_address)
            copy_path(0, self.source.parent.resolve())
            wait("no recursive folder size", lambda: not text_at(size))
            self.assertTrue(text_at(permission))
            click(370, 340)

    def test_show_in_files_pane_keeps_the_last_row_above_the_details(self):
        for i in range(60):
            self.source.with_name(f"sample-{i:02}.txt").touch()
        self.source.with_name("zz.txt").write_text("last\n")
        # The selected row has this color beside its short name.
        bottom = (170, 700, 180, 864)

        def selected():
            return count(classic.SELECTED, bottom)

        with self.project_window():
            open_row(58, 1)
            wait("details below the list", lambda: text_at((5, 837, 116, 862)))
            x("mousemove", 100, 500, "click", "--repeat", 40, "5")
            wait("end of the list", lambda: not src_folder())
            at_rest((0, 165, 270, 830))
            click(68, 829)
            x("mousemove", 450, 470)  # The row under the pointer has another color.
            wait("last file selected", lambda: selected() >= 180)
            capture_view("last-file")
            x("mousemove", 100, 500, "click", "--repeat", 40, "4")
            wait("top of the list", src_folder)
            at_rest((0, 165, 270, 830))
            # Selecting the folder makes the reveal load other details.
            click(142, file_row(0))
            wait("folder closed", lambda: not file_visible(2))
            click(920, 110)
            wait(
                "Editor menu", lambda: screen().getpixel((929, 180)) == classic.TOOLBAR
            )
            keys("Down", "Down", "Return")
            wait("last row revealed", lambda: selected() >= 180)
            sleep(0.5)
            capture_view("show-in-files")
            self.assertGreaterEqual(selected(), 180)
            click(370, 340)

    def test_large_folder_ends_at_last_file(self):
        big = Path("src/many")
        big.mkdir()
        for index in range(2300):
            (big / f"part-{index:04}.txt").touch()
        with self.project_window():
            click(68, file_row(1))

            def last_part():
                # main.rs and z.bin come after the expanded "many" folder.
                keys("End", "Up", "Up", "ctrl+shift+c")
                return clipboard() == str(big.resolve() / "part-2299.txt")

            wait("last sorted entry past 2048 files", last_part)
            keys("Up", "alt+c")
            wait("preceding entry in folder", lambda: clipboard() == "part-2298.txt")
            click(370, 340)

    def test_git_badges_follow_edits_deletions_and_an_external_commit(self):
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
        removed = Path("src/removed.txt")
        removed.write_text("before")
        git("add", "src")
        git("commit", "-qm", "original")
        removed.unlink()
        self.source.write_text("fn edited() {}")
        Path("src/new.txt").write_text("new")

        def badge(index, color):
            y = file_row(index)
            pixels = screen().crop((180, y - 9, 250, y + 9)).getcolors(3000)
            return any(
                max(abs(a - b) for a, b in zip(rgb, color)) < 22 for _, rgb in pixels
            )

        with self.project_window():
            wait("modified file", lambda: badge(1, (255, 214, 154)))
            wait("new file", lambda: badge(2, (88, 217, 161)))
            wait("deleted count on parent", lambda: badge(0, (255, 178, 181)))
            git("add", "--all")
            git("commit", "-qm", "new state")
            wait("clean tree after commit", lambda: not text_at((180, 170, 250, 231)))
            click(370, 340)

    def test_ignored_files_hide_and_follow_the_rules_of_git(self):
        def git(*args):
            who = ("-c", "user.name=Demo", "-c", "user.email=demo@example.org")
            sp.run(["git", *who, *args], check=True, timeout=5)

        git("init", "-qb", "main")
        for path in ("target/debug/out", "kept.log", "new.log", "readme.txt"):
            Path(path).parent.mkdir(parents=True, exist_ok=True)
            Path(path).write_text("text")
        rules = Path(".gitignore")
        rules.write_text("target/\n*.log\n")
        git("add", "-f", "kept.log")
        git("commit", "-qm", "original")
        source = ["src", "main.rs", "z.bin"]
        every = [*source, "target", ".gitignore", "kept.log", "new.log", "readme.txt"]
        some = [*source, ".gitignore", "kept.log", "readme.txt"]
        shell = [CLI[0], "open", "--", "/bin/bash", "--noprofile", "--norc", "-i"]
        with local_service(), window(cli=shell) as wid:
            title(wid, "Session 1")
            keys("ctrl+shift+b")
            wait("Files", lambda: file_visible(0))
            cli = Cli(None, wid)
            cli.json("file", "expand", Path("src").resolve())

            def listed(names):
                def same():
                    entries = cli.json("file", "entries")["entries"]
                    return [Path(entry["path"]).name for entry in entries] == names

                wait(f"{len(names)} entries", same)

            def selected():
                return [Path(path).name for path in files_view(wid)["selected"]]

            listed(every)
            # An open folder can be hidden and comes back as it was.
            cli.json("file", "expand", Path("target").resolve())
            keys("End", "alt+i")
            listed(some)
            self.assertEqual(selected(), ["readme.txt"])
            self.assertFalse(files_view(wid)["ignored"])
            keys("alt+v")
            x("sleep", 0.3)
            capture_view("files-ignored")
            keys("Escape")
            out = Path("target/debug/out").resolve()
            reason = cli.fails(FAILED, "file", "show", out)
            self.assertIn("Files does not list", reason)
            listed(some)
            cli.json("file", "select", Path("readme.txt").resolve())
            # A folder that excludes itself, as tools create it.
            Path("cache").mkdir()
            Path("cache/.gitignore").write_text("*\n")
            listed(some)
            # Every change of the rules or the index counts at once.
            with rules.open("a") as file:
                file.write("readme.txt\n")
            listed([name for name in some if name != "readme.txt"])
            # A hidden entry keeps the selection, as with hidden files.
            rules.write_text("target/\n")
            listed([name for name in every if name != "target"])
            self.assertEqual(selected(), ["readme.txt"])
            Path(".git/info/exclude").write_text("*.log\n")
            listed(some)
            git("add", "-f", "new.log")
            listed([name for name in every if name != "target"])
            Path("late.log").write_text("text")
            Path("shown.txt").write_text("text")
            listed(
                [*source, ".gitignore", "kept.log", "new.log", "readme.txt"]
                + ["shown.txt"]
            )
            keys("Home")
            cli.json("file", "folder", Path("target").resolve())
            listed(["debug"])
            cli.json("file", "folder", Path("src").resolve())
            listed(["main.rs", "z.bin"])
            # The rules of the folders above count here too.
            rules.write_text("target/\nz.bin\n")
            listed(["main.rs"])
            cli.json("file", "folder", Path.cwd())
            listed(
                ["src", ".gitignore", "kept.log", "new.log", "readme.txt"]
                + ["shown.txt"]
            )
            keys("alt+i")
            listed(
                ["cache", "src", "target"]
                + [".gitignore", "kept.log", "late.log", "new.log"]
                + ["readme.txt", "shown.txt"]
            )
            # The switch also counts for a repository below the folder.
            cli.json("file", "folder", Path.cwd().parent)
            cli.json("file", "expand", Path.cwd())
            keys("alt+i")
            below = ["hello", "src", ".gitignore", "kept.log", "new.log", "readme.txt"]
            listed([*below, "shown.txt"])
            Path(".git/info/exclude").write_text("*.log\nshown.txt\n")
            listed(below)
            # A folder is read again when it opens, also if its rules were watched.
            for path in ("src/a/deep.txt", ".github/workflows/test.yml"):
                Path(path).parent.mkdir(parents=True)
                Path(path).write_text("text")
            cli.json("file", "folder", Path.cwd())
            for path in ("src", "src/a"):
                cli.json("file", "expand", Path(path).resolve())
            rest = ["main.rs", ".gitignore", "kept.log", "new.log", "readme.txt"]
            listed([".github", "src", "a", "deep.txt", *rest])
            cli.json("file", "collapse", Path("src").resolve())
            cli.json("file", "expand", Path("src").resolve())
            listed([".github", "src", "a", *rest])
            # It is also read again when it comes back on the screen.
            for path in (".github", ".github/workflows"):
                cli.json("file", "expand", Path(path).resolve())
            source = ["src", "a", *rest]
            listed([".github", "workflows", "test.yml", *source])
            keys("ctrl+h")
            listed([name for name in source if name != ".gitignore"])
            Path(".github/late.yml").write_text("text")
            sleep(0.5)
            keys("ctrl+h")
            listed([".github", "workflows", "test.yml", "late.yml", *source])
            keys("alt+i")
            for key in ("ctrl+h", "alt+i", "ctrl+h"):
                keys(key)
                sleep(0.3)
            listed([".github", "workflows", "test.yml", "late.yml", *source])
            wait("an answer", lambda: "loading" not in cli.text("file", "views"))

    def test_external_changes_preserve_selection_and_expansion(self):
        with self.project_window():
            keys("Down")
            extra = self.source.with_name("another.rs")
            extra.write_text("fn extra() {}")
            wait("file added before the selection", lambda: file_visible(3))
            keys("ctrl+alt+c")
            wait("still on original file", lambda: clipboard() == "src/main.rs")
            extra.unlink()
            wait("external delete reflected", lambda: not file_visible(3))
            self.source.parent.rename("code")

            def renamed_path():
                keys("ctrl+alt+c")
                return clipboard() == "code/main.rs"

            wait("expanded directory and selection moved together", renamed_path)
            click(370, 340)

    def test_replaced_folder_stays_expanded_and_watched(self):
        fresh = Path.cwd().parent / "fresh"
        fresh.mkdir()
        (fresh / "one.txt").write_text("1")
        folder = self.source.parent
        with self.project_window():
            shutil.rmtree(folder)
            fresh.rename(folder)
            wait("replacement listed", lambda: file_visible(1) and not file_visible(2))
            (folder / "two.txt").write_text("2")
            wait("later change in the replacement", lambda: file_visible(2))
            click(370, 340)

    @unittest.skipIf(os.geteuid() == 0, "root may read every folder")
    def test_an_unreadable_folder_closes_together_with_its_error(self):
        locked = Path.cwd() / "src/.vault"
        locked.mkdir()
        locked.chmod(0)
        self.addCleanup(locked.chmod, 0o700)

        def error():
            # Between the four rows and the bar at the bottom.
            return text_at((10, 300, 240, 810))

        with self.project_window():
            wait("folder listed", lambda: file_visible(3))
            self.assertFalse(error())
            click(142, file_row(1))
            wait("reason below the tree", error)
            capture_view("unreadable-folder")
            keys("ctrl+h")
            wait("no reason for a hidden folder", lambda: not error())
            keys("ctrl+h")
            wait("reason with the folder", error)
            click(142, file_row(1))
            wait("no reason for a closed folder", lambda: not error())
            click(370, 340)

    def test_refresh_reloads_directory_after_external_change(self):
        with self.project_window():
            new = Path.cwd() / "extra.rs"
            new.write_text("fn main() {}")
            self.assertTrue(text_at((86, 95, 102, 111)), "visible refresh icon")
            click(94, 103)  # Beside Parent folder
            # Only Refresh also closes src. A noticed change would keep it open.
            wait("refreshed root", lambda: file_visible(1) and not file_visible(2))
            copy_path(1, new)
            click(370, 340)

    def test_keyboard_address_and_failed_navigation_preserve_tree(self):
        with self.project_window():
            keys("ctrl+l", "ctrl+c")
            wait("address selected", lambda: clipboard() == str(Path.cwd()))
            paste("missing-folder")
            keys("Return")
            wait("directory error above the tree", lambda: text_at((12, 265, 225, 380)))
            keys("Escape")
            wait("original tree restored", lambda: not text_at((12, 265, 225, 380)))
            copy_path(1, self.source.resolve())
            click(370, 340)

    def test_the_path_opens_the_menu_and_typing_closes_it(self):
        def shown():
            return screen().getpixel((300, 181)) == classic.TOOLBAR

        with self.project_window():
            click(110, 143)
            wait("menu below the path", shown)
            click(150, 143)  # Only moves the caret.
            x("sleep", 0.3)
            self.assertTrue(shown())
            keys("ctrl+a", "ctrl+c")
            wait("copied path", lambda: clipboard() == str(Path.cwd()))
            self.assertTrue(shown())
            keys("Down", "Escape")
            wait("closed by Escape", lambda: not shown())
            # The clipboard must not still hold the path that was copied before.
            sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"-", check=True)
            keys("ctrl+a", "ctrl+c")
            wait("the path stays", lambda: clipboard() == str(Path.cwd()))
            keys("ctrl+l")
            wait("menu of the shortcut", shown)
            x("type", "src")
            wait("closed by typing", lambda: not shown())
            keys("Return")
            wait("typed folder", lambda: not src_folder())
            copy_path(0, self.source.resolve())
            click(370, 340)

    def test_enter_home_path_back_forward_up(self):
        # A sibling outside the initial tree, with spaces and non-ASCII text.
        sibling = Path.cwd().parent / "另一个 project"
        sibling.mkdir()
        target = sibling / "hello.txt"
        target.write_text("Another folder\n")
        with self.project_window():
            address(f" ~/{sibling.relative_to(Path.home())}  ")
            wait("single sibling file", lambda: not file_visible(1))
            copy_path(0, target)
            click(16, 103)  # Back
            wait("src folder", lambda: file_visible(0))
            copy_path(0, Path.cwd() / "src")
            click(42, 103)  # Forward
            wait("sibling file", lambda: file_visible(0))
            copy_path(0, target)
            click(68, 103)  # Up
            wait("two project folders", lambda: file_visible(1))
            copy_path(0, Path.cwd())
            click(370, 340)

    def test_context_menu_open_code_hex_and_copy_relative_path(self):
        with self.project_window():
            choose(1, "relative")
            wait("relative file path", lambda: clipboard() == "src/main.rs")
            choose(2, "open")
            editor_at_right()
            wait("open binary as bytes", hex_address)
            check_hex("00 FF 47 6C 61 64 21 21")
            choose(1, "open")
            wait(
                "open Rust as code",
                lambda: text_at((611, 137, 766, 165)) and not hex_address(),
            )
            check_draft(self.source.read_text())
            click(370, 340)

    def test_create_folder_and_file_without_replacing_existing_content(self):
        original = self.source.read_bytes()
        folder = Path.cwd() / "src/新 folder"
        created = folder / "test.rs"
        with self.project_window():
            choose(1, "new")  # New file next to main.rs.
            paste("main.rs")
            keys("Return")
            wait(
                "name collision keeps the form open",
                dialog_error,
            )
            self.assertEqual(self.source.read_bytes(), original)
            keys("Escape")
            wait("tree restored after cancel", lambda: not dialog_error())
            choose(1, "mkdir")  # New folder next to main.rs.
            paste(folder.name)
            keys("Return")
            wait(
                "new folder shown before files",
                lambda: folder.is_dir() and file_visible(3),
            )
            copy_path(1, folder)
            choose(1, "new", folder=True)  # New file inside the collapsed folder.
            paste(created.name)
            keys("Return")
            wait(
                "new file appears in expanded folder",
                lambda: created.exists() and file_visible(4),
            )
            paste("fn test() {}")
            keys("ctrl+s")
            wait(
                "editor saved the new file",
                lambda: created.read_text() == "fn test() {}",
            )
            copy_path(2, created)
            click(830, 340)  # The terminal is to the right of Editor.

    def test_create_in_empty_root_and_reject_parent_paths(self):
        empty = Path.cwd().parent / "empty"
        empty.mkdir()
        with self.project_window():
            address(str(empty))
            wait("empty folder", lambda: not src_folder() and not file_visible(2))
            choose_root("mkdir")
            paste("../outside")
            keys("Return")
            wait("invalid name in modal", dialog_error)
            self.assertFalse((empty.parent / "outside").exists())
            paste("child")
            keys("Return")
            wait("new child", lambda: (empty / "child").is_dir() and file_visible(0))
            copy_path(0, empty / "child")
            click(370, 340)

    def test_default_app_receives_the_selected_file_and_containing_folder(self):
        # Register a local desktop handler in the test HOME. Let real GIO
        # resolve and launch it without opening a personal editor.
        entry = Path.home() / ".local/share/applications/read-file.desktop"
        entry.parent.mkdir(parents=True, exist_ok=True)
        copied = Path.home() / "opened.rs"
        entry.write_text(
            "[Desktop Entry]\nType=Application\nName=Read file\n"
            f"Exec=/usr/bin/cp %f {copied}\nMimeType=text/rust;text/plain;\n"
        )
        folder_entry = entry.with_name("show-folder.desktop")
        opened = Path.home() / "opened-folder"
        folder_entry.write_text(
            "[Desktop Entry]\nType=Application\nName=Show folder\n"
            f"Exec=/usr/bin/ln -s %f {opened}\nMimeType=inode/directory;\n"
        )
        apps = Path.home() / ".config/mimeapps.list"
        apps.parent.mkdir(exist_ok=True)
        apps.write_text(
            "[Default Applications]\ntext/rust=read-file.desktop;\n"
            "text/plain=read-file.desktop;\ninode/directory=show-folder.desktop;\n"
        )
        for path in (entry, copied, apps, folder_entry, opened):
            self.addCleanup(path.unlink, missing_ok=True)
        with self.project_window():
            choose(1, "external")
            wait(
                "desktop application received the Rust source",
                lambda: (
                    copied.exists() and copied.read_bytes() == self.source.read_bytes()
                ),
            )
            choose(1, "reveal")
            wait(
                "file manager received the containing folder",
                lambda: (
                    opened.is_symlink()
                    and opened.resolve() == self.source.resolve().parent
                ),
            )
            click(370, 340)

    def test_a_trashed_root_does_not_follow_its_shell(self):
        cli = [CLI[0], "open", "--", "/bin/bash", "--noprofile", "--norc", "-i"]
        root = Path.cwd()
        with local_service(), window(cli=cli) as wid:
            title(wid, "Session 1")
            x("type", "cd src")
            keys("Return", "ctrl+shift+b")
            wait("Files", lambda: file_visible(0))
            src = {"follow": "active", "folder": str(root / "src")}
            wait("shell in src", lambda: files_view(wid).items() >= src.items())
            move_divider(220, FILES_WIDTH)
            wait("wider Files", lambda: FILES_WIDTH in dividers())
            choose_root("trash")
            x("sleep", 0.3)
            keys("Tab", "Return")
            wait("src in Trash", lambda: not (root / "src").exists())
            # The shell is now inside the Trash. Files looks at it every second.
            x("sleep", 2.5)
            view = files_view(wid)
            self.assertEqual((view["follow"], view["folder"]), ("fixed", str(root)))

    def test_pin_files_to_a_background_tab(self):
        cli = [CLI[0], "open", "--", "/bin/bash", "--noprofile", "--norc", "-i"]
        with local_service() as api, window(cli=cli) as wid:
            title(wid, "Session 1")
            x("type", "cd src && pwd")
            keys("Return")
            wait(
                "first Bash in src",
                lambda: (
                    f"\n{Path.cwd()}/src\n"
                    in visible(api.call("poll", id=1, after=0, wait=0))
                ),
            )
            keys("ctrl+shift+t")
            title(wid, "Session 2")
            x("type", f"cd {Path.cwd()} && pwd")
            keys("Return")
            wait(
                "second shell in the project root",
                lambda: (
                    f"\n{Path.cwd()}\n"
                    in visible(api.call("poll", id=2, after=0, wait=0))
                ),
            )
            keys("ctrl+shift+b")
            wait("project tree", lambda: file_visible(0))
            # Files goes along with the tabs from the start.
            active = {"follow": "active", "folder": str(Path.cwd())}
            wait("second shell", lambda: files_view(wid).items() >= active.items())
            keys("ctrl+Tab")
            title(wid, "Session 1")
            src = active | {"folder": str(self.source.parent.resolve())}
            wait("first shell", lambda: files_view(wid).items() >= src.items())
            keys("ctrl+Tab")
            title(wid, "Session 2")
            wait("second again", lambda: files_view(wid).items() >= active.items())
            wait("its tree", lambda: src_folder() and not file_visible(1))
            follow(1)
            wait("show background tab files", lambda: file_visible(1))
            copy_path(0, self.source.resolve())
            title(wid, "Session 2")
            # The same row again stays in the folder.
            follow(1)
            pinned = {"follow": "fixed", "folder": str(self.source.parent.resolve())}
            wait("fixed folder", lambda: files_view(wid).items() >= pinned.items())
            follow_active()
            wait(
                "switch to current folder", lambda: src_folder() and not file_visible(1)
            )
            copy_path(0, Path.cwd() / "src")

            def prompts():
                return visible(api.call("poll", id=2, after=0, wait=0)).count("$")

            # A held Enter chooses once and does not reach the terminal.
            click(370, 340)
            before = prompts()
            click(110, 143)
            keys("Down")
            x("keydown", "Return", "sleep", 1, "keyup", "Return")
            wait("fixed again", lambda: files_view(wid)["follow"] == "fixed")
            self.assertEqual(prompts(), before)
            # Without a chosen row Enter only closes the menu.
            follow_active()
            wait("active again", lambda: files_view(wid)["follow"] == "active")
            folders()
            keys("Return")
            x("sleep", 0.5)
            self.assertEqual(files_view(wid)["follow"], "active")

    def test_follow_another_window_and_a_detached_session_without_claiming_either(self):
        bash = ["--", "/bin/bash", "--noprofile", "--norc", "-i"]
        root = Path.cwd()
        background = root / "background"
        background.mkdir()
        (background / "hidden-tab.txt").write_text("only on the detached shell")

        def focus(wid):
            x("windowraise", wid, "windowfocus", wid)

        def at(folder):
            keys("ctrl+l", "ctrl+a", "ctrl+c", "Escape")
            return clipboard() == str(folder)

        with local_service() as api, window(cli=[CLI[0], "open", *bash]) as files:
            title(files, "Session 1")
            keys("ctrl+shift+b")
            wait("project tree", lambda: file_visible(0))
            with window(cli=[CLI[0], "open", "--cd", root / "src", *bash]) as other:
                title(other, "Session 2")
                focus(files)
                follow(2)  # It has a controller in a separate process.
                wait("follow the other window", lambda: at(root / "src"))
                focus(other)
                x("type", "cd ..")
                keys("Return")
                focus(files)
                wait("follow cd in the other window", lambda: at(root))
                title(other, "Session 2")

            def controllers():
                return {s["id"]: s["controlled"] for s in api.call("list")["sessions"]}

            wait(
                "the other window released its shell",
                lambda: controllers() == {1: True, 2: False},
            )
            sid = sp.check_output(
                [CLI[0], "open", "--detach", "--cd", background, *bash],
                text=True,
                timeout=5,
            )
            self.assertEqual(int(sid), 3)
            focus(files)
            follow(3)  # It started after the first menu opened.
            wait("follow a shell without a tab", lambda: at(background))
            self.assertEqual(controllers(), {1: True, 2: False, 3: False})
            follow_active()
            wait("restore this window's folder", lambda: at(root))

    def test_change_folder_rebuilds_an_empty_wrapped_prompt(self):
        target = Path.cwd() / "plugins-and-extensions-for-this-project" / "hooks"
        target.mkdir(parents=True)
        rc = Path.home() / ".bashrc"
        rc.write_text("PS1='dev@workstation:\\w$ '\n")
        self.addCleanup(rc.unlink)
        with (
            patch.dict(os.environ, SHELL="/bin/bash"),
            local_service() as api,
            window(cli=[CLI[0], "open"]) as wid,
        ):
            title(wid, "Session 1")
            keys("ctrl+shift+b")
            wait("project tree", lambda: file_visible(1))
            click(100, file_row(0))
            wait("nested folder", lambda: file_visible(2))
            choose(1, "cd", folder=True)
            prompt = f"dev@workstation:~/{target.relative_to(Path.home())}$"

            def refreshed():
                frame = api.call("poll", id=1, after=0, wait=0)
                return visible(frame).replace("\n", "").rstrip().endswith(prompt)

            wait("new directory at the live prompt", refreshed)

    def test_change_folder_without_submitting_pending_input(self):
        target = Path.cwd() / "src ' $(touch injected) ~"
        Path("src").rename(target)
        rc = Path.home() / ".bashrc"
        rc.write_text("PS1='dev@host:\\w$ '\n")
        self.addCleanup(rc.unlink)
        with (
            patch.dict(os.environ, SHELL="/bin/bash"),
            local_service() as api,
            window(cli=[CLI[0], "open"]) as wid,
        ):

            def output():
                return visible(api.call("poll", id=1, after=0, wait=0))

            title(wid, "Session 1")
            x("type", "pwd > pending")
            keys("Left")
            wait("pending command", lambda: "pwd > pending" in output())
            keys("ctrl+shift+b")
            wait("project tree", lambda: file_visible(0))
            choose(0, "cd", folder=True)
            prompt = f"dev@host:~/{target.relative_to(Path.home())}$ pwd > pending"
            wait(
                "new Bash prompt with pending input",
                lambda: prompt in output().replace("\n", ""),
            )
            self.assertFalse(Path("injected").exists())
            self.assertFalse(Path("pending").exists())
            pending = target / "pendinXg"
            self.assertFalse((target / "pending").exists())
            keys("shift+x", "Return")
            wait(
                "pending command runs in the new directory on Enter",
                lambda: pending.exists() and pending.read_text().strip() == str(target),
            )

    def test_review_cd_then_follow_the_shell(self):
        cli = [CLI[0], "open", "--", "/bin/bash", "--noprofile", "--norc", "-i"]
        with local_service() as api, window(cli=cli) as wid:

            def output():
                return visible(api.call("poll", id=1, after=0, wait=0))

            title(wid, "Session 1")
            keys("ctrl+shift+b")
            wait("project tree", lambda: file_visible(0))
            choose(0, "cd", folder=True)
            wait("review folder change", review)
            self.assertNotIn("cd --", output())
            confirm_paste()
            wait("command in Bash", lambda: "cd --" in output())
            wait("terminal ready", terminal_active)
            keys("Return")
            x("type", "pwd")
            keys("Return")
            wait("shell changed directory", lambda: f"\n{Path.cwd()}/src\n" in output())
            wait("follow Bash into src", lambda: file_visible(1))
            copy_path(0, self.source.resolve())
            click(370, 340)
            x("type", "cd ..")
            keys("Return")
            wait("follow Bash to parent", lambda: not file_visible(1))
            copy_path(0, Path.cwd() / "src")


if __name__ == "__main__":
    unittest.main(verbosity=2)
