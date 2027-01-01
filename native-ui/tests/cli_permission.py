"""The question whether an agent may run a command, and its answers."""

import fcntl
import json
import os
from pathlib import Path
from time import monotonic, sleep

import classic
from accessibility import Atspi, GLib, accessibility_bus, descendants
from cli import APP, DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from flow import ROOT, capture, click, screen, title, wait, x
from history_search import transcript
from PIL import Image

SAVED = "0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f01"
# Runs until the test tells it to fail.
CLAUDE = """#!/bin/bash
echo ready
while [ ! -e "$HOME/fail" ]; do sleep 0.1; done
exit 1
"""
ANSWERS = ["Deny", "Always allow", "Allow for this session", "Allow once"]


def button(name):
    return starting(name, exact=True)


def starting(name, exact=False):
    """The button whose name begins like this."""
    while GLib.MainContext.default().iteration(False):
        pass
    try:
        for node in descendants(Atspi.get_desktop(0)):
            if node.get_role() != Atspi.Role.BUTTON:
                continue
            found = node.get_name() or ""
            if found == name or not exact and found.startswith(name):
                return node
    except GLib.Error:
        # The tree changed. The next poll sees the new one.
        pass
    return None


def asked():
    return button("Deny") is not None


def answer(name):
    node = wait(name, lambda: button(name))
    # A press right after the question appears does not count.
    sleep(1)
    assert node.do_action(0), name
    wait("the question is gone", lambda: not asked())


def ask(agent, reply, *command):
    base = agent.start(*command, "--json")
    answer(reply)
    return agent.finish(base)


def read_on():
    """Scroll the command to its end with the keyboard and leave the question."""
    x("key", "ctrl+alt+g", "End", "sleep", 0.5, "key", "Escape", "sleep", 0.5)


def keyboard(cli, agent, pane):
    """Only the shortcut gives the question the keyboard."""

    def ask_again():
        base = agent.start("pane", "list", "--json")
        wait("question", asked)
        sleep(1)
        return base

    def typed(text):
        x("type", text)
        wait(text, lambda: text in cli.text("cli", "get-text", "--pane-id", pane))

    # The shell still waits for the key after an earlier Escape.
    x("key", "Return")

    # Deny comes first.
    base = ask_again()
    x("key", "ctrl+alt+g", "Return")
    assert agent.finish(base)[0] == DENIED
    typed("denied")

    # A screen reader follows the selected answer.
    def spoken(name):
        node = wait(name, lambda: button(name))

        def focused():
            node.clear_cache()
            return node.get_state_set().contains(Atspi.StateType.FOCUSED)

        wait(f"focus on {name}", focused)

    base = ask_again()
    x("key", "ctrl+alt+g")
    spoken("Deny")
    x("key", "Right")
    spoken("Allow once")
    x("key", "Left")
    spoken("Allow for this session")
    x("key", "Right", "Right", "Return")
    assert agent.finish(base)[0] == DENIED
    typed("followed")

    # The arrows and Tab select. Enter answers.
    base = ask_again()
    x("key", "ctrl+alt+g", "Right", "Tab", "shift+Tab", "sleep", 1, "key", "Return")
    code, out, err = agent.finish(base)
    assert code == 0 and json.loads(out), err
    typed("allowed")

    # Back from Allow once is Deny, not Always allow.
    base = ask_again()
    x("key", "ctrl+alt+g", "shift+Tab", "Right", "sleep", 1, "key", "Return")
    assert agent.finish(base)[0] == DENIED
    typed("returned")

    # An Enter right after the switch or one that is held down allows nothing.
    base = ask_again()
    x(
        "key",
        "ctrl+alt+g",
        "Right",
        "keydown",
        "Return",
        "sleep",
        1.5,
        "keyup",
        "Return",
    )
    assert asked()
    # Escape, the shortcut or typing return to the terminal.
    x("key", "Escape")
    typed("escaped")
    x("key", "ctrl+alt+g", "ctrl+alt+g")
    typed("switched")
    x("key", "ctrl+alt+g", "Right", "sleep", 1, "key", "y", "Return")
    typed("continued")
    assert asked()
    answer("Deny")
    assert agent.finish(base)[0] == DENIED
    assert "[103;7u" not in cli.text("cli", "get-text", "--pane-id", pane)
    # Without a question the shortcut only says so.
    x("key", "ctrl+alt+g")
    typed("ended")
    # No program can move the keyboard.
    assert cli.result("cli", "perform", "permission.focus").returncode != 0
    x("key", "ctrl+c")


