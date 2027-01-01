"""Bookmarks of folders and files: the button, the lists and a restart."""

import json

from cli import APP, HOME, main
from editor import keys
from flow import at_rest, capture, click, screen, wait, x

WORK = HOME.resolve() / "work"
SAVED = HOME / ".local/state/gladterm/bookmarks.json"
HISTORY = SAVED.with_name("recent-files.json")
# The end of the address of Files, and the address of Editor.
BUTTON, EDITOR = (200, 143), (450, 110)


def saved(kind):
    """The bookmarks as name and own name."""
    marks = json.loads(SAVED.read_bytes())[kind] if SAVED.exists() else []
    return [(mark["path"].rsplit("/", 1)[1], mark.get("name")) for mark in marks]


def listed(kind, *expected):
    wait(f"{kind}: {expected}", lambda: saved(kind) == list(expected))


def address(cli, path):
    wait(
        f"Files in {path}",
        lambda: cli.json("file", "views")["views"][0]["folder"] == str(path),
    )


def folder(cli, path):
    cli.text("file", "folder", path)
    address(cli, path)
    x("sleep", 0.5)


def in_editor(cli, path):
    documents = cli.json("editor", "list")["documents"]
    return any(d["visible"] and d["path"] == str(path) for d in documents)


def open_menu(at=(28, 143)):
    x("sleep", 0.5)
    click(*at)
    x("sleep", 0.8)  # The service lists its sessions.
    at_rest()


def setup(cli):
    for name in ("shop", "lib"):
        (WORK / name).mkdir(parents=True)
    for name in ("first.rs", "second.rs"):
        (WORK / name).write_text(f"// {name}\n")
    cli.text("dock", "show", "files")
    cli.text("dock", "resize", "left", "--size", 252)


def change(cli):
    setup(cli)

    def toggle():
        cli.text("cli", "--window", cli.window, "perform", "bookmark.toggle")

    # In this narrow pane the button comes with the pointer and stays once filled.
    def filled():
        colors = screen().crop((189, 132, 212, 154)).getcolors(1000)
        return sum(n for n, (r, g, b) in colors if b - r > 90 and g > 190) > 30

    folder(cli, WORK / "shop")
    x("mousemove", 600, 500)
    capture("bookmark-narrow")
    x("mousemove", 120, 143)
    capture("bookmark-hover")
    x("mousemove", 232, 143, "sleep", 0.3)  # Folder actions, on the other side.
    click(*BUTTON)
    listed("folders", ("shop", None))
    x("mousemove", 600, 500)
    wait("filled button", filled)
    capture("bookmark-filled")
    click(*BUTTON)
    listed("folders")
    x("mousemove", 600, 500)
    wait("button gone", lambda: not filled())
    for name in ("shop", "lib"):
        folder(cli, WORK / name)
        toggle()
        wait(f"bookmark of {name}", lambda name=name: (name, None) in saved("folders"))

    # The button is about the open folder, not about what the user types.
    wait("filled button", filled)
    click(110, 143)
    x("type", "x")
    wait("no button for another path", lambda: not filled())
    keys("Escape", "Escape")
    wait("button again", filled)

    # The first row is shop. The keys ask for a name.
    open_menu()
    keys("Down", "Right", "Return")
    x("sleep", 0.5)
    keys("ctrl+a")
    x("type", "Work")
    capture("bookmark-rename")
    keys("Return")
    listed("folders", ("shop", "Work"), ("lib", None))

    # The list stays open to move a row again. The cursor goes along.
    open_menu()
    keys("Down", "Menu", "Down", "Return")
    listed("folders", ("lib", None), ("shop", "Work"))
    x("sleep", 0.3)
    keys("Menu", "Down", "Return")
    listed("folders", ("shop", "Work"), ("lib", None))
    x("sleep", 0.3)
    # The same with the pointer, on lib.
    x("mousemove", 120, 255, "click", 3, "sleep", 0.3)
    capture("bookmark-actions")
    click(460, 282)  # Move up
    listed("folders", ("lib", None), ("shop", "Work"))
    x("sleep", 0.3)
    x("mousemove", 120, 255, "click", 3, "sleep", 0.3)
    click(460, 282)
    listed("folders", ("shop", "Work"), ("lib", None))
    keys("Escape")

    # A bookmark goes along with a rename. What another program removes stays.
    cli.text("file", "rename", WORK / "shop", "store")
    listed("folders", ("store", "Work"), ("lib", None))
    folder(cli, WORK)
    (WORK / "lib").rmdir()
    open_menu()
    capture("bookmark-missing")

    def brightest(y):
        return screen().crop((20, y - 10, 70, y + 10)).convert("L").getextrema()[1]

    wait("gray row of lib", lambda: brightest(249) < brightest(217) - 40)
    keys("Escape", "Escape")
    listed("folders", ("store", "Work"), ("lib", None))

    # Files have a list of their own.
    for name in ("first.rs", "second.rs"):
        cli.text("file", "open", WORK / name, "--focus")
        x("sleep", 0.8)
        toggle()
        wait(f"bookmark of {name}", lambda name=name: (name, None) in saved("files"))
    open_menu(EDITOR)
    capture("bookmark-files")
    keys("ctrl+a")
    x("type", "FIRST")
    x("sleep", 0.3)
    keys("Down", "Return")
    wait(
        "first.rs in Editor",
        lambda: in_editor(cli, WORK / "first.rs"),
    )
    # The right button takes the keys to its row, away from Clear history.
    open_menu(EDITOR)
    keys("Up")
    x("mousemove", 400, 225, "click", 3, "sleep", 0.3)
    keys("Return")
    x("sleep", 0.5)
    keys("ctrl+a")
    x("type", "Second")
    keys("Return")
    listed("files", ("first.rs", None), ("second.rs", "Second"))
    assert len(json.loads(HISTORY.read_bytes())) == 2
    open_menu(EDITOR)
    keys("Down", "Right", "Up", "Return")
    listed("files", ("second.rs", "Second"))
    x("sleep", 0.3)
    keys("Up", "Return")  # Clear history
    wait("empty history", lambda: json.loads(HISTORY.read_bytes()) == [])
    listed("files", ("second.rs", "Second"))


