"""A working day with Files, Editor and Git. Every step compares the bytes on disk."""

import resource
import subprocess as sp
from time import monotonic

from cli import FAILED, HOME, Cli, main
from flow import wait
from full_disk import START

ROOT = HOME.resolve() / "work"


class Here(Cli):
    """The command line for one of several windows."""

    def __init__(self, cli, window):
        super().__init__(cli.api, cli.wid)
        self.window = window

    def result(self, *args):
        return super().result(*args, "--window", self.window)


def git(*args):
    run = ["git", "-c", "user.name=Test", "-c", "user.email=test@example.com", *args]
    sp.run(run, cwd=ROOT, check=True, capture_output=True)


def opened(cli, file):
    documents = cli.json("editor", "list")["documents"]
    return next(d for d in documents if d["path"] == str(file))


def load(cli, file):
    """Show the file, but leave the keyboard in the terminal."""
    before = cli.active()
    cli.json("file", "open", file, "--keep", "--focus")
    cli.text("pane", "focus", "--pane", before)
    wait(f"loaded {file.name}", lambda: opened(cli, file)["lines"])


def insert(cli, file, text, *place):
    place = place or ("--line", 1, "--column", 1)
    cli.json("editor", "insert", text, *place, "--file", file)


def refused(cli, file):
    """Save fails. The edits stay and the file is as it was."""
    before = file.read_bytes()
    error = cli.fails(FAILED, "editor", "save", file)
    assert opened(cli, file)["unsaved"], error
    assert file.read_bytes() == before, error
    names = {path.name for path in file.parent.iterdir()}
    return error, names


def formats(cli):
    """An edit changes only its own bytes."""
    for name, data in {
        "crlf.txt": b"one\r\ntwo\r\n",
        "mixed.txt": b"one\r\ntwo\nthree\r\n",
        "no-end.txt": b"one\ntwo",
        "bom.txt": b"\xef\xbb\xbfone\n",
        "utf16.txt": "one\ntwo\n".encode("utf-16"),
        "gbk.txt": ("中文内容，用于识别编码。\n" * 20).encode("gbk"),
        "long.txt": b"y" * 1_000_000 + b"\nend\n",
    }.items():
        file = ROOT / name
        file.write_bytes(data)
        load(cli, file)
        insert(cli, file, "x")
        cli.json("editor", "save", file)
        encoding = "utf-16-le" if name == "utf16.txt" else "ascii"
        at = {"bom.txt": 3, "utf16.txt": 2}.get(name, 0)
        expected = data[:at] + "x".encode(encoding) + data[at:]
        saved = file.read_bytes()
        assert saved == expected, (name, saved[:60], expected[:60])
        cli.json("editor", "undo", file)
        cli.json("editor", "save", file)
        assert file.read_bytes() == data, name
        cli.text("editor", "close", file)


def branches(cli):
    """Switch and rebase in a terminal with a clean and an edited document."""
    clean, edited = ROOT / "clean.txt", ROOT / "edited.txt"
    git("init", "-b", "main")
    clean.write_text("main\n")
    edited.write_text("main\n")
    git("add", "clean.txt", "edited.txt")
    git("commit", "-m", "Main")
    git("switch", "-c", "topic")
    for file in (clean, edited):
        file.write_text("topic\nmore\n")
    git("commit", "-am", "Topic")
    git("switch", "main")

    load(cli, edited)
    insert(cli, edited, "mine\n")
    load(cli, clean)
    lines = opened(cli, clean)["lines"]
    git("switch", "topic")
    wait("clean text follows", lambda: opened(cli, clean)["lines"] == lines + 1)
    refused(cli, edited)
    assert edited.read_text() == "topic\nmore\n"

    # Back on the branch where the edits began, they fit again.
    git("switch", "main")
    wait("clean text returns", lambda: opened(cli, clean)["lines"] == lines)
    cli.json("editor", "save", edited)
    assert edited.read_text() == "mine\nmain\n"
    git("restore", "edited.txt")

    # A rebase takes a file away for a moment and writes it again.
    git("commit", "--allow-empty", "-m", "Later")
    git("switch", "topic")
    git("rebase", "main")
    wait("rebased text", lambda: opened(cli, clean)["lines"] == lines + 1)
    git("rm", "-q", "clean.txt")
    git("commit", "-m", "Remove")
    insert(cli, clean, "late\n")
    cli.fails(FAILED, "editor", "save", clean)
    assert not clean.exists() and opened(cli, clean)["unsaved"]
    git("reset", "--hard", "HEAD~1")
    cli.json("editor", "save", clean)
    assert clean.read_text() == "late\ntopic\nmore\n"
    for file in (clean, edited):
        cli.json("editor", "revert", file, "--discard")
        cli.text("editor", "close", file)