def whole_command(cli, agent):
    """The card shows all of a long command, above every menu."""

    def spoken():
        """The card is named after everything that it asks."""
        return [
            node.get_name()
            for node in descendants(Atspi.get_desktop(0))
            if "word0 word1" in (node.get_name() or "")
        ]

    def start(words):
        text = " ".join(f"word{i}" for i in range(words))
        return agent.start("terminal", "new", "--json", "--", "/bin/echo", text)

    base = start(1500)
    wait("question", asked)
    assert any("word700 word701" in name and "word1499" in name for name in spoken())
    answer("Deny")
    assert agent.finish(base)[0] == DENIED

    # Nobody is asked about more than the card can show.
    code, _, err = agent.finish(start(3000))
    assert code == DENIED and "20000" in json.loads(err)["error"], err
    assert not asked()

    def card():
        base = start(150)
        wait("question", asked)
        x("mousemove", 1200, 980, "sleep", 0.6)
        image = screen().crop((260, 70, 680, 240)).tobytes()
        answer("Deny")
        assert agent.finish(base)[0] == DENIED
        return image

    alone = card()
    before = screen().crop((480, 110, 600, 200)).tobytes()
    x("mousemove", 470, 100, "click", 3)
    wait(
        "menu of the terminal",
        lambda: screen().crop((480, 110, 600, 200)).tobytes() != before,
    )
    assert card() == alone
    capture("permission-menu")
    x("key", "Escape")


def end_of_a_command(cli, agent):
    """Nobody can allow a command before its end was on the screen."""

    def allow():
        sleep(1)
        assert button("Allow once").do_action(0)
        sleep(1)

    def spoken(text):
        return any(
            text in (node.get_name() or "")
            for node in descendants(Atspi.get_desktop(0))
        )

    words = " ".join(f"word{i}" for i in range(1000))
    base = agent.start("terminal", "new", "--json", "--", "/bin/echo", words)
    wait("question", asked)
    allow()
    assert asked() and spoken("Scroll to review the full request")
    capture("permission-scroll")
    read_on()
    assert not spoken("Scroll to review the full request")
    # Reading the start again changes nothing.
    x("key", "ctrl+alt+g", "Home", "sleep", 0.5, "key", "Escape")
    sleep(1)
    assert not spoken("Scroll to review the full request")
    # In a window of another size the end is somewhere else.
    before = cli.json("window", "get", "--window", cli.window)
    resize(cli, before["width"] - 80, before["height"] - 80)
    allow()
    assert asked() and spoken("Scroll to review the full request")
    resize(cli, before["width"], before["height"])
    allow()
    assert asked() and spoken("Scroll to review the full request")
    read_on()
    allow()
    code, out, err = agent.finish(base)
    assert code == 0 and json.loads(out), err

    # Blanks are visible.
    text = "true" + " " * 2000 + "\u3164" * 9 + "; echo end"
    base = agent.start("terminal", "new", "--json", "--", "/bin/echo", text)
    wait("question", asked)
    assert spoken(r"\x20\x20") and spoken(r"\u{3164}; echo end")
    answer("Deny")
    assert agent.finish(base)[0] == DENIED


def resize(cli, width, height):
    cli.text("window", "resize", "--width", width, "--height", height)

    def ready():
        state = cli.json("window", "get", "--window", cli.window)
        return (state["width"], state["height"]) == (width, height)

    wait("window size", ready)


