"""Switch color modes without losing the chosen scheme or custom colors."""

import json
import os
from contextlib import ExitStack
from pathlib import Path

import classic
from crash import serve, shell, window
from editor import keys
from flow import (
    ROOT,
    click,
    count,
    discard_settings,
    hold_reader,
    screen,
    visible_windows,
    wait,
    x,
)
from preferences import settings
from tab_titles import paste
from workspace import send, title

from tests.test_daemon import visible


def leave(wid, save):
    if save:
        keys("ctrl+s")
    else:
        discard_settings(wid)
    title(wid, "Session 1")


def exercise(api):
    config = Path.home() / ".config/gladterm/settings.json"
    shell(api)

    def contents():
        return visible(api.call("poll", id=1, after=0, wait=0))

    def preview(rgb):
        wait("preview changed", lambda: count(rgb, (230, 410, 560, 459)) > 5000)

    def paired_preview(background, function, red):
        sample = (232, 404, 686, 483)
        click(419, 390)
        wait("GladTerm editor preview", lambda: count(function, sample) > 1)
        assert screen().getpixel((780, 430)) == background
        click(275, 390)
        wait("GladTerm terminal preview", lambda: count(red, sample) > 100)
        assert screen().getpixel((780, 430)) == background
        x("mousemove", 1200, 980)

    def grid(rgb):
        wait("terminal repainted", lambda: count(rgb, (60, 200, 860, 620)) > 300000)

    dark, light = classic.TERMINAL, (248, 251, 255)
    custom = (118, 47, 156)
    with window(1) as wid:
        title(wid, "Session 1")
        send("export COLOR_TEST=preserved")
        wait("shell ready", lambda: "COLOR_TEST=preserved" in contents())
        original = contents()
        settings(wid)
        paired_preview(classic.BACKGROUND, classic.FUNCTION, classic.RED)
        click(840, 193)
        preview(dark)
        paired_preview(dark, classic.FUNCTION, classic.RED)
        screen().save(ROOT / "native-ui/target/settings-dark.png")
        x("key", "alt+4")
        preview(light)
        wait(
            "light toolbar",
            lambda: count(classic.LIGHT["toolbar"], (470, 374, 666, 402)) > 2500,
        )
        paired_preview(light, (0, 92, 180), (185, 28, 57))
        screen().save(ROOT / "native-ui/target/settings-light.png")
        discard_settings(wid)
        title(wid, "Session 1")
        grid(classic.BACKGROUND)
        assert json.loads(config.read_bytes()) == {"language": "en"}
        settings(wid)
        click(840, 193)
        click(340, 193)
        preview(light)
        click(714, 329)
        x("key", "ctrl+a")
        paste("#762f9c")
        wait("custom accent", lambda: count(custom, (588, 314, 626, 352)) > 650)
        x("key", "alt+4")
        preview(dark)
        x("key", "alt+4")
        wait(
            "unsaved custom accent restored",
            lambda: count(custom, (588, 314, 626, 352)) > 650,
        )
        x("key", "ctrl+s")
        title(wid, "Session 1")
        grid(light)
        saved = json.loads(config.read_bytes())
        assert saved["appearance"] == "light"
        assert (
            classic.theme(config, "color_scheme")["light"]["ui"]["accent"] == "#762f9c"
        )
        assert classic.theme(config, "color_scheme")["dark"]["ui"][
            "accent"
        ] == classic.hexadecimal(classic.ACCENT)
        assert contents() == original
    with window(1) as wid:
        title(wid, "Session 1")
        grid(light)
        settings(wid, custom)
        x("key", "alt+4")
        preview(dark)
        x("key", "ctrl+s")
        title(wid, "Session 1")
        grid(dark)
        saved = json.loads(config.read_bytes())
        assert saved["appearance"] == "dark"
        assert (
            classic.theme(config, "color_scheme")["light"]["ui"]["accent"] == "#762f9c"
        )
        send("echo shell-$COLOR_TEST")
        wait("shell variable retained", lambda: "shell-preserved" in contents())

    config.write_text(json.dumps(saved | {"appearance": "light"}))
    with window(1) as wid:
        title(wid, "Session 1")
        grid(light)
        settings(wid, custom)
        click(400, 193)
        preview(dark)
        x("key", "ctrl+s")
        title(wid, "Session 1")
        assert json.loads(config.read_bytes())["appearance"] == "dark"


