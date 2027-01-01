"""gladterm git in a real window."""

import subprocess as sp
from time import sleep

from cli import FAILED, HOME, MISSING, USAGE, Agent, main
from editor import clipboard, keys, set_clipboard
from flow import wait, x
from PIL import Image

ROOT = HOME.resolve() / "work"


def git(*args):
    run = ["git", "-c", "user.name=Test", "-c", "user.email=test@example.com", *args]
    return sp.run(
        run, cwd=ROOT, check=True, capture_output=True, text=True
    ).stdout.strip()


def commit(text):
    git("add", "-A")
    git("commit", "-m", text)
    return git("rev-parse", "HEAD")


def exercise(cli):
    ROOT.mkdir()
    git("init", "-b", "main")
    a, b = ROOT / "a.txt", ROOT / "b.txt"
    a.write_text("one\n")
    first = commit("First")
    a.write_text("two\n")
    b.write_text("new\n")
    second = commit("Second")
    before = cli.active()
    assert cli.json("git", "views")["views"] == []
    cli.fails(MISSING, "git", "refresh")

    # The first command adds a view, which has to be shown to read anything.
    view = cli.json("git", "history", "--directory", ROOT, "--focus")
    assert view["shows"] == "history" and view["folder"] == str(ROOT)
    cli.text("pane", "focus", "--pane", before)
    assert cli.active() == before
    cli.fails(MISSING, "git", "history", "--view", 987654)
    cli.fails(MISSING, "git", "history", "--directory", HOME)

    view = cli.json("git", "show", "HEAD~1")
    assert view["shows"] == "commit" and view["commit"] == first
    assert [f["path"] for f in view["files"]] == ["a.txt"]
    cli.fails(MISSING, "git", "show", "nothing")
    cli.fails(MISSING, "git", "show", "--", "--upload-pack=x")
    view = cli.json("git", "diff", "--from", "HEAD~1", "--to", "HEAD")
    assert (view["shows"], view["from"], view["commit"]) == ("compare", first, second)
    assert sorted(f["path"] for f in view["files"]) == ["a.txt", "b.txt"]
    view = cli.json("git", "diff", b, "--from", first)
    assert [f["path"] for f in view["files"]] == ["b.txt"]
    cli.fails(USAGE, "git", "diff", "--to", "HEAD")
    cli.fails(USAGE, "git", "diff", "--staged")

    # Staged and other changes of the same file.
    a.write_text("three\n")
    git("add", "a.txt")
    a.write_text("four\n")
    view = cli.json("git", "status")
    assert view["shows"] == "status" and view["branch"] == "main"
    assert {f["group"] for f in view["files"]} == {"staged", "changes"}
    for option, line in (("--staged", "+three"), ("--unstaged", "+four")):
        view = cli.json("git", "diff", a, option, "--focus")
        assert view["shows"] == "diff" and view["file"] == str(a), view
        set_clipboard("-")
        keys("End", "Return")
        wait(f"{line} in {option}", lambda line=line: clipboard() == line)
    cli.text("pane", "focus", "--pane", before)
    cli.fails(MISSING, "git", "diff", b, "--staged")
    view = cli.json("git", "diff")
    assert view["shows"] == "worktree"
    assert [f["path"] for f in view["files"]] == ["a.txt"]
    assert cli.json("git", "set", "--split", "on")["split"]
    assert cli.json("git", "blame", a)["shows"] == "blame"
    cli.fails(FAILED, "git", "set", "--split", "off")
    assert cli.json("git", "history", a)["file"] == str(a)
    assert cli.json("git", "refresh")["shows"] == "history"
    assert cli.json("git", "follow", "fixed")["follow"] == "fixed"
    cli.fails(USAGE, "git", "follow", "fixed", "--session", 1)
    assert cli.active() == before

    # Nothing above wrote to the repository.
    assert git("rev-parse", "HEAD") == second
    assert git("diff", "--cached", "--name-only") == "a.txt"
    code, out, err = Agent(cli.api).run("git", "status", "--json")
    assert code == 0, (out, err)
    keyboard(cli)
    follows_other_programs(cli)
    several_views(cli)
    another_repository(cli)


