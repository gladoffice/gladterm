"""gladterm search in a real window."""

import json
from pathlib import Path
from time import sleep

from chat_links import agent as agent_program
from cli import APP, DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from crash import window
from flow import focused, wait, x
from history_search import copied_result, said
from workspace import title

from tests.opencode_acp import ready


def transcript(path, *rows):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(json.dumps(row) + "\n" for row in rows))


def says(api, text):
    """A session that printed a text and waits."""
    argv = ["/bin/sh", "-c", f"echo {text}; exec cat"]
    return api.call("spawn", argv=argv, cwd=str(HOME), cols=80, rows=24)["id"]


def terminals(cli):
    pane = cli.active()
    (HOME / "items").write_text("for i in $(seq 90); do echo item-$i end; done\n")
    x("type", "sh items")
    x("key", "Return")

    def find(*args):
        return cli.json("search", "terminals", *args)["matches"]

    wait("output", lambda: find("item-90 end"))
    (hit,) = find("ITEM-42", "--word", "--context", 1)
    assert (hit["session"], hit["pane"], hit["tab"]) == (1, pane, 1), hit
    assert hit["text"] == "item-42 end" and hit["column"] == 1
    assert (hit["before"], hit["after"]) == (["item-41 end"], ["item-43 end"])
    assert not find("ITEM-42", "--case")
    result = cli.json(
        "search", "terminals", "^item-[0-9]+ end$", "--regex", "--limit", 3
    )
    assert [m["text"] for m in result["matches"]] == [
        f"item-{n} end" for n in (90, 89, 88)
    ]
    assert result["truncated"] and result["searched"] == 1
    assert "--limit" in cli.text("search", "terminals", "item-", "--limit", 1)

    # A session without a window, and one that does not exist.
    hidden = says(cli.api, "hidden-42")
    wait("hidden output", lambda: find("hidden-42", "--session", hidden))
    (other,) = find("hidden-42", "--all")
    assert other["session"] == hidden and other["pane"] is None
    cli.fails(MISSING, "search", "terminals", "x", "--session", 999)
    cli.fails(MISSING, "search", "terminals", "x", "--pane", 999)
    cli.fails(USAGE, "search", "terminals", "(", "--regex")
    cli.fails(USAGE, "search", "terminals", " ")

    # Go to a result, but never to a line that now holds something else.
    go = ("search", "go", hit["line"], "--pane", pane)
    before = focused()
    assert cli.json(*go, "--text", hit["text"])["line"] == hit["line"]
    assert focused() == before
    wait(
        "scrolled",
        lambda: "item-42 end" in cli.text("cli", "get-text", "--pane-id", pane),
    )
    assert "item-90 end" not in cli.text("cli", "get-text", "--pane-id", pane)
    cli.fails(MISSING, *go, "--text", "item-43")
    cli.fails(MISSING, "search", "go", 99999, "--pane", pane)
    cli.fails(USAGE, "search", "go", 0, "--pane", pane)
    return hidden


def files(cli):
    folder = HOME / "project"
    (folder / "src").mkdir(parents=True)
    (folder / "src/needle.txt").write_text("one\n中文 Needle here\nthree\n")
    (folder / ".hidden").write_text("needle\n")

    def find(*args):
        found = cli.json("search", "files", *args, "--directory", folder)
        return [
            (str(Path(m["path"]).relative_to(folder)), m["line"], m["column"])
            for m in found["matches"]
        ]

    name, line = ("src/needle.txt", None, None), ("src/needle.txt", 2, 4)
    both = find("needle")
    assert len(both) == 2 and set(both) == {name, line}, both
    assert find("needle", "--names") == [name]
    assert find("needle", "--contents") == [line]
    assert find("needle", "--contents", "--case") == []
    assert (".hidden", 1, 1) in find("needle", "--hidden")
    assert find("needle", "--contents", "--glob", "*.rs") == []
    found = cli.json(
        *("search", "files", "needle", "--contents", "--context", 1),
        *("--directory", folder),
    )
    assert found["matches"][0]["before"] == ["one"]
    assert found["matches"][0]["after"] == ["three"]
    cli.fails(MISSING, "search", "files", "x", "--directory", folder / "no")
    cli.fails(USAGE, "search", "files", "x", "--names", "--contents")


def conversations(cli):
    row = {
        "type": "user",
        "cwd": str(HOME / "project"),
        "sessionId": "demo-session",
        "timestamp": "2026-01-03T11:00:00Z",
        "message": {"role": "user", "content": "Repair the violet widget"},
    }
    transcript(HOME / ".claude/projects/demo/demo-session.jsonl", row)
    find = ("search", "conversations")
    (hit,) = cli.json(*find, "violet")["matches"]
    assert hit["conversation"] == "demo-session" and hit["agent"] == "claude"
    assert hit["speaker"] == "user" and hit["at"] == 0
    assert cli.json(*find, "violet", "--directory", HOME / "else")["matches"] == []
    for one, other in (
        (("--agent", "claude"), ("--agent", "codex")),
        (("--agent", "claude"), ("--agent", "opencode")),
        (("--agent", "claude"), ("--agent", "agy")),
        (("--speaker", "user"), ("--speaker", "assistant")),
        (("--conversation", "DEMO"), ("--conversation", "session")),
    ):
        assert cli.json(*find, "violet", *one)["matches"] == [hit]
        assert cli.json(*find, "violet", *other)["matches"] == []
    cli.fails(USAGE, *find, "violet", "--time", "tomorrow")
    assert cli.json("search", "edits", HOME / "project/none.rs")["matches"] == []
    return hit


