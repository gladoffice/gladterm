"""What is said in Chat stands in bubbles, on one side or on two."""

import json
import os
from pathlib import Path

import classic
from automation import APP
from crash import window
from flow import ROOT, screen, wait, x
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
REPLIED = classic.mix(classic.UI["chat"], classic.TEXT, 7)


def spans(color):
    """The left and right end and the height of every bubble with this color."""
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
    return [(left, right, y - top + 1) for left, right, y, top in found]


def exercise(sides):
    wait("Chat open", ready)
    send(QUESTION)
    wait("a reply over the whole width", lambda: any(b - a > 700 for a, b, _ in replied()))
    for _ in range(2):
        x("type", "Thanks a lot")
        x("key", "shift+Return")
    send("Thanks a lot")
    question, thanks = wait("two messages", lambda: two(spans(classic.MESSAGE)))
    *_, done = wait("short reply", lambda: short(replied()))
    screen().save(
        ROOT / f"native-ui/target/chat-bubbles-{'two' if sides else 'one'}.png"
    )
    # Neither a link nor another line stretches a short message.
    assert question[1] - question[0] < 300 and thanks[1] - thanks[0] < 150
    assert done[0] < 30 and done[1] < 200, done
    for left, right, _ in (question, thanks):
        assert right > 900 if sides else left < 30, (left, right)
    # Each path stands in a line of its own, beside its only button.
    for name in ("src/one.rs", "src/two.rs", ""):
        x("type", name)
        x("key", "shift+Return")
    send("src/three.rs")
    left, right, _ = wait("list of files", lambda: tall(spans(classic.MESSAGE)))
    if os.getenv("GLADTERM_CAPTURE"):
        screen().save(ROOT / f"native-ui/target/chat-bubbles-files-{sides}.png")
    assert right - left < 190, (left, right)


def replied():
    return spans(REPLIED)


def tall(found):
    """The last bubble once it has four lines."""
    return found[-1] if found and 88 < found[-1][2] < 130 else None


def two(found):
    return found if len(found) == 2 else None


def short(found):
    return found if found and found[-1][1] - found[-1][0] < 200 else None


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    config = Path.home() / ".config/gladterm/settings.json"
    config.parent.mkdir(parents=True, exist_ok=True)
    for sides in (False, True):
        config.write_text(json.dumps({"chat_sides": sides}))
        cli = [APP, "run", "python3", "--acp", "--", "-c", AGENT]
        with local_service(), window(cli=cli):
            exercise(sides)
    print("Messages stood in bubbles on one side and on two.")
