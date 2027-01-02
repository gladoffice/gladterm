"""Read terminal text, hidden input and Chat through AT-SPI on a private D-Bus and X display."""

import hashlib
import os
import re
import subprocess as sp
import sys
from contextlib import contextmanager
from pathlib import Path
from time import monotonic, sleep

import gi
from accessibility import accessibility_bus, descendants
from chat_links import CLI
from crash import serve, shell, window
from flow import (
    open_notifications,
    return_to_main,
    screen,
    settings_window,
    wait,
    x,
)
from history_search import transcript
from hosts import local_service
from workspace import send

from tests.test_acp import RPC

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

SECRET = "hunter2"
REPLY = [f"word{i} " for i in range(40)]
AGENT = (
    RPC
    + f"""
import time
send(id=read()["id"], result={{"sessionId": "active"}})
for request in (9, 10):
    turn = read()
    for text in {REPLY!r}:
        send(method="session/update", params={{"sessionId": "active", "update": {{
            "sessionUpdate": "agent_message_chunk",
            "content": {{"type": "text", "text": text}}
        }}}})
        time.sleep(0.1)
    send(id=request, method="session/request_permission", params={{
        "sessionId": "active",
        "toolCall": {{"toolCallId": f"t{{request}}", "rawInput": {{"command": "make check"}}}},
        "options": [{{"optionId": "a", "name": "Allow once", "kind": "allow_once"}},
            {{"optionId": "r", "name": "Reject", "kind": "reject_once"}}]}})
    assert read()["result"]["outcome"]["optionId"] == "r"
    send(id=turn["id"], result={{"stopReason": "end_turn"}})
read()
"""
)


@contextmanager
def recording(*kinds):
    """Collect the events a screen reader would get."""
    events = []

    def heard(event):
        value = event.any_data
        events.append((event.type, value if isinstance(value, str) else ""))

    listener = Atspi.EventListener.new(heard)
    for kind in kinds:
        listener.register(kind)
    try:
        yield events
    finally:
        for kind in kinds:
            listener.deregister(kind)


def drain():
    while GLib.MainContext.default().iteration(False):
        pass


def nodes(root=None):
    drain()
    # A repaint can remove a node while this reads it.
    try:
        return list(descendants(root or Atspi.get_desktop(0)))
    except GLib.Error:
        return []


def find(role, name=None):
    for node in nodes():
        try:
            if node.get_role() == role and name in (None, node.get_name()):
                return node
        except GLib.Error:
            pass
    return None


def text(node):
    try:
        node.clear_cache()
        return Atspi.Text.get_text(node, 0, -1)
    except GLib.Error:
        return ""


def clip(value):
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=value.encode(), check=True)


def focused(node):
    if node is None:
        return False
    try:
        node.clear_cache()
        return node.get_state_set().contains(Atspi.StateType.FOCUSED)
    except GLib.Error:
        return False


# The places of a menu are toggles.
BUTTONS = Atspi.Role.BUTTON, Atspi.Role.TOGGLE_BUTTON


def pressed_by_enter():
    """The name of the button with the focus."""
    for node in nodes():
        try:
            if node.get_role() in BUTTONS and focused(node):
                return node.get_name()
        except GLib.Error:
            pass
    return None


def place(node):
    """The position of a row in its list, and the length of that list."""
    node.clear_cache()
    attributes = Atspi.Accessible.get_attributes(node) or {}
    return attributes.get("posinset"), attributes.get("setsize")


def heard(events, text):
    """Wait until the reader was told exactly this."""
    wait(text, lambda: drain() or text in [value for _, value in events])


def terminal():
    return find(Atspi.Role.TERMINAL)


WITH_TEXT = Atspi.Role.TERMINAL, Atspi.Role.ENTRY, Atspi.Role.PASSWORD_TEXT


def everything():
    """Every name and text in the tree."""
    found = []
    for node in nodes():
        try:
            found.append(node.get_name() or "")
            if node.get_role() in WITH_TEXT:
                found.append(text(node))
        except GLib.Error:
            pass
    return "\n".join(found)