def search_window(cli, hit):
    def opened():
        return cli.result("screenshot", "window", "--of", "search").returncode == 0

    # A new window takes the keyboard, so it must be asked for.
    before = focused()
    assert "--focus" in cli.fails(USAGE, "search", "window", "item")
    cli.fails(MISSING, "search", "close")
    assert not opened() and focused() == before
    cli.fails(
        *(MISSING, "search", "window", "--focus"),
        *("--conversation", "no-such-conversation"),
    )
    cli.text("search", "window", "item-42", "--focus")
    wait("search window", opened)
    # From here on it only changes what the window shows.
    cli.text("search", "window", "needle", "--section", "files", "--names")
    cli.text(
        *("search", "window", "--conversation", hit["conversation"]),
        *("--at", hit["at"]),
    )
    cli.fails(USAGE, "search", "window", "x", "--word")
    cli.fails(USAGE, "search", "window", "x", "--section", "help")
    cli.fails(USAGE, "search", "window", "--at", 3)
    cli.text("search", "close")
    wait("closed", lambda: not opened())


def indexes(cli):
    folder = HOME / "project"
    listing = cli.json("search", "indexes")
    assert listing["indexes"] == []
    missing = cli.fails(MISSING, "search", "index", folder / "no")
    assert str(folder / "no") in missing, missing
    (index,) = cli.json("search", "index", folder)["indexes"]
    assert index["directory"] == str(folder) and not index["contents"]
    # Only the names come from the index, and the text is read live.
    find = ("search", "files", "need.e", "--regex", "--indexed", "--directory", folder)
    assert cli.json(*find, "--names")["indexed"]
    found = cli.json(*find)
    assert len(found["matches"]) == 2 and not found["indexed"], found
    assert cli.json("search", "exclude", folder / "src")["excluded"]
    assert not cli.json("search", "exclude", folder / "src", "--undo")["excluded"]
    before = listing["refresh"]
    changed = cli.json("search", "refresh", "off" if before else "on")
    assert changed["refresh"] != before
    assert cli.json("search", "index", folder, "--delete")["indexes"] == []


def exercise(cli):
    pane = cli.active()
    hidden = terminals(cli)
    files(cli)
    hit = conversations(cli)
    search_window(cli, hit)
    indexes(cli)
    assert cli.active() == pane

    # An agent needs the permission for everything but its own terminal.
    rules(read="deny", manage="deny")
    agent = Agent(cli.api)
    for command in (
        ("search", "terminals", "hidden", "--session", hidden),
        ("search", "terminals", "hidden", "--all"),
        ("search", "conversations", "violet"),
        ("search", "files", "needle", "--directory", str(HOME)),
        ("search", "exclude", str(HOME)),
    ):
        code, out, _ = agent.run(*command, "--window", cli.window, "--json")
        assert code == DENIED and "hidden-42" not in out and "violet" not in out
    code, _, error = agent.run("search", "terminals", "x", "--window", cli.window)
    assert code == 0, error
    rules(read="allow", manage="deny")
    find = ("search", "terminals", "hidden-42", "--session", str(hidden))
    code, out, error = agent.run(*find, "--window", cli.window)
    assert code == 0 and "hidden-42" in out, error

    # Two windows: a pane number of one never means a pane of the other.
    second = says(cli.api, "second-42")
    with window(second, cli=[APP]):
        assert cli.result("search", "terminals", "x").returncode in (
            FAILED,
            USAGE,
            MISSING,
        )
        here = ("search", "terminals", "second-42", "--window", cli.window)
        wait("second output", lambda: cli.json(*here, "--session", second)["matches"])
        assert cli.json(*here)["matches"] == []

    # A conversation from the command line stays open, although the search
    # last showed the one in Chat.
    memory = HOME / ".local/state/gladterm/search.json"
    memory.write_text('{"conversations": {"current": true}}')
    with window(
        cli=[APP, "run", "python3", "--acp", "--", "-c", agent_program("Hi")]
    ) as wid:
        wait("Chat open", ready, timeout=55)
        here = ("--window", int(x("getwindowpid", wid)), "--focus")
        cli.text("search", "window", "--conversation", hit["conversation"], *here)
        title(wid, "AI conversations")
        sleep(1)
        when = "2026-01-03T11:00:00Z"
        copied_result(said("User", "Repair the violet widget", when))


if __name__ == "__main__":
    main(exercise)
