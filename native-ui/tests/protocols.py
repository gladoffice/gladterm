"""Check terminal graphics, text selection, cursor styles and key negotiation."""

import base64
import io
import json
import os
import unittest
from itertools import pairwise
from pathlib import Path

import classic
from editor import keys
from flow import Desktop, click, count, return_to_main, screen, settings_window, wait, x
from grid import clipboard
from PIL import Image


class Protocols(Desktop):
    def test_cursor_settings_keep_the_character_and_respect_the_program(self):
        fd = self.output_trigger()
        self.start("sh", "-ec", r"""printf 'H 门\r'; exec cat "$HOME/trigger" """)
        settings = Path.home() / ".config/gladterm/settings.json"
        previous = settings.read_bytes() if settings.exists() else None

        def restore():
            if previous is None:
                settings.unlink(missing_ok=True)
            else:
                settings.write_bytes(previous)

        self.addCleanup(restore)

        def cursor_width():
            image = screen()
            return sum(image.getpixel((x, 65)) == classic.CURSOR for x in range(20, 28))

        with self.window():
            parent = x("getwindowfocus")

            def open_terminal_page():
                keys("ctrl+comma")
                settings_window(parent, "GladTerm · Settings")
                keys("ctrl+3")

            def save():
                keys("ctrl+s")
                return_to_main(parent)
                return json.loads(settings.read_text())

            wait("solid block", lambda: cursor_width() == 8)
            # The crossbar of H is drawn in the background color inside the block.
            image = screen()
            self.assertLess(max(image.getpixel((24, 72))), 100)
            os.write(fd, b"\x1b[3G")
            wait(
                "block covers both columns of the wide glyph",
                lambda: screen().getpixel((51, 65)) == classic.CURSOR,
            )
            os.write(fd, b"\r")
            open_terminal_page()
            click(384, 550)
            wait(
                "cursor options",
                lambda: count(classic.SELECTED, (229, 572, 433, 670)) > 1400,
            )
            click(320, 624)
            self.assertEqual(save()["cursor_shape"], "hollow_block")
            wait(
                "outline",
                lambda: (
                    cursor_width() == 2
                    and screen().getpixel((27, 65)) == classic.CURSOR
                ),
            )

            open_terminal_page()
            keys(*(["Tab"] * 7), "Return", "End", "Return")
            self.assertEqual(save()["cursor_shape"], "vertical_bar")
            wait(
                "beam",
                lambda: (
                    cursor_width() == 2
                    and screen().getpixel((21, 65)) == classic.CURSOR
                ),
            )
            os.write(fd, b"\x1b[2 q")
            wait("program requests a block", lambda: cursor_width() == 8)
            os.write(fd, b"\x1b[0 q")
            wait("reset returns to the chosen beam", lambda: cursor_width() == 2)

            open_terminal_page()
            keys(*(["Tab"] * 8), "space")
            self.assertTrue(save()["always_blink"])
            wait("blink off", lambda: cursor_width() == 0)
            wait("blink on", lambda: cursor_width() == 2)
            open_terminal_page()
            click(260, 725)
            reset = save()
            self.assertEqual(reset["cursor_shape"], "solid_block")
            self.assertFalse(reset["always_blink"])
            wait("solid block restored", lambda: cursor_width() == 8)

    def test_select_multicell_cluster(self):
        self.start("sh", "-ec", "printf 'A👩‍💻门éZ'; exec cat >/dev/null")
        with self.window():
            wait("emoji", lambda: "👩‍💻" in self.raw())
            x(
                "mousemove",
                48,
                72,
                "mousedown",
                1,
                "mousemove",
                57,
                72,
                "mouseup",
                1,
                "key",
                "ctrl+shift+c",
            )
            wait("entire emoji", lambda: clipboard() == "👩‍💻".encode())

    def test_cursor_shape_follows_the_application_after_wide_text(self):
        self.start(
            "sh",
            "-ec",
            r"""stty raw -echo
            printf '门é \033[6 q'
            dd bs=1 count=1 of=/dev/null 2>/dev/null
            printf '\033[4 q'
            dd bs=1 count=1 of=/dev/null 2>/dev/null
            printf '\033[2 q'
            exec cat >/dev/null""",
        )

        def shape():
            area = screen().crop((52, 64, 60, 82))
            lit = [
                (a, b)
                for a in range(area.width)
                for b in range(area.height)
                if area.getpixel((a, b))[2] > 95
            ]
            if not lit:
                return None
            return len({a for a, _ in lit}), len({b for _, b in lit})

        with self.window():
            wait("beam at column four", lambda: shape() == (2, 18))
            x("key", "x")
            wait("underline at the same column", lambda: shape() == (8, 2))
            x("key", "x")
            wait("block at the same column", lambda: shape() == (8, 18))
            self.assertEqual(self.frame()["cursor"], [4, 0])

    def test_images_and_modified_return(self):
        png = io.BytesIO()
        Image.new("RGB", (4, 4), (0, 255, 0)).save(png, "PNG")
        halves = io.BytesIO()
        image = Image.new("RGB", (2, 2), (255, 0, 255))
        image.paste((0, 255, 255), (1, 0, 2, 2))
        image.save(halves, "PNG")
        self.start(
            "sh",
            "-ec",
            r"""stty raw -echo
            printf '\033[>1u\033_Ga=T,f=24,s=1,v=1,i=1,q=2,c=6,r=4,C=1;/wAA\033\\'
            printf '\033[1;10H\033]1337;File=inline=1;width=6;height=4;preserveAspectRatio=0:%s\007' "$1"
            printf '\033[1;20H\033]1337;File=inline=1;width=6;height=4;preserveAspectRatio=0:%s\007' "$2"
            exec tee "$HOME/keys" >/dev/null""",
            "image",
            base64.b64encode(png.getvalue()).decode(),
            base64.b64encode(halves.getvalue()).decode(),
        )
        with self.window():
            wait("Kitty red image", lambda: count((255, 0, 0), (0, 48, 96, 165)) > 800)
            wait(
                "iTerm green PNG", lambda: count((0, 255, 0), (96, 48, 220, 165)) > 1500
            )

            def sharp():
                row = screen().crop((160, 80, 250, 81))
                row = [row.getpixel((at, 0)) for at in range(row.width)]
                pair = (255, 0, 255), (0, 255, 255)
                return pair in pairwise(row)

            wait("enlarged pixels do not blend", sharp)
            x("key", "shift+Return")
            wait(
                "Kitty Shift+Enter",
                lambda: b"\x1b[13;2u" in (Path.home() / "keys").read_bytes(),
            )


if __name__ == "__main__":
    unittest.main()
