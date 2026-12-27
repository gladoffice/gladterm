"""Open files the way a file manager does, in a running window and without one."""

import os
import subprocess as sp
from pathlib import Path
from time import sleep

from cli import APP, DENIED, FAILED, HOME, USAGE, Agent, main, rules
from cli_notification import SHOWN, desktop, nothing_shown
from flow import wait, x

WORK = HOME.resolve() / "work"
LAYOUT = HOME / ".local/state/gladterm/last-window.json"


def exercise(cli):
    folder = WORK / "a folder"
    folder.mkdir(parents=True)
    names = ['it\'s "one" 50%25 $HOME.txt', "文件 二.md", "three.txt", "four.txt"]
    first, second, third, fourth = files = [folder / name for name in names]
    # Opening must never run a program.
    ran = WORK / "ran"
    for path in files:
        path.write_text(f"#!/bin/sh\ntouch {ran}\n")
        path.chmod(0o700)

    def documents():
        return cli.json("editor", "list")["documents"]

    def settled():
        """Colors and folds of a file come after its text."""
        seen = documents()
        while True:
            sleep(0.5)
            last, seen = seen, documents()
            if seen == last:
                return seen

    def shown():
        return [d["path"] for d in documents() if d["current"] and d["visible"]]

    def tabs():
        return cli.json("tab", "list")["tabs"]

    # Two files in one new tab, with the keyboard. One comes as an address.
    terminal = cli.active()
    cli.text(first, second.as_uri())
    assert len(tabs()) == 2 and tabs()[1]["active"]
    assert {d["path"] for d in documents()} == {str(first), str(second)}
    assert len({d["view"] for d in documents()}) == 1
    assert shown() == [str(second)]
    x("key", "ctrl+End")
    x("type", "typed")
    wait("text in the document", lambda: any(d["unsaved"] for d in documents()))

    # The visible Editor takes another file, and an open one keeps its edits.
    cli.text("edit", third)
    assert shown() == [str(third)] and len(tabs()) == 2
    cli.text("pane", "focus", "--pane", terminal)
    cli.text(second)
    assert shown() == [str(second)] and len(tabs()) == 2
    assert next(d for d in documents() if d["path"] == str(second))["unsaved"]

    # An Editor in a tab behind stays there.
    cli.text("pane", "focus", "--pane", terminal)
    cli.text(fourth)
    assert shown() == [str(fourth)] and len(tabs()) == 3

    # A folder opens in Files.
    cli.text(folder.as_uri())
    views = cli.json("file", "views")["views"]
    assert [v["folder"] for v in views if v["visible"]] == [str(folder)]

    # What cannot open changes nothing.
    before = settled()
    cli.fails(FAILED, "edit", WORK / "missing")
    cli.fails(FAILED, "edit", "/dev/null")
    cli.fails(USAGE, "edit", "file://host.example/etc/hostname")
    cli.fails(USAGE, "edit")
    agent = Agent(cli.api)
    rules(layout="deny")
    code, _, error = agent.run(third)
    assert code == DENIED, (code, error)
    after = documents()
    assert after == before, [pair for pair in zip(before, after) if pair[0] != pair[1]]

    # A name that is not UTF-8 stops nothing else, and the desktop says so.
    broken = os.fsencode(folder) + b"/\xff.txt"
    Path(os.fsdecode(broken)).write_text("text\n")
    fifth = folder / "five.txt"
    fifth.write_text("text\n")
    p = sp.run([APP, broken, fifth], check=False, capture_output=True, timeout=30)
    assert p.returncode == FAILED and b"UTF-8" in p.stderr, p
    assert str(fifth) in shown()
    # The first notification. The refused agent above shows the user nothing.
    body = SHOWN.get(timeout=12)["body"]
    assert "UTF-8" in body, body
    sixth = folder / "six.txt"
    sixth.write_text("text\n")
    p = cli.result(WORK / "missing", sixth)
    assert p.returncode == FAILED and "missing" in p.stderr, p
    assert str(sixth) in shown()
    assert "missing" in SHOWN.get(timeout=12)["body"]
    nothing_shown()

    many = [WORK / f"{n}.txt" for n in range(22)]
    for path in many:
        path.write_text("text\n")
    cli.text("edit", *many)
    opened = {d["path"] for d in documents()}
    assert len(opened & {str(path) for path in many}) == 20

    def windows():
        return cli.json("window", "list")["windows"]

    # The normal window saves its layout.
    cli.text("window", "close", "--keep", "--discard")
    wait("no window", lambda: not windows())
    code, _, error = agent.run(third)
    assert code == DENIED and not windows(), (code, error)
    normal = sp.Popen([APP])
    wait("the normal window", windows)
    wait("a saved layout", LAYOUT.is_file)
    cli.text("window", "close", "--keep")
    normal.wait(12)
    saved = LAYOUT.read_bytes()

    # Without a window, one starts with nothing but the files.
    cli.text(first, third)
    (window,) = windows()
    assert window["tabs"] == 1
    assert {d["path"] for d in documents()} == {str(first), str(third)}
    assert shown() == [str(third)]
    cli.text("window", "close", "--keep")
    wait("no window", lambda: not windows())
    assert LAYOUT.read_bytes() == saved
    assert not ran.exists()


if __name__ == "__main__":
    with desktop():
        main(exercise)
