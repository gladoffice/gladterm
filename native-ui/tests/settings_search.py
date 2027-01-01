"""Edit filtered settings and JSON in one independent Settings window."""

import json
import os
from pathlib import Path
from time import sleep

import classic
from crash import serve, shell, window
from editor import clipboard, set_clipboard
from flow import click, count, return_to_main, screen, settings_window, wait, x
from tab_titles import paste
from workspace import title


def exercise(api):
    shell(api)
    config = Path.home() / ".config/gladterm/settings.json"
    with window(1) as wid:
        title(wid, "Session 1")
        click(28, 26)
        title(wid, "Settings")

        def filter_by(text):
            x("key", "ctrl+f", "ctrl+a")
            paste(text)

        def preview():
            return count(classic.BACKGROUND, (232, 408, 567, 456)) > 5100

        def search_ink():
            # Compare the same word in the placeholder and the typed query.
            crop = screen().crop((16, 179, 51, 214)).getchannel("G")
            return crop.point(lambda v: 255 if v > 100 else 0).getbbox()

        wait("unfiltered live preview", preview)
        hint = wait("search placeholder", search_ink)
        # Suggestions must work before the Fonts page has ever been opened.
        filter_by("Font name")
        wait("font result", lambda: not preview())
        click(500, 297)  # Primary font
        x("key", "ctrl+a")
        paste("DejaVu Sans Mo")
        wait(
            "suggested font in search results",
            lambda: count(classic.SELECTED, (234, 316, 792, 370)) > 1600,
        )
        x("key", "Escape", "ctrl+a", "ctrl+c")
        wait("original font restored", lambda: clipboard() == "JetBrains Mono")
        filter_by("Search")
        wait("search results", lambda: not preview())
        typed = search_ink()
        assert typed and all(abs(a - b) <= 1 for a, b in zip(hint, typed)), (
            hint,
            typed,
        )
        filter_by("wheel")
        wait("filtered out preview", lambda: not preview())
        wait(
            "only wheel stepper",
            lambda: count(classic.CONTROL, (231, 263, 340, 313)) > 850,
        )
        screen().save("native-ui/target/settings-wheel.png")
        click(312, 289)
        x("key", "ctrl+s")
        return_to_main(wid)
        assert json.loads(config.read_text())["wheel_lines"] == 4
        original = config.read_bytes()
        x("key", "ctrl+comma")
        title(wid, "Settings")
        wait("fresh form", preview)
        x("key", "alt+4")
        click(804, 131)

        def copy_source():
            # A copy that arrives late would replace the text of the next paste.
            set_clipboard("not copied")

            def copied():
                # The page may not have the keyboard yet.
                x("key", "ctrl+a", "ctrl+c")
                for _ in range(30):
                    if clipboard() != "not copied":
                        return True
                    sleep(0.1)

            wait("copied source", copied)
            return clipboard()

        def problem():
            colors = screen().crop((210, 596, 916, 710)).getcolors(100000)
            red = sum(n for n, (r, g, b) in colors if r - g > 70 and r - b > 40)
            return red if red > 30 else 0

        wait("form changes in JSON", lambda: '"appearance": "light"' in copy_source())
        for invalid in ['{"font_size":99}', '{"wheel_lines":}']:
            before = problem()
            x("key", "ctrl+a")
            paste(invalid)
            x("key", "ctrl+s")
            # The message of the previous attempt stays until the new one.
            wait("actionable JSON error", lambda old=before: problem() not in (0, old))
            assert config.read_bytes() == original
            assert copy_source().strip() == invalid
        x("key", "ctrl+a")
        paste('{"language":"zh-CN","wheel_lines":7}')
        click(804, 131)
        wait("return to form", preview)
        x("key", "ctrl+s")
        return_to_main(wid)
        saved = json.loads(config.read_text())
        assert (saved["language"], saved["wheel_lines"]) == ("zh-CN", 7)
        x("key", "ctrl+comma")
        settings_window(wid)
        wait("translated form", preview)
        filter_by("Wheel lines")
        wait("English search in Chinese UI", lambda: not preview())
        x("key", "Return", "Right")
        wait(
            "jumped to wheel control",
            lambda: count(classic.CONTROL, (224, 366, 332, 408)) > 850,
        )
        filter_by("文本编辑器自动换行")
        x("key", "Return", "Left")
        filter_by("Editor font size")
        wait(
            "editor font stepper",
            lambda: count(classic.CONTROL, (229, 270, 340, 310)) > 850,
        )
        x("key", "Return", "Right")

        def checked():
            return count(classic.ACCENT, (225, 251, 245, 274)) > 120

        for role in ("Editor", "Global UI"):
            filter_by(f"{role} ligatures")
            wait(f"{role} ligatures checkbox", checked)
            x("key", "Return", "space")
            # The next search shows its checkbox in the same place.
            wait(f"{role} ligatures off", lambda: not checked())
        filter_by("全局界面 字号")
        wait(
            "matching localized stepper",
            lambda: count(classic.CONTROL, (229, 252, 340, 310)) > 850,
        )
        click(183, 195)
        x("key", "Right", "ctrl+s")
        return_to_main(wid)
        saved = json.loads(config.read_text())
        assert (saved["wheel_lines"], saved["ui_size"]) == (8, 15), saved
        # The key of a page also works in the search field.
        x("key", "ctrl+comma")
        settings_window(wid)
        wait("form again", preview)
        x("key", "ctrl+f", "ctrl+shift+h")
        wait("Connect to host", lambda: not preview())
        assert saved["editor_wrap"] is False
        assert saved["editor_size"] == 15 and not saved["editor_ligatures"]
        assert not saved["ui_ligatures"] and saved["chat_ligatures"]
        assert saved["font_size"] == 14 and not saved["font_ligatures"]
        x("key", "ctrl+comma")
        settings_window(wid)
        filter_by("Font size (px)")
        x("key", "Escape", "ctrl+2", "alt+2", *(["Tab"] * 6), "Right")
        filter_by("Ligatures")
        x("key", "Escape", "ctrl+s")
        return_to_main(wid)
        saved = json.loads(config.read_text())
        assert saved["editor_size"] == 16 and saved["font_size"] == 14
        assert [s["id"] for s in api.call("list")["sessions"]] == [1]


if __name__ == "__main__":
    assert os.getenv("GLADTERM_NATIVE_TEST") == "1"
    with serve() as (_, api):
        try:
            exercise(api)
        except Exception:
            screen().save("native-ui/target/failed-settings-search.png")
            raise
    print("Instant filtering, bilingual search, jump, form and JSON edits passed.")
