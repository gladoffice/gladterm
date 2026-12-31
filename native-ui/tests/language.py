"""Switch the live GPUI window, find a localized command, then reopen the PTY."""

import json
import os
from pathlib import Path
from unittest.mock import patch

import classic
from crash import serve, shell, window
from flow import (
    ROOT,
    click,
    count,
    return_to_main,
    screen,
    settings_window,
    terminal_active,
    wait,
    x,
)
from tab_titles import paste
from workspace import send, title

from tests.test_daemon import visible


def open_settings(wid):
    wait("terminal toolbar", terminal_active)
    x("key", "ctrl+comma")
    child = settings_window(wid)
    wait("settings form", lambda: count(classic.ACCENT, (752, 698, 928, 746)) > 800)
    return child


def language_page():
    return count(classic.SELECTED, (375, 226, 920, 260)) > 500


def search(query):
    click(97, 387)
    wait("Language page", language_page)
    click(762, 194)
    wait("language menu", lambda: count(classic.SELECTED, (629, 268, 930, 478)) > 3000)
    paste(query)
    x("key", "Return")


def choose(api, language, query, next_id, region_label, region):
    config = Path.home() / ".config/gladterm/settings.json"
    loc = ROOT / "native-ui/locales"
    words = json.loads((loc / f"{language}.json").read_text())

    def session(wid, sid):
        name = words["GladTerm · {} {}"].format(words["Session"], sid)
        wait(f"{language} title {sid}", lambda: x("getwindowname", wid) == name)

    with window(1) as wid:
        open_settings(wid)
        search(query)
        x("key", "ctrl+s")
        return_to_main(wid)
        session(wid, 1)
        assert json.loads(config.read_text())["language"] == language
        child = open_settings(wid)
        wait(
            "translated settings",
            lambda: x("getwindowname", child) == words["GladTerm · Settings"],
        )
        screen().save(ROOT / f"native-ui/target/settings-{language}.png")
        x("key", "ctrl+2")
        wait(
            "translated fonts",
            lambda: count(classic.SELECTED, (226, 178, 320, 211)) > 800,
        )
        screen().save(ROOT / f"native-ui/target/settings-fonts-{language}.png")
        # Find the localized region and advance the same setting across languages.
        x("key", "ctrl+f")
        paste(f"CJK {region_label}")

        wait(
            "filtered region choices",
            lambda: count(classic.SELECTED, (226, 178, 320, 211)) < 800,
        )
        x("key", "Return")
        wait("focused region choices", language_page)
        screen().save(ROOT / f"native-ui/target/settings-language-{language}.png")
        x("key", "space", "ctrl+s")
        return_to_main(wid)
        session(wid, 1)
        assert json.loads(config.read_text())["cjk"] == region
        x("key", "ctrl+shift+p")
        settings_window(wid, words["GladTerm · Command palette"])
        paste(words["New tab"])
        wait("localized query", lambda: count(classic.ACCENT, (60, 235, 400, 275)) > 20)
        screen().save(ROOT / f"native-ui/target/commands-{language}.png")
        x("key", "Return")
        return_to_main(wid)
        session(wid, next_id)
        send("echo $((11*12))")

        def result():
            return visible(api.call("poll", id=next_id, after=0, wait=0))

        wait("unmodified shell and keyboard focus", lambda: "\n132\n" in result())
        assert words["New tab"] not in result()
    return session


def rtl_notice():
    def warning():
        return count((255, 214, 154), (225, 214, 918, 282)) > 40

    with window(1) as wid:
        open_settings(wid)
        x("key", "ctrl+6")
        wait("Language page", language_page)
        assert not warning()

        def help_text():
            # The expanded font order and punctuation exception both wrap.
            ink = screen().crop((650, 323, 908, 526)).getchannel("G")
            return sum(ink.histogram()[100:])

        compact_ink = help_text()
        click(761, 132)
        wait("expanded language descriptions", lambda: help_text() > compact_ink + 350)
        click(761, 132)
        wait("compact language controls", lambda: help_text() == compact_ink)
        for code in ("ar", "fa", "he"):
            for query in (code, "en"):
                x("key", "Return")
                wait(
                    "language options",
                    lambda: count(classic.SELECTED, (629, 268, 930, 478)) > 3000,
                )
                paste(query)
                x("key", "Return")
                if query == "en":
                    wait(
                        "warning removed on returning to English",
                        lambda: language_page() and not warning(),
                    )
                else:
                    wait(f"RTL notice for {query} before saving", warning)
                    screen().save(ROOT / f"native-ui/target/settings-rtl-{query}.png")
        x("key", "Escape")
        return_to_main(wid)


def long_labels():
    """In a narrow window long labels leave room for what is beside them."""
    config = Path.home() / ".config/gladterm/settings.json"
    before = config.read_text()
    for language, page, what, seen in (
        # The font samples go below the switches and the next row stays near.
        (
            "el",
            "2",
            "chat width below the samples",
            lambda: count(classic.SELECTED, (498, 408, 620, 434)) > 1500,
        ),
        # The title of the preview does not cover the SVG field.
        (
            "ru",
            "4",
            "SVG field beside the preview",
            lambda: count(classic.UI["input"], (485, 375, 550, 440)) > 3000,
        ),
    ):
        config.write_text(json.dumps(json.loads(before) | {"language": language}))
        with window(1) as wid:
            child = open_settings(wid)
            x("windowmove", child, 0, 0, "windowsize", child, 700, 1090)
            x("key", f"ctrl+{page}")
            wait(what, seen)
            screen().save(ROOT / f"native-ui/target/settings-narrow-{language}.png")
            x("key", "Escape")
            return_to_main(wid)
    config.write_text(before)


def first_language():
    config = Path.home() / ".config/gladterm/settings.json"
    with patch.dict(os.environ, LC_MESSAGES="de_AT.UTF-8"), window(1) as wid:
        title(wid, "Sitzung 1")
        assert json.loads(config.read_text()) == {"language": "de"}

    # A new system locale takes effect only after resetting the Language page.
    with window(1) as wid:
        title(wid, "Sitzung 1")
        open_settings(wid)
        x("key", "ctrl+6", *(["Tab"] * 6), "Return", "ctrl+s")
        title(wid, "Session 1")
        assert json.loads(config.read_text())["language"] == "en"


def exercise(api):
    shell(api)
    first_language()
    rtl_notice()
    long_labels()
    choose(api, "fr", "fra", 2, "CN", "cn")
    choose(api, "zh-CN", "简体中文", 3, "台湾", "tw")
    choose(api, "zh-TW", "Traditional Chinese", 4, "香港", "hk")
    choose(api, "ko", "한국어", 5, "일본", "jp")
    choose(api, "ja", "日本語", 6, "韓国", "kr")
    session = choose(api, "de", "deu", 7, "KR", "auto")

    with window(1) as wid:
        session(wid, 1)
        open_settings(wid)
        search("en")
        x("key", "ctrl+s")
        title(wid, "Session 1")
    print(
        "French, Simplified Chinese, OpenCC Taiwan, Korean, Japanese, German and English passed."
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        exercise(api)
