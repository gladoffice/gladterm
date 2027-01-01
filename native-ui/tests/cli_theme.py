"""gladterm theme in a real window."""

import json

import classic
from cli import DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from flow import (
    child_window,
    count,
    drag_to_new_window,
    focused,
    return_to_main,
    settings_window,
    title,
    wait,
    x,
)

CONFIG = HOME / ".config/gladterm"
THEMES = CONFIG / "themes"
SCREEN = (0, 0, 1600, 1100)


def saved():
    return json.loads((CONFIG / "settings.json").read_bytes())


def read(cli):
    listing = cli.json("theme", "list")
    assert listing["mode"] == "dark" and listing["interface"] == "graphite-gray"
    assert listing["terminal"] == "gladterm" and listing["editor"] == "follow_terminal"
    github = next(t for t in listing["themes"] if t["theme"] == "github")
    assert github["source"] == "builtin" and github["used_by"] == []
    assert github["parts"] == ["terminal", "editor"]
    only = cli.json("theme", "list", "--for", "interface")["themes"]
    assert only and all("interface" in t["parts"] for t in only)
    assert "Color mode: dark" in cli.text("theme", "list")

    colors = cli.json("theme", "show")
    assert colors["theme"] is None and set(colors["dark"]) == set(github["parts"]) | {
        "interface"
    }
    assert len(colors["light"]["terminal"]) == 22
    one = cli.json("theme", "show", "github", "--for", "editor", "--mode", "dark")
    assert one["light"] is None and list(one["dark"]) == ["editor"]
    cli.fails(MISSING, "theme", "show", "Nothing")
    cli.fails(USAGE, "theme", "show", "github", "--for", "interface")


def change(cli):
    agent = Agent(cli.api)
    rules(manage="deny")
    before = (CONFIG / "settings.json").read_bytes()
    code, _, error = agent.run("theme", "use", "github")
    assert code == DENIED, error
    assert agent.run("theme", "list")[0] == 0
    cli.fails(MISSING, "theme", "use", "Nothing")
    cli.fails(USAGE, "theme", "use", "sky", "--for", "terminal")
    cli.fails(USAGE, "theme", "use", "follow_terminal")
    assert (CONFIG / "settings.json").read_bytes() == before

    pane, window = cli.active(), focused()
    rules(manage="allow")
    code, _, error = agent.run("theme", "mode", "light")
    assert code == 0 and saved()["appearance"] == "light", error
    cli.text("theme", "mode", "dark")
    assert cli.json("theme", "use", "github")["used_by"] == ["terminal"]
    assert saved()["editor_theme"] == "follow_terminal"
    cli.text("theme", "use", "catppuccin", "--for", "editor")
    assert saved()["terminal_theme"] == "github"
    assert saved()["editor_theme"] == "catppuccin"
    cli.text("theme", "use", "follow_terminal", "--for", "editor")
    cli.text("theme", "mode", "light")
    assert saved()["appearance"] == "light"
    cli.text("theme", "mode", "dark")

    new = cli.json("theme", "set", "--for", "interface", "toolbar=#ff00ff")
    assert new["used_by"] == ["interface"]
    wait("the new toolbar", lambda: count((255, 0, 255), SCREEN) > 2000)
    shown = cli.json("theme", "show")["dark"]["interface"]
    assert shown["toolbar"] == "#ff00ff"
    # Another color updates the same theme.
    again = cli.json("theme", "set", "--for", "interface", "tab=#112233")
    assert again["theme"] == new["theme"] == "custom:interface"
    assert [file.name for file in THEMES.iterdir()] == ["custom-interface.json"]
    shown = cli.json("theme", "show")["dark"]["interface"]
    assert (shown["toolbar"], shown["tab"]) == ("#ff00ff", "#112233")
    cli.fails(USAGE, "theme", "set", "--for", "interface", "ansi_1=#ff00ff")
    cli.fails(USAGE, "theme", "set", "--for", "terminal", "ansi_1=red")
    cli.fails(USAGE, "theme", "set", "--for", "terminal")

    mine = cli.json("theme", "rename", new["theme"], "Mine")
    assert mine["theme"] == "user:Mine" and saved()["color_scheme"] == "user:Mine"
    files = [file.name for file in THEMES.iterdir()]
    assert files == ["Mine.gladtheme.json"], files
    copy = cli.json("theme", "duplicate", "Mine")
    assert copy["used_by"] == [] and copy["name"] == "Mine (2)"
    cli.fails(FAILED, "theme", "rename", "Mine", "Mine (2)")
    cli.fails(FAILED, "theme", "rename", "Mine", "../Mine")
    cli.fails(USAGE, "theme", "rename", "github", "Other")
    cli.fails(USAGE, "theme", "delete", "github", "--yes")
    cli.fails(USAGE, "theme", "delete", "Mine")
    cli.text("theme", "delete", "Mine", "--yes")
    assert saved()["color_scheme"] == "graphite-gray"
    cli.text("theme", "delete", "Mine (2)", "--yes")
    assert not list(THEMES.iterdir())
    cli.text("theme", "reset")
    assert saved()["terminal_theme"] == "gladterm"
    assert (cli.active(), focused()) == (pane, window)