def follows_other_programs(cli):
    """Commands in a terminal reach the pane without Refresh and without Files."""

    def shown():
        return cli.json("git", "views")["views"][0]

    def lists(*files):
        now = shown()
        return [(f["path"], f["group"]) for f in now["files"]] == list(files)

    git("reset", "--hard")
    git("switch", "-c", "topic")
    a = ROOT / "a.txt"
    cli.json("git", "status")
    wait("clean list", lists)
    keys("Tab")
    x("type", "My message")
    a.write_text("edited\n")
    git("add", "a.txt")
    wait("staged elsewhere", lambda: lists(("a.txt", "staged")))
    git("commit", "-m", "Elsewhere")
    wait("committed elsewhere", lists)
    git("switch", "main")
    wait("other branch", lambda: shown()["branch"] == "main")
    keys("ctrl+a", "ctrl+c")
    wait("message kept", lambda: clipboard() == "My message")
    keys("BackSpace")

    # A pane out of sight runs nothing and catches up when it returns.
    docks = cli.json("dock", "list")["views"]
    (pane,) = [view for view in docks if view["name"].startswith("git")]
    files = cli.json("dock", "new", "files", "--to", pane["place"])
    assert not shown()["visible"]
    a.write_text("hidden\n")
    git("add", "a.txt")
    sleep(1)
    assert lists(), "a hidden pane read the repository"
    cli.json("dock", "show", pane["name"], "--focus")
    wait("caught up", lambda: lists(("a.txt", "staged")))
    cli.text("dock", "hide", files["name"])

    # An open diff of the worktree and the history follow too.
    git("reset", "--hard")
    cli.json("git", "diff")
    wait("no changes", lambda: not shown()["files"])
    a.write_text("again\n")
    git("add", "a.txt")

    def changed(*files):
        wait(
            f"diff of {files}",
            lambda: [f["path"] for f in shown()["files"]] == list(files),
        )

    changed("a.txt")
    git("reset", "--hard")
    changed()
    # The selected line moves with its file. It goes when that file changes. Only new
    # files with one line: the patch has to fit, because a scrolled one stays as it is.
    cli.json("dock", "resize", "bottom", "--size", 400)
    chosen = ROOT / "2.txt"
    chosen.write_text("chosen\n")
    git("add", "2.txt")
    changed("2.txt")
    keys("End")
    (ROOT / "0.txt").write_text("first\n")
    git("add", "0.txt")
    changed("0.txt", "2.txt")
    set_clipboard("nothing")
    keys("Return")
    wait("copied the selected line", lambda: "chosen" in clipboard())
    chosen.write_text("other\n")
    (ROOT / "1.txt").write_text("second\n")
    git("add", "1.txt", "2.txt")
    changed("0.txt", "1.txt", "2.txt")
    set_clipboard("nothing")
    keys("Return")
    sleep(0.5)
    assert clipboard() == "nothing", "Enter used another line"
    git("reset", "--hard")

    def opens_newest():
        cli.json("git", "history")
        wait("history", lambda: not shown()["loading"])
        # Only a list that follows can have it, because it comes after loading.
        git("commit", "--allow-empty", "-m", "Newest")
        sleep(1.5)
        keys("Home", "Return")
        wait("commit", lambda: shown()["shows"] == "commit" and not shown()["loading"])
        return shown()["commit"] == git("rev-parse", "HEAD")

    # On a slow computer an older commit can open, and that stays open. Try again.
    wait("newest commit on top", opens_newest)


