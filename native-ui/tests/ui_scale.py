"""Global UI changes Settings and Chat controls independently of Chat and Input."""

import json
import os
from pathlib import Path

from crash import serve, window
from flow import CLI, ROOT, screen, settings_window, wait, x
from harness import plugin, ready
from PIL import ImageGrab


def sample(family, size):
    config = Path.home() / ".config/gladterm/settings.json"
    config.parent.mkdir(parents=True, exist_ok=True)
    config.write_text(
        json.dumps({"ui_family": family, "ui_size": size, "language": "en"})
    )
    with window(cli=[*CLI, "run", "length"]) as wid:
        wait("Chat ready", ready)
        x("sleep", 0.3)
        chat = screen()
        chat.save(ROOT / f"native-ui/target/chat-ui-{size}-{family}.png")
        x("key", "ctrl+comma")
        child = settings_window(wid)
        x("windowmove", child, 0, 106)

        def panel():
            return ImageGrab.grab(
                xdisplay=os.environ["DISPLAY"], bbox=(0, 0, 1160, 866)
            )

        x("sleep", 0.3)
        settings = panel()
        settings.save(ROOT / f"native-ui/target/settings-ui-{size}-{family}.png")
        x("key", "ctrl+3", "sleep", 0.2)
        fonts = panel()
        fonts.save(ROOT / f"native-ui/target/fonts-ui-{size}-{family}.png")
        if size == 20:
            x("key", "ctrl+2", "sleep", 0.3)
            panel().save(ROOT / "native-ui/target/language-ui-large.png")
        return {
            "Settings title": settings.crop((10, 108, 390, 154)),
            "Settings navigation": settings.crop((9, 230, 161, 361)),
            "Chat commands": chat.crop((20, 730, 920, 836)),
            "Chat header": chat.crop((28, 54, 920, 100)),
            "Fonts controls": fonts.crop((226, 176, 914, 208)),
        }


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve():
        plugin("install", ROOT / "plugins/length.chat.lua")
        original = sample("Inter", 15)
        different_face = sample("JetBrains Mono", 15)
        enlarged = sample("Inter", 20)
        for label, region in original.items():
            assert different_face[label] != region, (label, "family")
            assert enlarged[label] != region, (label, "size")

        def ink_height(tile):
            _, top, _, bottom = (
                tile.convert("L").point(lambda p: 255 if p > 120 else 0).getbbox()
            )
            return bottom - top

        for label in ["Settings title", "Chat header"]:
            assert ink_height(enlarged[label]) > ink_height(original[label]), label
        print("Global UI family and size changed five interface regions.")
