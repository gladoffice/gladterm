"""gladterm file in a real window."""

import json
import shutil
import subprocess as sp
from hashlib import sha256
from pathlib import Path
from time import sleep
from zipfile import ZipFile

from builtin_views import text_at
from cli import APP, DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from editor import clipboard, keys
from flow import click, wait, x
from PIL import Image
from PIL.TiffImagePlugin import IFDRational

ROOT = HOME.resolve() / "work"


def names(cli, *args):
    result = cli.json("file", "entries", *args)
    return [Path(entry["path"]).name for entry in result["entries"]]


def photo_properties(cli):
    """A made-up photo tells about its camera, and a text about its lines."""

    def values(path, section):
        rows = cli.json("file", "properties", path)["properties"]
        assert rows[0]["section"] == "General", rows
        return {p["column"]: p["value"] for p in rows if p["section"] == section}

    path = ROOT / "photo.jpg"
    exif = Image.Exif()
    exif[0x010F] = "Glad"
    exif[0x8769] = {0x829A: IFDRational(1, 250), 0x8827: 400}
    Image.new("RGB", (640, 320), "teal").save(path, exif=exif)
    image = values(path, "Image")
    assert image["dimensions"] == "640 × 320", image
    assert image["camera_maker"] == "Glad", image
    assert (image["exposure_time"], image["iso"]) == ("1/250 s", "400"), image
    assert values(path, "General")["mime_type"] == "image/jpeg"
    path.write_text("one\ntwo words\n")
    text = values(path, "Text")
    assert (text["encoding"], text["line_endings"]) == ("UTF-8", "LF"), text
    assert (text["line_count"], text["word_count"]) == ("2", "3"), text
    rows = cli.json("file", "properties", path, "--checksum")["properties"]
    found = [p["value"] for p in rows if p["column"] == "sha_256"]
    assert found == [sha256(path.read_bytes()).hexdigest()], rows
    error = cli.fails(FAILED, "file", "properties", ROOT, "--checksum")
    assert "Only regular files" in error, error
    path.unlink()

    path = ROOT / "plan.docx"
    with ZipFile(path, "w") as document:
        core = '<c xmlns:dc="d"><dc:title>A plan</dc:title><dc:creator>Ada</dc:creator></c>'
        document.writestr("docProps/core.xml", core)
    document = values(path, "Document")
    assert document == {"title": "A plan", "author": "Ada"}, document
    path.unlink()


