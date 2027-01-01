"""What is said in Chat stands in bubbles, on two sides or on one."""

import json
import os
from pathlib import Path

import classic
from automation import APP
from crash import window
from editor import clipboard, set_clipboard
from flow import ROOT, capture, click, count, screen, wait, x
from hosts import local_service
from workspace import send

from tests.opencode_acp import ready
from tests.test_acp import RPC

QUESTION = "Please fix lines.rs"
REPLY = """The **last line** was cut:

- `src/lines.rs` keeps it.

```rust
let lines = 3;
```

| File | Result |
|---|---|
| lines.rs | passed |"""
AGENT = (
    RPC
    + f"""
send(id=read()["id"], result={{"sessionId": "active"}})
for text in {[REPLY, "Done.", "Done."]!r}:
    turn = read()
    send(method="session/update", params={{"sessionId": "active", "update": {{
        "sessionUpdate": "agent_message_chunk",
        "content": {{"type": "text", "text": text}}
    }}}})
    send(id=turn["id"], result={{"stopReason": "end_turn"}})
read()
"""
)
WAITING = RPC + """
send(id=read()["id"], result={"sessionId": "active"})
read()
read()
"""
# Chat has the color that a working agent has on a dark bar.
LIGHT_CHAT = {"background": "#171420", "status": "#0b0f17", "chat": "#6dd3ff"}
REPLIED = classic.mix(classic.UI["chat"], classic.TEXT, 7)


# The settings of each case. The first one has the defaults.
CASES = {
    "two": {},
    "one": {"chat_one_side": True},
    "wide": {"chat_wide_bubbles": True},
    "always": {"chat_buttons": True},
}


def spans(color):
    """The left and right end, the height and the top of every bubble with this color."""
    image = screen()
    found = []
    for y in range(104, 670):
        row = [i for i in range(20, 922) if image.getpixel((i, y)) == color]
        # Letters interrupt a bubble. Its first rows are round.
        if len(row) > 40:
            ends = row[0], row[-1]
            if found and y - found[-1][2] < 6:
                left, right, _, top = found[-1]
                found[-1] = min(left, ends[0]), max(right, ends[1]), y, top
            else:
                found.append((*ends, y, y))
    return [(left, right, y - top + 1, top) for left, right, y, top in found]


def name_row(bubble):
    """What stands in the row of the name: groups of ink from left to right."""
    top = bubble[3]
    row = screen().crop((20, top - 34, 922, top - 10))
    empty = classic.UI["chat"]
    ink = [
        20 + n
        for n in range(row.width)
        if any(row.getpixel((n, y)) != empty for y in range(row.height))
    ]
    groups = []
    for n in ink:
        if groups and n - groups[-1][1] < 8:
            groups[-1][1] = n
        else:
            groups.append([n, n])
    return groups


