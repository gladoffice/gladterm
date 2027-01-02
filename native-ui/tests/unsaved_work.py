"""Nothing unsaved goes without an answer, also if it changes behind a question."""

import json
import os
import subprocess as sp
from contextlib import contextmanager
from pathlib import Path

from acp_fixture import chat, desktop, typing
from cli import APP, FAILED, HOME, Cli, main
from closing import click_end, review_ready
from editor import check_kept_draft, keys
from file_edit import question
from flow import (
    ROOT,
    at_rest,
    discard_settings,
    return_to_main,
    screen,
    settings_window,
    title,
    visible_windows,
    wait,
    window_name,
    x,
)
from harness import plugin
from sessions import close_window
from workspace import send

WORK = HOME.resolve() / "work"
GATE = HOME / "gate"

# A host that does not answer until the test lets the connection fail.
SSH = f"""#!/bin/sh
while [ ! -e '{GATE}' ]; do sleep 0.1; done
exit 255
"""


def edit(cli, file, window):
    """Change a file in the Editor of a window, but not on the disk."""
    here = ("--window", window)
    cli.json("file", "open", file, "--keep", *here)
    cli.json("editor", "show", file, "--focus", *here)
    cli.text("pane", "focus", "--pane", 1, *here)
    cli.json("editor", "replace", "old", "new", "--file", file, *here)


def exercise(cli):
    WORK.mkdir()
    another_document(cli)
    closed_document(cli)
    shared_document(cli)
    host_form(cli)
    settings_edits(cli)
    settings_close(cli)
    settings_form(cli)
    last_window(cli)


def another_document(cli):
    """A command shows another file while the question about one is open."""
    here = ("--window", cli.window)
    a, b = WORK / "a.txt", WORK / "b.txt"
    for file in (a, b):
        file.write_text("old\n")
    editor = cli.json("tab", "new", "--tool", "editor", "--focus")
    for file in (a, b):
        edit(cli, file, cli.window)
    cli.json("editor", "show", a, "--focus", *here)
    keys("ctrl+shift+w")
    title(cli.wid, "Unsaved changes")
    asked = wait("question", question)
    cli.json("editor", "show", b, *here)
    keys("Return")
    wait("the file in the question saved", lambda: a.read_text() == "new\n")
    wait("question about the other one", lambda: question() not in (False, asked))
    assert b.read_text() == "old\n"
    keys("Escape")
    assert cli.json("editor", "show", b, *here)["unsaved"]
    cli.text("tab", "close", "--discard", "--pane", editor["pane"], *here)


def closed_document(cli):
    """Commands save and close the file in the question. Save writes no other one."""
    here = ("--window", cli.window)
    a, b = WORK / "gone.txt", WORK / "stays.txt"
    for file in (a, b):
        file.write_text("old\n")
    editor = cli.json("tab", "new", "--tool", "editor", "--focus")
    for file in (a, b):
        edit(cli, file, cli.window)
    cli.json("editor", "show", a, "--focus", *here)
    keys("ctrl+shift+w")
    title(cli.wid, "Unsaved changes")
    cli.json("editor", "save", a, *here)
    cli.text("editor", "close", a, *here)
    at_rest((200, 376, 690, 420))  # The question no longer has its file.
    asked = wait("question", question)
    keys("Return")
    wait("question about the other one", lambda: question() not in (False, asked))
    assert b.read_text() == "old\n"
    keys("Escape")
    assert cli.json("editor", "show", b, *here)["unsaved"]
    cli.text("tab", "close", "--discard", "--pane", editor["pane"], *here)