def checksums(cli):
    """Calculate a list, save it and compare the files with it."""
    folder = ROOT / "sums"
    (folder / "docs").mkdir(parents=True)
    (folder / "a b.txt").write_text("abc")
    (folder / "docs/new.txt").write_text("new")
    a, new = (sha256(text).hexdigest() for text in (b"abc", b"new"))

    # The text is the list and nothing else.
    text = cli.text("file", "checksum", folder / "a b.txt", folder / "docs")
    assert text == f"{a}  a b.txt\n{new}  docs/new.txt\n", text
    result = cli.json(
        *("file", "checksum", "--algorithm", "sha256", "--algorithm", "md5"),
        folder / "a b.txt",
    )
    assert result["folder"] == str(folder) and result["saved"] is None, result
    (entry,) = result["files"]
    assert (entry["name"], entry["size"], entry["error"]) == ("a b.txt", 3, None)
    values = {"SHA-256": a, "MD5": "900150983cd24fb0d6963f7d28e17f72"}
    assert entry["checksums"] == values, entry
    assert result["list"].startswith(f"SHA256 (a b.txt) = {a}\n"), result
    error = cli.fails(USAGE, "file", "checksum", "--algorithm", "sha7", folder)
    assert "SHA-256" in error and "BLAKE3" in error, error
    cli.fails(USAGE, "file", "checksum")
    cli.fails(MISSING, "file", "checksum", folder / "nothing")

    # The list names the files from its own folder and never replaces a file unasked.
    sums = folder / "SHA256SUMS"
    save = ("file", "checksum", "--save", sums, folder)
    assert cli.text(*save) == f"Saved {sums}\n"
    assert sums.read_text() == f"{a}  a b.txt\n{new}  docs/new.txt\n"
    assert "--replace" in cli.fails(FAILED, *save)
    assert len(cli.json(*save, "--replace")["files"]) == 2
    sp.run(["sha256sum", "--check", "--strict", sums.name], cwd=folder, check=True)

    verify = ("file", "verify-checksums", sums)
    assert cli.text(*verify) == "2 same\n"
    assert "docs/new.txt" in cli.text(*verify, "--all")

    # A file that is not in the list is no failure.
    (folder / "extra").write_text("")
    text = cli.text(*verify, folder)
    assert "unlisted" in text and "2 same, 1 unlisted" in text, text

    # Problems come with the exit code 1 and the whole result.
    (folder / "a b.txt").write_text("abd")
    (folder / "docs/new.txt").unlink()
    with sums.open("a") as file:
        file.write(f"{a}  ../b.txt\n")
    result = cli.result(*verify)
    assert result.returncode == FAILED and result.stderr, result
    assert "1 different, 1 missing, 1 outside" in result.stdout, result
    result = cli.result(*verify, "--json")
    assert result.returncode == FAILED, result
    assert json.loads(result.stderr)["code"] == "failed", result
    found = json.loads(result.stdout)
    verdicts = [(f["name"], f["verdict"]) for f in found["files"]]
    assert not found["ok"] and verdicts == [
        ("a b.txt", "different"),
        ("docs/new.txt", "missing"),
        ("../b.txt", "outside"),
    ], found

    # An unreadable file is an error next to the list of the others.
    (folder / "extra").chmod(0)
    result = cli.result("file", "checksum", folder / "a b.txt", folder / "extra")
    assert result.returncode == FAILED and "extra: " in result.stderr, result
    assert result.stdout.endswith("  a b.txt\n"), result
    (folder / "extra").chmod(0o600)


def returning_root(cli):
    """A root comes back although the folders above it were gone too."""
    top = ROOT / "one"
    root = top / "two/three"
    root.mkdir(parents=True)
    (root / "first.txt").write_text("1")
    cli.json("file", "folder", root)

    def listed(name):
        return name in cli.result("file", "entries", "--json").stdout

    wait("nested root", lambda: listed("first.txt"))
    shutil.rmtree(top)
    wait("missing root", lambda: not listed("first.txt"))
    # As when another branch brings this folder back, but in slow steps.
    for folder in (top, root.parent, root):
        sleep(0.6)
        folder.mkdir()
    (root / "second.txt").write_text("2")
    wait("root is listed again", lambda: listed("second.txt"))
    shutil.rmtree(top)
    cli.json("file", "folder", ROOT)


