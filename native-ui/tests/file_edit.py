"""Drive the GPUI file editors against real files in a private project."""

import json
import os
import shutil
import subprocess as sp
import unittest
from pathlib import Path
from time import sleep

import classic
from builtin_views import (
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
from crash import title
from editor import check_draft, check_kept_draft, clipboard, keys, set_clipboard
from flow import (
    at_rest,
    capture,
    click,
    count,
    dividers,
    double_click,
    return_to_main,
    screen,
    settings_window,
    wait,
    x,
)
from PIL import Image


def slow_pdf(layers=30):
    """A page with so many clear layers that drawing it takes seconds."""
    drawing = b"/G gs 0.5 0.2 0.1 rg\n" + b"0 0 600 800 re f\n" * layers
    page = b"/MediaBox[0 0 600 800]/Resources<</ExtGState<</G<</ca .5>>>>>>"
    objects = [
        b"<</Type/Catalog/Pages 2 0 R>>",
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>",
        b"<</Type/Page/Parent 2 0 R/Contents 4 0 R%s>>" % page,
        b"<</Length %d>>stream\n%s\nendstream" % (len(drawing), drawing),
    ]
    out, places = b"%PDF-1.4\n", b""
    for number, text in enumerate(objects, 1):
        places += b"%010d 00000 n \n" % len(out)
        out += b"%d 0 obj\n%s\nendobj\n" % (number, text)
    table = b"xref\n0 5\n0000000000 65535 f \n%s" % places
    end = b"trailer<</Size 5/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF\n" % len(out)
    return out + table + end


def tabbed_hex():
    # The first byte is selected one document-tab row below the address.
    return count(classic.ACCENT, (640, 166, 675, 191)) > 150


def toolbar():
    return screen().crop((887, 91, 934, 115))


def error_message(area=(589, 840, 922, 862)):
    # Error text replaces the dark status strip at the bottom of the editor.
    colors = screen().crop(area).getcolors(10000)
    return sum(n for n, (r, _, b) in colors if r > 240 and r - b > 60) > 10


def paste(text):
    set_clipboard(text)
    keys("ctrl+a", "ctrl+v")


def question():
    """Which document it asks about. There are no buttons and no keys during a save."""
    button = count(classic.ACCENT, (672, 440, 732, 510)) > 500
    return button and screen().crop((200, 376, 690, 420)).tobytes()


def code_menu(choice, *navigation):
    # Open below the last line with space for every row and the window margin.
    y = 282

    def opened():
        return screen().getpixel((668, y + 8)) == classic.TOOLBAR

    x("mousemove", 660, y, "click", 3)
    wait("code menu", opened)
    if isinstance(choice, int):
        click(715, y + 21 + 32 * choice + 9 * sum(choice >= i for i in [2, 6, 13]))
    else:
        keys(choice, *navigation, "Return")
    wait("closed code menu", lambda: not opened())


class FileEdit(ProjectDesktop):
    def edit(self, row, ready):
        open_row(58, row)
        wait("file editor", ready)
        self.clean = toolbar()

    def edit_code(self):
        # Small antialiased glyphs need not contain a fully covered pixel.
        def highlighted_function():
            colors = screen().crop((612, 136, 818, 159)).getcolors(10000)
            return any(
                max(abs(a - b) for a, b in zip(rgb, classic.FUNCTION)) <= 3
                for _, rgb in colors
            )

        self.edit(1, highlighted_function)

    def done(self):
        wait("editor finished saving", lambda: toolbar() == self.clean)
        click(380, 380)

    def discard(self):
        click(879, 104)  # Discard
        wait(
            "discard confirmation",
            lambda: count(classic.ACCENT, (490, 400, 720, 590)) > 700,
        )
        keys("Tab", "Return")
        wait(
            "discarded changes",
            lambda: text_at((611, 137, 807, 165)) and not error_message(),
        )
        click(670, 149)
        check_draft(self.source.read_text())
        click(380, 380)

    def test_editor_address_lists_the_other_two_files(self):
        second, third = Path("src/second.txt"), Path("src/third.txt")
        second.write_text("second document")
        third.write_text("third document")
        with self.project_window():
            for row, path in enumerate([self.source, second, third], 1):
                open_row(58, row)
                check_draft(path.read_text())
            click(690, 104)

            def two_files():
                # Two file rows followed by Clear history, with no fourth row.
                image = screen()
                rows = (image.crop((600, y, 910, y + 10)) for y in (145, 177, 218, 250))
                return [
                    list(row.getdata()).count(classic.TOOLBAR) > 1600 for row in rows
                ] == [True, True, True, False]

            wait("two recent files and Clear history", two_files)
            capture("recent-files")

            def hold_return():
                x("keydown", "Return", "sleep", 1.5, "keyup", "Return")

            # The key goes on repeating after the document has the keyboard.
            keys("Down")
            hold_return()
            check_draft(second.read_text())
            saved = Path.home() / ".local/state/gladterm/recent-files.json"
            self.assertEqual(
                json.loads(saved.read_bytes())[:3],
                [str(p.resolve()) for p in (second, third, self.source)],
            )
            # Clear history is the last row. All of the text is still selected.
            keys("ctrl+l")
            wait("the list again", two_files)
            keys("Up")
            hold_return()
            wait("cleared history", lambda: json.loads(saved.read_bytes()) == [])
            check_kept_draft(second.read_text())

            # Files hands over the keyboard too. Going back to a tab opens nothing.
            click(58, file_row(3))
            x("sleep", 0.5)
            hold_return()
            check_kept_draft(third.read_text())
            self.assertEqual(json.loads(saved.read_bytes()), [str(third.resolve())])

            # The mouse chooses a file, and a damaged list can only be cleared.
            saved.write_text(json.dumps([str(self.source.resolve())]))
            keys("ctrl+l")
            x("sleep", 1)
            click(690, 150)
            check_kept_draft(self.source.read_text())
            saved.write_text("damaged")
            keys("ctrl+l")
            x("sleep", 1)
            self.assertEqual(saved.read_text(), "damaged")
            click(690, 150)
            wait("cleared damage", lambda: saved.read_text() == "[]")
            click(380, 380)

    def test_status_bar_changes_files_terminal_and_editor_together(self):
        config = Path.home() / ".config/gladterm/settings.json"
        self.addCleanup(config.unlink, missing_ok=True)
        with self.project_window() as wid:
            self.edit_code()
            click(380, 380)
            bars = [(5, 838, 120, 862), (265, 838, 405, 862), (745, 838, 928, 862)]

            def samples(height):
                # Check the transition from the border to the bar across all panes.
                def bar(image, column):
                    top = image.height - height
                    return (
                        image.getpixel((column, top)) != classic.PANEL
                        and image.getpixel((column, top + 1)) == classic.PANEL
                    )

                def crops():
                    image = screen()
                    if all(bar(image, column) for column in (175, 480, 775)):
                        return [image.crop(box) for box in bars]

                return wait(f"footers of {height} pixels", crops)

            def resize(role, amount):
                x("key", "ctrl+comma")
                title(wid, "Settings")
                x(
                    "key",
                    "ctrl+2",
                    role,
                    *(["Tab"] * 6),
                    *(["Right" if amount > 0 else "Left"] * abs(amount)),
                    "ctrl+s",
                )
                return_to_main(wid)
                wait("file permissions visible again", lambda: text_at(bars[0]))

            at_rest(bars[2])  # The language follows the text.
            before = samples(26)
            resize("alt+8", 5)
            self.assertEqual(samples(26), before)
            resize("alt+7", 5)
            wait(
                "all three footers use the new size",
                lambda: all(a != b for a, b in zip(before, samples(31))),
            )
            size = 17
            for target in [10, 18, 20, 24]:
                resize("alt+7", target - size)
                samples(target + 14)
                size = target
            click(380, 380)

    def test_cjk_preference_changes_files_terminal_and_editor_together(self):
        # The same character appears in the tree, ls output and source code.
        self.source.write_text("门\n")
        Path("src/门").touch()
        config = Path.home() / ".config/gladterm/settings.json"
        self.addCleanup(config.unlink, missing_ok=True)

        def has_strokes(on_left):
            image = screen()
            for x0, y0 in [(61, 234), (277, 122), (640, 147)]:
                glyph = image.crop((x0, y0, x0 + 17, y0 + 19)).getchannel("G")
                ink = glyph.point(lambda g: 255 if g > 110 else 0)
                if not (bounds := ink.getbbox()):
                    return False
                first = ink.crop((0, bounds[1], 17, bounds[1] + 1))
                if (first.getbbox()[0] < 6) != on_left:
                    return False
            return True

        def change_region(*steps):
            x("key", "ctrl+comma")
            title(wid, "Settings")
            x("key", "ctrl+6", "Tab", *steps, "ctrl+s")
            return_to_main(wid)

        with self.project_window() as wid:
            self.edit(1, lambda: text_at((626, 137, 693, 164)))
            click(380, 380)
            wait("default Chinese dots", lambda: has_strokes(on_left=True))
            change_region(*["Right"] * 4)
            wait("Japanese center strokes", lambda: has_strokes(on_left=False))
            change_region(*["Left"] * 3)
            wait("mainland dots restored", lambda: has_strokes(on_left=True))
            self.assertEqual(self.source.read_text(), "门\n")

    def test_resize_across_an_editor_ligature(self):
        self.check_wrapped_arrow("")

    def test_resize_across_a_virtualized_editor_ligature(self):
        self.check_wrapped_arrow("//" + "a" * 70000)

    def check_wrapped_arrow(self, suffix):
        config = Path.home() / ".config/gladterm/settings.json"
        config.parent.mkdir(parents=True, exist_ok=True)
        self.addCleanup(config.unlink, missing_ok=True)
        config.write_text(
            '{"editor_size":16,"editor_wrap":true,"editor_ligatures":true}'
        )
        line = "0" * 28 + "->"
        self.source.write_text("->@\n" + line + "\n>\n->\n" + suffix)
        with self.project_window() as wid:
            self.edit(1, lambda: text_at((629, 146, 658, 165)))
            click(380, 380)
            x("windowsize", wid, 760, 866)
            wait(
                "joined arrow after the wrapped digits",
                lambda: text_at((518, 191, 535, 209)),
            )
            x("windowsize", wid, 940, 866)
            wait(
                "digits at the right edge again", lambda: text_at((898, 168, 916, 186))
            )
            # The '>' at the wrap must match a literal '>' on the next line.
            # Include the 8 px gap before column one to catch a left overhang.
            frame = screen()
            wrapped = frame.crop((636, 190, 663, 210))
            reference = frame.crop((636, 212, 663, 232))
            self.assertTrue(reference.getextrema()[1][1] > 120)
            self.assertEqual(wrapped, reference)
            self.assertTrue(text_at((912, 168, 922, 186)))  # '-' at the end
            click(647, 199)
            keys("ctrl+Home", "Down", "Home", "shift+End", "ctrl+c")
            wait("original unbroken source line", lambda: clipboard() == line)
            click(380, 380)

    def test_editor_and_terminal_ligatures_switch_independently(self):
        sample = "// -> != => ===\n"
        self.source.write_text(sample)
        Path("src/zz->X").touch()
        config = Path.home() / ".config/gladterm/settings.json"
        self.addCleanup(config.unlink, missing_ok=True)

        # Sample the operators and adjacent character on a 10 × 20 px grid.
        config.parent.mkdir(parents=True, exist_ok=True)
        config.write_text('{"font_size":16,"editor_size":16}')

        def toggle(role):
            x("key", "ctrl+comma")
            title(wid, "Settings")
            x("key", "ctrl+2", role, *(["Tab"] * 7), "space", "ctrl+s")
            return_to_main(wid)

        def samples():
            frame = screen()
            return (
                frame.crop((277, 124, 392, 144)).tobytes(),
                frame.crop(operators).tobytes(),
            )

        with self.project_window() as wid:
            # Wait for syntax highlighting and exclude the caret at the start of the line.
            operators = (646, 146, 768, 165)
            self.edit(1, lambda: count(classic.COMMENT, operators) > 40)
            click(380, 380)
            terminal, editor = samples()
            toggle("alt+2")
            wait("editor operators split", lambda: samples()[1] != editor)
            same, separate = samples()
            self.assertTrue(same == terminal)
            # ls may quote the path. The X must stay in its original cell.
            left = 278 + self.raw().splitlines()[3].index("X") * 10
            suffix = (left, 124, left + 10, 144)
            final_x = screen().crop(suffix)
            self.assertTrue(text_at(suffix))
            toggle("alt+1")
            wait("terminal operators joined", lambda: samples()[0] != terminal)
            self.assertEqual(screen().crop(suffix), final_x)
            self.assertTrue(samples()[1] == separate)
            toggle("alt+2")
            wait("editor operators joined", lambda: samples()[1] == editor)
            self.assertTrue(samples()[0] != terminal)
            click(655, 149)
            check_draft(sample)
            keys("ctrl+Home", "Right", "Right", "Right", "shift+Right", "ctrl+c")
            wait("select just the first character in ->", lambda: clipboard() == "-")
            self.assertEqual(self.source.read_text(), sample)
            click(380, 380)

    def test_double_click_copies_identifier_and_replaces_only_that_word(self):
        self.source.write_text("fn example_name2() {}\n// src/other_file.rs\n")
        with self.project_window():
            self.edit_code()
            x("mousemove", 700, 148, "click", "--repeat", 2, "--delay", 70, 1)
            keys("ctrl+c")
            wait("identifier copied", lambda: clipboard() == "example_name2")
            x("type", "renamed")
            keys("ctrl+s")
            expected = "fn renamed() {}\n// src/other_file.rs\n"
            wait("only identifier changed", lambda: self.source.read_text() == expected)
            x("mousemove", 714, 169, "click", "--repeat", 2, "--delay", 70, 1)
            keys("ctrl+c")
            wait(
                "basename without slash or extension",
                lambda: clipboard() == "other_file",
            )
            self.done()

    def test_reset_layout_preserves_unsaved_edits(self):
        original = self.source.read_text()
        updated = "fn changed() {}\n"
        with self.project_window() as wid:
            self.edit_code()
            paste(updated)
            click(380, 380)
            keys("ctrl+comma")
            settings_window(wid, "GladTerm · Settings")
            keys("ctrl+3", *(["Tab"] * 14), "Return")  # Reset layout
            # The refused question stays and darkens the window until Escape.
            keys("Tab", "Return", "sleep", 0.5)
            shade = screen().getpixel((190, 600))
            keys("Escape", "sleep", 0.5)
            self.assertNotEqual(screen().getpixel((190, 600)), shade)
            keys("Escape")
            return_to_main(wid)
            self.assertEqual(self.source.read_text(), original)
            click(670, 149)
            check_draft(updated)
            keys("ctrl+s")
            wait("editor can still save", lambda: self.source.read_text() == updated)
            self.done()

    def test_toggle_comments_preserves_selection_and_saves_current_language(self):
        original = "fn demo() {\r\n    hi();\r\n}\r\n"
        self.source.write_bytes(original.encode())
        with self.project_window():
            self.edit(1, lambda: text_at((640, 140, 733, 162)))
            keys("ctrl+Home", "shift+Down", "shift+Down", "ctrl+slash", "ctrl+s")
            marked = "// fn demo() {\r\n//     hi();\r\n}\r\n"
            wait(
                "two commented lines",
                lambda: self.source.read_bytes() == marked.encode(),
            )
            keys("ctrl+z", "ctrl+shift+z", "ctrl+slash", "ctrl+s")
            wait(
                "same two lines restored",
                lambda: self.source.read_bytes() == original.encode(),
            )
            keys("ctrl+Home", "Down", "ctrl+shift+y", *"python", "Return")
            keys("ctrl+slash", "ctrl+s")
            updated = original.replace("hi();", "# hi();")
            wait(
                "current line in Python",
                lambda: self.source.read_bytes() == updated.encode(),
            )
            keys("ctrl+shift+y", *"json", "Return", "ctrl+slash")
            check_draft(updated)
            self.done()

    def test_code_paste_undo_save(self):
        original = self.source.read_text()
        updated = 'fn hello() {\n    println!("你好，世界");\n}\n'
        with self.project_window():
            self.edit_code()
            paste(updated)
            keys("ctrl+z")
            check_draft(original)
            keys("ctrl+y")
            wait(
                "highlighted function",
                lambda: count(classic.FUNCTION, (585, 124, 830, 172)),
            )
            capture_view("edit-code")
            self.assertEqual(self.source.read_text(), original)
            keys("ctrl+s")
            wait("saved Unicode code", lambda: self.source.read_text() == updated)
            check_draft(updated)
            keys("ctrl+End", "a", "ctrl+s")
            wait(
                "editing continues after save",
                lambda: self.source.read_text() == updated + "a",
            )
            self.done()

    def test_reselecting_editor_tab_keeps_input_in_the_editor(self):
        with self.project_window():
            self.edit_code()
            click(604, 68)  # Editor dock tab
            keys("ctrl+a", "k", "ctrl+s")
            wait("editor receives input", lambda: self.source.read_text() == "k")
            self.done()

    def test_gutter_and_copy_path_use_logical_lines(self):
        self.source.write_text("fn a() {}\n// 第二行\n// line 3\n// line 4\nlast")
        path = self.source.resolve()

        def copy_location(line, suffix):
            y = 155 + (line - 1) * 21
            x("mousemove", 665, y, "click", 3)
            wait(
                "editor menu",
                lambda: screen().getpixel((673, y + 8)) == classic.TOOLBAR,
            )
            click(737, y + 21 + 6 * 32 + 18)
            wait(
                "full path with line reference",
                lambda: clipboard() == f"{path}#L{suffix}",
            )

        with self.project_window():
            self.edit_code()
            copy_location(3, "3")
            click(603, 176)
            keys("ctrl+c")
            wait("gutter selected a whole line", lambda: clipboard() == "// 第二行\n")
            copy_location(4, "4")
            keys("ctrl+Home", "Down", "shift+Down", "shift+Down")
            copy_location(5, "2-L3")
            keys("ctrl+c")
            wait(
                "menu kept the selection",
                lambda: clipboard() == "// 第二行\n// line 3\n",
            )
            keys("ctrl+End", "shift+Up", "shift+Up")
            copy_location(1, "3-L5")
            click(602, 239)
            keys("ctrl+c")
            wait("last line without newline", lambda: clipboard() == "last")
            self.done()

    def test_shortcuts_copy_current_location_and_toggle_wrapping(self):
        path = self.source.resolve()
        self.source.write_text("fn demo() {}\n// test\n// " + "wrapped " * 20)
        with self.project_window():
            self.edit_code()
            keys("ctrl+Home", "Down", "ctrl+shift+c")
            wait("current line", lambda: clipboard() == f"{path}#L2")
            keys("shift+Down", "shift+Right", "ctrl+shift+c")
            wait("selected lines", lambda: clipboard() == f"{path}#L2-L3")
            keys("ctrl+Home", "alt+z")
            wait("wrap disabled", lambda: not text_at((649, 212, 825, 225)))
            keys("alt+z")
            wait("wrap restored", lambda: text_at((649, 212, 825, 225)))
            click(370, 340)

    def test_code_menu_moves_selected_text_and_saves_after_undo_redo(self):
        original = "fn demo() {}\n你好 abc\n"
        self.source.write_text(original)
        with self.project_window():
            self.edit_code()
            code_menu(8)  # Go to line
            keys("2", "Return", "shift+Right", "shift+Right")
            code_menu("Home")  # Cut, skipping disabled Undo and Redo
            wait("cut selected characters", lambda: clipboard() == "你好")
            code_menu(0)  # Undo
            wait("undo restores the saved version", lambda: toolbar() == self.clean)
            code_menu(1)  # Redo
            wait("redo removes the selection again", lambda: toolbar() != self.clean)
            code_menu(4)  # Paste at the clicked position
            self.assertEqual(self.source.read_text(), original)
            code_menu("End", "Up", "Up")  # Save, above Wrap lines and Folding
            expected = "fn demo() {}\n abc\n你好"
            wait("moved text saved", lambda: self.source.read_text() == expected)
            self.done()

    def test_copy_cut_logical_lines_without_a_selection(self):
        first = "fn greeting() {} // " + "长文本" * 25 + "\r\n"
        source = first + "\r\n最后一行"
        self.source.write_bytes(source.encode())
        with self.project_window():
            self.edit_code()
            keys("ctrl+Home", "Right", "Right", "ctrl+c")
            wait("copy entire wrapped line", lambda: clipboard() == first)
            keys("shift+Right", "ctrl+c")
            wait("only selected character", lambda: clipboard() == " ")
            keys("ctrl+Home", "ctrl+x")
            wait("cut first logical line", lambda: clipboard() == first)
            check_draft("\r\n最后一行")
            keys("ctrl+Home", "ctrl+x")
            wait("cut blank line", lambda: clipboard() == "\r\n")
            check_draft("最后一行")
            keys("ctrl+z", "ctrl+z", "ctrl+End", "Left", "ctrl+x")
            wait(
                "cut final line without a trailing newline",
                lambda: clipboard() == "最后一行",
            )
            check_draft(first)
            keys("ctrl+z")
            check_draft(source)
            click(380, 380)

    def test_edit_undo_and_save_end_of_large_json_backup(self):
        path = self.source.rename("src/settings.json.backup.123")
        rows = [f'  "entry{i}": "{"x" * 50}",' for i in range(9800)]
        prefix = "{\n" + "\n".join(rows) + "\n"
        original = prefix + '  "value": 1}'
        self.assertGreater(len(original), 650 * 1024)
        path.write_text(original)
        with self.project_window():
            self.edit(1, lambda: text_at((640, 162, 760, 189)))
            keys("ctrl+End", "Left", "BackSpace", "2", "ctrl+c")
            wait("edited last line", lambda: clipboard() == '  "value": 2}')
            keys("ctrl+z", "ctrl+z", "ctrl+c")
            wait("restored last line", lambda: clipboard() == '  "value": 1}')
            clean = toolbar()
            keys("ctrl+y", "ctrl+y")
            wait("unsaved change after redo", lambda: toolbar() != clean)
            keys("ctrl+s")
            expected = prefix + '  "value": 2}'
            wait("saved entire JSON backup", lambda: path.read_text() == expected)
            wait("editor finished saving", lambda: toolbar() == clean)
            # Editing keeps the document pinned. Close it to test a disk read.
            keys("ctrl+70")
            self.edit(2, hex_address)
            self.edit(1, lambda: not hex_address() and text_at((640, 162, 760, 189)))
            keys("ctrl+End", "ctrl+c")
            wait("reopened saved last line", lambda: clipboard() == '  "value": 2}')
            click(380, 380)

    def test_jump_to_highlighted_function_inside_a_large_file_and_edit_it(self):
        comments = "// comment\n" * 65536
        line = "fn middle() {}\n"
        self.source.write_text(comments + line + comments)
        with self.project_window():
            self.edit(1, lambda: count(classic.COMMENT, (640, 136, 850, 185)) > 5)
            keys("ctrl+g", *"65537", "Return")
            wait(
                "function name highlighted after jumping to line 65537",
                lambda: count(classic.FUNCTION, (640, 136, 922, 835)) > 1,
            )
            keys("ctrl+c")
            wait("current line after jump", lambda: clipboard() == line)
            keys("End", "space", "x", "ctrl+s")
            expected = comments + "fn middle() {} x\n" + comments
            wait(
                "edit in the middle saved", lambda: self.source.read_text() == expected
            )
            self.done()

    def test_code_colors_in_both_previews_and_small_and_large_source(self):
        config = Path.home() / ".config/gladterm/settings.json"
        self.addCleanup(config.unlink, missing_ok=True)
        Path("src/more.rs").write_text(
            "// large\nfn greeting() {}\n" + "// large preview\n" * 130_000
        )
        with self.project_window() as wid:
            self.edit_code()
            click(400, 420)
            x("key", "ctrl+comma")
            title(wid, "Settings")
            appearance = (232, 404, 686, 483)
            fonts = (232, 507, 805, 588)
            default = classic.FUNCTION
            mocha = (137, 180, 250)
            wait(
                "ANSI colors in Terminal",
                lambda: count(classic.RED, appearance) > 100,
            )
            click(348, 390)
            wait(
                "Chat composer preview",
                lambda: count(classic.COMPOSER, appearance) > 1000,
            )
            self.assertEqual(count(classic.RED, appearance), 0)
            click(419, 390)
            wait("Editor function name", lambda: count(default, appearance) > 1)
            click(275, 390)
            wait(
                "Terminal preview restored",
                lambda: count(classic.RED, appearance) > 100,
            )
            keys("alt+6", "Home", "Down", "Down", "Down", "Return")
            wait(
                "Mocha function in editor preview", lambda: count(mocha, appearance) > 1
            )
            keys("ctrl+2", "alt+2")
            wait("Editor font in code example", lambda: count(mocha, fonts) > 1)
            click(348, 492)
            wait(
                "Chat without changing font role",
                lambda: count(classic.COMPOSER, fonts) > 1000,
            )
            self.assertGreater(count(classic.SELECTED, (308, 178, 353, 209)), 600)
            keys("ctrl+s")
            return_to_main(wid)
            self.assertEqual(
                json.loads(config.read_bytes())["editor_theme"], "catppuccin"
            )
            wait(
                "syntax palette applied to the open file",
                lambda: count(mocha, (612, 136, 818, 159)) > 1,
            )
            open_row(58, 2)
            wait(
                "same palette on a large file",
                lambda: count(mocha, (612, 158, 818, 177)) > 1,
            )
            click(400, 400)
            keys("ctrl+comma")
            title(wid, "Settings")
            keys("alt+6", "Home", "Return", "ctrl+s")
            return_to_main(wid)
            wait(
                "large file follows terminal again",
                lambda: count(default, (612, 158, 818, 177)) > 1,
            )
            click(400, 400)

    def test_hex_uses_editor_font_and_size_for_byte_selection(self):
        config = Path.home() / ".config/gladterm/settings.json"
        self.addCleanup(config.unlink, missing_ok=True)
        with self.project_window() as wid:
            self.edit(2, hex_address)
            click(380, 380)

            def change(role, *steps):
                x("key", "ctrl+comma")
                title(wid, "Settings")
                x("key", "ctrl+2", role, *steps, "ctrl+s")
                return_to_main(wid)
                wait(
                    "hex editor repainted",
                    lambda: count(classic.ACCENT, (620, 125, 750, 186)) > 130,
                )

            def address():
                return screen().crop((590, 130, 643, 175))

            before = address()
            family = ("Down", "Down", "Return")
            change("alt+1", *family)
            self.assertEqual(address(), before)
            change("alt+2", *family)
            wait("Editor family changes hex offsets", lambda: address() != before)
            change("alt+2", *(["Tab"] * 6), *(["Right"] * 7))
            wait(
                "larger offset and first byte",
                lambda: count(classic.ACCENT, (668, 128, 710, 170)) > 475,
            )
            click(722, 147)
            keys("ctrl+c")
            wait("second byte after resizing", lambda: clipboard() == "FF")
            click(380, 380)

    def test_page_keys_in_the_hex_editor(self):
        data = bytes(n // 8 % 251 for n in range(8 * 200))
        Path("src/z.bin").write_bytes(b"\x00\xff" + data[2:])

        def row():
            set_clipboard("-")
            keys("ctrl+c")
            wait("copied byte", lambda: clipboard() != "-")
            return int(clipboard(), 16)

        with self.project_window():
            self.edit(2, hex_address)
            keys("Right", "Right", "Next")
            page = row()
            self.assertTrue(20 <= page <= 40, page)
            keys("Next")
            self.assertEqual(row(), 2 * page)
            keys("Prior", "Prior")
            self.assertEqual(row(), 0)
            keys("shift+Next", "ctrl+c")
            wait("selected page", lambda: len(clipboard().split()) == 8 * page + 1)
            keys(*["Next"] * 12)
            self.assertEqual(row(), 199)
            click(380, 380)

    def test_hex_overwrite_undo_save(self):
        path = Path("src/z.bin")
        original = path.read_bytes()
        with self.project_window():
            self.edit(2, hex_address)
            keys("Right")
            keys("4", "1", "ctrl+z", "ctrl+c")
            wait("undo restores the entire byte", lambda: clipboard() == "FF")
            keys("ctrl+y", "shift+Right", "ctrl+c")
            wait("two selected bytes", lambda: clipboard() == "41 47")
            capture_view("edit-hex")
            self.assertEqual(path.read_bytes(), original)
            keys("ctrl+s")
            wait(
                "one overwritten byte",
                lambda: path.read_bytes() == b"\x00A" + original[2:],
            )
            check_hex("00 41 47 6C 61 64 21 21")
            self.done()

    @unittest.skipUnless(
        shutil.which("pdftoppm") and shutil.which("pdfinfo"), "Poppler"
    )
    def test_a_change_during_a_save_shows_after_it(self):
        # The edit makes this a PDF. Drawing it keeps the save busy for seconds
        # after the file is written.
        pdf = slow_pdf(layers=90) + b"\x00\xff"
        path = Path("src/a.bin").resolve()
        path.write_bytes(pdf.replace(b"%PDF", b"%PDX", 1))
        other = b"\x00other!!"
        with self.project_window():
            self.edit(1, hex_address)
            keys("Right", "Right", "Right", "4", "6", "ctrl+s")
            wait("file written", lambda: path.read_bytes() == pdf)
            new = path.with_name("new.tmp")
            new.write_bytes(other)
            new.replace(path)

            def reloaded():
                keys("ctrl+Home", "shift+End", "ctrl+c")
                x("sleep", 0.3)
                return clipboard() == "00 6F 74 68 65 72 21 21"

            wait("bytes of the other program", reloaded)
            self.assertEqual(path.read_bytes(), other)
            click(380, 380)

    def cancel_close_and_save(self, wid):
        title(wid, "Unsaved changes")
        keys("Escape")
        title(wid, f"Session {self.sid}")
        check_draft("fn kept() {}")
        keys("ctrl+s")
        wait("protected edits saved", lambda: self.source.read_text() == "fn kept() {}")
        self.done()

    def test_dirty_file_survives_file_change_and_last_tab_close(self):
        with self.project_window() as wid:
            self.edit_code()
            paste("fn kept() {}")
            open_row(58, 2)
            wait("second document opens without a prompt", tabbed_hex)
            click(185, 31)
            title(wid, "Close tab")
            keys("Return")
            wait(
                "last terminal detached",
                lambda: (
                    not any(s["controlled"] for s in self.api.call("list")["sessions"])
                ),
            )
            click(625, 149)
            check_draft("fn kept() {}")
            keys("ctrl+End", "x", "ctrl+s")
            wait(
                "fixed editor still saves",
                lambda: self.source.read_text() == "fn kept() {}x",
            )
            click(110, 31)  # With no PTY tabs, New pane adds the missing Sessions.
            title(wid, "Sessions")
            keys("Return")
            title(wid, f"Session {self.sid}")
            click(380, 380)

    def test_dirty_file_survives_end_all(self):
        with self.project_window() as wid:
            self.edit_code()
            paste("fn kept() {}")
            click(407, 323)
            keys("ctrl+shift+o")
            title(wid, "Sessions")
            keys("alt+Delete")
            title(wid, "End all")
            keys("y")
            self.cancel_close_and_save(wid)

    def test_editor_close_saves_or_discards_before_reopening(self):
        def closed():
            return len(dividers()) == 1

        with self.project_window() as wid:
            self.edit_code()
            paste("fn saved() {}")
            click(924, 69)
            title(wid, "Unsaved changes")
            capture_view("unsaved-editor")
            keys("Return")
            wait("saved file", lambda: self.source.read_text() == "fn saved() {}")
            title(wid, f"Session {self.sid}")
            wait("editor closed", closed)
            open_row(58, 1)
            wait("editor reopened", lambda: text_at((640, 140, 733, 162)))
            check_draft("fn saved() {}")
            paste("fn discard_me() {}")
            click(924, 69)
            title(wid, "Unsaved changes")
            keys("Left", "Return")
            title(wid, f"Session {self.sid}")
            wait("editor closed again", closed)
            open_row(58, 1)
            wait("editor reopened again", lambda: text_at((640, 140, 733, 162)))
            check_draft("fn saved() {}")
            self.assertEqual(self.source.read_text(), "fn saved() {}")
            click(380, 380)

    def test_window_close_asks_about_file_before_terminal_sessions(self):
        from sessions import close_window

        original = self.source.read_text()
        with self.project_window() as wid:
            self.edit_code()
            paste("fn pending() {}")
            close_window(wid)
            title(wid, "Unsaved changes")
            keys("Left", "Return")
            title(wid, "Close window")
            keys("Escape")
            title(wid, f"Session {self.sid}")
            self.assertEqual(self.source.read_text(), original)
            click(660, 148)
            check_draft("fn pending() {}")
            close_window(wid)
            title(wid, "Unsaved changes")
            keys("Return")
            title(wid, "Close window")
            self.assertEqual(self.source.read_text(), "fn pending() {}")
            keys("Escape")
            click(380, 380)

    def test_failed_save_during_close_keeps_local_and_external_versions(self):
        with self.project_window() as wid:
            self.edit_code()
            paste("fn local() {}")
            self.source.write_text("fn external() {}")
            click(924, 69)
            title(wid, "Unsaved changes")

            def red():
                return count((255, 178, 181), (195, 365, 740, 520))

            # "Don't save" has the same color. The reason is a longer text.
            button = wait("buttons", red)
            keys("Return")
            wait("save error inside prompt", lambda: red() > 2 * button)
            capture_view("unsaved-conflict")
            keys("Escape")
            title(wid, f"Session {self.sid}")
            check_kept_draft("fn local() {}")
            self.assertEqual(self.source.read_text(), "fn external() {}")
            click(380, 380)

    def test_switch_documents_retains_edits_and_undo(self):
        original = self.source.read_text()
        with self.project_window():
            self.edit_code()
            paste("fn saved() {}")
            open_row(58, 2)
            wait("second document", tabbed_hex)
            check_hex("00 FF 47 6C 61 64 21 21")
            self.assertEqual(self.source.read_text(), original)
            click(627, 149)
            check_draft("fn saved() {}")
            keys("ctrl+z")
            check_draft(original)
            keys("ctrl+shift+z")
            check_draft("fn saved() {}")
            keys("ctrl+s")
            wait("first file saved", lambda: self.source.read_text() == "fn saved() {}")
            click(380, 380)

    def test_single_click_replaces_preview_and_double_click_keeps_it(self):
        with self.project_window():
            self.edit_code()
            open_row(58, 2)
            wait("unmodified preview replaced", hex_address)
            x("mousemove", 58, file_row(1), "click", "--repeat", 2, "--delay", 90, 1)
            wait("source selected", lambda: text_at((640, 140, 733, 162)))
            click(58, file_row(2))
            wait("double-clicked source retained", tabbed_hex)
            click(626, 149)
            check_draft(self.source.read_text())
            click(380, 380)

    def test_reopen_a_closed_document_without_touching_an_unsaved_neighbor(self):
        with self.project_window():
            self.edit_code()
            paste("fn kept() {}")
            open_row(58, 2)
            wait("preview beside unsaved source", tabbed_hex)
            keys("ctrl+70")  # Physical F4
            wait("original document", lambda: text_at((640, 140, 733, 162)))
            check_draft("fn kept() {}")
            keys("ctrl+shift+70")
            wait("binary reopened", tabbed_hex)
            check_hex("00 FF 47 6C 61 64 21 21")
            click(625, 149)
            check_kept_draft("fn kept() {}")
            keys("ctrl+s")
            wait("source saved", lambda: self.source.read_text() == "fn kept() {}")
            click(380, 380)

    def test_external_parent_rename_tracks_inactive_dirty_document(self):
        original = self.source.read_text()
        with self.project_window():
            self.edit_code()
            paste("fn kept() {}")
            open_row(58, 2)
            wait("preview beside unsaved source", tabbed_hex)
            moved = self.source.parent.rename("code") / self.source.name

            def preview_follows_folder():
                keys("ctrl+l", "ctrl+c")
                return clipboard() == str(moved.resolve().with_name("z.bin"))

            wait("preview follows the renamed directory", preview_follows_folder)
            self.assertEqual(moved.read_text(), original)
            keys("Escape")
            click(625, 149)
            check_draft("fn kept() {}")
            keys("ctrl+s")
            wait(
                "source saved in renamed directory",
                lambda: moved.read_text() == "fn kept() {}",
            )
            self.assertFalse(self.source.exists())
            click(380, 380)

    def test_a_file_renamed_over_a_dirty_one_keeps_both_tabs(self):
        with self.project_window():
            self.edit_code()
            paste("fn kept() {}")
            open_row(58, 2)
            wait("preview beside unsaved source", tabbed_hex)
            path = str(self.source.resolve())
            Path("src/z.bin").replace(self.source)
            renamed = self.source.read_bytes()

            def preview_follows_file():
                keys("ctrl+l", "ctrl+c")
                return clipboard() == path

            wait("preview follows the renamed file", preview_follows_file)
            keys("Escape")  # The list of recent files covers the tabs.
            click(625, 149)
            check_draft("fn kept() {}")
            keys("ctrl+s")
            wait("save conflict", error_message)
            self.assertEqual(self.source.read_bytes(), renamed)
            click(380, 380)

    def test_file_addresses_keep_dirty_tabs_when_changing_folders(self):
        def dialog():
            # Its button. The dialog takes every click until it closes.
            return count(classic.ACCENT, (620, 478, 696, 504)) > 500

        with self.project_window():
            self.edit_code()
            paste("fn pending() {}")
            keys("ctrl+l")
            paste("  src/z.bin ")
            keys("Return")
            wait(
                "binary opened without navigating the separate Files pane",
                lambda: tabbed_hex() and src_folder(),
            )
            check_hex("00 FF 47 6C 61 64 21 21")
            click(625, 149)
            check_draft("fn pending() {}")
            keys("ctrl+s")
            wait("saved source", lambda: self.source.read_text() == "fn pending() {}")
            wait("saved source listed", lambda: file_visible(1))
            click(115, 396)
            keys("Home", "Down", "68", "ctrl+c")  # Physical F2
            wait("rename the saved source", lambda: clipboard() == "main")
            wait("Rename button", dialog)
            paste("renamed.rs")
            keys("Return")
            renamed = Path("src/renamed.rs")
            wait("rename after saving", renamed.exists)
            self.assertEqual(renamed.read_text(), "fn pending() {}")
            wait("dialog closed", lambda: not dialog())
            click(380, 380)

    def test_close_editor_resolves_each_dirty_document_separately(self):
        other = Path("src/second.rs")
        other.write_text("fn old() {}")
        original = self.source.read_text()
        with self.project_window() as wid:
            self.edit_code()
            paste("fn discard_me() {}")
            open_row(58, 2)
            wait("new document", lambda: text_at((625, 170, 745, 192)))
            paste("fn keep_me() {}")

            click(924, 69)
            title(wid, "Unsaved changes")
            second = wait("question about the second document", question)
            keys("Return")
            wait(
                "second document saved", lambda: other.read_text() == "fn keep_me() {}"
            )
            wait(
                "question about the first document",
                lambda: question() not in (False, second),
            )
            keys("Left", "Return")
            title(wid, f"Session {self.sid}")
            self.assertEqual(self.source.read_text(), original)
            # The title changes a frame earlier. `open_row` looks at the panes.
            wait("editor closed", lambda: len(dividers()) == 1)
            open_row(58, 1)
            wait("first document reopened", lambda: text_at((640, 140, 733, 162)))
            check_draft(original)
            click(380, 380)

    def test_double_click_discards_only_the_document_it_shows(self):
        other = Path("src/second.rs")
        other.write_text("fn old() {}")
        with self.project_window() as wid:
            self.edit_code()
            paste("fn keep_me() {}")
            open_row(58, 2)
            wait("new document", lambda: text_at((625, 170, 745, 192)))
            paste("fn discard_me() {}")
            click(924, 69)
            title(wid, "Unsaved changes")
            wait("buttons", lambda: count(classic.ACCENT, (672, 440, 732, 510)) > 500)
            double_click(610, 476)
            title(wid, "Unsaved changes")
            keys("Return")
            title(wid, f"Session {self.sid}")
            self.assertEqual(self.source.read_text(), "fn keep_me() {}")
            self.assertEqual(other.read_text(), "fn old() {}")
            click(380, 380)

    def test_inactive_file_renamed_during_save_prompt_is_still_saved(self):
        other = Path("src/second.rs")
        other.write_text("fn old() {}")
        with self.project_window() as wid:
            self.edit_code()
            paste("fn first() {}")
            open_row(58, 2)
            wait("second document", lambda: text_at((625, 170, 745, 192)))
            paste("fn second() {}")
            click(924, 69)
            title(wid, "Unsaved changes")
            bounds = (59, file_row(1) - 8, 151, file_row(1) + 8)
            before = screen().crop(bounds)
            first = self.source.rename("src/first.rs")
            wait("rename appears in Files", lambda: screen().crop(bounds) != before)
            second = wait("question about the second file", question)
            keys("Return")
            wait("saved second file", lambda: other.read_text() == "fn second() {}")
            wait(
                "question about the renamed file",
                lambda: question() not in (False, second),
            )
            keys("Return")
            wait("saved renamed file", lambda: first.read_text() == "fn first() {}")
            title(wid, f"Session {self.sid}")
            self.assertFalse(self.source.exists())
            click(380, 380)

    def test_save_refuses_to_drop_extended_attributes(self):
        original = self.source.read_bytes()
        os.setxattr(self.source, "user.review", b"keep")
        with self.project_window():
            self.edit_code()
            keys("ctrl+a", "a", "b", "ctrl+s")
            wait("metadata warning", error_message)
            self.assertEqual(self.source.read_bytes(), original)
            self.assertEqual(os.getxattr(self.source, "user.review"), b"keep")
            check_draft("ab")
            self.discard()

    def test_replace_captures_in_selection_and_undo_as_one_edit(self):
        original = "fn greeting() {} // id1\r\nID2 id3 id4long\r\nid5\r\n"
        self.source.write_bytes(original.encode())
        with self.project_window():
            self.edit_code()
            keys("ctrl+Home", "Down", "Home", "shift+End", "ctrl+h")
            paste(r"id(\d)")
            keys("alt+r", "alt+c", "alt+w", "alt+l", "Tab")
            paste("猫$1")
            keys("ctrl+alt+Return", "Escape")
            changed = original.replace("ID2 id3", "猫2 猫3")
            check_draft(changed)
            keys("ctrl+z")
            check_draft(original)
            keys("ctrl+shift+z", "ctrl+s")
            wait(
                "saved replacement",
                lambda: self.source.read_bytes() == changed.encode(),
            )
            self.done()

    def test_replacing_line_ends_advances_to_the_next_line(self):
        self.source.write_text("fn greeting() {}\nb\nc")
        with self.project_window():
            self.edit_code()
            keys("ctrl+Home", "ctrl+h")
            paste("$")
            keys("alt+r", "Tab")
            paste(";")
            keys("Return", "Return", "Escape", "ctrl+s")
            wait(
                "one semicolon on each of two lines",
                lambda: self.source.read_text() == "fn greeting() {};\nb;\nc",
            )
            self.done()

    def test_up_and_down_cross_layout_blocks_and_find_a_scrolled_away_caret(self):
        lines = ["fn greeting() {}"] + [f"// line {n:03} of 300" for n in range(1, 300)]
        self.source.write_text("\n".join(lines))

        def current(index):
            keys("ctrl+c")
            wait(f"line {index}", lambda: clipboard() == lines[index] + "\n")

        def press(key, times):
            for _ in range(times // 40):
                x("key", "--delay", 25, *[key] * 40)

        with self.project_window():
            self.edit_code()
            keys("ctrl+Home")
            press("Down", 280)
            current(280)
            press("Up", 240)
            current(40)
            x("mousemove", 760, 400, "click", "--repeat", 60, "--delay", 10, 5)
            keys("Down")
            current(41)
            click(380, 380)

    def test_up_and_down_keep_the_column_over_shorter_lines(self):
        lines = ["fn greeting() {}", "", "// 中文", "ab", "// column"]
        self.source.write_text("\n".join(lines))

        def typed(row, column):
            """Type a letter at the caret, take it back and compare."""
            line = lines[row]
            changed = [*lines]
            changed[row] = f"{line[:column]}x{line[column:]}"
            keys("x")
            check_draft("\n".join(changed))
            keys("ctrl+z")

        start = ["ctrl+Home", *["Right"] * 8]
        with self.project_window():
            self.edit_code()
            keys(*start, *["Down"] * 4)
            typed(4, 8)
            keys(*["Up"] * 4)
            typed(0, 8)
            # The first and the last line keep it too.
            keys(*start, "Up", *["Down"] * 5, *["Up"] * 4)
            typed(0, 8)
            keys(*start, *["shift+Down"] * 4, "ctrl+c")
            selected = "\n".join(lines)[8:-1]
            wait("selection", lambda: clipboard() == selected)
            # Another motion and a click start from where the caret is.
            keys(*start, "Down", "End", "Down", "Down", "Down")
            typed(4, 0)
            keys(*start, "Down")
            click(850, 175)
            keys("Down", "Down", "Down")
            typed(4, 0)
            click(380, 380)

    def test_left_moves_forward_in_a_hebrew_line_only(self):
        self.source.write_text("שלום\nabcd\n")
        with self.project_window():
            self.edit(1, lambda: text_at((611, 137, 807, 165)))
            click(670, 149)
            keys("ctrl+Home", "Left", "Left", "X")
            check_draft("שלXום\nabcd\n")
            keys("ctrl+End", "Left", "Left", "Y")
            check_draft("שלXום\nabcYd\n")
            self.discard()

    def test_page_keys_move_the_text_and_the_caret(self):
        lines = ["fn greeting() {}"] + [f"// line {n:03} of 300" for n in range(1, 300)]
        text = "\n".join(lines)
        self.source.write_text(text)

        def current():
            set_clipboard("-")
            keys("ctrl+c")
            wait("copied line", lambda: clipboard() != "-")
            return lines.index(clipboard().rstrip("\n"))

        def caret_line():
            return count(classic.CURRENT_LINE, (930, 135, 931, 845)) >= 19

        with self.project_window():
            self.edit_code()
            keys("ctrl+Home", *["Right"] * 8, "Next")
            page = current()
            self.assertTrue(25 <= page <= 40, page)
            wait("caret in view", caret_line)
            keys("Next")
            self.assertEqual(current(), 2 * page)
            wait("caret in view", caret_line)
            keys("Prior")
            self.assertEqual(current(), page)
            wait("caret in view", caret_line)
            keys("Prior", "shift+Next", "ctrl+c")
            selected = text[8 : len("\n".join(lines[:page])) + 1 + 8]
            wait("selected page", lambda: clipboard() == selected)
            # Both ends.
            keys(*["Next"] * 14)
            self.assertEqual(current(), 299)
            wait("caret in view", caret_line)
            keys(*["Prior"] * 14)
            self.assertEqual(current(), 0)
            wait("caret in view", caret_line)
            click(380, 380)

    def test_up_and_down_keep_the_column_in_blocks_that_are_not_painted(self):
        lines = ["fn greeting() {}"]
        lines += [f"// line {n:03} of 300" if n % 2 == 0 else "" for n in range(1, 300)]
        text = "\n".join(lines)
        self.source.write_text(text)

        def typed(row):
            keys("x")
            at = len("\n".join(lines[:row])) + (row > 0) + 8
            check_draft(f"{text[:at]}x{text[at:]}")
            keys("ctrl+z")

        with self.project_window():
            self.edit_code()
            keys("ctrl+Home", *["Right"] * 8)
            for _ in range(6):
                x("key", "--delay", 25, *["Down"] * 40)
            typed(240)
            for _ in range(5):
                x("key", "--delay", 25, *["Up"] * 40)
            typed(40)
            # The caret is out of view, and the next line is empty.
            x("mousemove", 760, 400, "click", "--repeat", 60, "--delay", 10, 5)
            keys("Down", "Down")
            typed(42)
            click(380, 380)

    def test_typing_in_a_lower_layout_block_keeps_the_first_line(self):
        lines = [f"let a{i:04} = 1;" for i in range(600)]
        self.source.write_text("\n".join(lines))

        def rows(first, last):
            return screen().crop((585, 125 + first * 20, 920, 145 + last * 20))

        def caret_line(top=145, bottom=835):
            return count(classic.CURRENT_LINE, (930, top, 931, bottom)) >= 19

        with self.project_window():
            self.edit(1, lambda: text_at((640, 146, 760, 165)))
            before = rows(1, 30)
            click(700, 155)
            # The second block begins at line 138. Show the end of the first one
            # above it, then put the caret into the second one.
            keys("ctrl+g", *"150", "Return")
            wait("second block", lambda: rows(1, 30) != before)
            at_rest((585, 145, 920, 745))
            before = rows(1, 30)
            x("mousemove", 750, 400, "click", 4, "click", 4)
            wait("scrolled up", lambda: rows(1, 30) != before)
            at_rest((585, 145, 920, 745))
            click(850, 135 + 25 * 20)
            wait("caret in the line", lambda: caret_line(610, 660))
            at_rest((585, 145, 920, 745))
            above, line = rows(1, 20), rows(25, 25)
            keys("x")
            wait("typed letter", lambda: rows(25, 25) != line)
            sleep(0.5)
            self.assertEqual(rows(1, 20), above)
            # A caret out of view still comes back, from either side.
            for button in (4, 5):
                x("mousemove", 750, 400, "click", "--repeat", 60, "--delay", 10, button)
                wait("caret out of view", lambda: not caret_line())
                keys("x")
                wait("caret in view", caret_line)
            self.discard()

    def test_up_visits_every_row_of_wrapped_lines_between_blocks(self):
        lines = [f"// line {n:03} " + "wrapped " * 20 for n in range(1, 120)]
        self.source.write_text("\n".join(["fn greeting() {}"] + lines))

        def current():
            sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"-", check=True)
            keys("ctrl+c")
            wait("copied line", lambda: clipboard() != "-")
            return clipboard()

        def press(key, times):
            for _ in range(times // 40):
                x("key", "--delay", 25, *[key] * 40)

        with self.project_window():
            self.edit_code()
            # A caret at the left edge must not stay in one row.
            for column in (5, 0):
                keys("ctrl+Home", *["Right"] * column)
                press("Down", 40)
                before = current()
                press("Down", 200)
                self.assertNotEqual(current(), before)
                press("Up", 200)
                self.assertEqual(current(), before)
            # A line of three layout blocks. The last row of a block has one
            # character, then only the space that each block adds.
            self.source.write_text("fn greeting() {}\n" + "x" * 400 + "\nend")

            def ends_with(line):
                keys("ctrl+End")
                return current() == line

            wait("new text", lambda: ends_with("end"))
            keys("ctrl+Home", "Down", "shift+Down", "ctrl+c")
            wait("one row", lambda: set(clipboard()) == {"x"})
            columns = len(clipboard()) - 1
            for rest in (1, 0):
                # Two bytes in one column change the length of a block in columns.
                wide = (2048 - rest) % columns
                block = "é" * wide + "x" * (2048 - 2 * wide)
                self.source.write_text(f"fn greeting() {{}}\n{block * 3}\nend {rest}")
                wait("long line", lambda r=rest: ends_with(f"end {r}"))
                for column in (0, 5):
                    keys("ctrl+Home", *["Right"] * column)
                    press("Down", 320)
                    self.assertEqual(current(), f"end {rest}")
                    press("Up", 320)
                    self.assertEqual(current(), "fn greeting() {}\n")
            click(380, 380)

    def test_external_change_keeps_the_line_and_a_deleted_file_its_text(self):
        lines = ["fn greeting() {}"] + [f"// line {n:03}" for n in range(1, 300)]
        text = "\n".join(lines) + "\n"
        self.source.write_text(text)
        with self.project_window():
            self.edit_code()
            keys("ctrl+g", *"200", "Return")
            changed = text.replace("line 199", "changed")
            self.source.write_text(changed)

            def reloaded():
                keys("ctrl+c")
                return clipboard() == "// changed\n"

            wait("same line in the new text", reloaded)

            def first_line():
                return screen().getpixel((930, 155)) == classic.CURRENT_LINE

            keys("ctrl+Home")
            wait("caret on the first line", first_line)
            self.source.unlink()
            x("sleep", 2)
            self.assertTrue(first_line(), "a missing file took its text away")
            check_draft(changed)
            # As when another program deletes the file and makes it again.
            self.source.write_text(text)

            def returned():
                keys("ctrl+a", "ctrl+c")
                return clipboard() == text

            wait("file text returned", returned)
            click(380, 380)

    def test_large_image_preview_follows_the_file(self):
        def write(color):
            # Random rows cannot be compressed below the editable hex limit.
            noise = Image.frombytes("RGB", (400, 300), os.urandom(400 * 300 * 3))
            image = Image.new("RGB", (400, 600), color)
            image.paste(noise, (0, 300))
            image.save("src/a.png")

        def shows(color):
            return lambda: count(color, (600, 150, 920, 560)) > 5000

        write("red")
        self.assertGreater(Path("src/a.png").stat().st_size, 256 * 1024)
        with self.project_window():
            open_row(58, 1)
            wait("first image", shows((255, 0, 0)))
            write("blue")
            wait("regenerated image", shows((0, 0, 255)))
            click(380, 380)

    def test_replace_only_one_literal_with_dollar(self):
        self.source.write_text("fn greeting() {} // apple apple\n")
        with self.project_window():
            self.edit_code()
            keys("ctrl+Home", "ctrl+h", *"apple", "Return", "Tab")
            paste("$1")
            keys("Return", "Escape", "ctrl+s")
            wait(
                "only first apple changed",
                lambda: self.source.read_text() == "fn greeting() {} // $1 apple\n",
            )
            self.done()

    def test_go_to_line_find_and_replace_use_the_selected_match(self):
        self.source.write_bytes(
            "fn greeting() {} // foo\r\n你好 foo\r\nfoo\r\n".encode()
        )
        with self.project_window():
            self.edit_code()
            keys("ctrl+g", "2", "Return", "x")
            # xdotool's "F3" also presses Alt in Xvfb. Send the F3 keycode directly.
            keys("ctrl+f", "f", "o", "o", "Return", "69", "Escape")
            keys("ctrl+c")
            wait("third match selected", lambda: clipboard() == "foo")
            keys("y", "shift+69", "Escape", "z", "ctrl+s")
            expected = "fn greeting() {} // foo\r\nx你好 z\r\ny\r\n".encode()
            wait(
                "line jump and replacement saved",
                lambda: self.source.read_bytes() == expected,
            )
            self.done()

    def test_find_marks_every_match_while_typing(self):
        self.source.write_text("fn foo() {}\n// Foo foo\n" + "\n" * 300 + "foo\n")
        mark, current = (0x65, 0x50, 0x2B), (0xFF, 0xDF, 0x8C)
        text = (600, 130, 900, 420)
        with self.project_window():
            self.edit_code()
            keys("ctrl+f", "f", "o", "o")
            wait("matches marked", lambda: count(mark, text) > 150)
            at_rest(text)
            marked = count(mark, text)
            keys("alt+c")
            wait("Foo marked too", lambda: count(mark, text) > marked * 1.3)
            keys("alt+c")
            wait("exact case again", lambda: count(mark, text) == marked)
            before = count(current, text)
            keys("Return")
            wait("current match stands out", lambda: count(current, text) > before + 80)
            keys("Escape")
            wait("marks gone with the Find bar", lambda: count(mark, text) == 0)
            self.done()

    def test_convert_encoding_requires_save_and_preserves_text(self):
        original = self.source.read_bytes()
        with self.project_window():
            self.edit_code()

            def picker():
                return count(classic.TOOLBAR, (730, 505, 910, 826)) > 10000

            click(873, 852)  # UTF-8
            wait("encoding picker", picker)
            click(873, 852)
            x("sleep", 0.5)
            self.assertFalse(picker(), "the button of an open list closes it")
            click(873, 852)
            wait("encoding picker again", picker)
            keys("Down", "Escape")
            wait("Escape closes the list", lambda: not picker())
            check_draft(original.decode())
            click(873, 852)
            wait("encoding picker after Escape", picker)
            click(876, 465)  # Convert
            wait(
                "conversion options",
                lambda: count(classic.SELECTED, (826, 357, 927, 381)) > 500,
            )
            keys("Down", "Return")  # From UTF-8 to UTF-8 BOM
            wait("encoding change is pending", lambda: toolbar() != self.clean)
            self.assertEqual(self.source.read_bytes(), original)
            keys("ctrl+s")
            wait(
                "saved with a signature",
                lambda: self.source.read_bytes() == b"\xef\xbb\xbf" + original,
            )
            check_draft(original.decode())
            self.done()

    def test_pane_font_changes_both_addresses_but_not_editor_text(self):
        config = Path.home() / ".config/gladterm/settings.json"
        self.addCleanup(config.unlink, missing_ok=True)

        def addresses():
            frame = screen()
            result = []
            for area in [(96, 127, 238, 158), (593, 95, 862, 125)]:
                ink = (
                    frame.crop(area)
                    .getchannel("G")
                    .point(lambda v: 255 if v > 130 else 0)
                )
                bounds = ink.getbbox()
                if not bounds:
                    return []
                result.append((ink.tobytes(), bounds[3] - bounds[1]))
            return result

        with self.project_window() as wid:
            self.edit_code()
            click(380, 380)
            before = wait("both paths visible", addresses)
            code = (635, 145, 805, 163)
            original = screen().crop(code)
            footer = screen().crop((588, 840, 933, 865))

            def change_panes(*steps):
                x("key", "ctrl+comma")
                title(wid, "Settings")
                x("key", "ctrl+2", "alt+4")
                if steps:
                    x("key", *(["Tab"] * 6), *steps)
                else:
                    paste("JetBrains Mono")
                    x("key", "Return")
                x("key", "ctrl+s")
                return_to_main(wid)

            change_panes()
            wait(
                "both paths use the selected face",
                lambda: all(
                    old != new
                    for (old, _), (new, _) in zip(before, addresses(), strict=True)
                ),
            )
            changed = addresses()
            change_panes(*["Right"] * 6)
            wait(
                "both paths grow with Tool panes",
                lambda: all(
                    new > old
                    for (_, old), (_, new) in zip(changed, addresses(), strict=True)
                ),
            )
            at_rest()
            self.assertEqual(screen().crop(code), original)
            self.assertEqual(screen().crop((588, 840, 933, 865)), footer)
            saved = json.loads(config.read_text())
            self.assertEqual(saved["pane_size"], 20)
            self.assertEqual(saved["ui_size"], 14)

    def test_editor_address_opens_another_file(self):
        with self.project_window():
            self.edit_code()
            keys("ctrl+l", "ctrl+c")
            wait(
                "selected editor path",
                lambda: clipboard() == str(self.source.resolve()),
            )
            paste(str(Path("src/z.bin").resolve()))
            keys("Return")
            wait("opened binary from address", hex_address)
            check_hex("00 FF 47 6C 61 64 21 21")
            click(380, 380)

    def test_external_change_preserves_both_versions_until_discard(self):
        with self.project_window():
            self.edit_code()
            paste("fn local() {}")
            keys("Return")
            self.source.write_text("fn external() {}\n")
            keys("ctrl+s")
            wait("save conflict", error_message)
            check_draft("fn local() {}\n")
            self.assertEqual(self.source.read_text(), "fn external() {}\n")
            self.discard()


if __name__ == "__main__":
    unittest.main(verbosity=2)
