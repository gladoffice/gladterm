"""The folder row of Files and Git changes the project of both together."""

import subprocess as sp

import classic
from builtin_views import text_at
from cli import HOME, main
from editor import clipboard, keys
from flow import (
    at_rest,
    capture,
    click,
    count,
    focused,
    screen,
    search_window,
    terminal_active,
    title,
    wait,
    x,
)
from navigation_scope import git, repository, staged
from workspace import send

WORK = HOME.resolve() / "work"
# The button in Files, the path in Git.
FILES, GIT = (28, 143), (591, 651)


def exercise(cli):
    def view(kind):
        return cli.json(kind, "views")["views"][0]

    def shows(kind, folder, follow):
        def ready():
            info = view(kind)
            return (info["folder"], info["follow"]) == (str(folder), follow)

        wait(f"{kind} {follow} in {folder.name}", ready)

    def open_menu(line):
        x("sleep", 0.6)  # A command returns before the window shows its result.
        if line:
            click(*line)
        else:
            click(120, 500)  # An empty part of the pane in the left dock.
            x("sleep", 0.4)
            keys("ctrl+l")
        x("sleep", 0.8)  # The service lists its sessions.
        at_rest()

    def choose(line, *names):
        open_menu(line)
        keys(*names)

    def draft():
        click(200, 748)  # Below the note that the repository is held.
        # An empty clipboard would end the wait for a copy.
        sp.run(["xclip", "-selection", "clipboard"], input=b"-", check=True)
        keys("ctrl+a", "ctrl+c")
        return clipboard()

    shop, lib, plain = WORK / "shop", WORK / "lib", WORK / "plain"
    for folder in (shop, lib):
        repository(folder)
        (folder / "a.txt").write_text("changed\n")
        git(folder, "branch", "-m", "feature/a-long-branch-name")
    plain.mkdir()

    wait("first shell", terminal_active)
    cli.text("dock", "show", "files")
    cli.text("dock", "show", "git")
    cli.text("dock", "resize", "bottom", "--size", 310)
    cli.text("dock", "resize", "left", "--size", 252)
    for folder in (lib, shop):
        cli.text("file", "folder", folder)
        shows("git", folder, "auto")
    # The address keeps its place beside a long branch and the marks of changes.
    # Two rows of pixels above its text show the width of the field.
    wait(
        "room for the address",
        lambda: count(classic.UI["input"], (40, 130, 200, 132)) >= 2 * 120,
    )
    capture("project-line")

    # Follow, Choose folder, the shell, then the recent folders: shop and lib.
    choose(GIT, *["Down"] * 5)
    capture("project-list")
    keys("Return")
    shows("file", lib, "fixed")
    shows("git", lib, "auto")

    # An unfinished message holds its repository, and so does the stage button.
    cli.text("git", "status")
    # The history had text in this place too, but no field.
    wait(
        "message field",
        lambda: count(classic.UI["input"], (400, 690, 700, 710)) >= 300 * 19,
    )
    click(200, 706)
    x("type", "Not done")
    choose(FILES, *["Down"] * 5, "Return")
    shows("file", shop, "fixed")
    shows("git", lib, "fixed")
    capture("project-own")
    assert draft() == "Not done"
    wait("list of lib", lambda: view("git")["files"])
    x("sleep", 0.6)
    at_rest()
    click(920, 810)
    wait("staged in lib", lambda: staged(lib) == "a.txt")
    assert staged(shop) == ""

    # Without a message the pane rejoins. Esc in the list changes nothing.
    assert draft() == "Not done"
    keys("BackSpace")
    choose(GIT, "Escape")
    assert view("git")["follow"] == "fixed"
    choose(GIT, "Down", "Return")
    shows("git", shop, "auto")

    # A pinned pane stays, and so do sessions that a pane follows.
    cli.text("git", "follow", "fixed")
    choose(FILES, *["Down"] * 5, "Return")
    shows("file", lib, "fixed")
    assert view("git")["folder"] == str(shop)
    cli.text("git", "follow", "auto")
    shows("git", lib, "auto")

    # Files leads from behind another tab of the same dock.
    cli.text("dock", "move", "git", "left")
    choose(None, "Down", "Return")
    shows("file", HOME.resolve(), "active")
    click(600, 400)
    send(f"cd {shop}")
    shows("git", shop, "auto")
    capture("project-stacked")

    # The mark of an own folder never changes the width that decides about it.
    cli.text("git", "follow", "fixed")
    for size in (440, 470, 500):
        cli.text("dock", "resize", "left", "--size", size)
        x("sleep", 0.8)
        bars = []
        for _ in range(8):
            bars.append(screen().crop((0, 86, size - 8, 200)).tobytes())
            x("sleep", 0.03)
        assert len(set(bars)) == 1, size
    cli.text("dock", "resize", "left", "--size", 252)
    cli.text("git", "follow", "auto")

    # Outside Git both panes say so, and a deleted folder changes neither.
    cli.text("file", "folder", plain)
    shows("git", plain, "auto")
    cli.text("dock", "hide", "files")
    shows("git", shop, "auto")

    # Without Files the choice is for Git. Files opens there, not where it was
    # closed, and the choice ends with it. The shell is in shop now, so plain and
    # lib are the recent folders.
    choose(None, *["Down"] * 5, "Return")
    shows("git", lib, "auto")
    cli.text("dock", "show", "files")
    wait("Files at the choice", lambda: view("file")["folder"] == str(lib))
    cli.text("dock", "show", "git")
    shows("git", lib, "auto")
    cli.text("file", "folder", plain)
    shows("git", plain, "auto")
    cli.text("dock", "hide", "files")
    shows("git", shop, "auto")

    # A folder that vanishes while the menu is open changes nothing.
    open_menu(None)
    lib.rename(WORK / "gone")
    keys(*["Down"] * 5, "Return")
    wait("deleted folder", lambda: "Cannot list" in (view("git")["notice"] or ""))
    assert view("git")["folder"] == str(shop)

    # Without either pane the command opens Files and then the list. The words
    # are not all in its name.
    cli.text("dock", "hide", "git")
    main_window = focused()
    keys("ctrl+shift+p")
    title(main_window, "Command palette")
    x("type", "open project folder")
    keys("Return")
    wait("palette closed", lambda: not search_window(main_window))
    x("windowfocus", "--sync", main_window)
    wait("Files for the list", lambda: cli.json("file", "views")["views"])
    x("sleep", 1)
    keys("Down", "Down", "Down", "Return")
    shows("file", shop, "session")
    # Choosing the checked shell again stays in its folder.
    choose(None, "Down", "Down", "Down", "Return")
    shows("file", shop, "fixed")

    # A folder without a repository is listed after it was opened, but a wrong
    # path is not. The last one stands first.
    cli.text("file", "folder", plain)
    shows("file", plain, "fixed")
    missing = WORK / "missing"
    keys("ctrl+l")
    x("type", str(missing))
    keys("Return")
    wait("wrong path", lambda: "Cannot list" in (view("file")["notice"] or ""))
    keys("Escape")
    inner = plain / "inner"
    inner.mkdir()
    cli.text("file", "folder", inner)
    shows("file", inner, "fixed")
    choose(None, *["Down"] * 5, "Return")
    shows("file", plain, "fixed")

    # Long paths lose their beginning. Their ends tell these two apart.
    long = WORK / ("long-name-" * 9)
    for name in ("first", "other"):
        (long / name).mkdir(parents=True)
        cli.text("file", "folder", long / name)
        shows("file", long / name, "fixed")
    open_menu(None)
    capture("project-long-paths")
    ends = [(345, y - 8, 386, y + 8) for y in (363, 395)]
    assert all(text_at(end) for end in ends)
    first, second = (screen().crop(end).tobytes() for end in ends)
    assert first != second, "the ends of long paths are cut"
    keys("Down", "Down", "Down", "Down", "Down", "Return")
    shows("file", long / "first", "fixed")


if __name__ == "__main__":
    main(exercise)