def archives(cli):
    """Extract and compress without a dialog and without replacing anything."""
    folder = ROOT / "archives"
    (folder / "more").mkdir(parents=True)
    (folder / "one.txt").write_text("one")
    (folder / "more/two.txt").write_text("two")

    def secret(line, *args):
        """The exit code and the reply with this line as the password."""
        done = sp.run(
            [APP, "file", *map(str, args), "--password-stdin", "--json"],
            check=False,
            input=line,
            capture_output=True,
            text=True,
            timeout=60,
        )
        assert not line.strip() or line.strip() not in done.stdout + done.stderr
        return done.returncode, json.loads(done.stdout or done.stderr)

    items = folder / "one.txt", folder / "more"
    made = cli.json("file", "compress", *items)
    assert made == {"paths": [str(folder / "archives.zip")], "left_out": []}
    with ZipFile(made["paths"][0]) as archive:
        assert {"one.txt", "more/two.txt"} <= set(archive.namelist())
    # A taken name gets a number.
    assert cli.text("file", "compress", *items) == f"{folder / 'archives 2.zip'}\n"
    archive = folder / "archives.zip"
    for expected in ("archives", "archives 2"):
        made = cli.json("file", "extract", archive)
        assert made["paths"] == [str(folder / expected)]
        assert (folder / expected / "more/two.txt").read_text() == "two"
    made = cli.json("file", "extract", archive, "--here")
    assert sorted(made["paths"]) == [str(folder / "more 2"), str(folder / "one 2.txt")]
    cli.json("file", "extract", archive, "--to", ROOT / "docs")
    assert (ROOT / "docs/one.txt").read_text() == "one"
    cli.fails(USAGE, "file", "extract", archive, "--here", "--to", ROOT)
    cli.fails(MISSING, "file", "extract", folder / "nothing.zip")
    cli.fails(FAILED, "file", "extract", folder / "one.txt")

    numbers = folder / "more/numbers"
    numbers.write_text(" ".join(str(n * n) for n in range(50_000)))
    options = "file", "compress", numbers, "--format", "tar.gz", "--level"
    sizes = [
        Path(cli.json(*options, level)["paths"][0]).stat().st_size
        for level in ("fast", "normal", "smallest")
    ]
    assert sizes == sorted(sizes, reverse=True) and len(set(sizes)) == 3, sizes
    cli.fails(USAGE, *options, "9")

    # A password comes only from the standard input.
    options = "--name", "locked", "--format", "7z", "--hide-names"
    code, reply = secret("pass wörd\n", "compress", folder / "one.txt", *options)
    locked = folder / "locked.7z"
    assert code == 0 and reply["paths"] == [str(locked)], reply
    assert "password" in cli.fails(FAILED, "file", "extract", locked)
    assert secret("not this one\n", "extract", locked)[0] == FAILED
    assert secret("\n", "extract", locked)[0] == USAGE
    assert not (folder / "locked").exists()
    code, reply = secret("pass wörd\n", "extract", locked)
    assert code == 0 and (folder / "locked/one.txt").read_text() == "one", reply
    tar = "--format", "tar.gz"
    assert secret("x-secret-x\n", "compress", folder / "one.txt", *tar)[0] == USAGE
    cli.fails(USAGE, "file", "compress", folder / "one.txt", "--hide-names")
    cli.fails(USAGE, "file", "compress", folder / "one.txt", "--name", "a/b")
    assert not [p.name for p in folder.iterdir() if p.name.startswith(".")]
    # Files has shown each result. Leave a short list for what follows.
    cli.json("file", "collapse")