def settled(seconds=0.5):
    """Let the window and the event queue calm down."""
    end = monotonic() + seconds
    while monotonic() < end:
        drain()
        sleep(0.02)


def terminals():
    node = wait("terminal node", terminal)
    assert node.get_name() == "PTY 1"
    wait("focus", lambda: focused(node))
    wait("prompt", lambda: text(node).endswith("$ "))
    x("type", "echo ")
    clip("a中文b")
    x("key", "ctrl+shift+v")
    wait("typed line", lambda: text(node).endswith("$ echo a中文b"))
    end = Atspi.Text.get_character_count(node)
    wait("caret at the end", lambda: Atspi.Text.get_caret_offset(node) == end)
    x("key", "Left")
    wait("caret moved", lambda: Atspi.Text.get_caret_offset(node) == end - 1)
    line = Atspi.Text.get_string_at_offset(node, end - 2, Atspi.TextGranularity.LINE)
    assert line.content == "$ echo a中文b", line.content
    word = Atspi.Text.get_string_at_offset(node, end - 2, Atspi.TextGranularity.WORD)
    assert word.content.strip() == "a中文b", word.content
    # The box of the character lies in the terminal, for magnifiers.
    box = Atspi.Text.get_character_extents(node, end - 3, Atspi.CoordType.WINDOW)
    assert box.width > 0 and box.height > 0 and box.y > 40, vars(box)

    with recording("object:text-changed:insert") as events:
        x("key", "Return")
        wait("output", lambda: text(node).endswith("\na中文b\n$ "))
        settled()
        assert "".join(value for _, value in events).strip() == "a中文b\n$", events

    # Triple-click the first row.
    box = Atspi.Text.get_character_extents(node, 3, Atspi.CoordType.SCREEN)
    x("mousemove", box.x + 2, box.y + 5, "click", "--repeat", "3", "--delay", "60", "1")

    def chosen():
        if Atspi.Text.get_n_selections(node) == 1:
            part = Atspi.Text.get_selection(node, 0)
            return text(node)[part.start_offset : part.end_offset]
        return ""

    wait("selected line", lambda: chosen() == "$ echo a中文b")

    # Rows that scroll in are inserted once, without the rows above them.
    send("seq 1 100")
    wait("long output", lambda: "\n100\n$ " in text(node))
    settled()
    with recording("object:text-changed:insert") as events:
        send("seq 201 205")
        wait("scrolled output", lambda: "\n205\n$ " in text(node))
        settled()
        inserted = "".join(value for _, value in events)
        assert "205" in inserted and "\n99\n" not in inserted, events

    # A flood neither blocks the window nor reaches the reader whole.
    with recording("object:text-changed:insert") as events:
        send("seq 1 400000; echo done")
        wait("end of the flood", lambda: "\ndone\n$ " in text(node), timeout=40)
        settled()
        size = sum(len(value) for _, value in events)
        assert size < 4000, size


def hidden_input():
    # Orca ignores an object for good once it went away.
    before = terminal()
    with recording("object:text-changed", "object:announcement") as events:
        x("type", "read -sp Secret: word; echo ${#word}")
        settled()
        events.clear()
        x("key", "Return")
        field = wait(
            "password field", lambda: find(Atspi.Role.PASSWORD_TEXT, "Password")
        )
        wait("focus on the password", lambda: focused(field))
        assert terminal() is None
        x("type", SECRET)
        settled(1.5)
        field = find(Atspi.Role.PASSWORD_TEXT)
        assert field and not text(field)
        shown = everything()
        assert "Secret:" not in shown and SECRET not in shown, shown
        x("key", "Return")
        node = wait("terminal again", terminal)
        assert node != before
        wait("length", lambda: f"{len(SECRET)}\n$ " in text(node))
        settled()
        assert not any(SECRET in value for _, value in events), events