def shared_document(cli):
    """The other window with the file closes behind the question of this one."""
    file = WORK / "shared.txt"
    file.write_text("old\n")
    other = cli.json("window", "new", "--window", cli.window)["window"]
    edit(cli, file, cli.window)
    cli.json("file", "open", file, "--keep", "--window", other)
    cli.json("editor", "show", file, "--focus", "--window", other)
    wait(
        "edits in both windows",
        lambda: cli.json("editor", "show", file, "--window", other)["unsaved"],
    )
    x("windowfocus", "--sync", cli.wid)
    close_window(cli.wid)
    title(cli.wid, "Close window")
    cli.text("window", "close", "--keep", "--window", other)
    keys("Return")  # Keep running
    title(cli.wid, "Unsaved changes")
    keys("Escape")
    here = ("--window", cli.window)
    assert cli.json("editor", "show", file, *here)["unsaved"]
    # The question showed the file, and no command discards it under the keyboard.
    cli.text("pane", "focus", "--pane", 1, *here)
    cli.json("editor", "revert", file, "--discard", *here)


def host_form(cli):
    """A failed connection and a restart leave a host that is being entered."""
    here = ("--window", cli.window)

    def hosts():
        cli.text("settings", "open", "hosts", *here)
        return settings_window(cli.wid, "GladTerm · Hosts")

    hosts()
    x("type", "slow")
    x("key", "Return", "Return")
    wait("connection", lambda: cli.json("window", "get", *here)["blocked"])
    other = cli.json("window", "new", *here)["window"]
    cli.text("settings", "open", "hosts", "--window", other)
    settings_window(cli.wid, "GladTerm · Hosts")
    x("type", "unfinished")
    GATE.touch()
    wait("failure", lambda: not cli.json("window", "get", *here)["blocked"])
    x("sleep", 0.5)
    settings_window(cli.wid, "GladTerm · Hosts")
    check_kept_draft("unfinished")
    assert "edits" in cli.fails(FAILED, "restart", "window", *here)
    x("key", "ctrl+a", "BackSpace", "Escape")
    cli.text("window", "close", "--keep", "--window", other)


def settings_edits(cli):
    """Settings goes with the last window, but not its edits."""
    here = ("--window", cli.window)
    cli.text("settings", "open", "hosts", *here)
    settings_window(cli.wid, "GladTerm · Hosts")
    x("type", "unfinished")
    error = cli.fails(FAILED, "window", "close", "--keep", *here)
    assert "Settings" in error, error
    close_window(cli.wid)
    x("sleep", 0.5)
    settings_window(cli.wid, "GladTerm · Hosts")
    check_kept_draft("unfinished")
    # Neither closing Settings nor a Save on another page takes the host along.
    for leave in (["Escape"], ["ctrl+1", "sleep", 0.3, "key", "ctrl+s"]):
        x("key", *leave, "sleep", 0.5)
        settings_window(cli.wid, "GladTerm · Hosts")
        check_kept_draft("unfinished")
    x("key", "ctrl+a", "BackSpace", "Escape")
    return_to_main(cli.wid)


def settings_close(cli):
    """Settings itself does not close with an edited agent or JSON file."""
    here = ("--window", cli.window)

    def settings(page):
        cli.text("settings", "open", page, *here)
        name = "Keyboard shortcuts" if page == "keys" else "Settings"
        return settings_window(cli.wid, f"GladTerm · {name}")

    def stays(child, text):
        x("sleep", 0.5)
        assert child in visible_windows(cli.wid)
        x("windowfocus", "--sync", child)
        check_kept_draft(text)

    child = settings("acp")
    x("type", "unfinished")
    x("key", "Escape")
    stays(child, "unfinished")
    close_window(child)
    stays(child, "unfinished")
    # A dialog on another page shows the reason itself.
    settings("keys")
    x("key", "alt+shift+r", "sleep", 0.4)

    def reddish():
        colors = screen().getcolors(1 << 20)
        return sum(n for n, (r, _, b) in colors if r > 240 and r - b > 60)

    before = reddish()
    close_window(child)
    wait("reason", lambda: reddish() > before + 20)
    assert child in visible_windows(cli.wid)
    x("key", "Escape", "sleep", 0.3)
    # Without one, this returns to the form.
    x("key", "Escape")
    stays(child, "unfinished")
    x("mousemove", 262, 725, "click", 1, "sleep", 0.3)  # Discard
    x("key", "Escape")
    return_to_main(cli.wid)

    child = settings("keys")
    x("mousemove", 804, 131, "click", 1, "sleep", 0.5)
    x("key", "ctrl+a")
    x("type", "unfinished")
    close_window(child)
    stays(child, "unfinished")
    x("key", "Escape", "sleep", 0.3)  # Discard the JSON only.
    assert child in visible_windows(cli.wid)
    close_window(child)
    return_to_main(cli.wid)


