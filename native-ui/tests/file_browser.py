"""Navigate a real project with the GPUI Files dock in an isolated HOME."""

import os
import unittest
from pathlib import Path
from unittest.mock import patch

import classic
from builtin_views import (
    ProjectDesktop,
    check_hex,
    file_row,
    file_visible,
    hex_address,
    src_folder,
    text_at,
)
from crash import title, window
from editor import check_draft, clipboard, keys
from file_edit import paste
from flow import CLI, click, confirm_paste, review, screen, terminal_active, wait, x
from hosts import local_service

from tests.test_daemon import visible


def choose(row, action):
    y = file_row(row)

    def opened():
        return screen().getpixel((160, y + 8)) == classic.TOOLBAR

    x("mousemove", 152, y, "click", 3, "mousemove", 450, y)
    wait("file menu", opened)
    click(181, y + 19 + 30 * action)
    wait("file menu closed", lambda: not opened())


def copy_path(row, path):
    choose(row, 3 if path.is_dir() else 2)
    wait("absolute path in clipboard", lambda: clipboard() == str(path))


def address(path):
    click(138, 143)
    paste(path)
    keys("Return")


class FileBrowser(ProjectDesktop):
    def test_file_details_follow_selection(self):
        self.source.chmod(0o640)
        for i in range(22):
            self.source.with_name(f"sample-{i:02}.txt").touch()
        with self.project_window():
            permission = (5, 837, 116, 862)
            size = (190, 837, 248, 862)
            wait("folder permissions", lambda: text_at(permission))
            self.assertFalse(text_at(size))
            click(58, file_row(1))
            wait("file size", lambda: text_at(size))
            self.assertTrue(text_at(permission))
            # The last row stays usable above the details strip after opening a file.
            click(68, file_row(24))
            wait("z.bin opens from the bottom row", hex_address)
            copy_path(0, self.source.parent.resolve())
            wait("no recursive folder size", lambda: not text_at(size))
            self.assertTrue(text_at(permission))
            click(370, 340)

    def test_refresh_reloads_directory_after_external_change(self):
        with self.project_window():
            new = Path.cwd() / "extra.rs"
            new.write_text("fn main() {}")
            self.assertTrue(text_at((223, 94, 239, 110)), "visible refresh icon")
            click(231, 103)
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

    def test_enter_home_path_back_forward_up(self):
        # A sibling outside the initial tree, with spaces and non-ASCII text.
        sibling = Path.cwd().parent / "另一个 project"
        sibling.mkdir()
        target = sibling / "hello.txt"
        target.write_text("Another folder\n")
        with self.project_window():
            address(f"~/{sibling.relative_to(Path.home())}")
            wait("single sibling file", lambda: not file_visible(1))
            copy_path(0, target)
            click(20, 143)  # Back
            wait("src folder", lambda: file_visible(0))
            copy_path(0, Path.cwd() / "src")
            click(48, 143)  # Forward
            wait("sibling file", lambda: file_visible(0))
            copy_path(0, target)
            click(76, 143)  # Up
            wait("two project folders", lambda: file_visible(1))
            copy_path(0, Path.cwd())
            click(370, 340)

    def test_context_menu_open_code_hex_and_copy_relative_path(self):
        with self.project_window():
            choose(1, 3)
            wait("relative file path", lambda: clipboard() == "src/main.rs")
            choose(2, 0)
            wait("open binary as bytes", hex_address)
            check_hex("00 FF 47 6C 61 64 21 21")
            choose(1, 0)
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
            choose(1, 6)  # New file next to main.rs.
            paste("main.rs")
            keys("Return")
            wait(
                "name collision keeps the form open",
                lambda: text_at((12, 267, 225, 370)),
            )
            self.assertEqual(self.source.read_bytes(), original)
            keys("Escape")
            wait("tree restored after cancel", lambda: not text_at((12, 267, 225, 370)))
            choose(1, 7)  # New folder next to main.rs.
            paste(folder.name)
            keys("Return")
            wait(
                "new folder shown before files",
                lambda: folder.is_dir() and file_visible(3),
            )
            copy_path(1, folder)
            choose(1, 7)  # New file inside the collapsed folder.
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
            click(370, 340)

    def test_create_in_empty_root_and_reject_parent_paths(self):
        empty = Path.cwd().parent / "empty"
        empty.mkdir()
        with self.project_window():
            address(str(empty))
            wait("empty folder", lambda: not src_folder() and not file_visible(2))
            click(201, 103)  # Create
            keys("Up", "Return")  # New folder
            paste("../outside")
            keys("Return")
            wait(
                "invalid name above empty message", lambda: text_at((12, 223, 225, 300))
            )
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
            choose(1, 1)
            wait(
                "desktop application received the Rust source",
                lambda: (
                    copied.exists() and copied.read_bytes() == self.source.read_bytes()
                ),
            )
            choose(1, 5)
            wait(
                "file manager received the containing folder",
                lambda: (
                    opened.is_symlink()
                    and opened.resolve() == self.source.resolve().parent
                ),
            )
            click(370, 340)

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
            click(37, 103)
            click(62, 182)  # Session 1
            wait("show background tab files", lambda: file_visible(1))
            copy_path(0, self.source.resolve())
            title(wid, "Session 2")
            click(37, 103)
            click(62, 152)  # Active terminal
            wait(
                "switch to current folder", lambda: src_folder() and not file_visible(1)
            )
            copy_path(0, Path.cwd() / "src")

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
            choose(1, 1)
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
            choose(0, 1)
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
            choose(0, 1)
            wait("review folder change", review)
            self.assertNotIn("cd --", output())
            confirm_paste()
            wait("command in Bash", lambda: "cd --" in output())
            wait("terminal ready", terminal_active)
            keys("Return")
            x("type", "pwd")
            keys("Return")
            wait("shell changed directory", lambda: f"\n{Path.cwd()}/src\n" in output())
            copy_path(0, Path.cwd() / "src")  # Fixed until the user enables follow.
            click(37, 103)
            click(62, 152)  # Active terminal
            wait("follow Bash into src", lambda: file_visible(1))
            copy_path(0, self.source.resolve())
            click(370, 340)
            x("type", "cd ..")
            keys("Return")
            wait("follow Bash to parent", lambda: not file_visible(1))
            copy_path(0, Path.cwd() / "src")


if __name__ == "__main__":
    unittest.main(verbosity=2)
