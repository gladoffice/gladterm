"""Long text stays on one row and scrolls sideways in search and Settings."""

import unittest

import classic
from flow import Desktop, capture, click, paste, screen, wait, x
from workspace import title

LONG = " ".join(f"word{i:02d}" for i in range(40))


def rows(left, right, top, bottom):
    """Count the separate rows of bright text inside a field."""
    image = screen().crop((left, top, right, bottom)).convert("L")
    lit = [
        image.crop((0, y, image.width, y + 1)).getextrema()[1] > 130
        for y in range(image.height)
    ]
    return sum(now and not before for before, now in zip([False, *lit], lit))


class LongFields(Desktop):
    def test_search_stays_on_one_row(self):
        self.start("cat")
        with self.window() as app:
            wid = x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            for key, name, (left, top, right, bottom) in [
                ("ctrl+alt+p", "Find", (60, 184, 880, 211)),
                ("ctrl+shift+p", "Command palette", (60, 184, 880, 211)),
            ]:
                x("key", key)
                title(wid, name)
                wait(
                    "search window painted",
                    lambda edge=(400, top - 8): screen().getpixel(edge) != classic.BACKGROUND,
                )
                x("sleep", 0.3)
                before = screen()
                paste(LONG + "\n")
                wait("text entered", lambda before=before: screen() != before)
                x("sleep", 0.4)
                capture(f"long-field-{key[-1]}-{len(key)}")
                # The results below must not move down for a second row.
                self.assertEqual(rows(left, right, top, bottom), 1)
                edge = range(top - 8, bottom + 9)
                border = [screen().getpixel((400, y)) for y in edge]
                empty = [before.getpixel((400, y)) for y in edge]
                self.assertEqual(border[:4], empty[:4])
                self.assertEqual(border[-6:], empty[-6:])
                x("key", "Escape")
                title(wid, f"Session {self.sid}")

    def test_font_name_stays_on_one_row(self):
        self.start("cat")
        with self.window() as app:
            wid = x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            click(28, 26)
            title(wid, "Settings")
            x("sleep", 0.5)
            capture("long-field-settings-before")
            click(80, 314)  # Fonts & layout
            x("sleep", 0.5)
            click(620, 233)
            x("key", "ctrl+a")

            def field():
                return screen().crop((370, 219, 870, 247))

            before = field()
            paste(LONG)
            wait("font name entered", lambda: field() != before)
            x("sleep", 0.5)
            capture("long-field-settings")
            self.assertEqual(rows(370, 870, 219, 247), 1)
            x("key", "Escape", "Escape")


if __name__ == "__main__":
    unittest.main()