def settings_form(cli):
    """Settings asks before it closes with changes in its form."""
    here = ("--window", cli.window)
    file = HOME / ".config/gladterm/settings.json"

    def pasting():
        return json.loads(file.read_text()).get("right_click_copy_paste", False)

    def toggle():
        x("key", "ctrl+3", "sleep", 0.3, "key", "Tab", "Tab", "space", "sleep", 0.2)

    def form():
        cli.text("settings", "open", "terminal", *here)
        child = settings_window(cli.wid, "GladTerm · Settings")
        x("sleep", 0.5)
        return child

    def asked(child, leave):
        """The question darkens the window, which stays."""

        def corner():
            return screen().getpixel((190, 600))

        before = corner()
        leave()
        wait("question", lambda: corner() != before)
        x("sleep", 0.3)
        assert child in visible_windows(cli.wid)
        return lambda: wait("no question", lambda: corner() == before)

    def escape():
        x("key", "Escape")

    cli.text("settings", "set", "right_click_copy_paste=false", *here)
    before = file.read_bytes()

    # No change, and one that is taken back.
    form()
    escape()
    return_to_main(cli.wid)
    child = form()
    toggle()
    x("key", "space", "sleep", 0.2)
    close_window(child)
    return_to_main(cli.wid)

    # Cancel keeps the change. The other ways to close ask as well.
    child = form()
    toggle()
    gone = asked(child, escape)
    screen().save("native-ui/target/settings-unsaved.png")
    # The repeats of a held key answer nothing.
    x("keydown", "Tab", "sleep", 0.8, "keyup", "Tab")  # To Cancel
    x("key", "Return")
    gone()
    # The second half of a double click on Close is no answer.
    gone = asked(child, lambda: x("mousemove", 921, 132, "click", "--repeat", 2, 1))
    escape()
    gone()
    gone = asked(child, lambda: close_window(child))
    close_window(child)
    x("sleep", 0.3)
    assert child in visible_windows(cli.wid)
    escape()
    gone()
    assert file.read_bytes() == before
    assert "Settings" in cli.fails(FAILED, "window", "close", "--keep", *here)
    settings_window(cli.wid)
    discard_settings(cli.wid)
    assert file.read_bytes() == before

    # Cancel beside Save drops the change at once.
    form()
    toggle()
    x("mousemove", 818, 725, "click", 1)
    return_to_main(cli.wid)
    assert file.read_bytes() == before

    # A plugin starts in the main window, after the answer.
    plugin("install", ROOT / "plugins/length.chat.lua")
    child = form()
    toggle()
    x("key", "ctrl+8", "sleep", 1)
    active = cli.active()
    asked(child, lambda: x("key", "Return"))
    assert cli.active() == active
    x("key", "Left", "Return")
    return_to_main(cli.wid)
    wait("plugin", lambda: cli.active() != active)
    cli.text("tab", "close", "--end", "--pane", cli.active(), *here)
    assert file.read_bytes() == before

    # A busy main window comes first. Nothing is asked in vain.
    def rename():
        x("windowfocus", "--sync", cli.wid, "key", "ctrl+shift+r")
        wait("Rename tab", lambda: window_name(cli.wid) == "GladTerm · Rename tab")

    def renamed():
        x("windowfocus", "--sync", cli.wid, "key", "Escape")
        wait("no panel", lambda: window_name(cli.wid) != "GladTerm · Rename tab")

    child = form()
    toggle()
    x("key", "ctrl+8", "sleep", 1)
    rename()
    x("windowraise", child, "windowfocus", "--sync", child, "sleep", 0.3)
    calm = screen().getpixel((190, 600))
    x("key", "Return", "sleep", 0.6)
    assert screen().getpixel((190, 600)) == calm
    renamed()
    # It can also get busy during the question. Discard still drops the change.
    x("windowraise", child, "windowfocus", "--sync", child, "sleep", 0.3)
    asked(child, lambda: x("key", "Return"))
    rename()
    x("windowraise", child, "windowfocus", "--sync", child, "sleep", 0.3)
    x("key", "Left", "Return", "sleep", 0.6)
    assert child in visible_windows(cli.wid)
    renamed()
    close_window(child)
    return_to_main(cli.wid)
    assert file.read_bytes() == before

    # The typed name of a theme counts, an open dialog alone does not.
    cli.text("settings", "open", "appearance", *here)
    child = settings_window(cli.wid, "GladTerm · Settings")
    x("sleep", 0.5, "key", "alt+8", "sleep", 0.3, "key", "Return", "sleep", 0.3)
    x("type", "Mine")
    error = cli.fails(FAILED, "restart", "window")
    assert "edits" in error, error
    close_window(child)
    x("sleep", 0.5)
    assert child in visible_windows(cli.wid)
    x("windowfocus", "--sync", child)
    check_kept_draft("Mine")
    escape()
    x("sleep", 0.3, "key", "alt+8", "sleep", 0.3, "key", "Return", "sleep", 0.3)
    close_window(child)
    return_to_main(cli.wid)
    assert file.read_bytes() == before

    # Save refuses a font that is not complete. The form keeps it.
    child = form()
    x("key", "ctrl+2", "sleep", 0.5, "key", "ctrl+a")
    x("type", "No such font")
    gone = asked(child, lambda: close_window(child))
    x("key", "Return", "sleep", 0.5)
    assert child in visible_windows(cli.wid)
    assert file.read_bytes() == before
    escape()
    gone()
    check_kept_draft("No such font")
    discard_settings(cli.wid)

    for save in (["Return"], ["ctrl+s"]):
        expected = not pasting()
        child = form()
        toggle()
        asked(child, escape)
        x("key", *save)
        return_to_main(cli.wid)
        assert pasting() == expected