def restarted(cli):
    """The first bookmark is there in a new window of a new service."""
    cli.text("dock", "show", "files")
    folder(cli, HOME.resolve())
    open_menu()
    keys("Down", "Return")
    wait(
        "bookmarked folder",
        lambda: cli.json("file", "views")["views"][0]["folder"] == str(WORK / "store"),
    )
    listed("folders", ("store", "Work"), ("lib", None))


def save(**marks):
    SAVED.write_text(json.dumps({"folders": [], "files": []} | marks))


def edited(cli):
    """What the file holds can change between two looks at it."""
    shop = WORK / "shop"
    shop.mkdir()
    cli.text("dock", "show", "files")
    folder(cli, HOME.resolve())

    # The first two rows look the same. The keys stay on the one that moves.
    work = {"path": str(WORK), "name": "shop"}
    marks = [work, {"path": str(shop)}, {"path": str(WORK / "store")}]
    save(folders=marks)
    open_menu()
    capture("bookmark-same-names")
    keys("Down", "Menu", "Down", "Return")
    listed("folders", ("shop", None), ("work", "shop"), ("store", None))
    x("sleep", 0.3)
    keys("Return")
    address(cli, WORK)
    open_menu()
    keys("Down", "Down", "Menu", "Down", "Down", "Return")
    listed("folders", ("shop", None), ("store", None), ("work", "shop"))
    x("sleep", 0.3)
    keys("Up", "Return")
    address(cli, WORK / "store")

    # A press belongs to its row, also if another one is there at the release.
    for name in ("one", "three"):
        (WORK / name).mkdir()
    folder(cli, HOME.resolve())
    save(folders=[{"path": str(WORK / name)} for name in ("one", "two", "three")])
    open_menu()
    x("mousemove", 120, 249, "mousedown", 1)
    cli.text("file", "rename", WORK / "one", "two")
    listed("folders", ("two", None), ("three", None))
    x("sleep", 0.5, "mouseup", 1, "sleep", 0.5)
    address(cli, HOME.resolve())
    keys("Escape", "Escape")
    (WORK / "two").rmdir()

    # A file takes only its own bookmark along.
    gone = [{"path": str(WORK / name)} for name in ("one", "two")]
    save(folders=gone, files=gone[:1])
    (WORK / "one").touch()
    cli.text("file", "rename", WORK / "one", "two")
    listed("files", ("two", None))
    listed("folders", ("one", None), ("two", None))

    # The recent files still come when another program removes the last bookmark.
    for name in ("first.rs", "second.rs"):
        cli.text("file", "open", WORK / name, "--focus")
        x("sleep", 0.8)
    open_menu(EDITOR)
    keys("Escape", "Escape")
    save()
    open_menu(EDITOR)
    keys("Down", "Return")
    wait("first.rs from the history", lambda: in_editor(cli, WORK / "first.rs"))


if __name__ == "__main__":
    assert APP.exists()
    main(change)
    main(restarted)
    main(edited)
    print("Bookmarks were added, named, moved, followed, kept and opened again.")