def menu():
    """The reader follows the cursor of a menu and can press an item that returned."""

    def paste():
        return find(Atspi.Role.MENU_ITEM, "Paste")

    clip("echo pasted")
    x("mousemove", 300, 300, "click", "3")
    before = wait("menu", paste)
    # Copy comes first if text is selected.
    x("key", "End")
    wait("focus in the menu", lambda: focused(before))
    x("key", "Escape")
    wait("menu closed", lambda: paste() is None)
    wait("focus back in the terminal", lambda: focused(terminal()))
    x("mousemove", 300, 300, "click", "3")
    after = wait("menu again", paste)
    assert after != before
    after.do_action(0)
    wait("pasted by the reader", lambda: text(terminal()).endswith("$ echo pasted"))
    x("key", "ctrl+u")


def launcher():
    """The reader hears the name of each icon that the keyboard reaches."""
    x("key", "ctrl+alt+shift+n")
    for name, key in (("Terminal", "Down"), ("New tab", "Right"), ("Split left", "Up")):
        wait(f"focus on {name}", lambda name=name: pressed_by_enter() == name)
        x("key", key)
    x("key", "Escape")
    wait(
        "launcher closed", lambda: find(Atspi.Role.TOGGLE_BUTTON, "Split left") is None
    )
    wait("focus back in the terminal", lambda: focused(terminal()))


def tools():
    """The reader hears the row of the Tools menu that the arrow keys select."""
    wait("terminal", lambda: (node := terminal()) and focused(node))
    with recording("object:announcement") as events:
        for key, name in (
            ("ctrl+shift+j", "Screenshot"),
            ("Down", "Pick a color"),
            ("Up", "Screenshot"),
            ("Right", "Select an area"),
        ):
            x("key", key)
            heard(events, name)
            events.clear()
    x("key", "Escape", "Escape")
    wait("menu closed", lambda: find(Atspi.Role.MENU, "Tools") is None)


def paste_review():
    """The reader hears the selected answer, which stands outside of the terminal."""
    wait("terminal", terminal)
    clip("one\ntwo")
    with recording("object:announcement") as events:

        def said(text):
            wait(text, lambda: drain() or any(text in value for _, value in events))
            events.clear()

        x("key", "ctrl+shift+v")
        said("No Enter is added. Cancel")
        x("key", "Right")
        said("Paste once")
        x("key", "Left")
        said("Cancel")
        x("key", "Return")
        wait("canceled", lambda: find(Atspi.Role.BUTTON, "Paste once") is None)


def hidden_tab():
    send("echo only-in-tab-one")
    node = terminal()
    wait("marker", lambda: "\nonly-in-tab-one\n" in text(node))
    x("key", "ctrl+shift+t")
    wait("second terminal", lambda: find(Atspi.Role.TERMINAL, "PTY 2"))
    settled()
    assert "only-in-tab-one" not in everything()


def notifications():
    """The keyboard reaches each row, and the reader hears state, time and path."""

    def listed():
        rows = [n for n in nodes() if "  ·  Session" in n.get_name()]
        kind = re.compile(r"\d\d:\d\d · Message · [~/].*")
        return next((n for n in rows if kind.fullmatch(n.get_description())), None)

    def look():
        rows = [n for n in nodes() if n.get_name() == "Look here"]
        return next((n for n in rows if " · " in n.get_description()), None)

    wait("terminal", lambda: (node := terminal()) and focused(node))
    send("sleep 1; printf '\\e]777;notify;Build;ready\\a'")
    # What happens in the visible terminal counts as read.
    x("key", "ctrl+shift+t")
    wait("second terminal", lambda: find(Atspi.Role.TERMINAL, "PTY 2"))
    open_notifications()
    row = wait("notification", listed)
    title = row.get_name()
    assert "Session" in title, title
    sp.check_call([CLI[0], "notification", "show", "Look here"])
    wait("message", look)

    def press(key, name):
        x("key", key)
        wait(f"focus on {name}", lambda: pressed_by_enter() == name)

    # The shortcut selected the only row there was. Home and End follow the list.
    press("Home", "Look here")
    press("Down", title)
    press("Up", "Look here")
    press("End", title)
    press("Tab", "Clear all")
    x("key", "Return")
    wait("no notifications", lambda: listed() is None and look() is None)
    x("key", "Escape")
    wait(
        "focus back in the terminal",
        lambda: focused(find(Atspi.Role.TERMINAL, "PTY 2")),
    )


