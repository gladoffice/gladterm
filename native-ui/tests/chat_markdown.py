"""Wrapped list items and rules of a reply in Chat, and the text they copy."""

import os
from time import sleep

from automation import APP
from chat_links import agent
from crash import window
from editor import clipboard, keys
from flow import ROOT, drag, screen, wait
from hosts import local_service
from workspace import send

from tests.opencode_acp import ready

ITEM = "An item " + "with more words than one line of this window has room for " * 3
REPLY = f"- {ITEM.strip()}\n\n---\n\nLast"


def bright(image, box):
    """Whether the box has pixels of text."""
    return max(image.crop(box).convert("L").tobytes()) > 180


def exercise():
    wait("Chat open", ready, timeout=55)
    send("show markdown")

    def rule():
        image = screen()
        for y in range(200, 680):
            row = [image.getpixel((x, y)) for x in range(60, 700)]
            above = image.getpixel((60, y - 3))
            if len(set(row)) == 1 and row[0] != above == image.getpixel((60, y + 3)):
                return y
        return None

    y = wait("a rule in place of three dashes", rule, timeout=40)
    sleep(0.5)
    image = screen()
    if os.getenv("GLADTERM_CAPTURE"):
        image.save(ROOT / "native-ui/target/chat-markdown.png")
    # The first text of the reply is the item, and its marker is beside it.
    text = [n for n in range(y - 70, y) if bright(image, (66, n, 300, n + 1))]
    top = text[0]
    marker = image.crop((48, top, 62, top + 14)).convert("L").getextrema()
    assert marker[1] - marker[0] > 60, marker
    # The next lines start below the text, not below the marker.
    assert not bright(image, (40, top + 18, 62, y - 4))
    drag(67, top + 6, 500, y + 34)
    keys("ctrl+c")
    wait("copy the dashes", lambda: clipboard() == f"{ITEM.strip()}\n\n---\n\nLast")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with (
        local_service(),
        window(cli=[APP, "run", "python3", "--acp", "--", "-c", agent(REPLY)]),
    ):
        exercise()
