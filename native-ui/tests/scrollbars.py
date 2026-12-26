"""Use the overlay in a real terminal and file tree, including the hidden setting."""

import json
import unittest
from pathlib import Path

import classic
from builtin_views import ProjectDesktop, open_row, src_folder
from editor import clipboard, keys
from flow import Desktop, click, count, screen, title, wait, x


def drag(xpos, start, end):
    x(
        "mousemove",
        xpos,
        start,
        "sleep",
        0.3,
        "mousedown",
        1,
        "sleep",
        0.15,
        "mousemove",
        xpos,
        (start + end) // 2,
        "sleep",
        0.15,
        "mousemove",
        xpos,
        end,
        "sleep",
        0.15,
        "mouseup",
        1,
        "mousemove",
        1200,
        980,
    )


class Scrollbars(Desktop):
    def test_short_context_menu_stays_still_while_scrolling(self):
        self.shell()
        with self.window():
            x("mousemove", 300, 300, "click", 3, "mousemove", 1200, 980)
            popup = classic.TOOLBAR
            wait("copy and paste menu", lambda: screen().getpixel((440, 350)) == popup)
            before = screen()
            # Copy is disabled with an empty selection. Its text must stay put
            # while the wheel moves over Paste in the same two-row popup.
            x("mousemove", 440, 353, "click", 5)
            wait("hovered Paste", lambda: screen().getpixel((440, 350)) != popup)
            after = screen()
            copy = (315, 304, 400, 333)
            self.assertEqual(before.crop(copy), after.crop(copy))
            self.assertEqual(after.getpixel((546, 328)), popup)
            keys("Escape")
            keys("e", "c", "h", "o", "space", "4", "2", "Return")
            wait("menu dismissed", lambda: "42" in self.raw().splitlines())

    def test_settings_help_leaves_room_to_drag_past_right_aligned_fields(self):
        self.shell()
        with self.window():
            wid = x("getwindowfocus")
            keys("ctrl+comma")
            child = title(wid, "Settings")
            keys("ctrl+5")
            x("windowsize", child, 936, 480)
            wait(
                "language selector",
                lambda: count(classic.CONTROL, (680, 186, 860, 200)) > 1500,
            )
            click(761, 132)

            def tinted_help():
                return (
                    count(
                        classic.mix(classic.MUTED, classic.ACCENT, 35),
                        (226, 210, 560, 239),
                    )
                    > 0
                )

            def thumb(y):
                return screen().getpixel((930, y))[1] > 80

            wait("tinted language help", tinted_help)
            wait("scrollbar beside the form", lambda: thumb(205) and not thumb(500))
            # Hover expands the thumb, but the field stays unobstructed.
            selector = (866, 180, 920, 208)
            before = screen().crop(selector)
            x("mousemove", 930, 205)
            wait("wider thumb", lambda: screen().getpixel((925, 205))[1] > 100)
            self.assertEqual(before, screen().crop(selector))
            drag(930, 205, 502)
            wait("lower settings visible", lambda: not thumb(205) and thumb(500))
            drag(930, 502, 185)
            wait("first description restored", tinted_help)
            click(761, 132)
            wait(
                "help hidden and no scrollbar",
                lambda: not tinted_help() and not thumb(205),
            )
            keys("Escape")

    def test_settings_json_scrolls_by_wheel_and_thumb_without_changing_text(self):
        self.shell()
        config = Path.home() / ".config/gladterm/settings.json"
        config.parent.mkdir(parents=True, exist_ok=True)
        self.addCleanup(config.unlink, missing_ok=True)

        def exercise(enabled):
            config.write_text(json.dumps({"vertical_scrollbars": enabled}))
            original = config.read_bytes()
            with self.window():
                wid = x("getwindowfocus")
                keys("ctrl+comma")
                title(wid, "Settings")
                click(801, 131)

                def thumb(y):
                    return screen().getpixel((916, y))[1] > 80

                def contents():
                    return (
                        screen()
                        .crop((295, 250, 698, 607))
                        .convert("L")
                        .point(lambda p: 255 if p > 64 else 0)
                    )

                wait(
                    "JSON editor",
                    lambda: count(classic.STRING, (295, 250, 650, 607)) > 200,
                )
                if enabled:
                    wait("JSON thumb at the top", lambda: thumb(234) and not thumb(680))
                start = contents()
                x("mousemove", 538, 398, "click", "--repeat", 5, 5)
                wait("wheel moves the JSON text", lambda: contents() != start)
                keys("ctrl+End")
                if enabled:
                    wait("last JSON lines", lambda: thumb(680) and not thumb(234))
                    drag(916, 680, 198)
                    wait(
                        "drag to first lines",
                        lambda: thumb(234) and contents() == start,
                    )
                else:
                    self.assertFalse(thumb(680))
                    x("click", "--repeat", 50, "--delay", 15, 4)
                    wait("wheel returns to first lines", lambda: contents() == start)
                    keys("ctrl+End", "ctrl+Home", "shift+Right", "ctrl+c")
                    wait("copied brace", lambda: clipboard() == "{")
                keys("Escape", "Escape")
                title(wid, f"Session {self.sid}")
                self.assertEqual(config.read_bytes(), original)

        exercise(True)
        exercise(False)

    def test_drag_history_then_disable_the_bar_and_keep_wheel_input(self):
        self.start("sh", "-ec", "echo first-line; seq 350; echo last-line; exec cat")
        wait("scrollback", lambda: self.frame()["history"] > 280)
        with self.window():

            def at(y):
                return screen().getpixel((936, y))[1] > 55

            wait("scrollbar at bottom", lambda: at(798) and not at(80))
            drag(936, 798, 52)
            wait("drag to oldest line", lambda: self.raw().startswith("first-line"))
            wait("thumb follows history", lambda: at(80) and not at(798))
            drag(936, 80, 837)
            wait(
                "return to live output", lambda: self.frame()["offset"] == 0 and at(798)
            )
            wid = x("getwindowfocus")
            keys("ctrl+comma")
            config = Path.home() / ".config/gladterm/settings.json"
            self.addCleanup(config.unlink, missing_ok=True)
            title(wid, "Settings")
            keys(*(["Tab"] * 5), "Left")
            keys("ctrl+s")
            title(wid, f"Session {self.sid}")
            self.assertFalse(json.loads(config.read_text())["vertical_scrollbars"])
            wait("hidden", lambda: not at(798))
            x("mousemove", 380, 300, "click", 4)
            wait("wheel still scrolls", lambda: self.frame()["offset"] > 0)
            keys("shift+Home")
            wait("keyboard still scrolls", lambda: self.raw().startswith("first-line"))
            self.assertFalse(at(80))
            keys("shift+End")


