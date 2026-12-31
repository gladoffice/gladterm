"""gladterm editor in a real window."""

import os
import shutil
import subprocess as sp
import wave
from pathlib import Path
from time import sleep

from audio_player import PLAYER
from cli import APP, DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from flow import wait, x
from PIL import Image

ROOT = HOME.resolve() / "work"
TOOLS = HOME / "tools"
DATA = Path(__file__).with_name("data")
PLAYERS = ("pw-play", "paplay", "aplay")


def slow_pdf(layers=30):
    """A page with so many clear layers that drawing it takes seconds."""
    drawing = b"/G gs 0.5 0.2 0.1 rg\n" + b"0 0 600 800 re f\n" * layers
    page = b"/MediaBox[0 0 600 800]/Resources<</ExtGState<</G<</ca .5>>>>>>"
    objects = [
        b"<</Type/Catalog/Pages 2 0 R>>",
        b"<</Type/Pages/Kids[3 0 R]/Count 1>>",
        b"<</Type/Page/Parent 2 0 R/Contents 4 0 R%s>>" % page,
        b"<</Length %d>>stream\n%s\nendstream" % (len(drawing), drawing),
    ]
    out, places = b"%PDF-1.4\n", b""
    for number, text in enumerate(objects, 1):
        places += b"%010d 00000 n \n" % len(out)
        out += b"%d 0 obj\n%s\nendobj\n" % (number, text)
    table = b"xref\n0 5\n0000000000 65535 f \n%s" % places
    end = b"trailer<</Size 5/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF\n" % len(out)
    return out + table + end


def follows_other_programs(cli, files):
    """An agent rewrites the open file. Files changes nothing about it."""
    folder = ROOT / "one/two"
    folder.mkdir(parents=True)
    file, other = folder / "agent.txt", ROOT / "other.txt"
    file.write_text("one\n")
    other.write_text("other\n")
    before = cli.active()
    for path in (other, file):
        cli.json("file", "open", path, "--keep")
    cli.json("editor", "show", file, "--focus")
    cli.text("pane", "focus", "--pane", before)
    if files:
        cli.json("dock", "show", "files")
        cli.json("file", "folder", folder)
        listed = lambda: cli.result("file", "entries", "--json").stdout
        wait("Files with the file", lambda: file.name in listed())
    views = cli.json("dock", "list")["views"]
    shown = [v["visible"] for v in views if v["name"].startswith("files")]
    assert shown == [True] * files, views

    # Neither shows nor checks anything by itself.
    def document():
        documents = cli.json("editor", "list")["documents"]
        return next(d for d in documents if d["path"] == str(file))

    def replace(text):
        new = file.with_suffix(".new")
        new.write_text(text)
        new.replace(file)

    lines = wait("loaded file", lambda: document()["lines"])
    assert document()["visible"]
    file.write_text("one\ntwo\n")
    wait("written in place", lambda: document()["lines"] == lines + 1)
    replace("one\ntwo\nthree\n")
    wait("replaced", lambda: document()["lines"] == lines + 2)
    file.unlink()
    sleep(1.5)
    assert document()["lines"] == lines + 2, "a missing file took its text away"
    file.write_text("back\n")
    wait("the file came back", lambda: document()["lines"] == lines)

    # As when another branch has no such folders, but in slow steps.
    for text, size in ("a\nb\n", 1), ("a\n", 0):
        shutil.rmtree(folder.parent)
        for missing in (folder.parent, folder):
            sleep(1)
            missing.mkdir()
        sleep(1)
        file.write_text(text)
        wait("the folders came back", lambda n=size: document()["lines"] == lines + n)

    # Unsaved edits stay, and so does what the agent wrote.
    cli.json("editor", "insert", "mine\n", "--end", "--file", file)
    replace("agent\n")
    sleep(1.5)
    assert document()["unsaved"] and document()["lines"] == lines + 1
    cli.result("editor", "save", file)
    assert document()["unsaved"] and file.read_text() == "agent\n"
    cli.json("editor", "revert", file, "--discard")
    wait("the text of the agent", lambda: document()["lines"] == lines)

    # Behind another view it reads nothing and catches up when it returns.
    views = cli.json("dock", "list")["views"]
    (pane,) = [v for v in views if v["name"].startswith("editor")]
    stack = "--to", pane["place"], "--beside", pane["name"]
    git = cli.json("dock", "new", "git", *stack)
    assert not document()["visible"]
    file.write_text("1\n2\n3\n")
    sleep(1.5)
    assert document()["lines"] == lines, "a hidden Editor read the file"
    cli.json("dock", "show", pane["name"])
    wait("caught up", lambda: document()["lines"] == lines + 2)
    cli.text("dock", "hide", git["name"])
    for view in views:
        if view["name"].startswith("files"):
            cli.text("dock", "hide", view["name"])
    for path in (file, other):
        cli.text("editor", "close", path)
    other.unlink()
    shutil.rmtree(folder.parent)


