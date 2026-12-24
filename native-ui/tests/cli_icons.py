"""gladterm icons in a real window."""

import json

from cli import DENIED, FAILED, HOME, MISSING, USAGE, Agent, main, rules
from file_icons import extension
from flow import focused, return_to_main, settings_window, title, x

CONFIG = HOME / ".config/gladterm"


def active():
    return json.loads((CONFIG / "settings.json").read_bytes()).get("file_icons")


def exercise(cli):
    title(cli.wid, "Session 1")
    pane, window = cli.active(), focused()
    themes = {t["theme"]: t for t in cli.json("icons", "list")["themes"]}
    assert list(themes) == ["material", "catppuccin", "symbols", "seti"]
    assert [t for t in themes if themes[t]["active"]] == ["material"]
    assert "material*" in cli.text("icons", "list")

    rules(manage="deny")
    code, _, error = Agent(cli.api).run("icons", "use", "seti")
    assert code == DENIED, error
    cli.fails(MISSING, "icons", "use", "Nothing")
    assert active() in (None, "material")
    assert cli.json("icons", "use", "seti")["active"]
    assert active() == "seti"

    source = HOME / "two.vsix"
    extension(source)
    message = cli.fails(USAGE, "icons", "import", source)
    assert "1  Cyan" in message and "2  Magenta" in message
    new = cli.json("icons", "import", source, "--theme", "Magenta")
    assert new["theme"] == active() == "user:Magenta" and new["source"] == "user"
    again = cli.json("icons", "import", source, "--theme", 1, "--name", "Blue")
    assert again["name"] == "Blue"
    cli.fails(FAILED, "icons", "import", source, "--theme", 1, "--name", "a\nb")
    cli.fails(FAILED, "icons", "import", "/dev/zero")
    for group in ("icons", "theme"):
        nothing = cli.fails(MISSING, group, "import", HOME / "nothing.vsix")
        assert "nothing.vsix does not exist" in nothing, nothing

    folder = CONFIG / "icons"
    renamed = cli.json("icons", "rename", "Magenta", "Pink")
    assert renamed["theme"] == "user:Pink" and not renamed["active"]
    assert {f.name for f in folder.iterdir()} == {"Pink.gladicons", "Blue.gladicons"}
    cli.fails(USAGE, "icons", "rename", "seti", "Other")
    cli.fails(FAILED, "icons", "rename", "Pink", "Blue")

    for name in ("Out.gladicons", "Out.vsix"):
        file = HOME / name
        cli.text("icons", "export", file, "--theme", "Pink")
        cli.fails(FAILED, "icons", "export", file)
        cli.text("icons", "export", file, "--replace")
        assert cli.json("icons", "import", file, "--name", "Back")["active"]
        cli.text("icons", "delete", "Back", "--yes")
        assert active() == "material"
    cli.fails(FAILED, "icons", "export", HOME / "Out.zip")

    # An open Settings window takes the change over.
    x("key", "ctrl+comma")
    title(cli.wid, "Settings")
    cli.text("icons", "use", "Blue")
    x("windowfocus", "--sync", settings_window(cli.wid), "key", "ctrl+s")
    return_to_main(cli.wid)
    assert active() == "user:Blue"

    cli.fails(USAGE, "icons", "delete", "Blue")
    cli.fails(USAGE, "icons", "delete", "seti", "--yes")
    for name in ("Blue", "Pink"):
        cli.text("icons", "delete", name, "--yes")
    assert active() == "material" and not list(folder.iterdir())
    assert (cli.active(), focused()) == (pane, window)


if __name__ == "__main__":
    main(exercise)
