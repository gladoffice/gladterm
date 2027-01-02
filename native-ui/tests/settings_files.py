"""Edit each Settings file in an isolated window without overwriting the others."""

import json
import os
from pathlib import Path
from time import monotonic, sleep

import classic
from crash import serve, shell, window
from editor import clipboard, set_clipboard
from flow import (
    at_rest,
    click,
    count,
    discard_settings,
    return_to_main,
    screen,
    wait,
    x,
)
from tab_titles import paste
from workspace import title


def copy_json():
    """Copy the editor and wait for it.

    A busy window can handle the keys late. It would then take the clipboard back
    from the text that the test wants to paste next.
    """
    before = "nothing copied yet"
    set_clipboard(before)
    x("key", "ctrl+a", "ctrl+c")
    limit = monotonic() + 5
    while (text := clipboard()) == before and monotonic() < limit:
        sleep(0.05)
    return "" if text == before else text.strip()


def wait_for_form(number):
    # The sidebar highlights the active page only outside the JSON editor.
    y = 237 + 31 * (int(number) - 1)
    wait(
        f"Settings page {number} selected",
        lambda: count(classic.SELECTED, (12, y - 10, 196, y + 10)) > 1500,
    )


def keep_changes_on_disk(wid, config):
    settings = config / "settings.json"
    changed = json.dumps(json.loads(settings.read_text()) | {"font_size": 17})
    # Break the file while Settings is open and before it opens.
    text = '{"font_size": 17,'
    for before_open in (False, True):
        if before_open:
            settings.write_text(text)
        x("key", "ctrl+comma")
        title(wid, "Settings")
        x("key", "ctrl+3")
        wait_for_form("3")
        if not before_open:
            settings.write_text(text)
        x("key", "Tab", "Tab", "space", "ctrl+s", "sleep", 0.6)
        title(wid, "Settings")  # Refusing to save keeps the window open.
        assert settings.read_text() == text
        click(804, 131)
        wait(
            "unsaved choice kept",
            lambda: '"right_click_copy_paste": true' in copy_json(),
        )
        x("key", "ctrl+s", "sleep", 0.6)
        title(wid, "Settings")
        assert settings.read_text() == text
        x("key", "Escape")
        wait_for_form("3")
        discard_settings(wid)

    settings.write_text(changed)
    x("key", "ctrl+comma")
    title(wid, "Settings")
    x("key", "ctrl+9")
    wait_for_form("9")
    click(804, 131)
    keys = config / "keys.json"
    wait("shortcuts JSON", lambda: copy_json() == keys.read_text().strip())
    keys.write_text("{}")
    paste('{"tab.new": "ctrl-shift-y"}')
    x("key", "ctrl+s", "sleep", 0.6)
    assert keys.read_text() == "{}"
    x("key", "Escape")
    wait_for_form("9")
    # A file without readable text opens no empty editor for new text.
    keys.write_bytes(b'{"tab.new": "\xff"}')
    click(804, 131)
    x("sleep", 0.6)
    wait_for_form("9")
    keys.write_text("{}")
    x("key", "Escape")
    return_to_main(wid)


def change_look_from_about(wid, config):
    """The form must not put its old color and font back over these edits."""
    settings = config / "settings.json"
    changes = {"color_scheme": "sky", "font_family": "DejaVu Sans Mono"}
    x("key", "ctrl+comma")
    title(wid, "Settings")
    x("key", "ctrl+0", *["ctrl+Tab"] * 3, "sleep", 0.3)
    click(804, 131)
    wait("About edits the common settings", lambda: '"editor_wrap"' in copy_json())
    paste(json.dumps(json.loads(copy_json()) | changes))
    click(804, 131)  # Back to the form
    x("sleep", 0.3, "key", "ctrl+s")
    return_to_main(wid)
    saved = json.loads(settings.read_text())
    assert saved == saved | changes, saved
    assert not (config / "themes/custom-interface.json").exists()


def exercise(api):
    shell(api)
    config = Path.home() / ".config/gladterm"
    settings = config / "settings.json"
    with window(1) as wid:
        title(wid, "Session 1")
        x("key", "ctrl+comma")
        title(wid, "Settings")
        original = settings.read_bytes()
        x("key", "ctrl+2")
        wait_for_form("2")
        click(804, 131)
        wait("Fonts edits the common settings", lambda: '"editor_wrap"' in copy_json())
        x("key", "Escape")
        wait_for_form("2")
        sample = {
            "id": "sample",
            "name": "Sample",
            "program": "/bin/echo",
            "args": ["--acp"],
        }
        files = [
            ("5", "tui.json", [sample], '[{"id":""}]'),
            ("5", "acp.json", [sample], '[{"id":""}]'),
            (
                "7",
                "hosts.json",
                [{"target": "example", "socket": "/tmp/control"}],
                '[{"target":"example","socket":"relative"}]',
            ),
            ("9", "keys.json", {"tab.new": "ctrl-shift-l"}, '{"tab.new":"x"}'),
        ]
        for number, name, data, invalid in files:
            path = config / name
            x("key", "ctrl+" + number)
            wait_for_form(number)
            if name == "acp.json":
                x("key", "alt+2", "sleep", 0.3)
            click(804, 131)
            empty = "{}" if number == "9" else "[]"
            wait(
                name + " is initially empty",
                lambda expected=empty: copy_json() == expected,
            )
            paste(invalid)
            x("key", "ctrl+s")
            at_rest()  # The paste reads the clipboard before the next copy changes it.
            wait(
                name + " keeps the refused text",
                lambda expected=invalid: copy_json() == expected,
            )
            assert not path.exists()
            paste(json.dumps(data))
            x("key", "ctrl+s")
            wait(name + " saved", path.is_file)
            assert settings.read_bytes() == original
            wait_for_form(number)
            click(804, 131)
            saved = path.read_text().strip()
            wait(name + " reopened", lambda expected=saved: copy_json() == expected)
            paste(empty)
            x("key", "Escape")
            wait_for_form(number)
            assert path.read_text().strip() == saved
        x("key", "Escape")
        return_to_main(wid)
        x("key", "ctrl+shift+l")
        title(wid, "Session 2")
        assert json.loads((config / "hosts.json").read_text()) == files[2][2]
        for name in ("tui.json", "acp.json"):
            assert json.loads((config / name).read_text())[0]["id"] == "sample"
        keep_changes_on_disk(wid, config)
        change_look_from_about(wid, config)


if __name__ == "__main__":
    assert os.getenv("GLADTERM_NATIVE_TEST") == "1"
    with serve() as (_, api):
        try:
            exercise(api)
        except Exception:
            screen().save("native-ui/target/failed-settings-files.png")
            raise
    print("Separate JSON editors validated, saved, canceled and applied a shortcut.")