def small_window(cli, agent):
    """Nobody can allow a command that the smallest window does not show."""

    def allow():
        """The middle of the filled button, if all of it is in the window."""
        image = screen()
        rows = [
            y
            for y in range(60, 360)
            if sum(image.getpixel((x, y)) == classic.ACCENT for x in range(540)) > 30
        ]
        if len(rows) < 15 or rows[-1] > 350:
            return None
        middle = rows[2]
        columns = [
            x for x in range(540) if image.getpixel((x, middle)) == classic.ACCENT
        ]
        return (columns[0] + columns[-1]) // 2, rows[len(rows) // 2]

    def command_height(left, bottom):
        """The field of the command above the answers, beside its text."""
        image = screen()
        return sum(
            all(
                image.getpixel((x, y)) == classic.BACKGROUND
                for x in range(left, left + 6)
            )
            for y in range(60, bottom)
        )

    def ask_long():
        long = " ".join(f"word{i}" for i in range(150))
        return agent.start("terminal", "new", "--json", "--", "/bin/echo", long)

    before = cli.json("window", "get", "--window", cli.window)
    resize(cli, 540, 360)
    # The card is wider with a larger font, so its field starts further left.
    for size, left in ((14, 67), (24, 36)):
        cli.text("settings", "set", f"ui_size={size}")
        # The last click left the pointer on the answer. GPUI keeps the hover
        # color until the pointer moves to another place in the window.
        x("mousemove", 5, 200)
        base = ask_long()
        wait("question", asked)
        read_on()
        place = wait("a visible answer", allow)
        capture(f"permission-small-{size}")
        assert command_height(left, place[1]) >= 2 * size
        sleep(1)
        if size == 24:
            # The note about lasting answers has no room, so they do not count.
            button("Always allow").do_action(0)
            sleep(1)
            assert asked()
        click(*place)
        code, out, err = agent.finish(base)
        assert code == 0 and json.loads(out), err
        wait("the question is gone", lambda: not asked())

    # The long Hungarian answers leave no room for the command.
    cli.text("settings", "set", "language=hu")
    names = json.loads((ROOT / "native-ui/locales/hu.json").read_text())
    base = ask_long()
    once = wait("Allow once", lambda: button(names["Allow once"]))
    capture("permission-hidden")
    sleep(1)
    assert allow() is None
    once.do_action(0)
    x("key", "ctrl+alt+g", "Right", "sleep", 1, "key", "Return", "sleep", 1)
    assert not Path(f"{base}.code").exists()
    x("key", "Escape")
    # A larger window shows the command, and the same answer counts.
    resize(cli, 900, 800)
    read_on()
    sleep(1)
    once = wait("Allow once again", lambda: button(names["Allow once"]))
    assert once.do_action(0)
    code, out, err = agent.finish(base)
    assert code == 0 and json.loads(out), err

    # Deny needs no space.
    resize(cli, 540, 360)
    base = ask_long()
    deny = wait("Deny", lambda: button(names["Deny"]))
    sleep(1)
    assert deny.do_action(0)
    assert agent.finish(base)[0] == DENIED
    cli.text("settings", "reset", "ui_size")
    cli.text("settings", "set", "language=en")
    resize(cli, before["width"], before["height"])


