"""Edit each Settings file in an isolated window without overwriting the others."""

import json
import os
from pathlib import Path

import classic
from crash import serve, shell, window
from editor import clipboard
from flow import click, count, return_to_main, screen, wait, x
from tab_titles import paste
from workspace import title


def copy_json():
    x("key", "ctrl+a", "ctrl+c")
    return clipboard().strip()


def wait_for_form(number):
    # The sidebar highlights the active page only outside the JSON editor.
    y = 239 + 37 * (int(number) - 1)
    wait(
        f"Settings page {number} selected",
        lambda: count(classic.SELECTED, (12, y - 10, 196, y + 10)) > 1500,
    )


def exercise(api):
    shell(api)
    config = Path.home() / ".config/gladterm"
    settings = config / "settings.json"
    with window(1) as wid:
        title(wid, "Session 1")
        x("key", "ctrl+comma")
        title(wid, "Settings")
        original = settings.read_bytes()
        x("key", "ctrl+3")
        wait_for_form("3")
        click(804, 131)
        wait("Fonts edits the common settings", lambda: '"editor_wrap"' in copy_json())
        x("key", "Escape")
        wait_for_form("3")
        files = [
            (
                "4",
                "acp.json",
                [
                    {
                        "id": "sample",
                        "name": "Sample",
                        "program": "/bin/echo",
                        "args": ["--acp"],
                    }
                ],
                '[{"id":""}]',
            ),
            (
                "5",
                "hosts.json",
                [{"target": "example", "socket": "/tmp/control"}],
                '[{"target":"example","socket":"relative"}]',
            ),
            ("7", "keys.json", {"tab.new": "ctrl-shift-l"}, '{"tab.new":"x"}'),
        ]
        for number, name, data, invalid in files:
            path = config / name
            x("key", "ctrl+" + number)
            wait_for_form(number)
            click(804, 131)
            empty = "{}" if number == "7" else "[]"
            wait(
                name + " is initially empty",
                lambda expected=empty: copy_json() == expected,
            )
            paste(invalid)
            x("key", "ctrl+s")
            assert copy_json() == invalid and not path.exists()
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
        assert json.loads((config / "hosts.json").read_text()) == files[1][2]
        assert json.loads((config / "acp.json").read_text())[0]["id"] == "sample"


if __name__ == "__main__":
    assert os.getenv("GLADTERM_NATIVE_TEST") == "1"
    with serve() as (_, api):
        try:
            exercise(api)
        except Exception:
            screen().save("native-ui/target/failed-settings-files.png")
            raise
    print("Separate JSON editors validated, saved, canceled and applied a shortcut.")