def unsaved():
    """A ring and the reader show which answer Enter gives."""
    wait("first terminal", lambda: (node := terminal()) and focused(node))
    sp.check_call([CLI[0], "editor", "show", "--focus"])
    x("type", "draft")
    settled()
    x("key", "ctrl+shift+w")
    name = "GladTerm · Unsaved changes"
    dialog = wait("question", lambda: find(Atspi.Role.DIALOG, name))
    wait("focus on Save", lambda: pressed_by_enter() == "Save")
    # The question itself is text of the dialog, not only painted.
    labels = [n.get_name() for n in descendants(dialog) if n.get_role_name() == "label"]
    assert any(label.startswith("Save changes to ") for label in labels), labels
    save = next(n for n in descendants(dialog) if n.get_name() == "Save")
    box = Atspi.Component.get_extents(save, Atspi.CoordType.SCREEN)
    area = box.x, box.y, box.x + box.width, box.y + box.height
    settled()
    ring = screen().crop(area).tobytes()
    x("key", "Left")
    wait("focus on Don’t save", lambda: pressed_by_enter() == "Don’t save")
    wait("no ring on Save", lambda: screen().crop(area).tobytes() != ring)
    x("key", "Return")
    wait("question closed", lambda: find(Atspi.Role.DIALOG, name) is None)
    wait("focus back in the terminal", lambda: focused(terminal()))


def settings():
    """Tab reaches the controls of each kind of page, and the reader hears them."""
    main = x("getwindowfocus")
    x("key", "ctrl+comma")
    settings_window(main, "GladTerm · Settings")

    def press(key, name):
        x("key", key)
        wait(f"focus on {name}", lambda: pressed_by_enter() == name)

    def check_box():
        box = find(Atspi.Role.CHECK_BOX)
        return box and focused(box)

    x("key", "ctrl+0", "ctrl+Tab")
    wait("Tools", lambda: find(Atspi.Role.BUTTON, "Choose folder…"))
    x("key", *(["Tab"] * 5))  # The options of notifications
    press("Tab", "Choose folder…")
    x("key", "ctrl+3")
    wait("Terminal", lambda: find(Atspi.Role.CHECK_BOX))
    x("key", "Tab", "Tab")  # Terminal engine, then the first check box
    wait("focus on a check box", check_box)
    # The next pages have no list of their controls.
    x("key", "ctrl+0")
    wait("Search", lambda: find(Atspi.Role.BUTTON, "Add folder…"))
    press("Tab", "Refresh")
    x("key", "Tab")
    wait("focus on automatic updates", check_box)
    with recording("object:announcement") as events:
        x("key", "alt+r")
        heard(events, "Inputs and filters were reset.")
    x("key", "ctrl+8")
    wait("Plugins", lambda: find(Atspi.Role.BUTTON, "Install / update…"))
    press("Tab", "Install / update…")
    press("shift+Tab", "Cancel")
    x("key", "ctrl+5")
    wait("Agents", lambda: find(Atspi.Role.PAGE_TAB, "ACP"))
    x("key", "alt+2")
    wait("ACP", lambda: find(Atspi.Role.BUTTON, "Check adapter"))
    settled()
    # An installed agent has its switch between the list and the first field.
    x("key", "shift+Tab")
    settled()
    if (pressed_by_enter() or "Show ").startswith("Show "):
        x("key", "shift+Tab")
        settled()
    first = wait("focus on the list", pressed_by_enter)
    if first.startswith("Not installed"):
        x("key", "Return")
    x("key", "Down")
    wait("focus on the next one", lambda: pressed_by_enter() not in (None, first))
    x("key", "Return")
    wait("focus on its name", lambda: pressed_by_enter() is None)
    x("key", "Escape")
    return_to_main(main)


def refusal():
    """The reader hears why the palette does not run a command."""
    main = x("getwindowfocus")
    x("key", "ctrl+shift+p")
    settings_window(main, "GladTerm · Command palette")
    x("type", "permission.focus")
    wait("command", lambda: find(Atspi.Role.LIST_ITEM, "Go to permission question"))
    with recording("object:announcement") as events:
        x("key", "Return")
        heard(events, "No agent is asking for permission.")
    x("key", "Escape")
    return_to_main(main)