def one_custom_theme():
    """Editing again replaces the custom theme. A named theme stays."""
    config = Path.home() / ".config/gladterm/settings.json"
    config.write_text('{"language":"en"}')
    themes = config.parent / "themes"
    known = {file.name for file in themes.iterdir()}
    names = known | {"custom-interface.json"}

    def edit(color):
        click(714, 329)
        x("key", "ctrl+a")
        paste(color)

    def accent():
        assert json.loads(config.read_bytes())["color_scheme"] == "custom:interface"
        return classic.theme(config, "color_scheme")["dark"]["ui"]["accent"]

    def rgb(color):
        return tuple(bytes.fromhex(color[1:]))

    def shown(color):
        wait(color, lambda: count(rgb(color), (588, 314, 626, 352)) > 650)

    with window(1) as wid:
        title(wid, "Session 1")
        accents = (classic.ACCENT, rgb("#762f9c"))
        for old, color in zip(accents, ("#762f9c", "#2f9c76")):
            settings(wid, old)
            edit(color)
            shown(color)
            x("key", "ctrl+s")
            title(wid, "Session 1")
            assert accent() == color
            assert {file.name for file in themes.iterdir()} == names
        # The list ends with Custom.
        settings(wid, rgb("#2f9c76"))
        x("key", "alt+1", "Home", "Return", "alt+1", "End")
        screen().save(ROOT / "native-ui/target/custom-in-list.png")
        x("key", "Return")
        shown("#2f9c76")
        # An edit of another theme shows that Save replaces it.
        x("key", "alt+1", "Home", "Return")
        edit("#9c2f55")
        shown("#9c2f55")
        screen().save(ROOT / "native-ui/target/custom-replaced.png")
        discard_settings(wid)
        title(wid, "Session 1")
        assert accent() == "#2f9c76"
        # Discard brings a deleted Custom back. Save removes its file.
        for save in (False, True):
            settings(wid, rgb("#2f9c76"))
            keys("alt+1", "Escape", "alt+8", "Up", "Return", "Return")
            leave(wid, save)
            assert (themes / "custom-interface.json").exists() != save
        assert json.loads(config.read_bytes())["color_scheme"] == "graphite-gray"


def switch_presets():
    config = Path.home() / ".config/gladterm/settings.json"
    config.write_text('{"language":"en"}')

    def scheme(name, accent):
        wait(
            name,
            lambda: (
                count(accent, (588, 314, 626, 352)) > 110
                and count(accent, (231, 244, 261, 277)) > 90
            ),
        )

    with window(1) as wid:
        title(wid, "Session 1")
        settings(wid)
        x("key", "alt+1", "Home", *(["Down"] * 4), "Return")
        scheme("Ember", (255, 175, 123))
        wait(
            "Ember terminal background",
            lambda: screen().getpixel((780, 430)) == (35, 28, 26),
        )
        click(419, 390)
        wait(
            "GladTerm syntax on Ember",
            lambda: count(classic.FUNCTION, (232, 404, 686, 483)) > 1,
        )
        assert screen().getpixel((780, 430)) == (35, 28, 26)
        click(275, 390)
        screen().save(ROOT / "native-ui/target/ember-dark.png")
        click(340, 193)
        scheme("unsaved Ember in Light", (161, 65, 21))
        x("key", "alt+1", "Down", "Return")
        scheme("Deep Brown in Light", (133, 83, 46))
        x("key", "alt+4")
        scheme("unsaved Deep Brown in Dark", (233, 181, 121))
        screen().save(ROOT / "native-ui/target/deep-brown-dark.png")
        x("key", "alt+4")
        scheme("Deep Brown after round trip", (133, 83, 46))
        assert json.loads(config.read_bytes()) == {"language": "en"}
        x("key", "ctrl+s")
        title(wid, "Session 1")

    saved = json.loads(config.read_bytes())
    assert saved["color_scheme"] == "deep-brown"
    with window(1) as wid:
        title(wid, "Session 1")
        settings(wid, (133, 83, 46))
        click(400, 193)
        scheme("saved Deep Brown follows mode", (233, 181, 121))
        discard_settings(wid)
        title(wid, "Session 1")
        assert json.loads(config.read_bytes()) == saved