def exercise(cli):
    ROOT.mkdir()
    # Later an Editor stays, with an empty document after the last one closed.
    assert cli.json("editor", "list")["documents"] == []
    cli.fails(MISSING, "editor", "goto", 1)
    follows_other_programs(cli, files=False)
    follows_other_programs(cli, files=True)
    a, b = ROOT / "a.txt", ROOT / "b.md"
    a.write_text("one two\nthree one\nfour\n")
    b.write_text("# Title\n\ntext\n")
    before = cli.active()

    # Text without a name. It gets one, and an existing file stays as it is.
    assert cli.json("editor", "show", "--focus")["path"] is None
    x("type", "draft")
    wait("typed text", lambda: cli.json("editor", "show", "--untitled")["unsaved"])
    cli.fails(FAILED, "editor", "close", "--untitled")
    cli.fails(FAILED, "editor", "save-as", a)
    assert a.read_text().startswith("one two")
    saved = cli.json("editor", "save-as", ROOT / "draft.txt")
    assert saved["path"] == str(ROOT / "draft.txt") and not saved["unsaved"]
    assert (ROOT / "draft.txt").read_text() == "draft"
    cli.text("pane", "focus", "--pane", before)

    # No --focus until the end, so the terminal keeps the keyboard.
    cli.json("file", "open", a, "--keep")
    cli.json("file", "open", b, "--keep")
    cli.json("editor", "show", a)
    documents = cli.json("editor", "list")["documents"]
    assert [d["path"] for d in documents if d["current"]] == [str(a)]
    cli.fails(MISSING, "editor", "show", ROOT / "closed.txt")
    cli.fails(MISSING, "editor", "goto", 1, "--view", 987654)
    cli.fails(USAGE, "editor", "show", a, "--untitled")

    # A hidden Editor loads nothing. Show it, then return to the terminal.
    cli.json("editor", "show", a, "--focus")
    cli.text("pane", "focus", "--pane", before)
    assert cli.active() == before
    document = cli.json("editor", "goto", 2, "--column", 3, "--file", a)
    assert (document["line"], document["column"]) == (2, 3), document
    cli.fails(USAGE, "editor", "goto", 99, "--file", a)
    document = cli.json("editor", "select", "1:1", "1:4", "--file", a)
    assert document["selected"] == 3
    cli.fails(USAGE, "editor", "select", "2", "1", "--file", a)
    cli.fails(USAGE, "editor", "select", "--file", a)

    # Find and replace change the document, never the file.
    found = cli.json("editor", "find", "one", "--all", "--file", a)
    assert found["matches"] == 2
    cli.fails(FAILED, "editor", "find", "missing", "--file", a)
    cli.fails(USAGE, "editor", "find", "(", "--regex", "--file", a)
    cli.fails(USAGE, "editor", "replace", "one", "1")
    found = cli.json("editor", "replace", "one", "1", "--all", "--file", a)
    assert found["matches"] == 2
    document = cli.json("editor", "show", a)
    assert document["unsaved"] and "one" in a.read_text()

    # Nothing loses these edits.
    cli.fails(FAILED, "editor", "close", a)
    cli.fails(FAILED, "editor", "revert", a)
    cli.fails(FAILED, "file", "trash", a)
    assert not cli.json("editor", "undo", a)["unsaved"]
    cli.fails(FAILED, "editor", "undo", a)
    assert cli.json("editor", "redo", a)["unsaved"]
    assert not cli.json("editor", "save", a)["unsaved"]
    assert a.read_text() == "1 two\nthree 1\nfour\n"
    cli.json("editor", "replace", "four", "4", "--file", a)
    assert not cli.json("editor", "revert", a, "--discard")["unsaved"]
    assert a.read_text().endswith("four\n")

    # Insert at a place, at the end and at the cursor. Each is one step.
    empty = ROOT / "empty.txt"
    empty.touch()
    cli.json("file", "open", empty, "--keep")
    cli.json("editor", "show", empty, "--focus")
    cli.text("pane", "focus", "--pane", before)
    insert = lambda *args, file=empty: cli.json(
        "editor", "insert", *args, "--file", file
    )
    document = insert("one\nthree\n")
    assert (document["line"], document["column"]) == (3, 1), document
    assert document["unsaved"] and empty.read_text() == ""
    document = insert("two\n", "--line", 2)
    assert (document["line"], document["column"]) == (3, 1), document
    insert("!", "--line", 1, "--column", 4)
    insert("?")
    insert("four", "--end")
    insert(".")
    cli.fails(USAGE, "editor", "insert", "x")
    cli.fails(USAGE, "editor", "insert", "", "--file", empty)
    for place in (
        ("--line", 0),
        ("--line", 9),
        ("--column", 2),
        ("--line", 1, "--end"),
    ):
        cli.fails(USAGE, "editor", "insert", "x", *place, "--file", empty)
    cli.fails(MISSING, "editor", "insert", "x", "--file", ROOT / "closed.txt")
    cli.json("editor", "save", empty)
    assert empty.read_text() == "one!?\ntwo\nthree\nfour."
    for _ in range(6):
        cli.json("editor", "undo", empty)
    cli.fails(FAILED, "editor", "undo", empty)
    cli.json("editor", "save", empty)
    assert empty.read_text() == ""
    cli.text("editor", "close", empty)

    # A large file loads in parts. Its columns are characters too, and a line that
    # it does not have moves nothing.
    large = ROOT / "large.txt"
    large.write_text("中A\n🙂🙂\n" + ("x" * 1023 + "\n") * (65 * 1024))
    opened = cli.json("file", "open", large, "--line", 1, "--column", 2, "--focus")
    assert opened["current"]
    cli.text("pane", "focus", "--pane", before)
    place = lambda: next(
        (d["line"], d["column"])
        for d in cli.json("editor", "list")["documents"]
        if d["path"] == str(large)
    )
    assert place() == (1, 2), place()
    document = cli.json("editor", "goto", 2, "--column", 9, "--file", large)
    assert (document["line"], document["column"]) == (2, 3), document
    cli.fails(FAILED, "editor", "goto", 99999, "--file", large)
    assert place() == (2, 3), place()
    cli.text("editor", "close", large)
    large.unlink()

    # Folding. In Markdown a level keeps the headings above it.
    text = "# One\n## Two\ntext\n### Three\ntext\n# Last\n```\n# text\n```\n"
    c = ROOT / "c.md"
    c.write_text(text)
    cli.json("file", "open", c, "--keep")
    cli.json("editor", "show", c, "--focus")
    cli.text("pane", "focus", "--pane", before)
    assert cli.json("editor", "fold", "--all", "--file", c)["folds"] == 5
    assert cli.json("editor", "unfold", 1, "--file", c)["folds"] == 4
    assert cli.json("editor", "unfold", "--all", "--file", c)["folds"] == 0
    assert cli.json("editor", "fold", "--level", 2, "--file", c)["folds"] == 2
    cli.json("editor", "unfold", "--all", "--file", c)
    cli.json("editor", "goto", 5, "--file", c)
    document = cli.json("editor", "fold", "--file", c)
    assert (document["folds"], document["line"]) == (1, 4), document
    cli.fails(FAILED, "editor", "fold", 3, "--file", c)
    cli.fails(FAILED, "editor", "unfold", 1, "--file", c)
    cli.fails(USAGE, "editor", "fold", 1, "--all", "--file", c)
    cli.fails(USAGE, "editor", "fold", "--level", 0, "--file", c)
    # The Editor checks a file that it shows again. A change on disk keeps the fold.
    lines = document["lines"]
    c.write_text("new\n" + text)
    cli.json("editor", "show", a)
    wait("new text", lambda: cli.json("editor", "show", c)["lines"] == lines + 1)
    assert cli.json("editor", "show", c)["folds"] == 1
    cli.text("editor", "close", c)

    # View options.
    assert cli.json("editor", "set", b, "--preview", "on")["shows"] == "preview"
    assert cli.json("editor", "set", b, "--preview", "off")["shows"] == "text"
    assert cli.json("editor", "set", a, "--language", "Rust")["language"] == "Rust"
    cli.fails(USAGE, "editor", "set", a, "--language", "nothing")
    cli.fails(FAILED, "editor", "set", a, "--preview", "on")
    cli.fails(FAILED, "editor", "set", a, "--zoom", "width")
    cli.json("editor", "set", "--wrap", "off")
    assert not cli.json("editor", "list")["wrap"]
    cli.fails(FAILED, "editor", "picture", a)

    # Rich text opens as text and is converted only for its preview.
    if shutil.which("soffice") and shutil.which("pdftoppm"):
        rich = ROOT / "a.rtf"
        rich.write_text(r"{\rtf1 One\page Two}")
        cli.json("file", "open", rich, "--keep")
        wait("rich text", lambda: cli.json("editor", "show", rich)["shows"] == "text")
        cli.json("editor", "set", rich, "--preview", "on")
        wait("pages", lambda: cli.json("editor", "show", rich)["pages"] == 2)
        assert cli.json("editor", "set", rich, "--page", 2)["shows"] == "preview"
        wait("page 2", lambda: cli.json("editor", "show", rich)["page"] == 2)
        assert cli.json("editor", "set", rich, "--preview", "off")["shows"] == "text"
        cli.text("editor", "close", rich)

    # A command for a page that still loads leaves the document alone that is
    # shown in its place meanwhile.
    if shutil.which("pdftoppm"):
        slow, picture = ROOT / "slow.pdf", ROOT / "a.png"
        slow.write_bytes(slow_pdf())
        Image.new("RGB", (40, 40), "red").save(picture)
        cli.json("file", "open", picture, "--keep")
        first = sp.Popen([APP, "file", "open", slow, "--keep"], stdout=sp.DEVNULL)
        wait("its document", lambda: str(slow) in str(cli.json("editor", "list")))
        command = [APP, "editor", "set", slow, "--zoom", "200"]
        with sp.Popen(command, stderr=sp.PIPE, text=True) as late:
            sleep(0.3)
            cli.json("editor", "show", picture)
            _, error = late.communicate(timeout=30)
        assert late.returncode == FAILED, (late.returncode, error)
        first.wait(30)
        cli.text("editor", "close", slow)
        cli.text("editor", "close", picture)

    # A sound plays without the keyboard.
    sound = ROOT / "a.wav"
    with wave.open(str(sound), "wb") as file:
        file.setparams((1, 2, 8000, 0, "NONE", ""))
        file.writeframes(bytes(2 * 8000 * 60))
    cli.json("file", "open", sound, "--keep")
    for command in ("play", "pause"):
        cli.fails(FAILED, "editor", command, a)
    shown = cli.json("editor", "show", sound)
    state = [shown[name] for name in ("sound", "position", "length")]
    assert state == ["paused", 0, 60], shown
    for time in (60, "x"):
        cli.fails(USAGE, "editor", "play", "--at", time)
    playing = cli.json("editor", "play", "--at", 20)
    assert playing["sound"] == "playing", playing
    assert 20 < playing["position"] < 30, playing
    wait(
        "later position",
        lambda: cli.json("editor", "show", sound)["position"] > playing["position"],
    )
    paused = cli.json("editor", "pause", sound)
    assert paused["sound"] == "paused", paused
    again = cli.json("editor", "show", sound)
    assert again["position"] == paused["position"], (paused, again)
    assert cli.json("editor", "play")["position"] > paused["position"]
    cli.json("editor", "pause")

    # A video has the same commands.
    video = ROOT / "colors.mkv"
    shutil.copy(DATA / video.name, video)
    cli.json("file", "open", video, "--keep")
    shown = cli.json("editor", "show", video)
    state = [shown[name] for name in ("sound", "position", "length")]
    assert state == ["paused", 0, 12], shown
    playing = cli.json("editor", "play", "--at", 4)
    assert playing["sound"] == "playing", playing
    wait(
        "later position",
        lambda: cli.json("editor", "show", video)["position"] > playing["position"],
    )
    paused = cli.json("editor", "pause", video)
    assert paused["sound"] == "paused" and paused["position"] >= 4, paused
    cli.text("editor", "close", video)
    cli.json("editor", "show", sound)
    for name in PLAYERS:
        (TOOLS / f"{name}-refuses").touch()
    cli.fails(FAILED, "editor", "play", sound)
    assert cli.json("editor", "show", sound)["sound"] == "paused"
    assert cli.active() == before
    cli.text("editor", "close", sound)

    cli.text("editor", "close", b)
    assert str(b) not in [d["path"] for d in cli.json("editor", "list")["documents"]]
    assert cli.json("editor", "reopen")["path"] == str(b)
    assert cli.active() == before

    # With the keyboard in the Editor, a command must not move its cursor.
    cli.json("editor", "show", a, "--focus")
    cli.fails(FAILED, "editor", "goto", 1, "--file", a)
    assert cli.json("editor", "goto", 1, "--file", a, "--focus")["line"] == 1

    rules(input="deny", manage="deny")
    agent = Agent(cli.api)
    code, _, _ = agent.run("editor", "replace", "two", "2", "--file", a)
    assert code == DENIED
    code, _, _ = agent.run("editor", "insert", "x", "--file", a)
    assert code == DENIED
    code, _, _ = agent.run("editor", "revert", a, "--discard")
    assert code == DENIED
    code, out, err = agent.run("editor", "list", "--json")
    assert code == 0, (out, err)

    # Even with the permission, an agent cannot loosen its own rules.
    rules(input="allow", manage="allow")
    settings = HOME / ".config/gladterm/settings.json"
    text = settings.read_text()
    view = str(cli.json("file", "open", settings, "--focus")["view"])
    # Text without a name that the agent could save there.
    blank = cli.json("dock", "new", "editor", "--to", "right")["name"]
    blank = blank.rsplit(":", 1)[-1]
    cli.json("editor", "insert", "{}", "--untitled", "--view", blank)
    other = settings.with_name("other.json")
    for args in (
        ("replace", "allow", "deny", "--file", settings),
        ("insert", "x", "--file", settings),
        ("undo", settings, "--view", view),
        ("save", settings, "--view", view),
        ("revert", settings, "--discard"),
        ("save-as", other, "--view", blank),
    ):
        code, _, err = agent.run("editor", *args)
        assert code == DENIED, (args, code, err)
    assert not other.exists()
    for args in (
        ("rename", settings, "old.json"),
        ("move", settings.parent, "--to", ROOT, "--standard-folders"),
        ("trash", settings.parent.parent, "--standard-folders"),
        ("copy", a, "--to", settings.parent),
        ("launch", settings),
    ):
        code, _, err = agent.run("file", *args)
        assert code == DENIED, (args, code, err)
    assert settings.read_text() == text


if __name__ == "__main__":
    programs = TOOLS / "bin"
    programs.mkdir(parents=True)
    for name in PLAYERS:
        (programs / name).write_text(PLAYER)
        (programs / name).chmod(0o755)
    # Only the window needs them.
    os.environ["PATH"] = f"{programs}:{os.environ['PATH']}"
    main(exercise)