def older_commands(cli, agent, pane):
    """The commands from before the catalog, which MCP and Lua share."""

    def older(reply, *args):
        base = agent.start("cli", "--window", cli.window, *args)
        if reply:
            answer(reply)
        return agent.finish(base)

    read = "get-text", "--pane-id", pane
    # The name that a program chose never stands before the real number.
    cli.text("terminal", "rename", "--pane", pane, "Session (PTY) 99")
    # The window learns the name when it lists the sessions.
    x("key", "ctrl+shift+o")
    title(cli.wid, "Sessions")
    x("key", "Escape")
    wait(
        "Sessions closed", lambda: x("getwindowname", cli.wid) != "GladTerm · Sessions"
    )
    base = agent.start("cli", "--window", cli.window, *read)
    wait("read permission", asked)
    # A reader hears the terminal that the command reads, and how to answer.
    labels = [
        node.get_name()
        for node in descendants(Atspi.get_desktop(0))
        if node.get_role_name() in ("label", "alert", "notification")
    ]
    assert "Terminal" in labels, labels
    panes = cli.json("pane", "list")["panes"]
    number = next(p["session"] for p in panes if p["pane"] == pane)
    target = f"Terminal: Session (PTY) {number} · Session (PTY) 99"
    assert any(target in name and "Alt" in name for name in labels), labels
    answer("Deny")
    cli.text("terminal", "rename", "--pane", pane, "")
    code, _, err = agent.finish(base)
    assert code == 1 and "denied" in err, err
    code, out, err = older("Allow once", *read)
    assert code == 0 and "echo typed" in out, err
    other = cli.json("tab", "new")["pane"]
    base = agent.start("cli", "--window", cli.window, "get-text")
    wait("read permission", asked)
    cli.text("pane", "focus", "--pane", other)
    answer("Allow once")
    code, out, err = agent.finish(base)
    assert code == 0 and "echo typed" in out and cli.active() == other, err

    def during(change, *args):
        """Allow a request after the window has changed."""
        base = agent.start("cli", "--window", cli.window, *args)
        wait("permission", asked)
        change()
        answer("Allow once")
        return agent.finish(base)

    def names():
        return {tab["pane"]: tab["title"] for tab in cli.json("tab", "list")["tabs"]}

    # The request names the tab that was visible, also if another one is now.
    def back():
        cli.text("pane", "focus", "--pane", pane)

    code, _, err = during(back, "set-tab-title", "Meant")
    assert code == 0, err
    assert names()[other] == "Meant" != names()[pane] and cli.active() == pane

    # A position means the tab that was there.
    first = cli.json("tab", "new", "--tool", "files", "--position", 1)["pane"]
    index = [tab["pane"] for tab in cli.json("tab", "list")["tabs"]].index(other)

    def shift():
        cli.text("tab", "close", "--pane", first)

    code, _, err = during(shift, "activate-tab", "--tab-index", index + 1)
    assert code == 0 and cli.active() == other, err

    # What works on the whole window does not depend on the selection.
    code, _, err = during(back, "perform", "view.files")
    assert code == 0, err
    code, _, err = older("Allow once", "perform", "view.files")
    assert code == 0, err
    # A split does.
    cli.text("pane", "focus", "--pane", other)
    code, _, err = during(back, "split-pane", "--right")
    assert code == 1 and "selected meanwhile" in err, err

    # The closed tab of the question comes back, not a newer one.
    newer = cli.json("tab", "new", "--tool", "git")["pane"]

    def close_newer():
        cli.text("tab", "close", "--pane", newer)

    def tools():
        return [tab["tool"] for tab in cli.json("tab", "list")["tabs"]]

    code, _, err = during(close_newer, "perform", "tab.reopen")
    assert code == 0, err
    wait("reopened tab", lambda: "files" in tools())
    assert "git" not in tools()

    # A tool has no text, so nothing is asked, and no other terminal is read.
    tool = next(t for t in cli.json("tab", "list")["tabs"] if t["tool"] == "files")
    cli.text("pane", "focus", "--pane", tool["pane"])
    code, _, err = older(None, "get-text")
    assert code == 1 and "local terminal" in err, err
    cli.text("pane", "focus", "--pane", pane)
    cli.text("tab", "close", "--others", "--keep", "--pane", pane)
    before = len(cli.json("pane", "list")["panes"])
    code, _, err = older("Deny", "spawn", "--", "/bin/true")
    assert code == 1 and "denied" in err, err
    assert len(cli.json("pane", "list")["panes"]) == before
    # The list needs no permission, and rules apply without a question.
    assert older(None, "list")[0] == 0
    rules(read="deny")
    code, _, err = older(None, *read)
    assert code == 1 and "does not allow" in err, err
    assert "echo typed" in cli.text("cli", *map(str, read))
    rules(read="ask", layout="deny")
    code, _, err = older(None, "set-tab-title", "agent")
    assert code == 1 and "does not allow" in err, err
    assert older(None, "list")[0] == 0
    rules(layout="ask")
    # Nobody is asked about what only a person can do.
    for action in ("terminal.paste", "screenshot.area", "pane.close"):
        code, _, err = older(None, "perform", action)
        assert code == 1 and "desktop" in err, err
    older_screenshot(cli, agent, pane)

    # The launcher asks too, and refuses without an answer.
    base = agent.start("open", "--detach", "--", "/bin/true")
    answer("Deny")
    assert agent.finish(base)[0] == DENIED


