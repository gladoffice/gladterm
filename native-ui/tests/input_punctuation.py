"""Check the real Chat composer with and without Chinese punctuation."""

import json
import os
from pathlib import Path

import classic
from crash import serve, window
from editor import check_kept_draft, keys
from flow import CLI, ROOT, screen, wait
from harness import plugin, ready
from tab_titles import paste


def width(sample):
    with serve() as (_, api), window(cli=[*CLI, "run", "length"]):
        wait("Chat input", ready)
        paste(sample)

        def caret():
            row = screen()
            return next(
                (x for x in range(50, 900) if row.getpixel((x, 742)) == classic.ACCENT),
                None,
            )

        end = wait("insertion point after the pasted text", caret)
        check_kept_draft(sample)
        keys("End")
        assert api.call("poll", id=1, after=0, wait=0)["exit"] is None
        return end


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    plugin("install", ROOT / "plugins/length.chat.lua")
    prefs = Path.home() / ".config/gladterm/settings.json"
    prefs.parent.mkdir(exist_ok=True, parents=True)

    def measure(region, enabled=None):
        config = {"cjk": region, "language": "en"}
        if enabled is not None:
            config["chinese_punctuation"] = enabled
        prefs.write_text(json.dumps(config))
        return width("“你好，‘朋友’……”"), width("don’t…")

    narrow, apostrophe = measure("auto")
    assert measure("cn") == (narrow, apostrophe)
    assert measure("tw", False) == (narrow, apostrophe)
    for region in ("auto", "cn", "tw", "hk", "jp", "kr"):
        quoted, latin = measure(region, True)
        assert quoted > narrow + 20, (region, quoted, narrow)
        assert latin == apostrophe, (region, latin, apostrophe)
    print("Opt-in quote spacing, apostrophes, single ellipses and exact text passed.")
