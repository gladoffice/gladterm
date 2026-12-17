"""Paint terminal images through GPUI and send a negotiated key to the PTY."""

import base64
import io
import unittest
from pathlib import Path

from PIL import Image
from flow import Desktop, count, wait, x


class Protocols(Desktop):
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