def pending_tabs(cli, agent, pane):
    """Tab positions and the last closed tab change during a question."""

    def tools():
        return [tab["tool"] for tab in cli.json("tab", "list")["tabs"]]

    first = cli.json("tab", "new", "--tool", "files", "--position", 1)
    last = cli.json("tab", "new", "--tool", "sessions")
    base = agent.start("pane", "move", "--pane", last["pane"], "--to-tab", 2)
    wait("move permission", asked)
    cli.text("tab", "close", "--pane", first["pane"])
    answer("Allow once")
    code, _, err = agent.finish(base)
    assert code == 0, err
    tabs = cli.json("tab", "list")["tabs"]
    assert any({pane, last["pane"]} <= set(tab["panes"]) for tab in tabs)
    cli.text("pane", "close", "--pane", last["pane"])

    newer = cli.json("tab", "new", "--tool", "git")
    base = agent.start("tab", "reopen")
    wait("reopen permission", asked)
    cli.text("tab", "close", "--pane", newer["pane"])
    answer("Allow once")
    code, _, err = agent.finish(base)
    assert code == 0, err
    assert cli.active() == pane
    # The tab of the question came back, and the newer one is still closed.
    assert "files" in tools() and "git" not in tools()
    cli.text("tab", "reopen")
    assert "git" in tools()
    cli.text("tab", "close", "--others", "--keep", "--pane", pane)

    # A tab that opens during the question was not meant.
    old = cli.json("tab", "new", "--tool", "files")["pane"]
    base = agent.start("tab", "close", "--others", "--keep", "--pane", pane)
    wait("close permission", asked)
    new = cli.json("tab", "new", "--tool", "git")["pane"]
    answer("Allow once")
    code, _, err = agent.finish(base)
    assert code == 0, err
    left = [tab["pane"] for tab in cli.json("tab", "list")["tabs"]]
    assert left == [pane, new] and old not in left

    # A tab that got another pane is no longer the same.
    base = agent.start("tab", "close", "--keep", "--pane", new)
    wait("close permission", asked)
    cli.text("pane", "split", "right", "--pane", new)
    answer("Allow once")
    code, _, err = agent.finish(base)
    assert code != 0 and "changed meanwhile" in err, err
    cli.text("tab", "close", "--others", "--keep", "--pane", pane)

    # The pane to split can close during the question.
    target = cli.json("tab", "new", "--tool", "files", "--focus")["pane"]
    split = "dock", "new", "files", "--to", "tab", "--split", "right"
    base = agent.start(*split, "--window", cli.window)
    wait("dock permission", asked)
    cli.text("tab", "close", "--pane", target)
    answer("Allow once")
    code, _, err = agent.finish(base)
    assert code == MISSING and "closed" in err, err

    # So can edits follow that nobody agreed to lose.
    rules(layout="allow", manage="ask")
    file = HOME / "edited.txt"
    file.write_text("one")
    editor = cli.json("tab", "new", "--tool", "editor", "--focus")["pane"]
    cli.text("file", "open", file, "--keep", "--focus")
    # A file behind the one in front counts as opened too.
    behind = HOME / "behind.txt"
    behind.write_text("")
    cli.text("file", "open", behind)
    recent = HOME / ".local/state/gladterm/recent-files.json"
    wait("recent file", lambda: str(behind) in recent.read_text())
    cli.text("pane", "focus", "--pane", pane)
    for later in (True, False):
        cli.text("editor", "insert", "more", "--file", file, "--end")
        base = agent.start("pane", "close", "--discard", "--pane", editor)
        wait("close permission", asked)
        if later:
            cli.text("editor", "insert", "later", "--file", file, "--end")
        answer("Allow once")
        code, _, err = agent.finish(base)
        assert (code != 0) == later and ("changed something" in err) == later, err
    assert file.read_text() == "one"
    rules(layout="ask")

    # A terminal beside a tool starts where the last terminal was at that time.
    folders = [HOME / name for name in ("meant", "later")]
    for folder in folders:
        folder.mkdir()
    meant, later = (cli.json("tab", "new", "--directory", f)["pane"] for f in folders)
    tool = cli.json("tab", "new", "--tool", "files")["pane"]
    cli.text("pane", "focus", "--pane", meant)
    base = agent.start(
        *("pane", "split", "right", "--pane", tool, "--env", "A=1", "--json")
    )
    wait("split permission", asked)
    cli.text("pane", "focus", "--pane", later)
    # Settings for the program need the permission to type too. That question
    # can follow at once.
    done = Path(f"{base}.code")
    while not done.exists():
        if node := button("Allow once"):
            sleep(1)
            node.do_action(0)
        sleep(0.2)
    code, out, err = agent.finish(base)
    assert code == 0, err
    number = json.loads(out)["session"]
    entry = next(s for s in cli.api.call("list")["sessions"] if s["id"] == number)
    assert Path(f"/proc/{entry['pid']}/cwd").resolve() == folders[0], entry
    cli.text("pane", "focus", "--pane", pane)
    cli.text("tab", "close", "--others", "--keep", "--pane", pane)