def last_window(cli):
    """The window takes no more text once the command that closes it answered."""
    file = WORK / "late.txt"
    file.write_text("old\n")
    here = ("--window", cli.window)
    cli.json("file", "open", file, "--keep", *here)
    cli.json("editor", "show", file, "--focus", *here)
    # A changed source of Settings keeps the window, an unchanged one does not.
    cli.text("settings", "open", "hosts", *here)
    settings_window(cli.wid, "GladTerm · Hosts")
    x("mousemove", 804, 131, "click", 1, "sleep", 0.5)
    x("type", "x")
    assert "Settings" in cli.fails(FAILED, "window", "close", "--keep", *here)
    x("key", "ctrl+z", "sleep", 0.2)
    cli.text("window", "close", "--keep", *here)
    late = cli.result("editor", "insert", "late", "--file", file, *here)
    assert late.returncode, late.stdout


@contextmanager
def reading(note):
    """The block runs while what closes waits for the note of its agent, which
    happens before a session ends and before the layout of a window is saved."""

    def reader():
        try:
            return os.open(note, os.O_WRONLY | os.O_NONBLOCK)
        except OSError:
            return None  # Nobody reads yet.

    writer = wait("a reader of the note", reader)
    try:
        yield
    finally:
        note.unlink()
        os.close(writer)