def files(cli):
    out = HOME / "exports"
    for name, options in [
        ("a.gladtheme.json", []),
        ("a.vsix", []),
        ("zed.json", ["--format", "zed"]),
        ("a.itermcolors", ["--mode", "light"]),
        ("ghostty", ["--format", "ghostty"]),
        ("a.conf", []),
        ("alacritty.toml", ["--format", "alacritty"]),
        ("wezterm.toml", ["--format", "wezterm"]),
        ("windows.json", ["--format", "windows-terminal"]),
    ]:
        file = out / name
        source = ["--theme", "github", *options]
        assert cli.json("theme", "export", file, *source)["file"] == str(file)
        cli.fails(FAILED, "theme", "export", file, *source)
        cli.text("theme", "export", file, *source, "--replace")
        new = cli.json("theme", "import", file, "--for", "terminal", "--name", "In")
        assert new["theme"] == "user:In" and new["used_by"] == ["terminal"]
        # A file with only one mode shows that mode.
        assert new["mode"] == ("light" if "light" in options else "dark"), name
        shown = cli.json("theme", "show", "In", "--mode", new["mode"])
        github = cli.json("theme", "show", "github", "--mode", new["mode"])
        background = [
            theme[new["mode"]]["terminal"]["background"] for theme in (shown, github)
        ]
        assert background[0] == background[1], (name, background)
        cli.text("theme", "mode", "dark")
        cli.text("theme", "delete", "In", "--yes")
    cli.fails(USAGE, "theme", "export", out / "b.toml")
    cli.fails(USAGE, "theme", "export", out / "b.vsix", "--for", "interface")
    cli.fails(USAGE, "theme", "export", out / "b.vsix", "--theme", "sky")
    cli.fails(FAILED, "theme", "import", "/dev/zero")
    cli.fails(FAILED, "theme", "import", CONFIG / "settings.json")

    schemes = json.loads((out / "windows.json").read_text())
    scheme = schemes.get("schemes", [schemes])[0]
    several = out / "several.json"
    several.write_text(
        json.dumps({"schemes": [{**scheme, "name": name} for name in ("One", "Two")]})
    )
    message = cli.fails(USAGE, "theme", "import", several)
    assert "1  One" in message and "2  Two" in message
    assert cli.json("theme", "import", several, "--theme", "Two")["name"] == "Two"
    cli.text("theme", "delete", "Two", "--yes")


def settings(cli):
    """An open Settings window takes changes over and keeps its own edits."""

    def edit(*keys):
        x("windowfocus", "--sync", cli.wid, "key", "ctrl+comma")
        title(cli.wid, "Settings")
        if keys:
            x("key", *keys)

    def save():
        x("windowfocus", "--sync", settings_window(cli.wid), "key", "ctrl+s")
        return_to_main(cli.wid)
        return saved()

    edit("alt+5")
    cli.text("theme", "use", "sky")
    cli.text("theme", "mode", "light")
    after = save()
    assert after["background_blur"]
    assert after["color_scheme"] == "sky" and after["appearance"] == "light"

    edit("alt+4")
    before = (CONFIG / "settings.json").read_bytes()
    assert "Settings" in cli.fails(DENIED, "theme", "use", "github")
    assert "Settings" in cli.fails(
        DENIED, "theme", "set", "--for", "editor", "type=#112233"
    )
    assert (CONFIG / "settings.json").read_bytes() == before
    assert save()["appearance"] == "dark"
    cli.text("theme", "reset")


def two_windows(cli):
    first = cli.active()
    x("windowfocus", "--sync", cli.wid, "key", "ctrl+shift+t")
    wait("second tab", lambda: cli.active() != first)
    session = next(
        p["session"] for p in cli.json("pane", "list")["panes"] if p["pane"] == first
    )
    # The drop target moves when the window draws the second tab.
    wait(
        "second tab painted",
        lambda: count(classic.BACKGROUND, (240, 12, 340, 42)) > 1500,
    )
    drag_to_new_window(106, 26, tabs=2)
    child = child_window(cli.wid, f"Session {session}")
    color = "toolbar=#00ff00"
    cli.fails(MISSING, "theme", "mode", "light", "--window", 1)
    assert saved()["appearance"] == "dark"
    # The other window is beside this one. It changes too and keeps the keyboard.
    x("windowmove", child, 810, 0)
    order = ["theme", "set", "--for", "interface", color, "--window", cli.window]
    cli.text(*order)
    wait("its toolbar", lambda: count((0, 255, 0), (0, 0, 810, 52)) > 2000)
    wait("the other toolbar", lambda: count((0, 255, 0), (810, 0, 940, 52)) > 1000)
    assert focused() == child


def exercise(cli):
    title(cli.wid, "Session 1")
    read(cli)
    change(cli)
    files(cli)
    settings(cli)
    two_windows(cli)


if __name__ == "__main__":
    main(exercise)
