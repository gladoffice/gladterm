"""Copy, move and trash real Files entries in the private test HOME."""

import os
import unittest
from pathlib import Path
from time import sleep

import classic
from builtin_views import (
    ProjectDesktop,
    collapse_folders,
    file_row,
    file_visible,
    open_row,
    src_folder,
    text_at,
)
from closing import warning_visible
from crash import title, window
from editor import check_draft, clipboard, keys
from file_browser import choose, choose_root, copy_path, dialog_error
from file_edit import error_message, paste, toolbar
from flow import (
    area,
    at_rest,
    capture,
    click,
    count,
    double_click,
    drag,
    editor_at_right,
    screen,
    terminal_active,
    wait,
    x,
)
from launch_menu import hover_panes
from tab_titles import paste as replace_selection


def navigation_buttons():
    return screen().crop((4, 126, 87, 161))


def trash_dialog():
    return count(classic.ACCENT, (500, 430, 700, 600)) > 800


def review_trash(row, *, folder=False):
    before = navigation_buttons()
    choose(row, "trash", folder=folder)
    wait("Trash confirmation", trash_dialog)
    return before


def move_dialog():
    return count(classic.ACCENT, (500, 400, 700, 660)) > 300


def rename_dialog():
    return count(classic.ACCENT, (620, 478, 696, 504)) > 500


def confirm_move():
    wait("question before the move", move_dialog)
    keys("Tab", "Return")
    wait("question closed", lambda: not move_dialog())


def drag_entry(*route):
    drag(*route)
    confirm_move()


def rust_file_below_vault():
    # A rename finishes before both branches of the tree repaint.
    y = file_row(3)
    return count((255, 112, 67), (39, y - 9, 57, y + 9)) > 20


