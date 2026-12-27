"""Shortcuts of the window with the keyboard in a docked tool."""

import subprocess as sp
from time import sleep

import classic
from builtin_views import text_at
from cli import FAILED, HOME, main
from editor import check_kept_draft, keys
from flow import (
    at_rest,
    click,
    notifications_closed,
    open_notifications,
    screen,
    title,
    wait,
    x,
)
from sessions import close_window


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

    # Git and the list of notifications take the keyboard. Escape gives it back.
    terminal()
    keys("ctrl+shift+g")
    wait("Git opened", lambda: shown("git"))
    x("type", "touch leaked")
    keys("Return", "Escape")
    reaches_shell("after-git")
    # The shortcut that opened the list closes it as well.
    for number, key in enumerate(("Escape", "ctrl+shift+m")):
        open_notifications()
        x("type", "touch leaked")
        keys("Return", key)
        notifications_closed()
        reaches_shell(f"after-notifications-{number}")
    assert not (HOME / "leaked").exists()

    closes_tools(cli, shown, terminal)
    loses_its_field(cli, shown, terminal)
    asks_for_a_commit_message(cli, shown)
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


def sessions(cli):
    return [tab["sessions"] for tab in cli.json("tab", "list")["tabs"]]


def closes_tools(cli, shown, terminal):
    """Ctrl+Shift+W closes the tool with the keyboard and no terminal."""
    before = sessions(cli)
    for key, kind in [
        ("ctrl+shift+o", "sessions"),
        ("ctrl+shift+b", "files"),
        ("ctrl+shift+g", "git"),
    ]:
        terminal()
        keys(key)
        wait(f"{kind} opened", lambda kind=kind: shown(kind))
        keys("ctrl+shift+w")
        wait(f"{kind} closed", lambda kind=kind: not shown(kind))
        assert sessions(cli) == before, kind


def loses_its_field(cli, shown, terminal):
    """Another folder removes the filter of Files while it has the keyboard."""
    folder = HOME.resolve() / "moved"
    folder.mkdir()
    before = sessions(cli)
    terminal()
    keys("ctrl+shift+b")
    wait("Files opened", lambda: shown("files"))
    cli.json("file", "follow", "active")
    keys("ctrl+f")
    x("type", "a")
    cli.text("terminal", "send", f"cd {folder}", "--enter", "--session", 1)
    wait(
        "Files followed the terminal",
        lambda: any(
            view["folder"] == str(folder) and not view["loading"]
            for view in cli.json("file", "views")["views"]
        ),
    )
    at_rest()  # The keyboard leaves the filter when the window draws the folder.
    keys("ctrl+shift+w")
    wait("Files closed", lambda: not shown("files"))
    assert sessions(cli) == before


def asks_for_a_commit_message(cli, shown):
    def focus_message():
        wait(
            "message field",
            lambda: screen().getpixel((180, 756)) == classic.UI["input"],
        )
        click(75, 756)

    repo = HOME.resolve() / "repo"
    repo.mkdir()
    (repo / "a.txt").write_text("one\n")
    user = ("-c", "user.name=Demo", "-c", "user.email=demo@example.org")
    for command in (["init", "-q"], ["add", "."], ["commit", "-qm", "base"]):
        sp.run(["git", *user, *command], cwd=repo, check=True, timeout=5)
    (repo / "a.txt").write_text("two\n")
    before = sessions(cli)
    cli.json("git", "history", "--directory", repo, "--focus")
    wait("commit listed", lambda: text_at((49, 735, 95, 766)))
    click(286, 658)  # Source Control
    focus_message()
    x("type", "Draft")
    # Commands never lose it silently, in a dock or in a tab.
    assert "commit message" in cli.fails(FAILED, "window", "close", "--keep")
    (git,) = [
        view["name"]
        for view in cli.json("dock", "list")["views"]
        if view["name"].startswith("git:")
    ]
    cli.json("dock", "move", git, "tab", "--focus")
    pane = cli.active()
    assert "commit message" in cli.fails(FAILED, "pane", "close", "--pane", pane)
    assert "commit message" in cli.fails(FAILED, "tab", "close", "--pane", pane)
    cli.json("dock", "move", git, "bottom", "--focus")
    wait("Git back in its dock", lambda: sessions(cli) == before and shown("git"))
    focus_message()
    here = ("--window", cli.window)
    assert "Commit message" in cli.fails(FAILED, "restart", "window", *here)
    reset = cli.fails(FAILED, "layout", "reset", "--yes", *here)
    assert "Commit message" in reset
    middle = (311, 394, 612, 477)
    before_question = screen().crop(middle).tobytes()
    close_window(cli.wid)
    wait("question of the window", lambda: text_at(middle))
    keys("Escape")
    for answer in (["Escape"], ["Tab", "Return"]):
        wait(
            "question closed",
            lambda: screen().crop(middle).tobytes() == before_question,
        )
        check_kept_draft("Draft")
        keys("ctrl+shift+w")
        wait("question", lambda: text_at(middle))
        assert shown("git")
        keys(*answer)
    wait("Git closed", lambda: not shown("git"))
    assert sessions(cli) == before


def asks_for_unsaved_text(cli, edit, shown, tabs):
    count = tabs()
    name = x("getwindowname", cli.wid)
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
        wait("no question", lambda: x("getwindowname", cli.wid) == name)
        assert shown("editor") == (answer == ["Escape"])
    assert tabs() == count


if __name__ == "__main__":
    main(exercise)
