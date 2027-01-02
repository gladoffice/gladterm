"""Edit a real GPUI theme and inspect the same Bash cells and a new Chat window."""

import json
import os
from pathlib import Path

import classic
from crash import serve, shell, window
from editor import clipboard
from flow import (
    CLI,
    ROOT,
    at_rest,
    click,
    count,
    discard_settings,
    return_to_main,
    screen,
    terminal_active,
    wait,
    x,
)
from harness import plugin
from tab_titles import paste
from workspace import send, title

from tests.test_daemon import visible

# The panel of Orchid with some of its accent.
ORCHID_SELECTED = classic.mix((37, 31, 54), (197, 165, 255), 18)


def settings(wid, accent=classic.ACCENT):
    x("key", "ctrl+comma")
    title(wid, "Settings")
    wait("appearance", lambda: count(accent, (860, 708, 918, 742)) > 800)


def note_wraps(wid):
    """The note below the saved permissions of agents is readable to its end."""

    def lines():
        body = screen().crop((236, 225, 440, 420)).convert("L")
        text = [
            max(body.crop((0, y, 204, y + 1)).get_flattened_data()) > 110
            for y in range(195)
        ]
        return sum(b and not a for a, b in zip([False, *text], text))

    settings(wid)
    x("key", "ctrl+0", *["ctrl+Tab"] * 2)  # Tools & Notifications, CLI permissions
    # The title, None and at least two lines of the note.
    wait("wrapped note", lambda: lines() >= 4)
    screen().save(ROOT / "native-ui/target/settings-permissions.png")
    x("key", "Escape")
    title(wid, "Session 1")


def fonts(selected=classic.SELECTED):
    x("key", "ctrl+2")
    wait("terminal font", lambda: count(selected, (225, 178, 300, 209)) > 800)


def increase(xpos, ypos):
    number = (xpos - 44, ypos - 12, xpos - 20, ypos + 12)
    before = screen().crop(number)
    click(xpos, ypos)
    wait("larger value", lambda: screen().crop(number) != before)


