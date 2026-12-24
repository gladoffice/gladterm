"""Resolve a conflict between a real CLI input line and a local Chat draft."""

import subprocess as sp
from time import sleep

from editor import check_draft, check_kept_draft
from flow import ROOT, chat_active, click, screen, terminal_active, wait, x


def conflict(app, raw, ready):
    def shot(state):
        screen().save(ROOT / "native-ui/target" / f"{app}-conflict-{state}.png")

    def button(color):
        im = screen().load()
        for y in range(365, 756, 2):
            for x0 in range(560, 850, 3):
                if im[x0, y] == color and im[x0, y + 15] == color:
                    return x0 + 5, y + 10

    def add():
        return button((27, 57, 81))

    text = "keep this 原稿"
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=text.encode(), check=True)
    x("key", "ctrl+shift+v")
    wait("draft visible in the original app", lambda: text in raw())
    wait("terminal accepts keys after paste", terminal_active)
    x("key", "F6")
    wait("open Chat", chat_active)
    try:
        wait("import offered", add)
        assert not ready()
        x("type", "local draft")
        x("key", "Return")
        sleep(0.25)
        assert "local draft" not in raw()
        shot("before")
        # A selection in the local draft must not be overwritten by import.
        x("key", "ctrl+a")
        click(*add())
        wait("copy is already in Chat", lambda: not add())
        both = "local draft\n" + text
        check_draft(both)
        wait("original input cleared by Add to Chat", lambda: text not in raw())
        wait("sending available again", ready)
        assert chat_active() and "local draft" not in raw()
        shot("after")
        check_kept_draft(both)
        x("key", "BackSpace")
    except Exception:
        shot("failed")
        raise