class FileMoves(ProjectDesktop):
    def test_multiselect_copies_paths_and_pastes_both_files(self):
        target = Path("vault")
        target.mkdir()
        with self.project_window():
            wait("vault at end", lambda: file_visible(3))
            keys("Down", "shift+Down", "ctrl+alt+c")
            wait(
                "copy selected rows in tree order",
                lambda: clipboard() == "src/main.rs\nsrc/z.bin",
            )
            keys("ctrl+c", "End", "ctrl+v")
            wait("both copies", lambda: (target / "z.bin").is_file())
            for path in (self.source, Path("src/z.bin")):
                self.assertEqual(path.read_bytes(), (target / path.name).read_bytes())
            click(370, 340)

    def test_copy_cut_and_drag_between_independent_files_docks(self):
        target = Path("vault")
        target.mkdir()
        note = Path("src/note.txt")
        note.write_text("keep this")
        with self.project_window():
            wait("expanded left tree", lambda: file_visible(4))
            keys("Down", "ctrl+c")
            click(370, 340)
            hover_panes()
            click(220, 122)
            click(260, 73)
            wait("second Files dock", lambda: src_folder() and src_folder(580))

            # The right tree starts collapsed while the left keeps src open.
            click(673, file_row(1))
            keys("ctrl+v")
            copied = target / "main.rs"
            wait("copy from left to right", copied.exists)
            self.assertEqual(self.source.read_bytes(), copied.read_bytes())
            self.assertTrue(file_visible(4))

            choose(2, "cut")
            click(673, file_row(1))
            keys("ctrl+v")
            wait(
                "cut source removed from left tree",
                lambda: (target / note.name).exists() and not file_visible(4),
            )
            self.assertFalse(note.exists())
            self.assertEqual((target / note.name).read_text(), "keep this")

            drag_entry(92, file_row(2), 673, file_row(1))
            wait(
                "binary dragged to the other tree",
                lambda: (target / "z.bin").exists() and not file_visible(3),
            )
            self.assertFalse(Path("src/z.bin").exists())
            click(673, file_row(0))

            def last_in_vault():
                keys("End", "ctrl+alt+c")
                return clipboard() == "vault/z.bin"

            wait("right tree shows the moved file", last_in_vault)
            click(370, 340)

    def test_external_rename_updates_another_files_root(self):
        with self.project_window():
            click(370, 340)
            hover_panes()
            click(220, 122)
            click(260, 73)
            wait("second Files dock", lambda: src_folder() and src_folder(580))
            click(673, file_row(0))
            keys("Return")
            wait(
                "right tree rooted in src",
                lambda: not src_folder(580) and text_at((628, 170, 718, 186)),
            )
            root = self.source.parent.rename("renamed-folder").resolve()
            wait(
                "left tree keeps the renamed folder expanded",
                lambda: text_at((86, 170, 140, 186)) and file_visible(2),
            )

            def renamed_root():
                keys("ctrl+l", "ctrl+a", "ctrl+c")
                return clipboard() == str(root)

            wait("right address follows the renamed folder", renamed_root)
            click(370, 340)

    def test_ctrl_click_then_drag_selected_files(self):
        target = Path("vault")
        target.mkdir()
        with self.project_window():
            wait("vault at end", lambda: file_visible(3))
            keys("Down")
            x(
                "keydown",
                "Control_L",
                "mousemove",
                90,
                file_row(2),
                "click",
                1,
                "keyup",
                "Control_L",
            )
            keys("alt+c")
            wait("two names", lambda: clipboard() == "main.rs\nz.bin")
            drag_entry(92, file_row(1), 92, file_row(3))
            wait("both moved", lambda: (target / "z.bin").is_file())
            self.assertTrue((target / "main.rs").is_file())
            self.assertEqual(list(Path("src").iterdir()), [])
            click(370, 340)

    def test_select_all_excludes_collapsed_children_and_trash_needs_confirmation(self):
        extra = Path("second.txt")
        extra.write_text("second")
        with self.project_window():
            click(96, file_row(0))
            wait("only two root rows", lambda: not file_visible(2))
            keys("ctrl+a", "alt+c")
            wait("collapsed contents omitted", lambda: clipboard() == "src\nsecond.txt")
            keys("Delete")
            wait("review both", trash_dialog)
            keys("Escape")
            wait("cancel both", lambda: not trash_dialog())
            self.assertTrue(self.source.exists())
            self.assertTrue(extra.exists())
            click(370, 340)

    def test_tree_shortcuts_copy_cut_paste_and_review_trash(self):
        target = Path("vault")
        target.mkdir()
        original = self.source.read_bytes()
        with self.project_window():
            keys("Down", "ctrl+c", "End", "ctrl+v")
            copied = target / "main.rs"
            wait(
                "copied to selected folder",
                lambda: copied.is_file() and copied.read_bytes() == original,
            )
            keys("Home", "Down", "Down", "ctrl+x", "End", "ctrl+v")
            wait(
                "moved to selected folder",
                lambda: (target / "z.bin").is_file() and not Path("src/z.bin").exists(),
            )
            keys("Home", "Down")
            before = navigation_buttons()
            keys("Delete")
            wait("delete requests confirmation", trash_dialog)
            keys("Escape")
            wait("cancel trash", lambda: navigation_buttons() == before)
            self.assertEqual(self.source.read_bytes(), original)
            click(370, 340)

    def test_rename_keeps_extension_and_tracks_editor_through_parent_rename(self):
        original = self.source.read_bytes()
        with self.project_window():
            click(92, file_row(1))
            editor_at_right()
            wait("open Rust source", lambda: text_at((611, 137, 766, 165)))
            choose(1, "rename")
            keys("ctrl+c")
            wait("only the stem is selected", lambda: clipboard() == "main")
            replace_selection("index")
            keys("Return")
            renamed = Path.cwd() / "src/index.rs"
            wait("file renamed", lambda: renamed.exists() and file_visible(2))
            self.assertFalse(self.source.exists())
            at_rest()  # The dialog closes after the file has its new name.
            copy_path(1, renamed)
            choose(0, "rename", folder=True)
            keys("ctrl+c")
            wait("whole folder name selected", lambda: clipboard() == "src")
            paste("资料")
            keys("Return")
            moved = Path.cwd() / "资料/index.rs"
            wait(
                "expanded renamed folder",
                lambda: moved.exists() and not src_folder() and file_visible(2),
            )
            copy_path(1, moved)
            self.assertEqual(moved.read_bytes(), original)
            click(670, 149)
            paste("fn updated() {}")
            keys("ctrl+s")
            wait(
                "editor saved under the new path",
                lambda: moved.read_text() == "fn updated() {}",
            )
            self.assertFalse(renamed.exists())
            click(370, 340)

    def test_external_save_with_a_backup_keeps_the_original_document(self):
        backup = self.source.with_name("main.rs~")
        with self.project_window():
            click(92, file_row(1))
            editor_at_right()
            wait("open Rust source", lambda: text_at((611, 137, 766, 165)))
            # sed -i.bak keeps the old file. Vim deletes it after writing.
            for kept in [True, False]:
                text = f"fn kept_{kept}() {{}}"
                self.source.rename(backup)
                self.source.write_text(text)
                if not kept:
                    backup.unlink()
                click(670, 149)

                def reloaded(text=text):
                    keys("ctrl+a", "ctrl+c")
                    return clipboard() == text

                wait("text written by the other program", reloaded)
                paste("fn updated() {}")
                keys("ctrl+s")
                wait(
                    "saved under the original name",
                    lambda: self.source.read_text() == "fn updated() {}",
                )
                self.assertEqual(backup.exists(), kept)
            click(370, 340)

    def test_rename_preserves_existing_entries_and_rejects_parent_paths(self):
        other = Path("src/other.rs")
        other.write_text("unchanged")
        with self.project_window():
            keys("68", "ctrl+c")  # Physical F2. The XKB name here sends Alt+F2.
            wait("folder selected via F2", lambda: clipboard() == "src")
            keys("Escape")
            choose(1, "rename")
            replace_selection("other")
            keys("Return")
            wait("collision warning", dialog_error)
            self.assertEqual(other.read_text(), "unchanged")
            self.assertTrue(self.source.exists())

            def message():
                area = screen().crop((240, 380, 700, 545)).get_flattened_data()
                return [r - g > 60 and r - b > 40 for r, g, b in area]

            collision = message()
            paste("../escape.rs")
            keys("Return")
            wait(
                "cannot leave the parent folder",
                lambda: message() != collision and dialog_error(),
            )
            self.assertFalse(Path("escape.rs").exists())
            paste("fixed.rs")
            keys("Return")
            wait(
                "corrected name accepted",
                lambda: Path("src/fixed.rs").exists() and src_folder(),
            )
            copy_path(1, Path.cwd() / "src/fixed.rs")
            click(370, 340)

    def test_rename_without_typing_keeps_a_name_that_is_not_utf8(self):
        # From an old archive or disk. The field shows a replacement character.
        self.source.rename(os.fsdecode(b"src/caf\xe9.rs"))
        names = sorted(os.listdir(b"src"))
        self.assertIn(b"caf\xe9.rs", names)
        with self.project_window():
            choose(1, "rename")
            wait("Rename button", rename_dialog)
            keys("Return")
            wait("dialog closed", lambda: not rename_dialog())
            self.assertEqual(sorted(os.listdir(b"src")), names)
            click(370, 340)

    def test_move_file_keeps_both_versions_on_collision_and_accepts_correction(self):
        original = self.source.read_bytes()
        existing = Path.cwd() / "main.rs"
        existing.write_text("already here")
        folder = Path.cwd() / "项目 archive"
        folder.mkdir()
        moved = folder / "main.rs"
        with self.project_window():
            choose(1, "move")  # Move to…
            keys("ctrl+c")
            wait(
                "current parent selected",
                lambda: clipboard() == str(Path.cwd() / "src"),
            )
            paste(str(Path.cwd()))
            keys("Return")
            wait("collision warning in dialog", dialog_error)
            self.assertEqual(self.source.read_bytes(), original)
            self.assertEqual(existing.read_text(), "already here")

            paste(folder.name)
            keys("Return")
            wait("move after correction", lambda: moved.exists() and src_folder())
            self.assertFalse(self.source.exists())
            self.assertEqual(moved.read_bytes(), original)
            copy_path(3, moved)
            click(370, 340)

    def test_move_folder_rejects_descendant_and_preserves_nested_files(self):
        nested = Path("src/nested")
        nested.mkdir()
        (nested / "notes.txt").write_text("keep me")
        target = Path.cwd() / "workspace"
        target.mkdir()
        with self.project_window():
            before = navigation_buttons()
            choose(0, "move", folder=True)  # Move the src folder.
            paste(str(nested))
            keys("Return")
            wait("invalid destination in dialog", dialog_error)
            self.assertTrue(self.source.exists())
            paste(str(target))
            keys("Return")
            moved = target / "src"
            wait(
                "nested project moved",
                lambda: navigation_buttons() == before and file_visible(1),
            )
            self.assertFalse(Path("src").exists())
            self.assertEqual((moved / "nested/notes.txt").read_text(), "keep me")
            copy_path(1, moved)
            click(370, 340)

    def test_split_files_moves_entries_between_folders_and_back_to_root(self):
        vault = Path("vault")
        vault.mkdir()
        original = self.source.read_bytes()
        self.start("bash", "--noprofile", "--norc")
        with window(self.sid) as wid:
            wait("terminal", terminal_active)
            hover_panes()
            click(180, 164)  # Split left
            click(260, 73)
            title(wid, "Files")
            wait("Files on the left", src_folder)
            click(100, file_row(0))
            wait("vault", lambda: file_visible(3))
            # Move far enough to start the drag, then cross a row into vault.
            x(
                "mousemove",
                92,
                file_row(1),
                "mousedown",
                1,
                "mousemove",
                93,
                file_row(1) + 9,
                "sleep",
                0.25,
                "mousemove",
                92,
                file_row(3),
            )
            try:
                y = file_row(3)
                wait(
                    "vault highlighted",
                    lambda: count(classic.ACCENT, (5, y - 15, 450, y + 15)) > 400,
                )
            finally:
                x("mouseup", 1)
            confirm_move()
            wait("Rust file under vault", rust_file_below_vault)
            self.assertTrue((vault / "main.rs").exists())
            self.assertFalse(self.source.exists())
            drag_entry(92, file_row(2), 92, file_row(0))
            nested = Path("src/vault/main.rs")
            wait(
                "folder moved",
                lambda: nested.exists() and file_visible(2) and not file_visible(3),
            )
            self.assertFalse(vault.exists())
            drag_entry(92, file_row(1), 141, 143)
            wait("folder returned to root", lambda: (vault / "main.rs").exists())
            self.assertEqual((vault / "main.rs").read_bytes(), original)
            self.assertFalse(nested.exists())

    def test_drag_file_then_its_folder_onto_another_folder(self):
        original = self.source.read_bytes()
        folder = Path.cwd() / "vault"
        folder.mkdir()
        with self.project_window():
            wait("vault below the source files", lambda: file_visible(3))
            drag_entry(92, file_row(1), 92, file_row(3))
            moved = folder / "main.rs"
            wait("Rust file under vault", rust_file_below_vault)
            self.assertFalse(self.source.exists())
            copy_path(3, moved)

            drag_entry(92, file_row(2), 92, file_row(0))
            nested = Path.cwd() / "src/vault"
            wait(
                "vault dropped into src",
                lambda: nested.exists() and src_folder() and not file_visible(3),
            )
            self.assertFalse(folder.exists())
            self.assertEqual((nested / "main.rs").read_bytes(), original)
            copy_path(1, nested)
            click(370, 340)

    def test_a_drag_asks_and_undo_moves_back_only_to_a_free_place(self):
        original = self.source.read_bytes()
        vault = Path("vault")
        vault.mkdir()
        moved = vault / "main.rs"
        undo = (188, 820)
        with self.project_window():
            wait("vault below the source files", lambda: file_visible(3))
            drag(92, file_row(1), 92, file_row(3))
            wait("question for one file", move_dialog)
            keys("Return")  # The dialog starts at Cancel.
            wait("canceled", lambda: not move_dialog())
            self.assertTrue(self.source.exists())

            drag_entry(92, file_row(1), 92, file_row(3))
            wait("moved", moved.exists)
            wait("Undo", lambda: text_at((165, 808, 212, 832)))
            capture("files-moved")
            self.source.write_text("new")
            click(*undo)
            sleep(0.5)
            self.assertEqual(self.source.read_text(), "new")
            self.assertEqual(moved.read_bytes(), original)
            self.source.unlink()
            click(*undo)
            wait("moved back", self.source.exists)
            self.assertEqual(self.source.read_bytes(), original)
            self.assertFalse(moved.exists())

            wait("vault at end", lambda: file_visible(3))
            drag(92, file_row(0), 92, file_row(3))
            wait("question for a folder", move_dialog)
            capture("files-move-question")
            keys("Escape")
            wait("canceled folder", lambda: not move_dialog())
            self.assertTrue(self.source.exists())
            click(370, 340)

    def test_a_short_or_canceled_drag_moves_nothing(self):
        vault = Path("vault")
        vault.mkdir()
        with self.project_window():
            wait("vault below the source files", lambda: file_visible(3))
            # The hand shakes across the border between two rows.
            drag(92, file_row(2) + 7, 94, file_row(3) - 6)
            sleep(0.3)
            self.assertFalse(move_dialog())
            x("mousemove", 92, file_row(2), "mousedown", 1, "sleep", 0.1)
            x("mousemove", 92, file_row(3), "sleep", 0.1)
            keys("Escape")
            x("mouseup", 1)
            sleep(0.3)
            self.assertFalse(move_dialog())
            self.assertEqual(list(vault.iterdir()), [])
            click(370, 340)

    def test_a_drop_beside_the_entries_or_on_a_file_goes_to_its_folder(self):
        note = Path("note.txt")
        note.write_text("note")
        source = self.source.read_bytes()
        with self.project_window():
            wait("note below the source files", lambda: file_visible(3))
            # The note is already in the root.
            drag(92, file_row(3), 120, 600)
            sleep(0.3)
            self.assertFalse(move_dialog())
            # A file stands for the folder around it.
            drag_entry(92, file_row(3), 92, file_row(2))
            wait("note in src", (Path("src") / note).exists)
            wait("note left the root", lambda: not file_visible(4))
            drag_entry(92, file_row(1), 120, 600)
            wait("source in the root", Path("main.rs").exists)
            self.assertEqual(Path("main.rs").read_bytes(), source)
            self.assertFalse(self.source.exists())
            click(370, 340)

    def test_a_full_list_scrolls_and_offers_its_root_during_a_drag(self):
        for index in range(60):
            Path(f"fill-{index:02}.txt").touch()
        with self.project_window():
            wait("a full list", lambda: file_visible(28))
            x("mousemove", 92, file_row(1), "mousedown", 1, "sleep", 0.1)
            x("mousemove", 92, 500, "sleep", 0.3)
            capture("files-drop-root")
            x("mousemove", 92, 795)
            wait("scrolled down", lambda: not src_folder())
            x("mousemove", 92, 172)
            wait("scrolled up", src_folder)
            x("mousemove", 92, 822, "sleep", 0.2, "mouseup", 1)
            confirm_move()
            wait("source in the root", Path("main.rs").exists)
            self.assertFalse(self.source.exists())
            click(370, 340)

    def test_cut_folders_and_standard_folders_ask_before_they_change(self):
        vault = Path("vault")
        vault.mkdir()
        config = Path.home() / ".config/user-dirs.dirs"
        source = Path("src").resolve()
        with self.project_window():
            wait("vault below the source files", lambda: file_visible(3))
            choose(0, "cut", folder=True)
            choose(3, "paste", folder=True)
            wait("question for a cut folder", move_dialog)
            keys("Escape")
            wait("canceled paste", lambda: not move_dialog())
            self.assertTrue(source.exists())

            config.write_text(f'XDG_DESKTOP_DIR="{source}"\n')
            self.addCleanup(config.unlink)
            before = navigation_buttons()
            choose(0, "rename", folder=True)
            paste("renamed")
            keys("Return")
            wait("question for a standard folder", move_dialog)
            capture("files-standard-folder")
            self.assertTrue(source.exists())
            keys("Tab", "Return")
            renamed = source.with_name("renamed")
            wait("renamed", renamed.exists)
            wait("dialog closed", lambda: navigation_buttons() == before)
            click(370, 340)

    def test_undo_asks_before_it_moves_a_standard_folder(self):
        vault = Path("vault").resolve()
        vault.mkdir()
        moved = Path("src/vault").resolve()
        config = Path.home() / ".config/user-dirs.dirs"
        config.parent.mkdir(exist_ok=True)
        with self.project_window():
            wait("vault below the source files", lambda: file_visible(3))
            drag_entry(92, file_row(3), 92, file_row(0))
            wait("moved", moved.exists)
            wait("Undo", lambda: text_at((165, 808, 212, 832)))
            config.write_text(f'XDG_DESKTOP_DIR="{moved}"\n')
            self.addCleanup(config.unlink)
            click(188, 820)
            wait("question for a standard folder", move_dialog)
            keys("Return")  # The dialog starts at Cancel.
            wait("canceled", lambda: not move_dialog())
            self.assertTrue(moved.exists())
            click(188, 820)
            confirm_move()
            wait("moved back", vault.exists)
            self.assertFalse(moved.exists())
            click(370, 340)

    def test_a_double_click_answers_only_the_first_of_two_questions(self):
        def main_button():
            return area(classic.ACCENT, (300, 300, 800, 760))

        config = Path.home() / ".config/user-dirs.dirs"
        source = Path("src").resolve()
        config.parent.mkdir(exist_ok=True)
        config.write_text(f'XDG_DESKTOP_DIR="{source}"\n')
        self.addCleanup(config.unlink)

        def ask():
            choose(0, "rename", folder=True)
            first = wait("question for the name", main_button)
            paste("renamed")
            return first

        with self.project_window():
            first = ask()
            self.assertFalse(warning_visible())
            keys("Return")
            wait("warning for a standard folder", warning_visible)
            at_rest()
            second = main_button()
            keys("Escape")
            wait("canceled", lambda: not main_button())
            # The two buttons share this area.
            left, top = max(first[0], second[0]), max(first[1], second[1])
            right, bottom = min(first[2], second[2]), min(first[3], second[3])
            self.assertTrue(left < right and top < bottom, (first, second))
            for delay in (120, 300):
                ask()
                double_click((left + right) // 2, (top + bottom) // 2, delay)
                self.assertTrue(warning_visible())
                self.assertTrue(source.exists())
                keys("Escape")
                wait("canceled again", lambda: not main_button())
            click(370, 340)

    def test_copy_folder_then_cut_file_and_paste_in_root(self):
        original = self.source.read_bytes()
        vault = Path.cwd() / "vault"
        vault.mkdir()
        with self.project_window():
            wait("vault below the source files", lambda: file_visible(3))
            choose(0, "copy", folder=True)  # Copy src.
            choose(3, "paste", folder=True)  # Paste into vault.
            copied = vault / "src"
            wait(
                "copied folder in vault",
                lambda: copied.exists() and src_folder() and file_visible(4),
            )
            copy_path(4, copied)
            self.assertEqual(self.source.read_bytes(), original)
            self.assertEqual((copied / "main.rs").read_bytes(), original)
            self.assertEqual(
                (copied / "z.bin").read_bytes(), Path("src/z.bin").read_bytes()
            )

            choose(1, "cut")  # Cut src/main.rs.
            self.assertEqual(self.source.read_bytes(), original)
            choose_root("paste")
            moved = Path.cwd() / "main.rs"
            wait("pasted file in root", moved.exists)
            self.assertFalse(self.source.exists())
            self.assertEqual(moved.read_bytes(), original)
            self.assertEqual((copied / "main.rs").read_bytes(), original)
            collapse_folders()
            wait("only root entries", lambda: not file_visible(3))
            copy_path(2, moved)
            click(370, 340)

    def test_canceled_copy_removes_its_partial_folder(self):
        vault = Path.cwd() / "vault"
        vault.mkdir()
        for i in range(60_000):  # Enough files to cancel halfway.
            (vault / str(i)).touch()

        def staged():
            return list(Path("src").glob(".gladterm-copy-*"))

        with self.project_window():
            wait("vault below the source files", lambda: file_visible(3))
            choose(3, "copy", folder=True)  # Copy vault.
            choose(0, "paste", folder=True)  # Paste into src.
            wait("copy in progress", lambda: staged() and not src_folder())
            click(218, 189)  # Cancel
            wait("partial copy removed", lambda: not staged() and src_folder())
            self.assertFalse(Path("src/vault").exists())
            self.assertEqual(len(list(vault.iterdir())), 60_000)
            click(370, 340)

    def test_trash_requires_confirmation_and_preserves_file_and_folder_contents(self):
        trash = Path.home() / ".local/share/Trash/files"
        original = self.source.read_bytes()
        binary = Path("src/z.bin").read_bytes()
        with self.project_window():
            before = review_trash(1)
            keys("Escape")
            wait("confirmation canceled", lambda: navigation_buttons() == before)
            self.assertEqual(self.source.read_bytes(), original)

            review_trash(1)
            keys("Tab", "Return")  # Move to Trash
            wait("file removed from tree", lambda: src_folder() and not file_visible(2))
            self.assertFalse(self.source.exists())
            self.assertEqual((trash / "main.rs").read_bytes(), original)
            copy_path(1, Path.cwd() / "src/z.bin")

            review_trash(0, folder=True)
            keys("Tab", "Return")
            wait(
                "folder removed from tree",
                lambda: not Path("src").exists() and not src_folder(),
            )
            self.assertFalse(Path("src").exists())
            self.assertEqual((trash / "src/z.bin").read_bytes(), binary)
            click(370, 340)

    def test_saved_file_can_be_cut_pasted_and_trashed_without_refresh(self):
        def save(path, text):
            clean = toolbar()
            click(670, 149)
            paste(text)
            keys("ctrl+s")
            wait("saved edit", lambda: path.read_text() == text)
            wait("editor finished saving", lambda: toolbar() == clean)

        # Other tests can already have a main.rs in this isolated Trash.
        self.source = self.source.rename("src/saved.rs")
        moved = Path.cwd() / self.source.name
        trashed = Path.home() / ".local/share/Trash/files" / self.source.name
        with self.project_window():
            choose(1, "cut")  # Cut before editing.
            click(92, file_row(1))
            editor_at_right()
            wait("open Rust source", lambda: text_at((611, 137, 766, 165)))
            save(self.source, "fn first() {}")
            choose_root("paste")
            wait("pasted file in root", moved.exists)
            self.assertEqual(moved.read_text(), "fn first() {}")
            y = file_row(2)
            wait(
                "Rust file in root",
                lambda: count((255, 112, 67), (25, y - 9, 43, y + 9)) > 20,
            )
            self.assertFalse(self.source.exists())

            save(moved, "fn second() {}")
            review_trash(2)
            keys("Tab", "Return")  # Move to Trash
            wait("saved file in Trash", lambda: trashed.exists() and not moved.exists())
            wait("Trash dialog closed", lambda: not trash_dialog())
            self.assertEqual(trashed.read_text(), "fn second() {}")
            click(370, 340)

    def test_unsaved_edit_blocks_trashing_parent_and_can_still_be_saved(self):
        with self.project_window():
            open_row(92, 1)
            wait("open Rust source", lambda: text_at((611, 137, 766, 165)))
            paste("fn kept() {}")
            choose(0, "trash", folder=True)
            wait("save or discard warning", error_message)
            # The keyboard stays in Files. Another Delete changes no text.
            keys("Delete")
            click(670, 149)
            check_draft("fn kept() {}")
            keys("ctrl+s")
            wait(
                "saved in original folder",
                lambda: self.source.read_text() == "fn kept() {}",
            )
            click(370, 340)


if __name__ == "__main__":
    unittest.main(verbosity=2)
