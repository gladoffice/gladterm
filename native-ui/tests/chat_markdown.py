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
REPLY = f"- {ITEM.strip()}\n\n---\n\nLast\n\n> 1. [x] Deploy"


# Every line of these items but the first starts with H.
NUMBERS = "\n".join(f"{n}. " + "Hhhhh " * 24 for n in (9, 10))
NUMBERS += "\n    Hhhhh\n\n    Hhhhh"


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
    # A number and a checkbox in a quote. Clicks there ended the window once.
    drag(121, y + 69, 300, y + 69)
    keys("ctrl+c")
    wait("copy the task", lambda: clipboard() == "Deploy")


def edges():
    """Where each line of text in the reply starts."""
    image = screen().crop((40, 252, 700, 660)).convert("L")
    rows = [image.crop((0, y, 660, y + 1)) for y in range(image.height)]
    found, start = [], None
    for y, row in enumerate(rows):
        if max(row.tobytes()) > 180:
            start = y if start is None else start
        elif start is not None:
            band = image.crop((0, start, 660, y)).point(lambda v: 255 * (v > 130))
            found.append(band.getbbox()[0])
            start = None
    return found


def aligned():
    """Wrapped lines of numbered items start below the text of the first one."""
    wait("Chat open", ready, timeout=55)
    send("show numbers")
    lines = wait("six lines", lambda: len(now := edges()) == 6 and now, timeout=40)
    if os.getenv("GLADTERM_CAPTURE"):
        screen().save(ROOT / "native-ui/target/chat-markdown-numbers.png")
    nine, below_nine, ten, *below_ten = lines
    assert ten < nine < below_nine, lines
    assert all(abs(below_nine - below) <= 1 for below in below_ten), lines


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    for reply, check in [(REPLY, exercise), (NUMBERS, aligned)]:
        cli = [APP, "run", "python3", "--acp", "--", "-c", agent(reply)]
        with local_service(), window(cli=cli):
            check()