def no_room(cli):
    """A folder without write access and a full disk keep both versions."""
    folder = ROOT / "locked"
    folder.mkdir()
    file = folder / "a.txt"
    file.write_text("old\n")
    load(cli, file)
    insert(cli, file, "new\n")
    folder.chmod(0o555)
    try:
        _, names = refused(cli, file)
        cli.fails(FAILED, "file", "rename", file, "b.txt")
    finally:
        folder.chmod(0o755)
    assert names == {"a.txt"}

    limits = resource.prlimit(cli.window, resource.RLIMIT_FSIZE)
    resource.prlimit(cli.window, resource.RLIMIT_FSIZE, (2, limits[1]))
    try:
        error, names = refused(cli, file)
        print("On a full disk:", error)
    finally:
        resource.prlimit(cli.window, resource.RLIMIT_FSIZE, limits)
    assert names == {"a.txt"}, "a part of the new file stayed"
    cli.json("editor", "save", file)
    assert file.read_text() == "new\nold\n"
    cli.text("editor", "close", file)


def large_log(cli):
    """Edit a page of a log that another program still writes."""
    file = ROOT / "server.log"
    line = b"2026-01-01 00:00:00 GET /index.html 200 1234 0.001\n"
    data = line * (100 * 1024 * 1024 // len(line))
    file.write_bytes(data)
    load(cli, file)
    insert(cli, file, "note\n")
    with file.open("ab") as log:
        log.write(b"later\n")
    refused(cli, file)
    cli.json("editor", "revert", file, "--discard")
    wait("page again", lambda: not opened(cli, file)["unsaved"])
    insert(cli, file, "note\n")
    cli.json("editor", "save", file)
    assert file.read_bytes() == b"note\n" + data + b"later\n"
    cli.text("editor", "close", file)
    file.unlink()


def two_windows(cli):
    """The other window neither loses nor overtakes edits."""
    file, target = ROOT / "shared.txt", ROOT / "target"
    file.write_text("old\n")
    target.mkdir()
    load(cli, file)
    insert(cli, file, "edit\n")
    other = Here(cli, cli.json("window", "new")["window"])
    # Both the move and the trash would take the file from under the edits.
    other.fails(FAILED, "file", "move", file, "--to", target)
    other.fails(FAILED, "file", "trash", file)
    assert file.read_text() == "old\n"
    # A copy has what is on the disk.
    other.json("file", "copy", file, "--to", target)
    assert (target / "shared.txt").read_text() == "old\n"
    cli.json("editor", "save", file)
    assert file.read_text() == "edit\nold\n"
    other.fails(FAILED, "file", "move", file, "--to", target)
    assert (target / "shared.txt").read_text() == "old\n"
    (target / "shared.txt").unlink()
    other.json("file", "move", file, "--to", target)
    moved = target / "shared.txt"
    wait("the document moved too", lambda: opened(cli, moved)["lines"])
    insert(cli, moved, "again\n")
    cli.json("editor", "save", moved)
    assert moved.read_text() == "again\nedit\nold\n" and not file.exists()
    cli.text("editor", "close", moved)
    other.text("window", "close", "--keep")


def many_files(cli):
    """20,000 files come and go with a branch while Files shows them."""
    project = ROOT / "many"
    for number in range(20_000):
        folder = project / f"d{number // 500:02}"
        if number % 500 == 0:
            folder.mkdir(parents=True)
        (folder / f"f{number:05}.txt").write_text(f"{number}\n")
    git("switch", "-c", "many")
    git("add", "many")
    git("commit", "-m", "Many files")

    def listed(name):
        return name in cli.result("file", "entries", "--json").stdout

    cli.json("dock", "show", "files")
    cli.json("file", "folder", project / "d39")
    wait("last folder", lambda: listed("f19999.txt"))
    git("switch", "main")
    wait("gone with the branch", lambda: not listed("f19999.txt"))
    assert not project.exists()
    git("switch", "many")
    started = monotonic()
    wait("back with the branch", lambda: listed("f19999.txt"))
    print(f"20,000 files returned after {monotonic() - started:.1f} s")
    file = project / "d39/f19999.txt"
    cli.json("file", "rename", file, "renamed.txt")
    assert file.with_name("renamed.txt").read_text() == "19999\n"
    assert len(list(project.rglob("*.txt"))) == 20_000


def exercise(cli):
    ROOT.mkdir()
    cli = Here(cli, cli.window)
    formats(cli)
    branches(cli)
    no_room(cli)
    large_log(cli)
    two_windows(cli)
    many_files(cli)


if __name__ == "__main__":
    main(exercise, start=START)
