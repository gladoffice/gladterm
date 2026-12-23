"""gladterm pane in a real window."""

from cli import MISSING, USAGE, main


def exercise(cli):
    listing = cli.json("pane", "list")
    assert listing["window"] == cli.window
    (pane,) = listing["panes"]
    assert pane["session"] == 1 and pane["active"]
    head, row = cli.text("pane", "list").splitlines()
    assert head.split() == ["PANE", "TAB", "SESSION", "SIZE", "TITLE"]
    assert row.startswith(f"{pane['pane']}*")
    cli.fails(MISSING, "pane", "list", "--window", 1)
    cli.fails(USAGE, "pane", "list", "--unknown")
    assert "pane list" in cli.text("pane", "list", "--help")


if __name__ == "__main__":
    main(exercise)
