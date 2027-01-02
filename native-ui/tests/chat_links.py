"""Open and copy real Chat links, including file positions, on a private display."""

import os
import subprocess as sp
from pathlib import Path
from time import sleep

import classic
from accessibility import accessibility_bus, descendants
from crash import window
from editor import clipboard, keys
from file_browser import copy_path
from flow import (
    CLI,
    ROOT,
    click,
    count,
    drag,
    editor_at_right,
    move_divider,
    screen,
    wait,
)
from flow import x as xdo
from hosts import local_service
from workspace import send

from tests.opencode_acp import ready
from tests.test_acp import RPC

import gi  # isort: skip

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

URL = "https://example.test/help?q=1#ref"
REFERENCE = "src/main.rs:2:5"
CODE = "let test = 123;"
REPLY = f"{URL}\n\n{REFERENCE}\n\n./src/\n\n```rust\n{CODE}\n```\n\nbackup.zip"


def agent(reply):
    return (
        RPC
        + f"""
send(id=read()["id"], result={{"sessionId": "active"}})
turn = read()
assert turn["method"] == "session/prompt"
send(method="session/update", params={{"sessionId": "active", "update": {{
    "sessionUpdate": "agent_message_chunk",
    "content": {{"type": "text", "text": {reply!r}}}
}}}})
send(id=turn["id"], result={{"stopReason":"end_turn"}})
read()
"""
    )


def file_address():
    """A Markdown link to a file address opens the file with the decoded name."""
    page = Path.home() / "my page.html"
    page.write_text("<p>first</p>\n<p>second</p>\n")
    address = f"file://{page.parent}/my%20page.html:2"
    reply = f"[Read the page]({address})"
    cli = [CLI[0], "run", "python3", "--acp", "--", "-c", agent(reply)]
    with window(cli=cli):
        wait("Chat open", ready)
        send("show links")
        shown = Atspi.StateType.SHOWING
        until("link to the file", lambda: ("link", address) in nodes(shown))
        if os.getenv("GLADTERM_CAPTURE"):
            screen().save(ROOT / "native-ui/target/chat-links-file.png")
        image = screen()
        blue = [
            (x, y)
            for y in range(180, 610)
            for x in range(30, 880)
            if (p := image.getpixel((x, y)))[2] > 180 and p[2] - p[0] > 80
        ]
        x, y = blue[-1]
        click(x - 10, y - 5)
        editor_at_right()
        keys("Home", "shift+End", "ctrl+c")
        wait("editor on line two", lambda: clipboard() == "<p>second</p>")


# The link goes on in the second row, and the last one is in a row with Hebrew.
LONG_URL = "https://example.test/" + "/".join(f"part-{n}" for n in range(9))
FLOW = f"{'Some words ' * 6}[the guide]({LONG_URL}) and **then** more words."
MIXED = f"שלום {URL} עולם"


def copy_link(x, y):
    xdo("mousemove", x, y, "click", 3)
    keys("Down", "Return")


def blue_rows():
    """The underlines of links, as rows with their first and last column."""
    image = screen()
    rows = []
    for y in range(180, 680):
        blue = [x for x in range(30, 880) if image.getpixel((x, y)) == (130, 186, 255)]
        if len(blue) > 40 and (not rows or y > rows[-1][0] + 3):
            rows.append((y, blue[0], blue[-1]))
    return rows