def another_repository(cli):
    """`.git` can be a link, and a new one can take its place."""
    folder = HOME.resolve() / "again"
    folder.mkdir()
    git("-C", folder, "init", "-b", "old")
    admin = folder / ".git"
    admin.rename(HOME / "again.git")
    admin.symlink_to(HOME.resolve() / "again.git")
    number = cli.json("git", "status", "--directory", folder, "--focus")["view"]

    def shown():
        views = cli.json("git", "views")["views"]
        return next(view for view in views if view["view"] == number)

    def lists(branch, *files):
        now = shown()
        found = [(f["path"], f["group"]) for f in now["files"]]
        return now["branch"] == branch and found == list(files)

    wait("linked repository", lambda: lists("old"))
    (folder / "inner").mkdir()
    file = folder / "inner/a.txt"
    file.write_text("text\n")
    git("-C", folder, "add", "inner/a.txt")
    wait("staged", lambda: lists("old", ("inner/a.txt", "staged")))
    admin.unlink()
    git("-C", folder, "init", "-b", "new")
    wait("new repository", lambda: lists("new", ("inner/a.txt", "untracked")))
    git("-C", folder, "add", "inner/a.txt")
    wait("staged again", lambda: lists("new", ("inner/a.txt", "staged")))


def several_views(cli):
    """A change in one view reaches a patch in another one and a hidden list."""

    def view(number):
        views = cli.json("git", "views")["views"]
        return next(v for v in views if v["view"] == number)

    def ready(number, name, *files):
        def matches():
            now = view(number)
            groups = [(f["path"], f["group"]) for f in now["files"]]
            found = now["shows"] == name and not now["loading"]
            return found and (not files or groups == list(files))

        wait(f"{name} {files}", matches)

    git("reset", "--hard")
    Image.new("RGB", (40, 30), "green").save(ROOT / "picture.png")
    commit("Picture")
    for name in "ab":
        (ROOT / f"{name}.txt").write_text("changed\n")
    first = cli.json("git", "views")["views"][0]["view"]
    cli.json("git", "status", "--view", first)
    cli.json("git", "diff", ROOT / "a.txt", "--unstaged", "--view", first)
    ready(first, "diff")
    second = cli.json("dock", "new", "git", "--to", "right")
    number = second["view"]
    cli.json("git", "folder", ROOT, "--view", number)
    cli.json("git", "status", "--view", number, "--focus")
    ready(number, "status", ("a.txt", "changes"), ("b.txt", "changes"))
    keys("Down", "Down", "space")
    ready(number, "status", ("b.txt", "staged"), ("a.txt", "changes"))
    ready(first, "diff")
    assert view(first)["file"] == str(ROOT / "a.txt")

    # Another view covers the list while the Editor saves a file.
    other = cli.json("dock", "new", "files", "--to", "right")
    assert not view(number)["visible"]
    c = ROOT / "c.txt"
    cli.json("file", "open", c, "--keep")
    cli.json("editor", "show", c, "--focus")
    cli.text("pane", "focus", "--pane", cli.json("pane", "list")["panes"][0]["pane"])
    cli.json("editor", "insert", "more", "--end", "--file", c)
    cli.json("editor", "save", c)
    cli.json("dock", "show", second["name"])
    staged, changes = ("b.txt", "staged"), ("a.txt", "changes")
    ready(number, "status", staged, changes, ("c.txt", "changes"))

    # A picture saved under a new name is a new file for it too.
    cli.json("dock", "show", other["name"])
    assert not view(number)["visible"]
    picture = ROOT / "picture.png"
    cli.json("file", "open", picture, "--keep")
    cli.json("editor", "picture", picture)
    cli.json("editor", "save-as", ROOT / "copy.png", "--file", picture)
    cli.json("dock", "show", second["name"])
    files = staged, changes, ("c.txt", "changes")
    ready(number, "status", *files, ("copy.png", "untracked"))


