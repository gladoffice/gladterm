"""Scroll far up in a long Chat. Earlier replies load in place and go away again."""

import json
import os
import re
import shutil
import subprocess as sp
from pathlib import Path
from time import sleep

from codex_chat import copy_last, ready
from crash import serve
from editor import clipboard, keys
from flow import ROOT, chat_in_rows, click, drag, screen, wait
from long_chat import PTY, chat_window

REPLIES = 30
LINES = 40


def exercise(api):
    home = Path.home()
    # The Linux foreground check uses the executable name, not argv[0].
    program = shutil.copy("/usr/bin/python3", home / "claude")
    api.call(
        "spawn",
        argv=[str(program), "-I", "-c", PTY],
        cwd=str(home),
        cols=100,
        rows=40,
        events="claude",
    )
    log = next(home.glob("events-*/events.jsonl"))

    def hook(event, **fields):
        sp.run(
            [ROOT / "target/release/gladterm-claude", "--hook", log],
            input=json.dumps(
                dict(session_id="test", hook_event_name=event, **fields)
            ).encode(),
            check=True,
            timeout=5,
        )

    def turn(number, text):
        hook("UserPromptSubmit")
        hook("MessageDisplay", message_id=number, index=0, delta=text, final=True)
        hook("Stop")

    def reply(number):
        return "".join(f"Reply {number} line {n} end\n" for n in range(LINES))

    def text_row(y):
        """The next height without a message header, which a click would fold."""
        image = screen()
        return next(
            at
            for at in range(y, 680)
            if not any(
                image.getpixel((i, j))[0] > 110
                for i in range(848, 900)
                for j in range(at - 26, at + 27)
            )
        )

    def copied(y):
        """Select a few rows below this height, past any prompt, and copy them."""
        sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"none", check=True)
        y = text_row(y)
        # One jump of the pointer to a header would select nothing.
        drag(29, y, 700, text_row(y + 100))
        keys("ctrl+c")
        wait("copied rows", lambda: clipboard() != "none")
        return clipboard()

    def reading(y=300):
        """The number of the reply and of its line at this height."""
        found = re.search(r"Reply (\d+) line (\d+)", copied(y))
        return found and tuple(map(int, found.groups()))

    def rows():
        return screen().crop((60, 180, 860, 560)).tobytes()

    def home_key():
        # A click also clears the selection, which would keep its rows.
        click(700, text_row(300))
        sleep(0.5)
        keys("Home")
        sleep(1)

    hook("SessionStart")
    for number in range(REPLIES):
        turn(str(number), reply(number))

    with chat_window():
        wait("Chat ready", ready)
        # The name of the last reply, with its Copy button, is above the window.
        wait("last reply", lambda: f"Reply {REPLIES - 1} line" in copied(400))

        # The first page starts inside a reply. The rows at its top stay where
        # they are while more appear above them.
        home_key()
        # Four turns and the last 36 lines of the reply above them fill it.
        top = REPLIES - 5
        number, line = reading()
        assert number == top and 4 <= line < 14, (number, line)
        keys("Page_Up")
        sleep(1)
        above = reading()
        assert above < (number, line), (above, number, line)

        # A new turn below moves nothing, and the selection stays.
        text = copied(300)
        still = rows()
        turn("next", "Something new")
        sleep(1)
        assert rows() == still
        sp.run(["xclip", "-selection", "clipboard", "-i"], input=b"none", check=True)
        keys("ctrl+c")
        wait("the kept selection", lambda: clipboard() == text)

        # Repeat until the first reply of the conversation.
        for _ in range(12):
            home_key()
            if reading(200)[0] == 0:
                break
        else:
            raise AssertionError("The first reply did not load")

        # The selection survives the way to the end.
        text = copied(300)
        keys("End")
        wait("the new reply", lambda: copy_last(bottom=674) == "Something new")
        keys("ctrl+c")
        wait("the same selection", lambda: clipboard() == text)
        assert "Reply 0 " in text, text

        # Chat let go of the earlier rows, so the top is a late reply again.
        home_key()
        number, _ = reading()
        assert number >= top, (number, top)

        # All pages together show only the end of a long reply. Its buttons take
        # all of it.
        text = "".join(f"Long line {n}\n" for n in range(2100))
        turn("long", text)
        keys("End")
        sleep(2)
        wait("the long reply", lambda: "Long line" in copied(400))

        def pressed():
            sp.run(
                ["xclip", "-selection", "clipboard", "-i"], input=b"none", check=True
            )
            keys("Return")
            sleep(1)
            return clipboard() != "none"

        # The third button of the message. Each time its top comes into view,
        # another page moves it away, and Return only goes back to it.
        keys("Tab", "Tab", "Tab")
        wait("every page", lambda: pressed() and pressed() and pressed(), timeout=90)
        lines = text.splitlines()
        assert clipboard() == "\n".join(lines)
        keys("Tab", "Return")
        sleep(1)
        # The quote is in the draft, which has the focus now.
        keys("ctrl+a")
        keys("ctrl+c")
        quote = "".join(f"> {line}\n" for line in lines)
        wait("the whole quote", lambda: clipboard() == quote)
    print(f"{REPLIES} replies of {LINES} lines, read to the first and back.")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    chat_in_rows()
    with serve() as (_, api):
        exercise(api)
