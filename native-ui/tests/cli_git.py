"""gladterm git in a real window."""

import subprocess as sp

from cli import FAILED, HOME, MISSING, USAGE, Agent, main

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
    for option in ("--staged", "--unstaged"):
        view = cli.json("git", "diff", a, option)
        assert view["shows"] == "diff" and view["file"] == str(a), view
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


if __name__ == "__main__":
    main(exercise)