def keyboard(cli):
    """Use every list of Git without the mouse. Git itself says what is staged."""

    def shown():
        return cli.json("git", "views")["views"][0]

    def shows(name, **expected):
        def ready():
            view = shown()
            found = view["shows"] == name and not view["loading"]
            return found and all(view[k] == v for k, v in expected.items())

        wait(f"{name} {expected}", ready)

    def staged(*paths):
        """The index has these files, and the list shows it."""
        wait(f"staged {paths}", lambda: git(*cached).split() == list(paths))
        wait(
            "list of changes",
            lambda: (
                not shown()["loading"]
                and [f["path"] for f in shown()["files"] if f["group"] == "staged"]
                == list(paths)
            ),
        )

    def nothing_staged():
        sleep(0.7)
        assert git(*cached) == ""

    def copied(expected):
        set_clipboard("-")
        keys("Return")
        wait(f"copied {expected}", lambda: clipboard() == expected)

    def terminal():
        return cli.api.call("poll", id=1, after=0, wait=0)["lines"]

    cached = ("diff", "--cached", "--name-only")
    git("reset", "--hard")
    base = "".join(f"line {n}\n" for n in range(28))
    for name in "abc":
        (ROOT / f"{name}.txt").write_text(base)
    third = commit("Third")
    second = git("rev-parse", "HEAD~1")
    screen = terminal()

    # History: Enter opens the commit, Alt+Left returns to the same row.
    cli.json("git", "history", "--directory", ROOT, "--focus")
    cli.json("git", "refresh")
    shows("history")
    keys("Home", "Return")
    shows("commit", commit=third)
    keys("alt+Left")
    shows("history")
    keys("Down", "Return")
    shows("commit", commit=second)
    # The first line of the details is the commit.
    keys("Home")
    copied(second)
    # The files of the commit. Enter returns to the patch at that file.
    keys("f")
    shows("commit", list_files=True)
    keys("Down", "Return")
    shows("commit", list_files=False)
    copied("diff --git a/b.txt b/b.txt")
    keys("alt+Left")
    shows("history")
    # A refresh keeps the commit, not the row.
    fourth = git("commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "Fourth")
    git("reset", "--hard", fourth)
    cli.json("git", "refresh")
    shows("history")
    keys("Return")
    shows("commit", commit=second)
    keys("alt+Left", "Home", "Return")
    shows("commit", commit=fourth)

    # Source Control: Space stages the selected file and nothing else.
    first = base.replace("line 0\n", "opening\n")
    last = base.replace("line 26", "closing")
    both = first.replace("line 26", "closing")
    for name in "abc":
        (ROOT / f"{name}.txt").write_text(both)
    cli.json("git", "status")
    shows("status")
    keys("space")
    nothing_staged()
    keys("Down", "space")
    staged("a.txt")
    # The next key continues after the file that moved to the other group.
    keys("Down", "space")
    staged("a.txt", "b.txt")
    keys("Home", "space")
    staged("b.txt")
    keys("Home", "space")
    staged()

    # Another program removed the change. Without Refresh the list drops the
    # file, and nothing takes its place under the keys.
    keys("Home", "Down")
    git("checkout", "b.txt")
    wait(
        "b.txt is gone",
        lambda: [f["path"] for f in shown()["files"]] == ["a.txt", "c.txt"],
    )
    keys("space", "Return")
    nothing_staged()
    shows("status")
    # The selection continues with the next file.
    keys("Down", "Return")
    shows("diff", file=str(ROOT / "c.txt"))
    keys("alt+Left")
    shows("status")

    # The message keeps its keys.
    keys("Tab")
    x("type", "one two")
    keys("Home", "Down", "Up", "End", "Return", "space")
    nothing_staged()
    shows("status")
    x("type", "three")
    keys("ctrl+a", "ctrl+c")
    wait("message", lambda: clipboard() == "one two\n three")
    keys("BackSpace", "Tab", "Home", "space")
    staged("a.txt")
    keys("Home", "space")
    staged()

    # One hunk of a file.
    keys("Home", "Return")
    shows("diff", file=str(ROOT / "a.txt"))
    keys("Right", "space")
    staged("a.txt")
    assert git("show", ":a.txt") + "\n" == last
    # The same file is still selected among the other changes.
    keys("Return")
    shows("diff", file=str(ROOT / "a.txt"))
    keys("space")
    wait("both hunks", lambda: git("show", ":a.txt") + "\n" == both)
    assert (ROOT / "a.txt").read_text() == both

    # Blame opens the commit of the selected line.
    git("reset", "--hard")
    cli.json("git", "blame", ROOT / "a.txt")
    shows("blame")
    keys("End", "Return")
    shows("commit", commit=third)

    assert terminal() == screen, "a key reached the terminal"


if __name__ == "__main__":
    main(exercise)