def written(path):
    """The file is there and its dialog, which darkens the Save button, is gone."""
    return path.exists() and count(classic.ACCENT, (863, 711, 920, 740)) > 500


def transfer_themes():
    config = Path.home() / ".config/gladterm/settings.json"
    config.write_text('{"language":"en"}')
    exported = Path.home() / "Project.gladtheme.json"
    installed = config.parent / "themes" / exported.name

    def in_file():
        return count((30, 30, 46), (640, 420, 700, 440)) > 50

    cores = os.sched_getaffinity(0)
    os.sched_setaffinity(0, sorted(cores)[:2])
    with window(1) as wid:
        os.sched_setaffinity(0, cores)
        title(wid, "Session 1")
        settings(wid)
        keys("alt+7", "Home", "Down", "Down", "Return")
        keys("alt+6", "Home", "Down", "Down", "Return")
        keys("alt+8", "Down", "Down", "Down", "Return", "ctrl+a")
        paste(str(exported))
        keys("Return")
        wait("all three palettes exported", lambda: written(exported))
        data = json.loads(exported.read_text())
        assert data["dark"]["terminal"]["background"] == "#1e1e2e"
        assert data["dark"]["editor"]["syntax"]["function"] == "#d2a8ff"
        assert data["light"]["ui"]["background"] == "#f5f6f7"
        discard_settings(wid)
        title(wid, "Session 1")
        assert json.loads(config.read_text()) == {"language": "en"}
        # Slow extensions trap neither the user in the import dialog nor the
        # threads that the next import needs. The window has two of them.
        with ExitStack() as readers:
            for name in "slow-one", "slow-two":
                package = Path.home() / name
                package.mkdir()
                (package / "package.json").write_text("{}")
                labels = package / "package.nls.json"
                os.mkfifo(labels)
                settings(wid)
                keys("alt+8", "Down", "Return", "ctrl+a")
                paste(str(package))
                keys("Return")
                readers.enter_context(hold_reader(labels))
                keys("Escape", "Escape")
                wait("cancel import", lambda: visible_windows(wid) == [wid], timeout=5)
                title(wid, "Session 1")
            settings(wid)
            keys("alt+8", "Down", "Return", "ctrl+a")
            paste(str(exported))
            keys("Return")
            wait("themes in the file", in_file)
            keys("Escape", "Escape")
            title(wid, "Session 1")
        settings(wid)
        keys("alt+8", "Down", "Return", "ctrl+a")
        paste(str(exported))
        keys("Return")
        wait("themes in the file", in_file)
        keys("Return")
        click(840, 193)
        wait(
            "imported terminal preview",
            lambda: count((30, 30, 46), (230, 405, 565, 459)) > 7000,
        )
        assert not installed.exists()
        keys("ctrl+s")
        title(wid, "Session 1")
        assert json.loads(installed.read_text()) == data
        saved = json.loads(config.read_text())
        assert all(
            saved[k] == "user:Project"
            for k in ("terminal_theme", "editor_theme", "color_scheme")
        )
        assert not saved["use_scheme_background"]
        wait("new terminal", lambda: count((30, 30, 46), (120, 200, 810, 620)) > 260000)
    with window(1) as wid:
        title(wid, "Session 1")
        settings(wid)
        click(840, 193)
        keys("ctrl+s")
        title(wid, "Session 1")
        wait(
            "pure black background",
            lambda: count(classic.BACKGROUND, (120, 200, 810, 620)) > 260000,
        )
        assert json.loads(config.read_text())["use_scheme_background"]
        assert json.loads(installed.read_text()) == data


