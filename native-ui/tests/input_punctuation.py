"""Check the real Chat composer at the same size in three regional settings."""

import json
import os
from pathlib import Path

from crash import serve, window
from editor import check_draft, keys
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
                (x for x in range(50, 900) if row.getpixel((x, 728)) == (56, 189, 248)),
                None,
            )

        end = wait("insertion point after the pasted text", caret)
        check_draft(sample)
        keys("End")
        assert api.call("poll", id=1, after=0, wait=0)["exit"] is None
        return end


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    plugin("install", ROOT / "plugins/length.chat.lua")
    prefs = Path.home() / ".config/gladterm/ui.json"
    prefs.parent.mkdir(exist_ok=True, parents=True)
    for region in ("jp", "cn", "tw"):
        prefs.write_text(json.dumps({"cjk": region}))
        quoted = width("“你好，‘朋友’……”")
        latin = width("don’t")
        if region == "jp":
            narrow = quoted
            apostrophe = latin
        else:
            assert quoted > narrow + 20, (region, quoted, narrow)
            assert latin == apostrophe, (region, latin, apostrophe)
    print("Regional quote spacing, Latin apostrophes and exact clipboard text passed.")