def replaced_agent(cli, agent, pane):
    """A saved agent that starts again keeps its pane, but not its session.

    The service refuses the old session once it has ended. Until then the window
    has to see that its pane shows another one.
    """
    project = HOME / "saved"
    project.mkdir()
    transcript(
        HOME / f".claude/projects/demo/{SAVED}.jsonl",
        {
            "type": "user",
            "cwd": str(project),
            "sessionId": SAVED,
            "timestamp": "2026-01-03T11:01:00Z",
            "message": {"role": "user", "content": [{"type": "text", "text": "Hi"}]},
        },
    )
    shown = cli.json("agent", "resume", SAVED, "--focus")["pane"]

    def session():
        panes = cli.json("pane", "list")["panes"]
        return next(p for p in panes if p["pane"] == shown)["session"]

    for command in (
        ("cli", "--window", cli.window, "get-text"),
        ("terminal", "copy", "--pane", shown),
    ):
        before = session()
        base = agent.start(*command)
        wait("permission", asked)
        # The pane offers the conversation again only if this is soon enough.
        (HOME / "fail").touch()
        wait("saved agent", lambda: session() is None)
        (HOME / "fail").rename(HOME / "failed")
        x("windowfocus", "--sync", cli.wid, "key", "Return")
        wait("next terminal", lambda old=before: session() not in (None, old))
        answer("Allow once")
        code, out, err = agent.finish(base)
        assert code != 0 and not out, (out, err)
        assert any(
            reason in err
            for reason in ("No session", "terminal changed", "another terminal")
        ), err
    cli.text("pane", "focus", "--pane", pane)
    cli.text("tab", "close", "--others", "--keep", "--pane", pane)


def older_screenshot(cli, agent, pane):
    """The picture shows the view that had the keyboard when the agent asked."""
    folder = HOME / "Pictures/GladTerm"

    def shot(during=None):
        before = set(folder.glob("*.png"))
        command = "cli", "--window", cli.window, "perform", "screenshot.all"
        base = agent.start(*command)
        if during:
            wait("screenshot permission", asked)
            during()
            answer("Allow once")
        code, _, err = agent.finish(base)
        assert code == 0, err
        (path,) = wait("picture", lambda: set(folder.glob("*.png")) - before)
        with Image.open(path) as picture:
            return picture.size

    # Its own terminal needs no permission, as for the other commands.
    own = cli.json("tab", "new", "--attach", agent.session, "--focus")["pane"]
    shot()
    cli.text("tab", "close", "--keep", "--pane", own)

    cli.text("pane", "focus", "--pane", pane)
    cli.text("dock", "show", "files")
    cli.text("dock", "resize", "left", "--size", 240)
    width, _ = shot(lambda: cli.text("dock", "show", "files", "--focus"))
    assert width > 300, width
    cli.text("dock", "hide", "left")
    cli.text("pane", "focus", "--pane", pane)