def hover(bubble, inside=True):
    """Point beside the bubble. The whole width of its rows counts."""
    if inside:
        x("mousemove", 500, bubble[3] + bubble[2] // 2)
    else:
        x("mousemove", 1200, 980)
    x("sleep", 0.3)


def buttons(bubble, right, always, side=None, markdown=True):
    """The buttons beside the name. Nothing else moves with them. Only Markdown has a
    button for its source."""
    number = 3 if markdown else 2
    hover(bubble, False)
    rest = name_row(bubble)
    hover(bubble)
    shown = name_row(bubble)
    hover(bubble, False)
    assert name_row(bubble) == rest, "the buttons stay without the pointer"
    if always:
        assert rest == shown
        shown = rest
    else:
        assert len(shown) == len(rest) + number, (rest, shown)
        assert all(group in shown for group in rest), "the name moved"
    found = shown[:number] if right else shown[-number:]
    # The name has a picture, a title and an arrow.
    assert len(shown) == number + 3, shown
    if side is not None:
        # Each button has a margin around its icon.
        edge = found[0][0] if right else found[-1][1]
        assert abs(edge - side) < 12, (edge, side)
    return [sum(group) // 2 for group in found], bubble[3] - 22


def exercise(name):
    right, wide = name != "one", name == "wide"
    always = name == "always"

    def picture(part):
        if os.getenv("GLADTERM_CAPTURE"):
            screen().save(ROOT / f"native-ui/target/chat-bubbles-{name}-{part}.png")

    wait("Chat open", ready)
    send(QUESTION)
    wait(
        "a reply over the whole width",
        lambda: any(b - a > 700 for a, b, *_ in replied()),
    )
    x("sleep", 0.5)
    [question], reply = spans(classic.MESSAGE), replied()[0]
    # The buttons meet the inner edge of a bubble that is wide enough.
    buttons(reply, False, always, reply[1])
    buttons(question, right, always, question[0] if right else None, markdown=False)
    for _ in range(2):
        x("type", "Thanks a lot")
        x("key", "shift+Return")
    send("Thanks a lot")
    wait("short reply", lambda: replied()[-1][2] < 60 and replied()[-1][3] > 600)
    x("sleep", 0.5)
    thanks, done = spans(classic.MESSAGE)[-1], replied()[-1]
    picture("rest")
    for left, end, *_ in (question, thanks, done):
        if wide:
            assert left < 30 and end > 900, (left, end)
        else:
            # Neither a link nor another line stretches a short message.
            assert end - left < 300, (left, end)
    if not wide:
        assert done[0] < 30 and done[1] < 200, done
        for left, end, *_ in (question, thanks):
            assert end > 900 if right else left < 30, (left, end)
    buttons(done, False, always, done[1] if wide else None, markdown=False)
    (copy, _), y = buttons(thanks, right, always, markdown=False)
    if not always:
        # The first tap of a finger only shows the buttons, the second one copies.
        set_clipboard("before")
        hover(thanks, False)
        for again in (False, True):
            # The pointer leaves at once, as nothing stays there after a tap.
            click(copy, y)
            x("sleep", 0.7)
            assert clipboard() == "before", "a hidden button acted"
            if not again:
                # A tap elsewhere hides them again.
                click(480, done[3] + 10)
                x("sleep", 0.7)
    else:
        hover(thanks)
    picture("hover")
    click(copy, y)
    wait(
        "the message as it was typed",
        lambda: clipboard() == "\n".join(["Thanks a lot"] * 3),
    )
    # Each path stands in a line of its own, beside its only button.
    for path in ("src/one.rs", "src/two.rs", ""):
        x("type", path)
        x("key", "shift+Return")
    send("src/three.rs")
    left, end, *_ = wait("list of files", lambda: tall(spans(classic.MESSAGE)))
    picture("files")
    assert wide or end - left < 190, (left, end)


def markdown():
    """Each message shows its Markdown formatted. A button shows the source."""
    wait("Chat open", ready)
    typed = "# Plan\n- **one** `two`\n\n```sh\nls\n```"
    for line in typed.split("\n"):
        x("type", "--", line)
        x("key", "shift+Return")
    x("key", "BackSpace", "Return")
    wait("reply", replied)
    x("sleep", 0.5)
    shown = spans(classic.MESSAGE)[0]
    # A heading and a list take the whole width, and the code is dark.
    assert shown[1] - shown[0] > 700, shown
    assert spans(classic.MESSAGE)[1:], "the code has no color of its own"
    capture("onerule-formatted")
    [view, copy, _], y = buttons(shown, True, False)
    hover(shown)
    click(view, y)

    def source():
        """Only the edge of the bubble has its color around the dark source."""
        return spans(classic.MESSAGE)[0][2] < 20

    wait("the source", source)
    capture("onerule-source")
    click(copy, y)
    wait("the original text", lambda: clipboard() == typed)
    # The next message and its reply change nothing above them.
    send("Thanks a lot")
    # Only this one is short. The first reply has the whole width.
    wait("the next reply", lambda: (found := replied()) and found[-1][1] < 200)
    x("mousemove", 500, 400, "click", "--repeat", 20, 4)
    wait("the top", lambda: spans(classic.MESSAGE)[0][3] == shown[3])
    assert source()
    click(view, y)
    wait("formatted again", lambda: spans(classic.MESSAGE)[0] == shown)


def working():
    """The bar of Chat in a scheme with a dark status bar and a light Chat."""
    wait("Chat open", ready)
    send("Wait")
    chat = tuple(bytes.fromhex(LIGHT_CHAT["chat"][1:]))

    def bar(color):
        return count(color, (0, 48, 940, 150))

    wait("the bar", lambda: bar(chat) > 5000)
    # A dark dot, and a dark red label for Stop on a little of it.
    wait("the dot of a working agent", lambda: bar((0x00, 0x5A, 0x78)) > 20)
    red = (0xA6, 0x25, 0x3A)
    wait("Stop", lambda: bar(red) > 5 and bar(classic.mix(chat, red, 15)) > 300)


def replied():
    return spans(REPLIED)


def tall(found):
    """The last bubble once it has four lines."""
    return found[-1] if found and 88 < found[-1][2] < 130 else None


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    config = Path.home() / ".config/gladterm/settings.json"
    config.parent.mkdir(parents=True, exist_ok=True)
    cli = [APP, "run", "python3", "--acp", "--", "-c", AGENT]
    for name, options in CASES.items():
        config.write_text(json.dumps(options))
        with local_service(), window(cli=cli):
            exercise(name)
    config.write_text("{}")
    with local_service(), window(cli=cli):
        markdown()
    scheme = classic.custom(config, LIGHT_CHAT, LIGHT_CHAT["background"])
    config.write_text(json.dumps(scheme))
    with local_service(), window(cli=[*cli[:-1], WAITING]):
        working()
    print("Messages stood in bubbles, with their buttons at the edges.")