def text_while_closing(api, wid):
    """The user answered, but text arrives before anything is gone."""
    cli = Cli(api, wid)
    wait("shell", lambda: typing(api))
    send('"$GLADTERM_TEST_CLI" inline kimi --acp -- acp')
    wait("Chat", chat)
    [session] = api.call("list")["sessions"]
    shell = session["pid"]
    [helper] = Path(f"/proc/{shell}/task/{shell}/children").read_text().split()
    variables = Path(f"/proc/{helper}/environ").read_text().split("\0")
    [events] = [v for v in variables if v.startswith("GLADTERM_EVENT_DIR=")]
    note = Path(events.partition("=")[2]) / "conversation.json"

    def close():
        """Each question comes once."""
        close_window(wid)
        title(wid, "Unsaved drafts")
        keys("Tab", "Return")  # Discard
        title(wid, "Close window")
        wait("close choices", review_ready)

    def type_text():
        keys("Right")
        x("type", "x")
        x("sleep", 0.3)

    def command(*args, meanwhile=type_text):
        """Work on while the command waits. Then it has to refuse."""
        os.mkfifo(note)
        line = [APP, *args, "--window", str(cli.window)]
        with sp.Popen(line, stderr=sp.PIPE, text=True) as process:
            with reading(note):
                meanwhile()
            error = process.communicate(timeout=30)[1]
        assert process.returncode == FAILED, (process.returncode, error)
        return error

    def draft(text):
        cli.text("agent", "draft", text, "--replace", "--session", session["id"])

    def runs():
        now = next(s for s in api.call("list")["sessions"] if s["id"] == session["id"])
        return now["pid"] == session["pid"] and now["exit"] is None

    note.unlink(missing_ok=True)
    pane = str(cli.active())
    error = command("pane", "close", "--end", "--force", "--pane", pane)
    assert "wrote a message" in error, error
    assert runs()
    check_kept_draft("x")

    # End in the question of the window.
    close()
    os.mkfifo(note)
    click_end()
    with reading(note):
        draft("first")
    title(wid, "Session 1")
    x("sleep", 0.5)
    assert runs()
    check_kept_draft("first")

    # Keep running
    close()
    os.mkfifo(note)
    keys("Return")
    with reading(note):
        title(wid, "Closing")
        draft("second")
    title(wid, "Unsaved drafts")
    keys("Escape")
    check_kept_draft("second")

    error = command("window", "close", "--keep", "--discard")
    assert "stays open" in error, error
    check_kept_draft("secondx")

    def another_tab():
        made.append(cli.json("tab", "new", "--", "/bin/sleep", "600"))

    # The saved layout would not have the new tab.
    made = []
    error = command("window", "close", "--keep", "--discard", meanwhile=another_tab)
    assert "stays open" in error, error
    cli.text("tab", "close", "--end", "--pane", made[0]["pane"])

    # Without new text nothing asks again. The layout is saved with a new tab.
    close()
    os.mkfifo(note)
    keys("Return")
    with reading(note):
        title(wid, "Closing")
        another_tab()
    wait(
        "window closed",
        lambda: not any(s["controlled"] for s in api.call("list")["sessions"]),
    )
    layout = json.loads((HOME / ".local/state/gladterm/last-window.json").read_text())
    kept = {tab["id"] for tab in layout["tabs"]}
    assert kept == {session["id"], made[1]["session"]}, layout["tabs"]


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    programs = Path.home() / "bin"
    programs.mkdir()
    (programs / "ssh").write_text(SSH)
    (programs / "ssh").chmod(0o700)
    os.environ["PATH"] = f"{programs}:{os.environ['PATH']}"
    main(exercise, keep=False)
    # The next window starts without the tabs of this one.
    (HOME / ".local/state/gladterm/last-window.json").unlink(missing_ok=True)
    # Only a window of a normal start saves its layout.
    with desktop("unsaved-work", start=()) as (_, api, wid):
        text_while_closing(api, wid)
