"""Extract and compress archives in Files and Editor."""

import gzip
import os
import subprocess as sp
import tarfile
import unittest
from hashlib import sha256
from io import BytesIO
from pathlib import Path
from time import sleep
from zipfile import ZipFile

import classic
from builtin_views import ProjectDesktop, text_at
from editor import clipboard, keys, set_clipboard
from flow import (
    ROOT,
    at_rest,
    capture,
    click,
    count,
    editor_at_right,
    screen,
    wait,
    x,
)

# The rows below in the menu of an entry, counted from its end.
EXTRACT, COMPRESS = 5, 4


def seven_zip(*args):
    sp.run([ROOT / "native-ui/target/release/7zz", *args], check=True, timeout=60)


def dialog():
    return text_at((280, 380, 700, 500))


def question():
    return screen().crop((230, 360, 680, 400)).tobytes()


def closed():
    wait("dialog closed", lambda: not dialog())


def refused():
    """The dialog closes, and another one says why."""
    before = question()
    keys("Return")
    wait("asked again", lambda: dialog() and question() != before)
    at_rest()


def selected(name):
    def matches():
        keys("alt+c")
        sleep(0.1)
        return clipboard() == name

    wait(f"{name} is selected", matches)


def select(name):
    """Type the name in the tree."""
    sleep(1.1)  # Forget what was typed before.
    x("type", "--delay", 40, name)
    selected(name)


def menu(row, key="Menu", *, blank=False):
    """Open the menu of the selected entry, or of the folder below the tree."""
    if blank:
        x("mousemove", 114, 370, "click", 3)
    else:
        keys(key)
    # Even the shortest menu extends past Files over the terminal.
    wait("Files menu", lambda: count(classic.TOOLBAR, (260, 210, 340, 310)) > 4000)
    keys(*["Up"] * row)


def extract(name, choice=0):
    """Extract to its folder (0) or here (1)."""
    select(name)
    menu(EXTRACT)
    keys("Right", *["Down"] * choice, "Return")


def tree():
    return sorted(path.name for path in Path().iterdir())