def no_detour(cli, agent, pane):
    """A shell that an agent types into has the rules of the agent."""
    result = HOME / "detour"
    rules(layout="deny", input="allow")
    # The shell still waits for the key after Escape.
    # A new prompt while the text is sent would refuse it.
    x("key", "Return", "sleep", 1)
    line = f"{APP} terminal list; echo $? > {result}"
    code, _, err = agent.run(
        "cli", "--window", cli.window, "send-text", "--pane-id", pane, line
    )
    assert code == 0, err
    x("key", "Return")
    wait("the command ends", lambda: result.exists() and result.read_text().strip())
    assert result.read_text().strip() == str(DENIED)


def replaced_document(cli, agent, pane):
    rules(input="ask")
    first, second = HOME / "first.txt", HOME / "second.txt"
    cli.text("editor", "show", "--focus")
    x("type", "first")
    wait("first draft", lambda: cli.json("editor", "show", "--untitled")["unsaved"])
    cli.text("pane", "focus", "--pane", pane)
    base = agent.start("editor", "insert", "extra", "--untitled", "--end")
    wait("permission for first draft", asked)
    cli.text("editor", "save-as", first)
    cli.text("editor", "close", first)
    cli.text("editor", "show", "--focus")
    x("type", "second")
    wait("second draft", lambda: cli.json("editor", "show", "--untitled")["unsaved"])
    cli.text("pane", "focus", "--pane", pane)
    answer("Allow once")
    code, _, error = agent.finish(base)
    assert code == FAILED and "editor list" in error, error
    cli.text("editor", "save-as", second)
    assert (first.read_text(), second.read_text()) == ("first", "second")


def settings_open(cli, agent):
    """An edit in the open Settings keeps an answer that came after it opened."""
    rules(layout="ask", permissions=[{"agent": "claude", "level": "read"}])
    cli.text("settings", "open", "permissions")
    remove = "Remove · Claude Code · "
    kept = wait("saved answer", lambda: starting(remove))
    assert ask(agent, "Always allow", "pane", "list")[0] == 0
    wait("the new answer in Settings", lambda: starting("Remove · Codex · "))
    assert kept.do_action(0)
    wait("removed answer", lambda: not starting(remove))
    assert button("Save").do_action(0)

    def saved():
        settings = json.loads((HOME / ".config/gladterm/settings.json").read_text())
        return settings["agent_permissions"]

    wait("saved edit", lambda: all(entry["agent"] != "claude" for entry in saved()))
    assert saved() == [{"agent": "codex", "level": "layout"}]