def other_apps():
    config = Path.home() / ".config/gladterm/settings.json"
    config.write_text('{"language":"en"}')
    ghostty = Path.home() / "Dracula"
    iterm = Path.home() / "Dracula.itermcolors"
    installed = config.parent / "themes/Dracula.gladtheme.json"
    ansi = ["21222c", "ff5555", "50fa7b", "f1fa8c", "bd93f9", "ff79c6", "8be9fd", "f8f8f2"]
    lines = [f"palette = {i}=#{color}" for i, color in enumerate(ansi)]
    ghostty.write_text(
        "\n".join(["background = 282a36", "foreground = f8f8f2", *lines]) + "\n"
    )
    with window(1) as wid:
        title(wid, "Session 1")
        settings(wid)
        keys("alt+8", "Down", "Return", "ctrl+a")
        paste(str(ghostty))
        keys("Return")
        wait("colors in the file", lambda: count((40, 42, 54), (500, 380, 700, 480)) > 50)
        screen().save(ROOT / "native-ui/target/import-ghostty.png")
        keys("Return")
        click(840, 193)
        keys("ctrl+s")
        title(wid, "Session 1")
        assert json.loads(config.read_text())["terminal_theme"] == "user:Dracula"
        saved = json.loads(installed.read_text())
        assert saved["dark"]["terminal"]["background"] == "#282a36"
        assert saved["light"]["terminal"]["background"] == "#f8fbff"
        assert "editor" not in saved["dark"]
        wait(
            "imported terminal",
            lambda: count((40, 42, 54), (120, 200, 810, 620)) > 260000,
        )
        settings(wid)
        keys("alt+7", "Escape", "alt+8", "Down", "Down", "Return")
        keys("Down", "Down", "Down")  # GladTerm, VS Code, Zed, iTerm2
        screen().save(ROOT / "native-ui/target/export-iterm2.png")
        keys("Return")
        wait("exported iTerm2 colors", lambda: written(iterm))
        assert "<key>Ansi 15 Color</key>" in iterm.read_text()
        keys("Escape")
        title(wid, "Session 1")


def manage_theme():
    config = Path.home() / ".config/gladterm/settings.json"
    config.write_text('{"language":"en"}')
    before = config.parent / "themes/First.gladtheme.json"
    after = config.parent / "themes/Second.gladtheme.json"
    with window(1) as wid:
        title(wid, "Session 1")
        settings(wid)
        keys("alt+7", "Home", "Down", "Down", "Return", "alt+8", "Return", "ctrl+a")
        paste("First")
        keys("Return", "ctrl+s")
        title(wid, "Session 1")
        saved = json.loads(config.read_text())
        assert saved["editor_theme"] == "follow_terminal"
        assert saved["terminal_theme"] == "user:First"
        assert (
            json.loads(before.read_text())["dark"]["editor"]["syntax"]["function"]
            == "#89b4fa"
        )
        settings(wid)
        keys("alt+7", "Escape", "alt+8", "Up", "Up", "Return", "ctrl+a")
        paste("Second")
        keys("Return", "ctrl+s")
        title(wid, "Session 1")
        assert after.exists() and not before.exists()
        assert json.loads(config.read_text())["terminal_theme"] == "user:Second"
        for save in (False, True):
            settings(wid)
            keys("alt+7", "Escape", "alt+8", "Up", "Return", "Return")
            leave(wid, save)
            assert after.exists() != save
        assert json.loads(config.read_text())["terminal_theme"] == "gladterm"


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        exercise(api)
        one_custom_theme()
        switch_presets()
        transfer_themes()
        other_apps()
        manage_theme()
    print("Saved and unsaved schemes, custom colors, Cancel and reattach passed.")
