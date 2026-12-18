"""Check terminal graphics, text selection, cursor styles and key negotiation."""

import base64
import io
import os
import unittest
from pathlib import Path

from flow import Desktop, count, screen, wait, x
from grid import clipboard
from PIL import Image


class Protocols(Desktop):
    def test_select_multicell_cluster(self):
        if os.environ["GLADTERM_ENGINE"] == "ghostty":
            self.skipTest("Alacritty assigns four columns to this emoji")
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
        if os.environ["GLADTERM_ENGINE"] == "ghostty":
            self.skipTest("Alacritty cursor style reporting")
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
            area = screen().crop((56, 64, 65, 83))
            lit = [
                (a, b)
                for a in range(9)
                for b in range(19)
                if area.getpixel((a, b))[2] > 95
            ]
            if not lit:
                return None
            return len({a for a, _ in lit}), len({b for _, b in lit})

        with self.window():
            wait("beam at column four", lambda: shape() == (2, 19))
            x("key", "x")
            wait("underline at the same column", lambda: shape() == (9, 2))
            x("key", "x")
            wait("block at the same column", lambda: shape() == (9, 19))
            self.assertEqual(self.frame()["cursor"], [4, 0])

    def test_images_and_modified_return(self):
        png = io.BytesIO()
        Image.new("RGB", (4, 4), (0, 255, 0)).save(png, "PNG")
        self.start(
            "sh",
            "-ec",
            r"""stty raw -echo
            printf '\033[>1u\033_Ga=T,f=24,s=1,v=1,i=1,q=2,c=6,r=4,C=1;/wAA\033\\'
            printf '\033[1;10H\033]1337;File=inline=1;width=6;height=4:%s\007' "$1"
            exec tee "$HOME/keys" >/dev/null""",
            "image",
            base64.b64encode(png.getvalue()).decode(),
        )
        with self.window():
            wait("Kitty red image", lambda: count((255, 0, 0), (0, 48, 96, 165)) > 800)
            wait(
                "iTerm green PNG", lambda: count((0, 255, 0), (96, 48, 220, 165)) > 1500
            )
            x("key", "shift+Return")
            wait(
                "Kitty Shift+Enter",
                lambda: b"\x1b[13;2u" in (Path.home() / "keys").read_bytes(),
            )


if __name__ == "__main__":
    unittest.main()