def exercise(cli):
    claude, codex = Agent(cli.api), Agent(cli.api, "codex")
    # These commands need no answer by default. Ask for them all the same.
    service, window = ("terminal", "list"), ("pane", "list")
    assert claude.run(*service)[0] == 0
    focus, active = x("getwindowfocus"), cli.active()
    # No window shows this terminal, so the pane in use is not its target.
    code, _, err = claude.run("pane", "close", "--keep")
    assert code == USAGE and "--pane" in err, err
    assert cli.active() == active
    rules(layout="ask")

    # A person at the command line is never asked.
    cli.json(*service)
    cli.json(*window)

    for command in (service, window):
        code, _, err = ask(claude, "Deny", *command)
        assert code == DENIED and "denied" in json.loads(err)["error"], err
        code, out, err = ask(claude, "Allow once", *command)
        assert code == 0 and json.loads(out), err

    # Typing goes to the terminal. Neither Enter nor Escape answers.
    base = claude.start(*window)
    wait("question", asked)
    assert all(button(name) for name in ANSWERS)
    x("type", "echo typed")
    x("key", "Return", "Escape")
    wait(
        "typed text",
        lambda: "typed" in "".join(cli.text("cli", "get-text").split("echo typed")[1:]),
    )
    assert asked() and x("getwindowfocus") == focus

    # Two questions appear one after the other.
    other = codex.start(*window)
    sleep(0.5)
    answer_first = wait("first question", lambda: button("Allow for this session"))
    assert answer_first.do_action(0)
    assert claude.finish(base)[0] == 0
    # The window goes on while another program holds up the settings.
    config = HOME / ".config/gladterm"
    folder = os.open(config, os.O_RDONLY)
    fcntl.flock(folder, fcntl.LOCK_EX)
    answer("Always allow")
    assert "codex" not in (config / "settings.json").read_text()
    before = monotonic()
    cli.text(*window)
    waited = monotonic() - before
    os.close(folder)
    assert waited < 0.8, waited  # The lock is tried for a second.
    assert codex.finish(other)[0] == 0

    # The answers last, also for the commands of the service.
    for agent in (claude, codex):
        for command in (service, window):
            assert agent.run(*command)[0] == 0
    saved = json.loads((HOME / ".config/gladterm/settings.json").read_text())
    assert saved["agent_permissions"] == [{"agent": "codex", "level": "layout"}]

    # Everybody sees what applies. The user takes the answers back.
    listed = json.loads(claude.run("permission", "list", "--json")[1])
    levels = {info["level"]: info for info in listed["levels"]}
    assert levels["layout"]["granted"] and levels["layout"]["rule"] == "ask"
    listed = cli.json("permission", "list")
    assert listed["caller"]["agent"] is None
    assert listed["saved"] == [{"agent": "codex", "level": "layout"}]
    session = {"session": claude.session, "agent": "claude", "level": "layout"}
    assert listed["sessions"] == [session]
    # "Always" ends with its entry in Settings, without another command.
    rules(permissions=[])
    for command in (service, window):
        assert ask(codex, "Deny", *command)[0] == DENIED
    cli.text("permission", "revoke")
    assert cli.json("permission", "list")["sessions"] == []
    assert ask(claude, "Deny", *window)[0] == DENIED

    whole_command(cli, claude)
    end_of_a_command(cli, claude)
    small_window(cli, claude)
    keyboard(cli, claude, active)
    x("type", "echo typed")
    older_commands(cli, claude, active)
    pending_tabs(cli, claude, active)
    replaced_agent(cli, claude, active)

    # A rule in Settings wins over all answers.
    rules(layout="deny")
    for command in (service, window):
        code, _, err = codex.run(*command, "--json")
        assert code == DENIED and "does not allow" in json.loads(err)["error"], err
    rules(layout="ask")

    # The question ends with the program that waits for it.
    new = Agent(cli.api, "opencode")
    for command in (service, window):
        base = new.start(*command, app=("timeout", "3", APP))
        wait("question", asked)
        assert new.finish(base)[0] == 124
        wait("no question", lambda: not asked())

    # One answer for the session serves the questions behind it too.
    many = Agent(cli.api, "gemini")
    command = " ".join([str(APP), "pane", "list", "--json"])
    script = f"{command} & first=$!; {command} & wait $! && wait $first"
    base = many.start(script, app=("bash", "-c"))
    answer("Allow for this session")
    code, out, err = many.finish(base)
    assert code == 0 and out.count('"panes"') == 2, (out, err)

    # So does "Always" if it cannot be saved. Later commands ask again.
    cli.text("permission", "revoke")
    settings = HOME / ".config/gladterm/settings.json"
    mode = settings.stat().st_mode
    settings.chmod(0o444)
    base = many.start(script, app=("bash", "-c"))
    answer("Always allow")
    code, out, err = many.finish(base)
    assert code == 0 and out.count('"panes"') == 2, (out, err)
    assert ask(many, "Deny", *window)[0] == DENIED
    settings.chmod(mode)
    assert "gemini" not in settings.read_text()

    # Nobody answers.
    code, _, err = new.finish(new.start(*window, "--json"), timeout=90)
    assert code == DENIED and "did not answer" in json.loads(err)["error"], err
    assert not asked()
    assert x("getwindowfocus") == focus and cli.active() == active
    no_detour(cli, claude, active)
    replaced_document(cli, claude, active)
    settings_open(cli, codex)


if __name__ == "__main__":
    program = HOME / ".local/bin/claude"
    program.parent.mkdir(parents=True, exist_ok=True)
    program.write_text(CLAUDE)
    program.chmod(0o755)
    os.environ["PATH"] = f"{program.parent}:{os.environ['PATH']}"
    bus = accessibility_bus()
    Atspi.init()
    try:
        main(exercise)
    finally:
        Atspi.exit()
        bus.down()
