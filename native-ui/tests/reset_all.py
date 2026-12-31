"""Reset preferences and bindings from a live session with a private profile."""

import json
import os
from pathlib import Path

import classic
from crash import serve, shell, window
from flow import ROOT, click, count, return_to_main, screen, wait, x
from harness import plugin
from language import open_settings
from workspace import send, title

from tests.test_daemon import visible


def exercise(api, wid, config):
    def confirmation():
        return count(classic.ACCENT, (490, 400, 720, 590)) > 700

    ui = config / "settings.json"
    keys = config / "keys.json"
    kept = (
        *("hosts.json", "tui.json", "acp.json"),
        *("plugins/length.chat.lua", "plugins/blob/main.lua"),
    )
    saved = [config / f for f in kept]
    original = {f: f.read_bytes() for f in [ui, keys, *saved]}
    open_settings(wid)
    click(105, 727)
    wait("confirmation", confirmation)
    screen().save(ROOT / "native-ui/target/settings-reset.png")
    click(888, 726)  # The underlying Save button must be blocked.
    x("key", "Return")
    wait("Enter cancels by default", lambda: not confirmation())
    x("key", "alt+shift+r")
    wait("confirmation from keyboard", confirmation)
    x("key", "Escape")
    wait("Escape cancels", lambda: not confirmation())
    assert all(f.read_bytes() == data for f, data in original.items())
    click(105, 727)
    wait("confirm again", confirmation)
    x("key", "Tab", "Return")
    return_to_main(wid)
    title(wid, "Session 1")
    defaults = json.loads(ui.read_bytes())
    assert defaults["language"] == "en"
    assert defaults["font_family"] == "JetBrains Mono"
    assert defaults["ui_family"] == "Inter"
    assert not defaults["font_ligatures"] and not defaults["chinese_punctuation"]
    assert defaults["wheel_lines"] == 3
    assert not defaults["ctrl_v_paste"] and not defaults["ctrl_c_copy"]
    assert json.loads(keys.read_bytes()) == {}
    assert all(f.read_bytes() == original[f] for f in saved)
    # The plugin stays installed and is off, as the question said.
    assert defaults["enabled_plugins"] == []
    send("echo $((7*9))")
    wait(
        "same PTY", lambda: "\n63\n" in visible(api.call("poll", id=1, after=0, wait=0))
    )
    x("key", "ctrl+shift+t")
    title(wid, "Session 2")

    # A malformed file must not block the command that repairs it.
    ui.write_text('{"wheel_lines": 7,')
    open_settings(wid)
    x("key", "alt+shift+r")
    wait("confirmation over a load error", confirmation)
    x("key", "Tab", "Return")
    return_to_main(wid)
    assert json.loads(ui.read_bytes())["wheel_lines"] == 3


if __name__ == "__main__":
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    config = Path.home() / ".config/gladterm"
    plugin("install", ROOT / "plugins/length.chat.lua")
    plugin("install", ROOT / "plugins/blob")
    (config / "settings.json").write_text(
        json.dumps(
            {
                "language": "zh-CN",
                "font_family": "Geist Mono",
                "font_ligatures": True,
                "ui_family": "IBM Plex Sans",
                "chinese_punctuation": True,
                "wheel_lines": 7,
                "ctrl_v_paste": True,
                "ctrl_c_copy": True,
                "enabled_plugins": ["blob"],
            }
        )
    )
    (config / "keys.json").write_text('{"tab.new": "ctrl-shift-l"}')
    (config / "hosts.json").write_text(
        '[{"target":"workstation","socket":"/tmp/test.sock"}]'
    )
    (config / "tui.json").write_text('[{"id":"claude","off":true}]')
    (config / "acp.json").write_text(
        '[{"id":"test-cli","name":"Test","program":"test-cli","args":["--stdio"]}]'
    )
    with serve() as (_, api):
        shell(api)
        with window(1) as wid:
            try:
                exercise(api, wid, config)
            except Exception:
                screen().save(ROOT / "native-ui/target/failed-reset-all.png")
                raise
    print(
        "Canceled and confirmed Reset all, kept user data and used the default shortcut."
    )