def keyboard_only(wid):
    """Reach every page through Tab and change settings without the pointer."""
    config = Path.home() / ".config/gladterm/settings.json"
    before = json.loads(config.read_bytes())
    assert before["language"] == "en" and before["appearance"] == "dark"
    assert not before["ctrl_v_paste"] and not before["ctrl_c_copy"]

    accent = (102, 204, 255)  # The caller has selected Classic Black.
    settings(wid, accent)
    x("key", "Tab", "ctrl+c")
    wait("Tab enters at Hex", lambda: clipboard() == classic.hexadecimal(accent))
    x("key", "ctrl+6", "Return", "Return")  # Language, English
    x("key", "Tab", "Right")  # CJK form
    x("key", "Tab", "space")  # Chinese punctuation
    x("key", "Tab", "space", "Tab", "space", "Tab", "space")  # CJK spacing
    x("key", "ctrl+1", "Tab")  # Back to Hex
    x("key", "Tab", "Tab", "space")  # Edit colors, then Background blur
    x("key", "Tab", "Left")  # Background opacity
    x("key", "alt+4")  # Switch to Light
    x("key", "ctrl+3", *(["Tab"] * 3), "space")  # Enable only Ctrl+V.
    x("key", "Tab", "Tab", "Up", "Up")  # Wheel lines
    screen().save(ROOT / "native-ui/target/settings-keyboard.png")
    x("key", "ctrl+2", "ctrl+c")  # Starts at the font name.
    wait("Fonts page", lambda: clipboard() == before["font_family"])
    fonts_area = (236, 268, 801, 450)
    closed = screen().crop(fonts_area)
    x("key", "Tab", "Return")  # Open the installed fonts.
    wait("font list", lambda: screen().crop(fonts_area) != closed)
    x("key", "Escape")  # Back to the font name.
    x("key", *(["Tab"] * 6), "Right")  # Terminal size
    x("key", "alt+2", *(["Tab"] * 6), "Right", "Tab", "space")  # Editor
    assert before["bar_size"] == 12 and before["status_size"] == 14
    x("key", "alt+7", *(["Tab"] * 6), "Right", "Tab", "space")  # Status bar
    x("key", "alt+8", *(["Tab"] * 6), "Left", "Tab")  # Chat statusline
    x("key", "Tab", "Left")  # Reading width
    x("key", "Tab")  # Editor wrap
    x("key", "Tab", "Tab", "Tab", "Return")  # Reset, Cancel, Save
    title(wid, "Session 1")
    saved = json.loads(config.read_bytes())
    expected = {
        "language": "en",
        "background_blur": True,
        "background_opacity": before["background_opacity"] - 5,
        "wheel_lines": before["wheel_lines"] + 2,
        "ctrl_v_paste": True,
        "appearance": "light",
        "font_size": before["font_size"] + 1,
        "editor_size": before["editor_size"] + 1,
        "editor_ligatures": False,
        "bar_size": before["bar_size"] + 1,
        "bar_ligatures": False,
        "status_size": before["status_size"] - 1,
        "full_width": False,
        "cjk": "cn",
        "chinese_punctuation": True,
        "editor_cjk_columns": True,
        "auto_spacing": False,
        "normalize_spaces": False,
    }
    assert saved == before | expected, saved

    x("key", "ctrl+comma")
    title(wid, "Settings")
    x("key", "ctrl+6", *(["Tab"] * 6), "Return", "ctrl+s")
    title(wid, "Session 1")
    assert json.loads(config.read_bytes()) == saved | {
        "language": "en",
        "cjk": "auto",
        "chinese_punctuation": False,
        "editor_cjk_columns": False,
        "auto_spacing": True,
        "normalize_spaces": True,
    }

    x("key", "ctrl+comma")
    title(wid, "Settings")
    # Wrap backwards from Hex past the first controls to Reset, then save.
    x("key", "Tab", *(["shift+Tab"] * 10))
    # Reset moves focus to Hex. The same Enter must not save as well.
    unsaved = config.read_bytes()
    x("key", "Return", "sleep", 0.5)
    title(wid, "Settings")
    assert config.read_bytes() == unsaved
    x("key", "ctrl+s")
    title(wid, "Session 1")
    saved = json.loads(config.read_bytes())
    assert saved["language"] == "en" and saved["appearance"] == "dark", saved
    assert saved["cjk"] == "auto"
    assert (
        saved["wheel_lines"] == expected["wheel_lines"]
        and saved["background_opacity"] == 100
    )
    assert not saved["background_blur"] and not saved["full_width"]
    assert (
        saved["font_size"] == expected["font_size"]
        and saved["status_size"] == expected["status_size"]
    )
    assert saved["ctrl_v_paste"] and not saved["ctrl_c_copy"]
    settings(wid)
    x("key", "ctrl+3", *(["Tab"] * 4), "space", "ctrl+s")
    title(wid, "Session 1")
    assert json.loads(config.read_bytes()) == saved | {"ctrl_c_copy": True}
    settings(wid)
    x("key", "ctrl+3", "Tab", *(["shift+Tab"] * 3), "Return", "ctrl+s")
    title(wid, "Session 1")
    reset = json.loads(config.read_bytes())
    assert not reset["ctrl_v_paste"] and not reset["ctrl_c_copy"]
    assert reset["wheel_lines"] == 3 and reset["font_size"] == saved["font_size"]