def saved():
    """The reader follows the message that the arrow keys select."""
    rows = [
        {
            "type": "user",
            "cwd": str(Path.home()),
            "sessionId": "demo",
            "timestamp": f"2026-01-03T11:00:0{n}Z",
            "message": {"role": "user", "content": f"Azure message {n}"},
        }
        for n in range(3)
    ]
    transcript(Path.home() / ".claude/projects/demo/session.jsonl", *rows)
    x("key", "ctrl+alt+a")
    wait("search", lambda: find(Atspi.Role.PAGE_TAB, "AI conversations"))
    settled()
    # Without a window manager the first window would keep the focus.
    found = x("search", "--name", "AI conversations").split()
    x("windowfocus", "--sync", found[0])
    x("key", "ctrl+l", "ctrl+a")
    x("type", str(Path.home()))
    x("key", "Return")
    x("type", "message 1")
    wait("result", lambda: find(Atspi.Role.LIST_ITEM))
    x("key", "Return")
    for n, key in ((1, "Down"), (2, "Up"), (1, "Escape")):
        name = f"User: Azure message {n}"
        row = wait(name, lambda name=name: find(Atspi.Role.LIST_ITEM, name))
        wait(f"focus on message {n}", lambda row=row: focused(row))
        assert "2026-01-03" in row.get_description(), row.get_description()
        if key == "Up":
            x("key", "Tab")
            copy = "Copy · Session ID"
            wait("focus on Copy", lambda copy=copy: pressed_by_enter() == copy)
            x("key", "Tab")
            wait("focus on the message again", lambda row=row: focused(row))
        x("key", key)


def git_list():
    """The commit that the arrow keys select has the focus for the reader."""
    repo = Path.home() / "commits"
    git = ["git", "-C", repo, "-c", "user.name=Test", "-c", "user.email=t@example.com"]
    sp.run(["git", "init", "-q", repo], check=True)
    for subject in ("First", "Second"):
        sp.run([*git, "commit", "-q", "--allow-empty", "-m", subject], check=True)
    # Git does not follow the terminals of a private socket.
    x("key", "ctrl+shift+g", "ctrl+l")
    x("type", str(repo))
    x("key", "Return", "ctrl+shift+g")
    second = wait("history", lambda: find(Atspi.Role.LIST_ITEM, "Second"))
    assert not focused(second)
    x("key", "Down")
    wait("second commit", lambda: focused(find(Atspi.Role.LIST_ITEM, "Second")))
    second = find(Atspi.Role.LIST_ITEM, "Second")
    assert place(second) == ("1", "2"), place(second)
    x("key", "Down")
    wait("first commit", lambda: focused(find(Atspi.Role.LIST_ITEM, "First")))
    x("key", "Escape")
    wait("terminal", lambda: focused(terminal()))


def files():
    """The reader follows the selected file, and the menu above a text field."""
    folder = Path.home() / "files"
    folder.mkdir()
    for name in ("one.txt", "two.txt"):
        (folder / name).write_text(name)
    x("key", "ctrl+shift+b", "ctrl+l")
    x("type", str(folder))
    x("key", "Return", "ctrl+shift+b")
    wait("files", lambda: find(Atspi.Role.TREE_ITEM, "two.txt"))
    x("key", "Home")
    for key, name in (("Down", "two.txt"), ("Up", "one.txt")):
        x("key", key)
        wait(name, lambda name=name: focused(find(Atspi.Role.TREE_ITEM, name)))
    row = find(Atspi.Role.TREE_ITEM, "one.txt")
    assert place(row) == ("1", "2"), place(row)
    # The button beside a checksum says its value.
    x("key", "Menu")
    wait("menu", lambda: find(Atspi.Role.MENU_ITEM, "Checksums…")).do_action(0)
    copy = "Copy · SHA-256"
    button = wait("checksum", lambda: find(Atspi.Role.BUTTON, copy))
    value = button.get_description()
    assert value == hashlib.sha256(b"one.txt").hexdigest(), value
    x("key", "Escape")
    wait("closed", lambda: find(Atspi.Role.BUTTON, copy) is None)
    wait("Files again", lambda: focused(find(Atspi.Role.TREE_ITEM, "one.txt")))
    # The path keeps the keyboard while Down moves through the menu below it.
    x("key", "ctrl+l")
    wait("menu of folders", lambda: find(Atspi.Role.MENU_ITEM))
    settled()
    with recording("object:announcement") as events:
        x("key", "Down")
        wait("a row of the menu", lambda: drain() or events)
        wait(
            "the row that was read",
            lambda: find(Atspi.Role.MENU_ITEM, events[-1][1]),
        )
    # Orca drops events that follow each other quickly, except those of an alert.
    line = find(Atspi.Role.NOTIFICATION, events[-1][1])
    assert line, "The row is no alert"
    # Out of the menu, the path and Files.
    x("key", "Escape", "Escape", "Escape")
    wait("terminal", lambda: focused(terminal()))