def exercise(cli):
    for path in ("src/inner", "docs"):
        (ROOT / path).mkdir(parents=True)
    for path in ("a.txt", "b.txt", ".hidden", "src/main.rs"):
        (ROOT / path).write_text("one\ntwo wörds\nthree\n")
    before = cli.active()
    assert cli.json("file", "views")["views"] == []
    cli.fails(MISSING, "file", "folder", ROOT)

    # A folder adds a Files view behind the terminal, which keeps the keyboard.
    opened = cli.json("file", "open", ROOT)
    assert opened["kind"] == "files" and opened["path"] == str(ROOT)
    files = opened["view"]
    assert cli.active() == before
    (view,) = cli.json("file", "views")["views"]
    assert view["view"] == files and view["folder"] == str(ROOT)
    cli.fails(MISSING, "file", "refresh", "--view", 987654)
    cli.fails(MISSING, "file", "folder", ROOT / "nothing")
    cli.fails(USAGE, "file", "folder", ROOT / "a.txt")

    # The list of a view that is shown.
    shown = cli.json("file", "show", "--focus")
    assert shown["view"] == files and shown["visible"]
    assert shown["hidden"] and ".hidden" in names(cli)
    cli.json("file", "set", "--hidden", "off")
    listing = names(cli)
    assert "a.txt" in listing and ".hidden" not in listing
    view = cli.json(
        "file", "set", "--hidden", "on", "--mode", "details", "--sort", "size"
    )
    assert (view["hidden"], view["mode"], view["sort"]) == (True, "details", "size")
    assert ".hidden" in names(cli)
    cli.json("file", "set", "--hidden", "off", "--mode", "list", "--sort", "name")
    assert view["ignored"]
    assert not cli.json("file", "set", "--ignored", "off")["ignored"]
    assert "no ignored files" in cli.text("file", "views")
    cli.json("file", "set", "--ignored", "on")
    first = cli.json("file", "entries", "--limit", 2)
    assert len(first["entries"]) == 2 and first["next"] == 2
    cli.fails(USAGE, "file", "entries", "--limit", 0)
    cli.fails(USAGE, "file", "set", "--columns", "nothing")
    assert "size" in cli.text("file", "columns")

    cli.json("file", "expand", ROOT / "src")
    assert "main.rs" in names(cli)
    cli.json("file", "collapse", ROOT / "src")
    assert "main.rs" not in names(cli)
    cli.fails(MISSING, "file", "expand", HOME)
    cli.fails(USAGE, "file", "expand", ROOT / "b.txt")
    assert cli.json("file", "views")["views"][0]["expanded"] == []
    view = cli.json("file", "select", ROOT / "a.txt", ROOT / "b.txt")
    assert sorted(view["selected"]) == [str(ROOT / "a.txt"), str(ROOT / "b.txt")]
    view = cli.json("file", "set", "--filter", "b.t")
    assert view["filter"] == "b.t"
    cli.json("file", "set", "--filter", "")
    # A filter takes the selection only while it hides the entry.
    cli.json("file", "select", ROOT / "a.txt")
    for text, selected in (("a.t", True), ("b.t", False), ("", True)):
        view = cli.json("file", "set", "--filter", text)
        assert view["selected"] == [str(ROOT / "a.txt")] * selected, (text, view)
    # It does not return after the user selected nothing.
    cli.json("file", "set", "--filter", "b.t")
    cli.json("file", "select")
    assert cli.json("file", "set", "--filter", "")["selected"] == []

    # Another folder, back, up and a reveal.
    assert cli.json("file", "folder", ROOT / "src")["folder"] == str(ROOT / "src")
    assert cli.json("file", "folder", "--go", "back")["folder"] == str(ROOT)
    assert cli.json("file", "folder", "--go", "up")["folder"] == str(ROOT.parent)
    view = cli.json("file", "show", ROOT / "src/main.rs")
    assert view["selected"] == [str(ROOT / "src/main.rs")]
    assert cli.json("file", "folder", ROOT)["folder"] == str(ROOT)
    assert cli.json("file", "follow", "fixed")["follow"] == "fixed"
    cli.fails(MISSING, "file", "follow", "session", "--session", 987654)

    # A file opens at a line and column, counted in characters.
    text = ROOT / "a.txt"
    opened = cli.json("file", "open", text, "--line", 2, "--column", 7, "--focus")
    assert opened["kind"] == "editor" and opened["current"]
    (document,) = [
        d for d in cli.json("editor", "list")["documents"] if d["path"] == str(text)
    ]
    assert (document["line"], document["column"]) == (2, 7), document
    cli.fails(MISSING, "file", "open", ROOT / "nothing")
    cli.fails(USAGE, "file", "open", ROOT, "--line", 2)
    # Somebody has the keyboard there now. The next file stays behind.
    opened = cli.json("file", "open", ROOT / "b.txt")
    assert not opened["current"]

    # Changes on the disk. Open documents follow, and nothing is replaced.
    done = cli.json("file", "rename", text, "c.txt")
    text = ROOT / "c.txt"
    assert done["changes"] == [{"path": str(ROOT / "a.txt"), "to": str(text)}]
    assert str(text) in [d["path"] for d in cli.json("editor", "list")["documents"]]
    cli.fails(FAILED, "file", "rename", text, "b.txt")
    cli.fails(USAGE, "file", "rename", text, "x/y")
    cli.json("file", "move", text, "--to", ROOT / "docs")
    assert (ROOT / "docs/c.txt").is_file() and not text.exists()
    # Files offers to undo it, as after a move with the mouse.
    wait("Undo", lambda: text_at((136, 808, 182, 832)))
    click(158, 820)
    wait("undone move", text.is_file)
    assert not (ROOT / "docs/c.txt").exists()
    cli.json("file", "copy", ROOT / "b.txt", "--to", ROOT / "docs")
    # An item that is named twice counts once.
    twice = [ROOT / "b.txt"] * 2
    (copied,) = cli.json("file", "duplicate", *twice)["changes"]
    assert Path(copied["to"]).read_text() == (ROOT / "b.txt").read_text()
    cli.fails(USAGE, "file", "move", ROOT / "b.txt")
    archives(cli)

    # Standard folders need an option. Without it nothing happens.
    config = HOME / ".config"
    cli.fails(USAGE, "file", "rename", config, "moved")
    cli.fails(USAGE, "file", "move", config, "--to", ROOT)
    cli.fails(USAGE, "file", "trash", config)
    cli.fails(USAGE, "file", "trash", HOME)
    assert config.is_dir()

    properties = cli.json("file", "properties", ROOT / "b.txt")
    assert "size" in [p["column"] for p in properties["properties"]]
    photo_properties(cli)
    checksums(cli)
    returning_root(cli)

    # A failed request leaves the list, and after a click elsewhere the address
    # names the listed folder again.
    def state():
        return cli.json("file", "views")["views"][0]

    cli.json("file", "folder", ROOT)
    cli.json("file", "show", "--focus")
    keys("ctrl+l", "ctrl+a")
    x("type", str(ROOT / "nothing"))
    keys("Return")
    wait("failed request", lambda: "Cannot list" in (state()["notice"] or ""))
    assert state()["folder"] == str(ROOT)
    click(120, 500)  # An empty part of the list.
    sp.run(["xclip", "-selection", "clipboard"], input=b"-", check=True)
    keys("ctrl+l", "ctrl+a", "ctrl+c")
    assert clipboard() == str(ROOT)
    keys("Escape")

    # New files and Move to keep following the terminal.
    assert cli.json("file", "follow", "active")["follow"] == "active"
    wait("folder of the terminal", lambda: state()["folder"] == str(HOME.resolve()))
    cli.json("file", "show", "--focus")
    keys("ctrl+n")
    x("type", "made.txt")
    keys("Return")
    made = HOME.resolve() / "made.txt"
    wait("new file", made.is_file)
    assert state()["follow"] == "active"
    wait("listed file", lambda: "made.txt" in names(cli))
    cli.json("file", "select", made)
    cli.json("file", "show", "--focus")
    keys("ctrl+m")
    x("type", str(ROOT / "docs"))
    keys("Return")
    wait("moved file", (ROOT / "docs/made.txt").is_file)
    assert state()["follow"] == "active"

    # Agents need the permission to change files.
    rules(input="deny", manage="deny")
    agent = Agent(cli.api)
    code, _, _ = agent.run("file", "move", ROOT / "b.txt", "--to", ROOT / "src")
    assert code == DENIED and (ROOT / "b.txt").exists()
    code, _, _ = agent.run("file", "trash", ROOT / "b.txt")
    assert code == DENIED and (ROOT / "b.txt").exists()
    archive = ROOT / "archives/archives.zip"
    code, _, _ = agent.run("file", "extract", archive, "--to", ROOT / "src")
    assert code == DENIED and not (ROOT / "src/one.txt").exists()
    code, _, _ = agent.run("file", "compress", ROOT / "b.txt")
    assert code == DENIED and not (ROOT / "b.zip").exists()
    code, _, _ = agent.run(
        "file", "checksum", ROOT / "b.txt", "--save", ROOT / "MD5SUMS"
    )
    assert code == DENIED and not (ROOT / "MD5SUMS").exists()
    code, out, err = agent.run("file", "checksum", ROOT / "b.txt")
    assert code == 0 and "  b.txt" in out, (out, err)
    code, out, err = agent.run("file", "views", "--json")
    assert code == 0, (out, err)
    # Even with it, no archive reaches the settings with the permissions.
    rules(input="allow")
    profile = config / "gladterm"
    archive.rename(config / "gladterm.zip")
    before = sorted(config.iterdir()), sorted(profile.iterdir())
    code, out, err = agent.run("file", "extract", config / "gladterm.zip")
    assert code == DENIED, (out, err)
    assert (sorted(config.iterdir()), sorted(profile.iterdir())) == before
    code, out, err = agent.run("file", "extract", config / "gladterm.zip", "--to", ROOT)
    assert code == 0 and (ROOT / "one.txt").is_file(), (out, err)


if __name__ == "__main__":
    main(exercise)