def flowing():
    """A link is a part of the text around it, also where it wraps."""
    opened = Path.home() / "browser"
    cli = [CLI[0], "run", "python3", "--acp", "--", "-c", agent(f"{FLOW}\n\n{MIXED}")]
    with window(cli=cli):
        wait("Chat open", ready)
        send("show links")
        found = wait(
            "a link in two rows and one below",
            lambda: len(rows := blue_rows()) == 3 and rows,
        )
        (first, left, _), (second, start, end), (mixed, a, b) = found
        if os.getenv("GLADTERM_CAPTURE"):
            xdo("mousemove", left + 30, first - 5, "sleep", 1)
            screen().save(ROOT / "native-ui/target/chat-links-flow.png")
        # It starts in the row of the words before it and ends at the left edge's row.
        assert left > 200 and start < 60 and second - first < 30, found
        for x, y in ((left + 20, first), (end - 10, second)):
            copy_link(x, y - 5)
            wait("copy the whole address", lambda: clipboard() == LONG_URL)
            sp.run(["xclip", "-selection", "clipboard"], input=b"-", check=True)
        copy_link((a + b) // 2, mixed - 5)
        wait("copy the address between Hebrew words", lambda: clipboard() == URL)
        # The selection goes through the link.
        drag(37, first - 5, 870, second - 5)
        keys("ctrl+c")
        text = f"{'Some words ' * 6}the guide  {LONG_URL} and then more words."
        wait("copy the text with its link", lambda: clipboard() == text)
        xdo("mousemove", end - 10, second - 5, "click", 2, "sleep", 0.5)
        assert not opened.exists()
        click(end - 10, second - 5)
        wait("the browser got the address", opened.is_file)
        assert opened.read_text().strip() == LONG_URL
        opened.unlink()
        xdo("keydown", "ctrl")
        click((a + b) // 2, mixed - 5)
        xdo("keyup", "ctrl")
        wait("the browser got the other address", opened.is_file)
        assert opened.read_text().strip() == URL
        opened.unlink()


# Links in a list with spaces before it, in one table row, with hidden
# characters before one, side by side, and one that opens nothing.
FIRST, SECOND = "https://example.test/first", "https://example.test/second"
PRIVATE = "https://alice@example.test/"
SIDES = f"""  - {FIRST}

| One | Two |
|---|---|
| {FIRST} | {SECOND} |

א \u202e{SECOND}

[Report]({FIRST})/tmp/report.pdf

{PRIVATE}"""


def side_by_side():
    """Each link has its own press, place and name."""
    opened = Path.home() / "browser"
    cli = [CLI[0], "run", "python3", "--acp", "--", "-c", agent(SIDES)]
    with window(cli=cli):
        wait("Chat open", ready)
        send("show links")
        until("all links", lambda: len(shown("link")) == 6)
        named = [node.get_name() for node in shown("link")]
        file = "/tmp/report.pdf"
        assert named == [FIRST, FIRST, SECOND, SECOND, FIRST, file], named
        if os.getenv("GLADTERM_CAPTURE"):
            screen().save(ROOT / "native-ui/target/chat-links-sides.png")
        places = [node.get_extents(Atspi.CoordType.WINDOW) for node in shown("link")]
        for place, address in zip(places[1:4], named[1:4], strict=True):
            click(place.x + place.width // 2, place.y + place.height // 2)
            wait("the browser got the address", opened.is_file)
            assert opened.read_text().strip() == address
            opened.unlink()
        # A space parts the two links.
        report, file = places[4:]
        assert file.x - report.x - report.width >= 3, (report.x, report.width, file.x)
        # The one that opens nothing can be copied by a screen reader and by key.
        sp.run(["xclip", "-selection", "clipboard"], input=b"-", check=True)
        assert shown("button", "Copy link")[0].do_action(0)
        until("copied by the screen reader", lambda: clipboard() == PRIVATE)
        click(700, 620)
        xdo("key", "Up", "sleep", 0.3, "key", "shift+Tab")
        copies("Copy link", PRIVATE)


def exercise():
    home = Path.home()
    project = home / "example"
    source = project / "src/main.rs"
    source.parent.mkdir(parents=True)
    source.write_text("fn main() {\n    let x = 1;\n}\n")
    (project / "backup.zip").write_bytes(b"not listed")
    cli = [CLI[0], "run", "python3", "--acp", "--cd", project, "--", "-c", agent(REPLY)]
    with window(cli=cli):
        wait("Chat open", ready)
        send("show links")
        wait("code header", lambda: count((32, 44, 60), (400, 180, 401, 610)) > 12)
        image = screen()
        if os.getenv("GLADTERM_CAPTURE"):
            image.save(ROOT / "native-ui/target/chat-links.png")
        header = [
            y for y in range(180, 610) if image.getpixel((400, y)) == (32, 44, 60)
        ]
        y = (header[0] + header[-1]) // 2
        icon = image.crop((739, header[0], 760, header[-1] + 1)).getchannel("G")
        _, top, _, bottom = icon.point(lambda v: 255 if v > 115 else 0).getbbox()
        assert abs(top - (icon.height - bottom)) <= 2, (top, icon.height - bottom)
        click(749, y)
        wait("copy code without fence", lambda: clipboard() == CODE)
        copy_link(86, 269)
        wait("copy displayed URL", lambda: clipboard() == URL)
        copy_link(86, 305)
        wait("copy reference including position", lambda: clipboard() == REFERENCE)
        opened = home / "browser"
        drag(60, 269, 184, 269)
        keys("ctrl+c")
        wait("copied part of the URL", lambda: "example" in clipboard())
        # The menu of the selection opens and works by keyboard.
        selected = clipboard()
        sp.run(["xclip", "-selection", "clipboard"], input=b"-", check=True)
        keys("Menu", "Down", "Return")
        wait("copied from the menu", lambda: clipboard() == selected)
        assert not opened.exists()
        # Selected text brings the Quote button to the input box.
        selected = clipboard()
        click(77, 775)
        keys("ctrl+a", "ctrl+c")
        wait("quoted text", lambda: clipboard() == f"> {selected}\n")
        keys("BackSpace")
        click(86, 269)
        wait("default browser received the URL", opened.is_file)
        assert opened.read_text().strip() == URL
        click(63, 341)
        wait(
            "directory in Files only",
            lambda: count(classic.CONTROL, (10, 91, 190, 112)) > 700,
        )
        move_divider(220, 252)
        assert not count(classic.CURRENT_LINE, (790, 135, 940, 204))
        # Before the wider pane is painted, the bookmark button is still there.
        click(90, 142)
        keys("ctrl+a", "ctrl+c")
        wait(
            "directory resolved from the agent",
            lambda: clipboard() == str(source.parent),
        )
        if os.getenv("GLADTERM_CAPTURE"):
            screen().save(ROOT / "native-ui/target/chat-links-folder.png")
        keys("Escape")  # The folder menu of the path covers the links.
        # Open the file by keyboard: past the buttons of the header and the URL.
        # The held key types nothing into the file.
        click(700, 305)
        keys(*["Tab"] * 6)
        xdo("keydown", "Return", "sleep", 1.5, "keyup", "Return")
        editor_at_right()
        wait(
            "editor on line two",
            lambda: screen().getpixel((929, 173)) == classic.CURRENT_LINE,
        )
        keys("shift+End", "ctrl+c")
        wait("editor at line two, column five", lambda: clipboard() == "let x = 1;")
        wait(
            "file selected", lambda: count(classic.SELECTED, (3, 167, 248, 188)) > 2500
        )
        copy_path(0, source)
        # An archive is selected in Files. Editor has no Alt+C for names.
        image = screen()
        underline = []
        for y in range(header[-1], 610):
            for x in range(255, 600):
                red, _, blue = image.getpixel((x, y))
                if blue > 180 and blue - red > 80:
                    underline.append((x, y))
        x, y = underline[-1]
        click(x - 10, y - 5)

        def archive_selected():
            keys("alt+c")
            return clipboard() == "backup.zip"

        wait("archive selected in Files", archive_selected)


# The turn goes on until the file exists. The agent then notes all it receives.
LONG = "\n\n".join([URL, *(f"Line {n}" for n in range(60)), f"```rust\n{CODE}\n```"])
MORE = "\n\n".join(["", *(f"More {n}" for n in range(30)), REFERENCE])
STREAM = (
    RPC
    + f"""
import pathlib, sys, time
send(id=read()["id"], result={{"sessionId": "active"}})
turn = read()
def say(text):
    send(method="session/update", params={{"sessionId": "active", "update": {{
        "sessionUpdate": "agent_message_chunk",
        "content": {{"type": "text", "text": text}}
    }}}})
say({LONG!r})
home = pathlib.Path.home()
while not (home / "more").exists():
    time.sleep(0.1)
say({MORE!r})
send(id=turn["id"], result={{"stopReason":"end_turn"}})
(home / "received").touch()
while True:
    message = read()
    with (home / "received").open("a") as file:
        file.write(repr(message))
"""
)


def find(wanted, take):
    """Something of every node with this state."""
    while GLib.MainContext.default().iteration(False):
        pass
    try:
        return [
            take(node)
            for node in descendants(Atspi.get_desktop(0))
            if node.get_state_set().contains(wanted)
        ]
    except GLib.Error as error:
        if error.domain != "atspi_error":
            raise
        return []


def nodes(wanted):
    """The role and name of everything with this state, as a screen reader hears it."""
    return find(wanted, lambda node: (node.get_role_name(), node.get_name()))


def shown(role, name=None):
    """The nodes on the screen with this role."""
    found = find(
        Atspi.StateType.SHOWING,
        lambda node: (node, node.get_role_name(), node.get_name()),
    )
    return [n for n, kind, text in found if kind == role and name in (None, text)]


def names():
    """The names of everything on screen."""
    return [name for _, name in nodes(Atspi.StateType.SHOWING)]


def focused():
    """The role and name of what has the keyboard."""
    return next(iter(nodes(Atspi.StateType.FOCUSED)), (None, None))


def folded():
    """Whether the current message shows only its header."""
    return ("button", "Source") not in nodes(Atspi.StateType.SHOWING)


def until(what, check):
    """As wait, but a failure shows the window and where the keyboard is."""
    try:
        wait(what, check)
    except TimeoutError:
        screen().save(ROOT / "native-ui/target/failed-chat-keys.png")
        raise AssertionError(f"{what}: the keyboard is on {focused()}") from None


def on(name, role=None):
    def there():
        now = focused()
        return now[1] == name and role in (None, now[0])

    until(name, there)


def copies(name, text, key="Return"):
    """Press the current button and compare the clipboard."""
    on(name)
    sp.run(["xclip", "-selection", "clipboard"], input=b"-", check=True)
    xdo("key", key)
    until(f"{name} copies", lambda: clipboard() == text)


def to_stop(name="Chat"):
    """Go to a button of the pane. The messages are one stop among them."""
    xdo("key", "ctrl+alt+j")
    on("GladTerm settings")
    xdo("key", "ctrl+alt+j")
    for _ in range(12):
        sleep(0.3)
        if focused()[1] == name:
            return
        xdo("key", "Tab")
    raise AssertionError(f"{name} is no stop")


def by_keyboard():
    """Press every kind of button without the mouse. Nothing goes to the agent."""
    home = Path.home()
    capture = os.getenv("GLADTERM_CAPTURE")

    def picture(name):
        if capture:
            sleep(0.3)
            screen().save(ROOT / f"native-ui/target/native-chat-keys-{name}.png")

    cli = [CLI[0], "run", "python3", "--acp", "--", "-c", STREAM]
    with window(cli=cli):
        wait("Chat open", ready, timeout=55)
        send("show links")
        until("code header", lambda: count((32, 44, 60), (400, 180, 401, 700)) > 12)
        xdo("type", "my draft")
        to_stop()
        picture("stop")
        xdo("key", "Return")
        until("a message", lambda: focused()[1] != "Chat" or "log" in focused()[0])
        picture("message")

        # Tab leads from the end of the long reply to its header.
        xdo("key", "Tab")
        until("fold button", lambda: focused()[0] == "button")
        agent_name = focused()[1]
        picture("fold")
        # Escape returns to the end, which Chat followed before.
        latest = ("button", "Latest")
        until("scrolled up", lambda: latest in nodes(Atspi.StateType.SHOWING))
        xdo("key", "Escape")
        until("the end", lambda: latest not in nodes(Atspi.StateType.SHOWING))
        xdo("key", "Tab")
        until("fold button again", lambda: focused() == ("button", agent_name))
        # Somebody who scrolled away stays there.
        xdo("key", "Next")
        until("scrolled away", lambda: focused()[0] != "button")
        xdo("key", "Escape")
        sleep(0.5)
        assert latest in nodes(Atspi.StateType.SHOWING)
        xdo("key", "Tab")
        until("fold button a third time", lambda: focused() == ("button", agent_name))
        xdo("key", "Return")
        until("folded", folded)
        xdo("key", "space")
        until("unfolded", lambda: not folded())
        on(agent_name, "button")
        xdo("key", "Right")
        on("Source")
        xdo("key", "Return")
        on("Preview")
        xdo("key", "Return")
        on("Source")
        xdo("key", "Tab")
        copies("Copy", LONG)
        xdo("key", "Tab")
        on("Quote")
        xdo("key", "Tab")
        on(URL, "link")
        xdo("key", "Return")
        until("the browser got the URL", (home / "browser").is_file)
        assert (home / "browser").read_text().strip() == URL
        picture("link")
        # Its menu copies the address.
        # Shift+F10. xdotool adds Alt if it gets the name of the key.
        for key in ("Menu", "shift+76"):
            sp.run(["xclip", "-selection", "clipboard"], input=b"-", check=True)
            xdo("key", key)
            until("the menu", lambda: "Copy link" in names())
            xdo("key", "Down", "Return")
            until("copied the URL", lambda: clipboard() == URL)
            on(URL, "link")
        # Out of sight, the first press only shows the link again.
        (home / "browser").unlink()
        xdo("key", "Next", "Next")
        until("scrolled away", lambda: focused()[1] != URL)
        xdo("key", "Return")
        on(URL)
        sleep(0.5)
        assert not (home / "browser").exists()
        xdo("key", "Return")
        until("the browser got the URL again", (home / "browser").is_file)

        # The next button is some screens below. New output moves nothing.
        xdo("key", "Tab")
        copies("Copy code", CODE)
        sleep(0.5)
        picture("code")
        still = screen().crop((30, 110, 880, 640)).tobytes()
        (home / "more").touch()
        until("the turn ended", (home / "received").is_file)
        sleep(1)
        on("Copy code")
        assert screen().crop((30, 110, 880, 640)).tobytes() == still
        # Its buttons are after this one. Then the first one follows.
        xdo("key", "Tab")
        on(REFERENCE, "link")
        xdo("key", "Tab")
        on(agent_name, "button")
        xdo("key", "shift+Tab")
        on(REFERENCE, "link")
        xdo("key", "Menu")
        until("the menu of a file", lambda: "Copy path" in names())
        xdo("key", "Down", "Return")
        until("copied the reference", lambda: clipboard() == REFERENCE)

        # The other message. Its buttons need no mouse either.
        # Plain text has no other view.
        xdo("key", "Up", "Tab", "Tab")
        copies("Copy", "show links")
        picture("prompt")
        xdo("key", "Escape", "Escape", "ctrl+a", "ctrl+c")
        until("the draft is as before", lambda: clipboard() == "my draft")
        # Quote goes to the draft. A second Enter that comes at once sends nothing.
        xdo("key", "End")
        to_stop()
        xdo("key", "Return")
        sleep(0.5)
        xdo("key", "Up", "Up", "Tab", "shift+Tab")
        on("Quote")
        xdo("key", "Return", "Return")
        sleep(0.6)
        xdo("key", "ctrl+a", "ctrl+c")
        until("quote in the draft", lambda: "my draft\n> show links" in clipboard())
        picture("quote")

        # So do Quote in the menu of a selection and the one below the draft.
        quote = "> tps://example.test"
        drag(60, 269, 184, 269)
        xdo("key", "Menu", "Down", "Down", "Return", "Return")
        sleep(0.6)
        xdo("key", "ctrl+a", "ctrl+c")
        until("quote of the menu", lambda: clipboard().count(quote) == 1)
        xdo("key", "End")
        to_stop("Quote")
        xdo("key", "Return")
        xdo("key", "Return")
        sleep(0.6)
        xdo("key", "ctrl+a", "ctrl+c")
        until("quote of the selection", lambda: clipboard().count(quote) == 2)
        # From the end of a line to the start of the next there is no text.
        draft = clipboard()
        drag(700, 305, 37, 339)
        to_stop("Quote")
        xdo("key", "Return")
        sleep(0.5)
        click(300, 723)
        xdo("key", "ctrl+a", "ctrl+c")
        sleep(0.5)
        assert clipboard() == draft, clipboard()

        # Collapsing the composer leaves the keyboard on a message, which has no
        # Quote button now. Escape stays there, and typed text goes nowhere.
        draft = clipboard()
        xdo("key", "ctrl+shift+e")
        until("a message", lambda: focused()[0] not in (None, "text", "entry"))
        xdo("key", "Tab", "shift+Tab", "Escape", "Escape")
        xdo("type", "lost ")
        xdo("key", "Up", "Up", "shift+Tab")
        copies("Copy", "show links")
        xdo("key", "ctrl+shift+e", "ctrl+a", "ctrl+c")
        until("the same draft", lambda: clipboard() == draft)
        assert not (home / "received").read_text()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    # Record the system browser handoff without starting a browser.
    opener = Path.home() / "xdg-open"
    opener.write_text('#!/bin/sh\necho "$1" > "$HOME/browser"\n')
    opener.chmod(0o700)
    os.environ["PATH"] = f"{Path.home()}:{os.environ['PATH']}"
    with local_service():
        exercise()
        (Path.home() / "browser").unlink()
        flowing()
        bus = accessibility_bus()
        Atspi.init()
        try:
            side_by_side()
            by_keyboard()
            file_address()
        finally:
            Atspi.exit()
            bus.down()
