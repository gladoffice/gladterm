"""Shortcuts of the window with the keyboard in a docked tool."""

from time import sleep

from cli import HOME, main
from editor import keys
from flow import click, title, wait, x


def exercise(cli):
    wid, shell = cli.wid, cli.active()
    source = HOME / "notes.txt"
    source.write_text("one\n")

    def shown(kind):
        views = cli.json("dock", "list")["views"]
        return any(v["name"].split(":")[0] == kind and v["visible"] for v in views)

    def tabs():
        return len(cli.json("tab", "list")["tabs"])

    def edit(find=False):
        cli.json("editor", "show", source, "--focus")
        if find:
            keys("ctrl+f")

    def terminal():
        cli.text("pane", "focus", "--pane", shell)

    def reaches_shell(name):
        x("type", f"touch {HOME / name}")
        x("key", "Return")
        wait(f"{name} typed in the terminal", (HOME / name).exists)

    title(wid, "Session 1")
    cli.json("file", "open", source, "--keep", "--focus")
    commands_from_editor(wid, edit, tabs)

    # The Editor keeps its own keys.
    edit()
    keys("ctrl+End")
    x("type", "two")
    keys("ctrl+a", "Delete", "ctrl+z", "ctrl+shift+z", "ctrl+z", "ctrl+s")
    wait("undo, redo and save", lambda: source.read_text() == "one\ntwo")

    # Git and Inbox take the keyboard. Escape gives it back.
    for key, kind in [("ctrl+shift+g", "git"), ("ctrl+shift+m", "inbox")]:
        terminal()
        keys(key)
        wait(f"{kind} opened", lambda kind=kind: shown(kind))
        x("type", "touch leaked")
        keys("Return", "Escape")
        reaches_shell(f"after-{kind}")
        assert not (HOME / "leaked").exists(), kind
    keys("ctrl+shift+m")
    wait("the shortcut of Inbox hides it", lambda: not shown("inbox"))

    closes_tools(cli, shown, terminal)
    asks_for_unsaved_text(cli, edit, shown, tabs)
    assert source.read_text() == "one\ntwo"

    # Without tabs the Editor still opens a shell.
    cli.json("file", "open", source, "--keep", "--focus")
    terminal()
    keys("ctrl+shift+w")
    title(wid, "Session 2")
    keys("ctrl+shift+w")
    wait("no tabs", lambda: x("getwindowname", wid) == "GladTerm")
    assert shown("editor")
    click(760, 400)
    keys("ctrl+shift+t")
    title(wid, "Session 3")
    reaches_shell("new-tab")


def commands_from_editor(wid, edit, tabs):
    for find in (False, True):
        for key, name in [
            ("ctrl+shift+p", "Command palette"),
            ("ctrl+alt+k", "Keyboard shortcuts"),
            ("ctrl+alt+h", "Help"),
        ]:
            edit(find)
            keys(key)
            title(wid, name)
            keys("Escape")
            title(wid, "Session 2" if find else "Session 1")
        edit(find)
        if not find:
            keys("ctrl+shift+t")
            title(wid, "Session 2")
            continue
        keys("ctrl+Tab")
        title(wid, "Session 1")
    assert tabs() == 2


def closes_tools(cli, shown, terminal):
    """Ctrl+Shift+W closes the tool with the keyboard and no terminal."""

    def sessions():
        return [tab["sessions"] for tab in cli.json("tab", "list")["tabs"]]

    before = sessions()
    for key, kind in [
        ("ctrl+shift+m", "inbox"),
        ("ctrl+shift+o", "sessions"),
        ("ctrl+shift+b", "files"),
        ("ctrl+shift+g", "git"),
    ]:
        terminal()
        keys(key)
        wait(f"{kind} opened", lambda kind=kind: shown(kind))
        keys("ctrl+shift+w")
        wait(f"{kind} closed", lambda kind=kind: not shown(kind))
        assert sessions() == before, kind


def asks_for_unsaved_text(cli, edit, shown, tabs):
    count = tabs()
    for answer in (["Escape"], ["Left", "Return"]):
        edit()
        x("type", "unsaved")
        keys("ctrl+f", "ctrl+shift+w")
        title(cli.wid, "Unsaved changes")
        # The question blocks the commands of the window.
        keys("ctrl+shift+t")
        sleep(0.3)
        assert tabs() == count
        title(cli.wid, "Unsaved changes")
        keys(*answer)
        title(cli.wid, "Session 1")
        assert shown("editor") == (answer == ["Escape"])
    assert tabs() == count


if __name__ == "__main__":
    main(exercise)