def sessions(api):
    """Enter and Space press the buttons above the list, not its current row."""

    def walk(name):
        x("key", "ctrl+alt+j", "sleep", 0.3, "key", "ctrl+alt+j")
        for _ in range(40):
            sleep(0.25)
            if pressed_by_enter() == name:
                return
            x("key", "Tab")
        raise AssertionError(f"{name} is out of reach")

    x("key", "ctrl+shift+o")
    wait("Sessions", lambda: find(Atspi.Role.BUTTON, "New shell"))
    settled()
    walk("All types")
    x("key", "space")
    options = wait("types", lambda: find(Atspi.Role.LIST_BOX, "All types"))
    wait("focus on a type", lambda: any(focused(n) for n in nodes(options)))
    x("key", "Escape")
    wait("types closed", lambda: find(Atspi.Role.LIST_BOX, "All types") is None)
    # The button of an open menu closes it, also with the mouse.
    opened = []
    for _ in range(2):
        button = find(Atspi.Role.BUTTON, "All types")
        box = Atspi.Component.get_extents(button, Atspi.CoordType.SCREEN)
        x("mousemove", box.x + box.width // 2, box.y + box.height // 2, "click", 1)
        sleep(0.7)
        opened.append(find(Atspi.Role.LIST_BOX, "All types") is not None)
    assert opened == [True, False], opened
    before = len(api.call("list")["sessions"])
    walk("New shell")
    x("key", "Return")
    wait("a new shell", lambda: len(api.call("list")["sessions"]) == before + 1)


def chat():
    entry = wait("composer", lambda: find(Atspi.Role.ENTRY), timeout=50)
    wait("Chat ready", lambda: find(Atspi.Role.BUTTON, "Send"), timeout=50)
    settled(1)
    x("type", "first line")
    x("key", "shift+Return")
    x("type", "second")
    wait("draft", lambda: text(entry) == "first line\nsecond")
    assert Atspi.Text.get_caret_offset(entry) == len("first line\nsecond")
    x("key", "shift+Left")
    wait("selected", lambda: Atspi.Text.get_n_selections(entry) == 1)
    x("key", "End")
    with recording("object:announcement") as events:
        x("key", "Return")
        own = wait("own message", lambda: find(Atspi.Role.HEADING, "You"))
        card = wait(
            "permission card",
            lambda: find(Atspi.Role.ALERT, "Tool permission requested"),
            timeout=30,
        )
        names = [node.get_name() for node in descendants(card)]
        assert "Reject" in names and any("make check" in n for n in names), names
        settled()
        said = [value for _, value in events]
        assert said.count("Tool permission requested") == 1, said
        # Each token arrives in the tree. The reader hears none of them.
        assert not any("word1 " in value for value in said[:-1]), said
        # The document stayed the same object for all these updates.
        assert find(Atspi.Role.HEADING, "You") == own
        # The tab says what its dot shows.
        tab = find(Atspi.Role.PAGE_TAB)
        wait("state", lambda: "Needs approval" in tab.get_description())
        # Nothing moves the keyboard to the card but the command.
        assert pressed_by_enter() is None
        # A new card takes no keys at first.
        x("sleep", 0.8, "key", "ctrl+alt+g")
        wait("focus on Reject", lambda: pressed_by_enter() == "Reject")
        for key, name in (("Right", "Allow once"), ("Tab", "Reject")):
            x("key", key)
            wait(f"focus on {name}", lambda name=name: pressed_by_enter() == name)
        x("key", "Return")
        wait(
            "finished",
            lambda: drain() or any("word39" in value for _, value in events),
        )
        settled()
        replies = [value for _, value in events if "word1 " in value]
        assert len(replies) == 1, replies
        assert replies[0].split(": ")[1].startswith("word0 word1 "), replies
    speaker = replies[0].split(": ")[0]
    wait("speaker", lambda: find(Atspi.Role.HEADING, speaker))
    log = wait("conversation", lambda: find(Atspi.Role.LOG, "Chat"))
    rows = [n.get_name() for n in descendants(log) if n.get_role_name() == "label"]
    assert any(row.startswith("word0 word1") for row in rows), rows
    assert "first line" in rows and "second" in rows, rows

    # The menu of the messages takes the focus of the document.
    row = next(n for n in descendants(log) if n.get_name() == "first line")
    box = Atspi.Component.get_extents(row, Atspi.CoordType.SCREEN)
    y = box.y + 10
    # The row is as wide as Chat, and the own message stands at its right end.
    right = box.x + box.width
    x("mousemove", right - 70, y, "mousedown", 1, "mousemove", right - 26, y)
    x("mouseup", 1, "mousemove", right - 50, y, "click", 3)
    item = wait("menu", lambda: find(Atspi.Role.MENU_ITEM, "Copy"))
    x("key", "Home")
    wait("focus in the menu", lambda: focused(item))
    x("key", "Escape")
    wait("menu closed", lambda: find(Atspi.Role.MENU_ITEM, "Copy") is None)
    away(entry)


def away(entry):
    """A question waits in silence while the user is in another window."""
    question = "Tool permission requested"
    main = x("getwindowfocus")
    Atspi.Component.grab_focus(entry)
    wait("focus on the composer", lambda: focused(entry))
    x("type", "again")
    wait("second draft", lambda: text(entry) == "again")
    with recording("object:announcement") as events:

        def asked():
            return [value for _, value in events].count(question)

        x("key", "Return")
        wait("sent", lambda: text(entry) == "")
        x("key", "ctrl+comma")
        settings_window(main, "GladTerm · Settings")
        wait("card", lambda: find(Atspi.Role.ALERT, question), timeout=30)
        settled()
        assert asked() == 0, events
        x("key", "Escape")
        return_to_main(main)
        wait("question", lambda: drain() or asked())
        settled()
        assert asked() == 1, events
        # It is not read again after the next visit.
        x("key", "ctrl+comma")
        settings_window(main, "GladTerm · Settings")
        settled()
        x("key", "Escape")
        return_to_main(main)
        settled()
        assert asked() == 1, events
    x("key", "ctrl+alt+g")
    wait("focus on Reject", lambda: pressed_by_enter() == "Reject")
    x("key", "Return")
    wait("answered", lambda: find(Atspi.Role.ALERT, question) is None)


if __name__ == "__main__":
    bus = accessibility_bus()
    Atspi.init()
    try:
        if "--chat" in sys.argv:
            cli = [CLI[0], "run", "python3", "--acp", "--", "-c", AGENT]
            with local_service(), window(cli=cli):
                chat()
        else:
            with serve() as (_, api):
                shell(api)
                with window(1):
                    terminals()
                    hidden_input()
                    menu()
                    launcher()
                    tools()
                    hidden_tab()
                    saved()
                with window(1):
                    git_list()
                    files()
                    sessions(api)
                # Only a window of the local service takes commands.
                with local_service(), window(cli=CLI[:1]):
                    unsaved()
                    settings()
                    refusal()
                    notifications()
                # Pasting asks first with an input method other than Fcitx.
                os.environ["XMODIFIERS"] = "@im=none-here"
                with window(1):
                    paste_review()
    finally:
        Atspi.exit()
        bus.down()
    print("Terminal text, hidden input and Chat through AT-SPI passed.")