def exercise(api):
    config = Path.home() / ".config/gladterm/settings.json"
    shell(api)

    def frame():
        return api.call("poll", id=1, after=0, wait=0)

    def visible_color(rgb):
        return count(rgb, (20, 65, 155, 140)) > 400

    with window(1) as wid:
        title(wid, "Session 1")
        wait("toolbar", terminal_active)
        # Indexed red and an explicit RGB of exactly the same color.
        send(r"printf '\e[41m     \e[48;2;205;49;49m     \e[0m\n'")
        wait("color blocks", lambda: visible_color((205, 49, 49)))
        original = frame()
        note_wraps(wid)
        settings(wid)
        screen().save(ROOT / "native-ui/target/settings.png")
        click(268, 466)  # ANSI 1 in the Terminal preview.
        x("key", "ctrl+c")
        wait(
            "red swatch selected for editing",
            lambda: clipboard() == "#" + bytes(classic.RED).hex(),
        )
        paste("invalid")
        x("key", "Return")

        # Subpixel rendering blends the orange correction hint with the card.
        def correction_hint():
            hint = screen().crop((295, 692, 776, 746))
            return (
                sum(r > 190 and r > g > b for r, g, b in hint.get_flattened_data()) > 20
            )

        wait("reject invalid color", correction_hint)
        assert json.loads(config.read_bytes()) == {"language": "en"}
        discard_settings(wid)
        title(wid, "Session 1")
        assert frame()["lines"] == original["lines"]

        settings(wid)
        fonts()
        paste("DejaVu Sans")
        x("key", "Return")
        wait("reject proportional font", correction_hint)
        assert json.loads(config.read_bytes()) == {"language": "en"}
        x("key", "ctrl+a")
        paste("DejaVu Sans Mo")
        wait(
            "suggested font",
            lambda: count(classic.SELECTED, (234, 269, 792, 294)) > 1600,
        )
        x("key", "Return")
        x("key", "ctrl+c")
        wait("font completed", lambda: clipboard() == "DejaVu Sans Mono")
        increase(313, 392)  # Terminal size
        x("key", "ctrl+1")
        wait("terminal preview", lambda: count(classic.RED, (230, 420, 565, 490)) > 100)
        x("key", "alt+1", "Home", "Down", "Down", "Down", "Return")
        wait(
            "Orchid preview", lambda: count((197, 165, 255), (588, 314, 626, 352)) > 500
        )
        click(671, 266)
        wait("color targets", lambda: count((48, 42, 67), (232, 361, 416, 575)) > 10000)
        x("key", "End")
        wait(
            "ANSI 15 visible",
            lambda: count(classic.BRIGHT_WHITE, (226, 535, 268, 595)) > 90,
        )
        x("key", "Home", *(["Down"] * 7))
        wait("ANSI 1 visible", lambda: count(classic.RED, (226, 358, 268, 594)) > 90)
        screen().save(ROOT / "native-ui/target/settings-targets.png")
        x("key", "Return")
        paste("#11ca87")
        wait("custom swatch", lambda: count((17, 202, 135), (588, 314, 626, 352)) > 90)
        x("key", "ctrl+3")
        increase(305, 387)  # Wheel lines
        assert frame()["lines"] == original["lines"]
        assert frame()["cols"] == original["cols"]
        screen().save(ROOT / "native-ui/target/settings-custom.png")
        x("key", "ctrl+s")
        title(wid, "Session 1")
        saved = json.loads(config.read_bytes())
        assert saved["font_size"] == 15 and saved["wheel_lines"] == 4, saved
        assert (
            classic.theme(config, "terminal_theme")["dark"]["terminal"]["ansi"][1]
            == "#11ca87"
        )
        assert config.stat().st_mode & 0o077 == 0
        wait(
            "only indexed red is repainted",
            lambda: visible_color((17, 202, 135)) and visible_color((205, 49, 49)),
        )
        wait("resized PTY", lambda: frame()["cols"] == 100)
        assert frame()["lines"][1] == original["lines"][1]
        assert "11ca87" not in visible(frame())
        screen().save(ROOT / "native-ui/target/settings-terminal.png")
        send("echo $((7*9))")
        wait("original shell input restored", lambda: "\n63\n" in visible(frame()))

    plugin("install", ROOT / "plugins/length.chat.lua")
    with window(cli=[*CLI, "run", "length"]) as wid:

        def chat():
            return api.call("poll", id=2, after=0, wait=0)

        def wait_for_chat():
            return_to_main(wid)
            wait(
                "themed composer",
                lambda: count((45, 37, 61), (25, 760, 890, 830)) > 500,
            )

        def input_height():
            # Measure the input background near its right edge, clear of the text.
            return count((23, 20, 32), (850, 560, 851, 780))

        wait_for_chat()
        x("type", "answer")
        before = chat()
        # The first letter can still change the height by a few pixels.
        at_rest((800, 560, 890, 780))
        height = input_height()
        outer_edge = (40, 725, 65, 760)
        assert saved["full_width"] and count((23, 20, 32), outer_edge) > 500
        settings(wid, (197, 165, 255))
        fonts(ORCHID_SELECTED)
        click(356, 437)  # Reading width
        x("key", "ctrl+s")
        wait_for_chat()
        assert not json.loads(config.read_bytes())["full_width"]
        wait("reading width", lambda: count((23, 20, 32), outer_edge) == 0)
        settings(wid, (197, 165, 255))
        fonts(ORCHID_SELECTED)
        x("key", "alt+5")  # Chat
        paste("DejaVu Sans")
        x("key", *(["Tab"] * 6), "Right")  # Chat size
        click(480, 437)  # Full width
        x("mousemove", 565, 470)  # Move off the button to see its selected color.
        wait(
            "full width selected",
            lambda: count(ORCHID_SELECTED, (439, 423, 521, 451)) > 900,
        )
        screen().save(ROOT / "native-ui/target/settings-fonts.png")
        x("key", "ctrl+s")
        wait_for_chat()
        wait("full width", lambda: count((23, 20, 32), outer_edge) > 500)
        wait("same height", lambda: input_height() == height)
        saved = json.loads(config.read_bytes())
        assert saved["chat_family"] == "DejaVu Sans" and saved["chat_size"] == 15
        assert saved["full_width"] and saved["composer_size"] == 14

        settings(wid, (197, 165, 255))
        fonts(ORCHID_SELECTED)
        x("key", "alt+6")
        # The sample wraps as the selected size grows, moving the stepper.
        x("key", *(["Tab"] * 6), *(["Right"] * 4))
        x("key", "ctrl+s")
        wait_for_chat()
        wait("higher input", lambda: input_height() >= height + 8)
        saved = json.loads(config.read_bytes())
        assert saved["composer_size"] == 18 and saved["chat_size"] == 15
        x("key", "ctrl+a", "ctrl+c")
        wait("draft survived changing font size", lambda: clipboard() == "answer")
        enlarged = input_height()
        paste("A long local draft. " * 36)
        wait("wrapped input grows", lambda: input_height() > enlarged + 60)
        x("key", "ctrl+a", "BackSpace")
        wait("cleared input shrinks", lambda: input_height() == enlarged)
        after = chat()
        assert (after["cols"], after["rows"]) == (before["cols"], before["rows"])
        assert after["lines"] == before["lines"]
        send("answer")
        wait("Chat send", lambda: "6 characters" in visible(chat()))
        wait(
            "user message on the right",
            lambda: count((62, 50, 83), (840, 120, 916, 350)) > 900,
        )
        screen().save(ROOT / "native-ui/target/settings-chat.png")
        settings(wid, (197, 165, 255))
        assert count((197, 165, 255), (588, 314, 626, 352)) > 500
        click(256, 724)
        wait(
            "reset preview",
            lambda: count(classic.ACCENT, (588, 314, 626, 352)) > 500,
        )
        discard_settings(wid)
        wait_for_chat()
        assert count((30, 25, 44), (25, 125, 890, 525)) > 10000
        assert json.loads(config.read_bytes()) == saved
        x("windowsize", wid, 540, 360)
        x("key", "ctrl+comma")
        child = title(wid, "Settings")
        x("windowmove", child, 0, 0, "windowsize", child, 680, 410)
        # The last section scrolls into view above Reset all.
        x("key", "ctrl+0", *["ctrl+Tab"] * 3)
        wait("last section", lambda: count(ORCHID_SELECTED, (8, 75, 160, 355)) > 800)
        x("key", "ctrl+2", "ctrl+c")
        wait(
            "font accessible at minimum size", lambda: clipboard() == "DejaVu Sans Mono"
        )

        def compact_terminal_selected():
            return count(ORCHID_SELECTED, (184, 72, 258, 104)) > 800

        wait("compact fonts", compact_terminal_selected)
        x("key", "Page_Down")
        wait("scroll below font roles", lambda: not compact_terminal_selected())
        x("key", "Page_Up")
        wait("return to font roles", compact_terminal_selected)
        click(216, 373)  # Reset
        x("key", "ctrl+s")
        wait(
            "saved defaults", lambda: json.loads(config.read_bytes())["chat_size"] == 14
        )
        defaults = json.loads(config.read_bytes())
        assert (
            defaults["color_scheme"] == saved["color_scheme"]
            and defaults["terminal_theme"] == saved["terminal_theme"]
        )
        assert defaults["composer_size"] == 14 and defaults["full_width"]

    with window(1) as wid:
        title(wid, "Session 1")
        settings(wid, (197, 165, 255))
        click(256, 724)
        for index, (name, rgb) in enumerate(
            [
                ("Sky", (16, 21, 30)),
                ("Classic Black", (0, 0, 0)),
                ("Orchid", (23, 20, 32)),
                ("Ember", (35, 28, 26)),
                ("Deep Brown", (15, 8, 4)),
                ("Forest Green", (8, 23, 16)),
                ("Ruby Red", (27, 12, 17)),
                ("Lagoon", (8, 23, 28)),
                ("Honey Gold", (25, 20, 8)),
            ],
            start=1,
        ):
            x("key", "alt+1", "Home", *(["Down"] * index), "Return")
            x("key", "alt+2", "Home", *(["Down"] * 5), "Return")
            wait(name, lambda rgb=rgb: count(rgb, (588, 314, 626, 352)) > 500)
        x("key", "alt+1", "Home", "Down", "Down", "Return")
        wait(
            "pure black preview", lambda: count((0, 0, 0), (230, 405, 566, 452)) > 5000
        )
        x("key", "ctrl+s")
        title(wid, "Session 1")
        wait(
            "pure black shell", lambda: count((0, 0, 0), (110, 300, 740, 670)) > 200000
        )
        colors = json.loads(config.read_bytes())
        assert colors["color_scheme"] == "classic" and colors["use_scheme_background"]
        send("echo $((11*13))")
        wait("same shell after preset", lambda: "\n143\n" in visible(frame()))
        keyboard_only(wid)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        exercise(api)
    print("Settings preview, error recovery, colors, Bash, Chat and keyboard passed.")
