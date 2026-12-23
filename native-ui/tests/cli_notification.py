"""gladterm notification in a real window."""

from cli import DENIED, FAILED, MISSING, USAGE, Agent, main, rules
from flow import click, wait, x


def exercise(cli):
    def inbox(*args):
        return cli.json("notification", "list", *args)["notifications"]

    first = cli.active()
    x("key", "ctrl+shift+t")
    wait("second tab", lambda: cli.active() != first)
    second = cli.active()

    # The user sends one for the first pane. It takes neither focus nor tab.
    added = cli.json("notification", "show", "Tests failed", "2 of 40", "--pane", first)
    assert added["window"]
    assert cli.active() == second
    (entry,) = inbox()
    assert entry["id"] == added["id"] and not entry["read"]
    assert (entry["title"], entry["text"]) == ("Tests failed", "2 of 40")
    assert entry["from"] is None and entry["pane"] == first
    head, row = cli.text("notification", "list").splitlines()
    assert head.split()[0] == "ID" and row.startswith(f"{entry['id']}*")

    cli.text("notification", "mark-read", entry["id"])
    assert inbox("--unread") == [] and inbox()[0]["read"]
    cli.fails(MISSING, "notification", "mark-read", 999999)
    cli.fails(MISSING, "notification", "show", "Lost", "--pane", 999)
    cli.fails(USAGE, "notification", "show", "two\nlines")
    cli.fails(USAGE, "notification", "show", "x" * 81)
    cli.fails(USAGE, "notification", "show", "x", "--urgency", "extreme")

    # An agent cannot hide who it is, or remove what others sent.
    agent = Agent(cli.api)
    rules(manage="deny")
    code, out, error = agent.run("notification", "show", "Allow this?", "--pane", first)
    assert code == 0, error
    own = int(out)
    sent = next(entry for entry in inbox() if entry["id"] == own)
    assert sent["from"] == "claude"
    assert agent.run("notification", "clear", entry["id"])[0] == DENIED
    assert agent.run("notification", "mute", "--pane", first)[0] == DENIED
    assert agent.run("notification", "clear", own)[0] == 0
    assert [e["id"] for e in inbox()] == [entry["id"]]
    codes = [agent.run("notification", "show", f"Step {i}")[0] for i in range(12)]
    assert codes[-1] == FAILED and codes.count(0) == 9, codes

    cli.text("notification", "clear")
    assert inbox() == []

    # A muted session still reaches the Inbox.
    cli.text("notification", "mute", "--pane", first)
    session = next(p for p in cli.json("pane", "list")["panes"] if p["pane"] == first)
    listing = cli.json("notification", "list")
    assert listing["muted"] == [session["session"]]
    cli.text("notification", "unmute", "--pane", first)
    assert cli.json("notification", "list")["muted"] == []

    # A click in the Inbox selects the pane.
    cli.text("notification", "show", "Look here", "--pane", first, "--urgency", "low")
    x("key", "ctrl+shift+m")
    wait("read in the open Inbox", lambda: inbox("--unread") == [])
    assert cli.active() == second
    click(90, 150)
    wait("pane of the message", lambda: cli.active() == first)


if __name__ == "__main__":
    main(exercise)