class Archives(ProjectDesktop):
    def tearDown(self):
        left = [path.name for path in Path().rglob(".gladterm-archive*")]
        self.assertEqual(left, [])
        super().tearDown()

    def test_each_way_to_extract_keeps_what_is_there(self):
        with ZipFile("foo.zip", "w") as archive:
            archive.writestr("项目/a.txt", "one")
            archive.writestr("b.txt", "two")
        with ZipFile("same.zip", "w") as archive:
            archive.writestr("same/c.txt", "three")
        Path("b.txt").write_text("mine")
        with self.project_window():
            extract("foo.zip")
            wait("folder", Path("foo/项目/a.txt").exists)
            self.assertEqual(Path("foo/b.txt").read_text(), "two")
            selected("foo")
            extract("foo.zip")
            wait("second folder", Path("foo 2/b.txt").exists)
            selected("foo 2")
            extract("foo.zip", 1)
            wait("loose items", Path("b 2.txt").exists)
            self.assertEqual(Path("b 2.txt").read_text(), "two")
            self.assertEqual(Path("b.txt").read_text(), "mine")
            self.assertEqual(Path("项目/a.txt").read_text(), "one")
            selected("b 2.txt")
            # A single folder with the name of the archive is that folder.
            extract("same.zip")
            wait("same folder", Path("same/c.txt").exists)
            self.assertFalse(Path("same/same").exists())
            click(370, 340)

    def test_a_wrong_password_asks_again(self):
        Path("secret.txt").write_text("hidden")
        for name, options in (("aes.zip", ["-mem=AES256"]), ("names.7z", ["-mhe=on"])):
            seven_zip("a", "-bso0", "-pright", *options, name, "secret.txt")
        with self.project_window():
            for name in ("aes.zip", "names.7z"):
                extract(name)
                wait("password dialog", dialog)
                x("type", "--delay", 40, "wrong")
                at_rest()
                capture("archive-password")
                refused()
                self.assertFalse(Path(name).with_suffix("").exists())
                x("type", "--delay", 40, "right")
                keys("Return")
                made = Path(name).with_suffix("") / "secret.txt"
                wait("contents", made.exists)
                self.assertEqual(made.read_text(), "hidden")
                closed()
            # Escape gives up. The folder of the first attempt can go a bit later.
            before = tree()
            extract("aes.zip")
            wait("password dialog", dialog)
            at_rest()
            keys("Escape")
            closed()
            wait("nothing left", lambda: tree() == before)
            click(370, 340)

    def test_a_hidden_password_moves_as_it_shows(self):
        Path("secret.txt").write_text("hidden")
        seven_zip("a", "-bso0", "-pאב1X2", "-mhe=on", "hebrew.7z", "secret.txt")
        with self.project_window():
            extract("hebrew.7z")
            wait("password dialog", dialog)
            at_rest()
            set_clipboard("אב12")
            keys("ctrl+v")
            at_rest()
            keys("Left", "X", "Return")
            made = Path("hebrew/secret.txt")
            wait("contents", made.exists)
            self.assertEqual(made.read_text(), "hidden")
            closed()
            click(370, 340)

    def test_nothing_leaves_the_folder(self):
        outside = Path("../secret")
        outside.write_text("private")

        def make(name, *members):
            with tarfile.open(name, "w:gz") as archive:
                for member, target in members:
                    info = tarfile.TarInfo(member)
                    if target is None:
                        info.size = 4
                        info.mode = 0o6755
                        archive.addfile(info, BytesIO(b"text"))
                    else:
                        info.type = tarfile.SYMTYPE
                        info.linkname = target
                        archive.addfile(info)

        with ZipFile("up.zip", "w") as archive:
            archive.writestr("../up.txt", "bad")
            archive.writestr(str(Path("../top.txt").absolute()), "bad")
        make("up.tar.gz", ("../up.txt", None))
        absolute = str(outside.absolute())
        make("links.tar.gz", ("ok", None), ("one", "../../secret"), ("two", absolute))
        with self.project_window():
            for name in ("up.zip", "up.tar.gz"):
                extract(name, 1)
                sleep(2)
            extract("links.tar.gz")
            wait("safe part", Path("links/ok").exists)
            self.assertEqual([p.name for p in Path("links").iterdir()], ["ok"])
            self.assertEqual(Path("links/ok").stat().st_mode & 0o7777, 0o755)
            wait("a message says what is missing", lambda: text_at((20, 165, 230, 230)))
            capture("archive-left-out")
            self.assertEqual(outside.read_text(), "private")
            above = sorted(path.name for path in Path("..").iterdir())
            self.assertEqual(above, ["hello", "secret"])
            click(370, 340)

    def test_checksums_of_a_file_and_of_a_list(self):
        Path("one.txt").write_text("abc")
        lines = {
            "one.txt": sha256(b"abc").hexdigest(),
            "gone.txt": sha256(b"1").hexdigest(),
        }
        sums = "".join(f"{value}  {name}\n" for name, value in lines.items())
        Path("SHA256SUMS").write_text(sums)

        def marked():
            """The row of the algorithm whose value was pasted."""
            return count(classic.SELECTED, (70, 230, 850, 740)) > 5000

        def different():
            """The verdict in the color of errors. An unknown value has another one."""
            return count((255, 178, 181), (70, 100, 850, 740)) > 20 and not marked()

        with self.project_window():
            select("one.txt")
            menu(2, "shift+76")
            keys("Return")
            wait("dialog", dialog)
            sleep(1)
            # The field has the keyboard. MD5 of the file, then of another one.
            value = "900150983cd24fb0d6963f7d28e17f72"
            x("type", "--delay", 10, value)
            wait("the same", marked)
            self.assertFalse(different())
            capture("checksums-same")
            keys("BackSpace", "3")
            wait("different", different)
            # Only the complete filename selects the value, even after a paste.
            other = value[:-1] + "3"
            set_clipboard(f"{other}  one.txt old\n{value}  one.txt\n")
            keys("ctrl+a", "ctrl+v")
            wait("same for one.txt", marked)
            set_clipboard(f"{value}  one.txt old\n{other}  one.txt\n")
            keys("ctrl+a", "ctrl+v")
            wait("different for one.txt", different)
            sha1 = (270, 434, 612, 452)
            wait("SHA-1", lambda: text_at(sha1))
            click(87, 443)
            click(830, 789)  # Calculate
            wait("no SHA-1", lambda: not text_at(sha1))
            click(106, 755)  # Reset
            wait("SHA-1 again", lambda: text_at(sha1))
            keys("Escape")
            closed()
            select("SHA256SUMS")
            menu(3, "shift+76")
            keys("Return")
            # A short list leaves the middle of the dialog empty. This is
            # "Show all files", which the menu does not cover.
            result = (775, 300, 872, 322)
            wait("result", lambda: text_at(result))

            def error(top):
                """Whether the icon here has the color of errors, not of a match."""
                icon = screen().crop((80, top, 96, top + 16))
                red, _, blue = max((rgb for _, rgb in icon.getcolors()), key=sum)
                return red > blue if max(red, blue) > 120 else None

            # Only the missing file. Its triangle has a base, the cross has none.
            wait("missing", lambda: error(340) and text_at((82, 353, 94, 355)))
            self.assertIsNone(error(368))
            capture("checksums-verify")
            click(766, 311)
            wait("both files", lambda: error(340) is False and error(368))
            self.assertTrue(text_at((82, 381, 94, 383)))
            keys("Escape")
            wait("dialog closed", lambda: not text_at(result))
            click(370, 340)

    def test_reset_calculates_checksums_of_several_files(self):
        Path("one.txt").write_text("1")
        Path("two.txt").write_text("2")
        with self.project_window():
            keys("ctrl+a")
            menu(1, "shift+76")
            keys("Return")
            # Four files, so each algorithm adds four rows.
            fourth, eighth = ((442, y - 9, 700, y + 9) for y in (462, 574))
            wait("SHA-256", lambda: text_at(fourth) and not text_at(eighth))
            click(79, 313)  # SHA-1
            click(831, 687)  # Calculate
            wait("SHA-1 too", lambda: text_at(eighth))
            click(558, 341)  # Reset
            wait("only SHA-256", lambda: text_at(fourth) and not text_at(eighth))
            keys("Escape")
            wait("dialog closed", lambda: not text_at(fourth))
            click(370, 340)

    def test_compress_several_items_and_read_them_with_python(self):
        Path("one.txt").write_text("1")
        Path("two.txt").write_text("2")
        numbers = " ".join(str(n * n) for n in range(50_000))
        Path("src/main.rs").write_text(numbers)
        expected = ["one.txt", "src/", "src/main.rs", "src/z.bin", "two.txt"]
        with self.project_window():
            keys("ctrl+a")
            # Shift+F10. xdotool adds Alt if it gets the name of the key.
            menu(3, "shift+76")  # Several entries have no Properties.
            keys("Return")
            wait("dialog", dialog)
            at_rest()
            capture("archive-compress")
            # The name of the folder is selected.
            keys("Return")
            wait("archive", Path("hello.zip").exists)
            closed()
            selected("hello.zip")
            with ZipFile("hello.zip") as archive:
                self.assertEqual(sorted(archive.namelist()), expected)
                self.assertEqual(archive.read("two.txt"), b"2")
            Path("hello.zip").unlink()
            select("src")
            menu(COMPRESS)
            keys("Return")
            wait("dialog", dialog)
            # Fast. The name keeps the focus.
            click(268, 475)
            # From the name to ZIP, 7z and tar.gz.
            x("type", "--delay", 40, "mine")
            keys("Tab", "Tab", "Tab", "space", "shift+Tab", "shift+Tab", "shift+Tab")
            keys("Return")
            wait("tar archive", Path("mine.tar.gz").exists)
            with tarfile.open("mine.tar.gz") as archive:
                names = sorted(archive.getnames())
            self.assertEqual(names, ["src", "src/main.rs", "src/z.bin"])
            # The normal level makes the same contents smaller.
            made = Path("mine.tar.gz").read_bytes()
            Path("../same.tar").write_bytes(gzip.decompress(made))
            seven_zip("a", "-bso0", "../same.tar.gz", "../same.tar")
            self.assertGreater(len(made), 1.02 * Path("../same.tar.gz").stat().st_size)
            select("src")
            menu(COMPRESS)
            keys("Return")
            wait("dialog", dialog)
            # The password field has the focus and goes away with tar.gz.
            click(400, 517)
            click(345, 435)
            at_rest()
            keys("Escape")
            closed()
            # It stays in the field for 7z, and so does the rest of the password.
            select("src")
            menu(COMPRESS)
            keys("Return")
            wait("dialog", dialog)
            click(400, 517)
            keys("a")
            click(298, 435)
            keys("b", "Return")
            wait("7z archive", Path("src.7z").exists)
            seven_zip("t", "-pab", "src.7z")
            with self.assertRaises(sp.CalledProcessError):
                seven_zip("t", "-pa", "src.7z")
            click(370, 340)

    def test_compress_the_folder_that_files_shows(self):
        with self.project_window():
            menu(COMPRESS, blank=True)
            keys("Return")
            wait("dialog", dialog)
            keys("Return")
            made = Path("../hello.zip")
            wait("archive beside the folder", made.exists)
            closed()
            with ZipFile(made) as archive:
                self.assertIn("hello/src/main.rs", archive.namelist())
            click(370, 340)

    def test_cancel_leaves_no_archive(self):
        Path("large.bin").write_bytes(os.urandom(64 << 20) * 5)
        with self.project_window():
            select("large.bin")
            menu(COMPRESS)
            keys("Return")
            wait("dialog", dialog)
            keys("Return")
            closed()
            wait("private folder", lambda: list(Path().glob(".gladterm-archive*")))
            at_rest((20, 165, 170, 200))
            capture("archive-progress")
            click(212, 186)
            wait("cleaned up", lambda: not list(Path().glob(".gladterm-archive*")))
            self.assertEqual(tree(), ["large.bin", "src"])
            click(370, 340)

    def test_the_buttons_in_editor(self):
        with ZipFile("foo.zip", "w") as archive:
            archive.writestr("a.txt", "one")
            archive.writestr("folder/", "")
            archive.writestr("long/" * 40 + "name.rs", "x" * 2000)
        with self.project_window():
            select("foo.zip")
            keys("Return")
            editor_at_right()
            wait("listing", lambda: text_at((640, 208, 931, 232)))
            at_rest()
            capture("archive-editor")
            click(690, 161)
            wait("folder", Path("foo/a.txt").exists)
            click(380, 380)


if __name__ == "__main__":
    unittest.main(verbosity=2)
