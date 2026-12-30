"""gladterm window in a real window. Xvfb has no window manager, so nothing here
tests maximizing, minimizing or which window is on top."""

from cli import DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from flow import settings_window, visible_windows, wait, window_name, x


def exercise(cli):
    def windows():
        return {w["window"]: w for w in cli.json("window", "list")["windows"]}

    def state(number=cli.window):
        return cli.json("window", "get", "--window", number)

    def session(number):
        return next(
            (s for s in cli.api.call("list")["sessions"] if s["id"] == number), None
        )

    assert set(windows()) == {cli.window}
    first = state()
    assert first["tabs"] == 1 and first["tab"] == 1 and first["blocked"] is None
    assert windows()[cli.window]["tabs"] == 1
    head, row = cli.text("window", "list").splitlines()
    assert head.split() == ["WINDOW", "TABS", "PANES", "TITLE"]
    assert row.startswith(str(cli.window))
    cli.fails(MISSING, "window", "get", "--window", 1)

    cli.text("window", "rename", "My work")
    wait("window title", lambda: "My work" in window_name(cli.wid))
    assert state()["name"] == "My work"
    cli.fails(USAGE, "window", "rename")
    cli.text("window", "rename", "--reset")
    wait("automatic title", lambda: window_name(cli.wid) == "GladTerm · Session 1")

    cli.text("window", "resize", "--width", 900, "--height", 700)
    wait("size", lambda: (state()["width"], state()["height"]) == (900, 700))
    cli.text("window", "resize", "--height", 640)
    wait("height", lambda: (state()["width"], state()["height"]) == (900, 640))
    cli.fails(USAGE, "window", "resize", "--width", 100)
    cli.fails(USAGE, "window", "resize")
    cli.fails(USAGE, "window", "fullscreen", "maybe")

    # A second window with a program. A missing one leaves no window behind.
    pane = state()["pane"]
    made = cli.json(
        *("window", "new", "--title", "Second", "--directory", HOME),
        *("--", "/bin/sleep", "600"),
    )
    second = made["window"]
    assert set(windows()) == {cli.window, second}
    assert windows()[second]["title"] == "Second"
    assert session(made["session"])["controlled"]
    assert state()["pane"] == pane and state()["tab"] == 1
    cli.fails(MISSING, "window", "new", "--agent", "nobody", "--window", cli.window)
    missing = HOME / "missing"
    where = "--window", cli.window, "--directory", missing
    for command in ("window", "tab"):
        message = cli.fails(MISSING, command, "new", *where)
        assert str(missing) in message and "program" not in message, message
    assert set(windows()) == {cli.window, second}
    # Without a hint the commands cannot guess between several windows.
    assert "window list" in cli.fails(USAGE, "window", "get")
    # Conflicting targets must never silently rename the last window.
    cli.fails(
        USAGE, "window", "rename", "--window", cli.window, "--window", second, "Wrong"
    )
    assert state(second)["name"] == "Second"
    cli.text("window", "rename", "--window", second, "--", "--计划 甲")
    assert state(second)["name"] == "--计划 甲"
    unknown = cli.fails(MISSING, "window", "get", "--window", 99999)
    assert "99999" in unknown and "window list" in unknown, unknown

    rules(input="deny", manage="deny")
    agent = Agent(cli.api)
    for words in (
        ("window", "new", "--", "true"),
        ("window", "close", "--end"),
    ):
        code, _, err = agent.run(*words[:2], "--window", second, *words[2:])
        assert code == DENIED, (words, code, err)
    assert second in windows()

    message = cli.fails(FAILED, "window", "close", "--window", second)
    assert "--keep" in message and "--end" in message
    cli.fails(USAGE, "window", "close", "--keep", "--end", "--window", second)
    cli.text("window", "close", "--keep", "--window", second)
    wait("closed window", lambda: second not in windows())
    assert not session(made["session"])["controlled"]
    third = cli.json("window", "new", "--tool", "files", "--window", cli.window)
    assert third["session"] is None
    cli.text("window", "close", "--window", third["window"])
    wait("closed tool window", lambda: third["window"] not in windows())
    fourth = cli.json("window", "new", "--window", cli.window)
    cli.text("window", "close", "--end", "--window", fourth["window"])
    wait("closed window with its session", lambda: fourth["window"] not in windows())
    assert session(fourth["session"]) is None

    # Windows for the user.
    for page, name in (("keys", "Keyboard shortcuts"), ("fonts", "Settings")):
        cli.text("settings", "open", page, "--window", cli.window)
        settings_window(cli.wid, f"GladTerm · {name}")
    x("key", "Escape")
    wait("settings closed", lambda: visible_windows(cli.wid) == [cli.wid])
    cli.text(
        *("search", "window", "--section", "commands", "--focus"),
        *("--window", cli.window),
    )
    settings_window(cli.wid, "GladTerm · Command palette")
    x("key", "Escape")
    wait("search closed", lambda: visible_windows(cli.wid) == [cli.wid])

    # The answer arrives although the last window ends the program.
    cli.text("window", "close", "--keep", "--window", cli.window)
    wait("no window", lambda: not windows())
    # The service notices the end of the program a moment later.
    wait("session goes on", lambda: session(1) and not session(1)["controlled"])


if __name__ == "__main__":
    main(exercise, keep=False)