class FileScrollbars(ProjectDesktop):
    def test_drag_editor_to_the_end_without_editing(self):
        original = "fn first() {}\n" + "// filler\n" * 280 + "fn last() {}\n"
        self.source.write_text(original)
        with self.project_window():
            open_row(58, 1)
            blue = classic.FUNCTION
            wait("first function", lambda: count(blue, (610, 135, 780, 165)))
            image = screen()
            right = max(i for i in range(900, 937) if image.getpixel((i, 156))[1] > 55)
            drag(right, 156, 841)
            wait("last function appears", lambda: count(blue, (610, 735, 780, 826)))
            self.assertFalse(count(blue, (610, 135, 780, 165)))
            self.assertEqual(self.source.read_text(), original)
            click(380, 380)

    def test_drag_tree_away_from_root_and_back(self):
        for i in range(120):
            self.source.with_name(f"sample-{i:03}.txt").touch()
        with self.project_window():
            edge = screen()
            right = max(i for i in range(220, 280) if edge.getpixel((i, 192))[1] > 55)
            drag(right, 192, 830)
            wait("last rows replace src", lambda: not src_folder())
            drag(right, 808, 164)
            wait("src visible after dragging up", src_folder)
            x("mousemove", 400, 310, "click", 1)


if __name__ == "__main__":
    unittest.main(verbosity=2)
