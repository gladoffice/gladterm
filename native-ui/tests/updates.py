"""Point out newer releases served by a local fixture, at most once a day."""

import json
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
from time import sleep

import gi
from accessibility import accessibility_bus, descendants
from crash import serve, shell, window
from flow import capture, return_to_main, settings_window, wait, x
from workspace import send, title

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

CONFIG = Path.home() / ".config/gladterm/settings.json"
STATE = Path.home() / ".local/state/gladterm/update.json"
NOTES = "# What changed\n\n- Terminals start faster.\n" + "\n".join(
    f"- Fixed problem {n} in the file browser and the editor." for n in range(40)
)
# An automatic check follows five seconds after the start.
QUIET = 8


class Releases(ThreadingHTTPServer):
    def __init__(self):
        super().__init__(("127.0.0.1", 0), Handler)
        self.requests = []
        self.status = 200
        self.tag = ""


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.server.requests.append(dict(self.headers))
        body = json.dumps({"tag_name": self.server.tag, "body": NOTES}).encode()
        self.send_response(self.server.status)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


def find(text, role=None):
    while GLib.MainContext.default().iteration(False):
        pass
    try:
        for node in descendants(Atspi.get_desktop(0)):
            if text in (node.get_name() or "") and role in (None, node.get_role()):
                return node
    except GLib.Error:
        # A redraw can replace a node during the walk. The next poll retries.
        return None


def shown(text, role=None):
    return wait(text, lambda: find(text, role), timeout=20)


def press(name, role=Atspi.Role.BUTTON):
    assert shown(name, role).do_action(0), name


def icon(version):
    return find(f"GladTerm {version} is available.", Atspi.Role.BUTTON)


def exercise(api, releases):
    shell(api)

    def due():
        state = json.loads(STATE.read_text())
        STATE.write_text(json.dumps(state | {"checked": 0}))

    releases.tag = "v99.0.0-beta.1"
    with window(1) as wid:
        title(wid, "Session 1")
        shown("GladTerm 99.0.0-beta.1 is available.", Atspi.Role.BUTTON)
        assert len(releases.requests) == 1
        headers = {k.lower(): v for k, v in releases.requests[0].items()}
        assert headers.pop("user-agent") == "GladTerm"
        assert headers.keys() == {"host", "accept"}
        capture("update-icon")
        press("GladTerm 99.0.0-beta.1 is available.")
        shown("GladTerm 99.0.0-beta.1 is available.", Atspi.Role.DIALOG)
        shown("- Terminals start faster.")
        shown("Installed version: ")
        capture("update-dark")
        x("key", "Escape")
        wait("closed details", lambda: not find("Terminals start faster"))
        # The shell has the keyboard again.
        send("exit 7")
        wait(
            "Bash read the command",
            lambda: api.call("list")["sessions"][0]["exit"] is not None,
        )
    shell(api)
    with window(2) as wid:
        title(wid, "Session 2")
        press("GladTerm 99.0.0-beta.1 is available.")
        press("Dismiss this version")
        wait("hidden icon", lambda: not icon("99.0.0-beta.1"))
        wait(
            "saved dismissal",
            lambda: json.loads(STATE.read_text())["dismissed"] == "99.0.0-beta.1",
        )
    with window(2) as wid:
        title(wid, "Session 2")
        sleep(QUIET)
        assert not icon("99.0.0-beta.1")
        assert len(releases.requests) == 1, "asked twice within a day"

    # A newer release brings the icon back. Turn the checks off.
    due()
    releases.tag = "v99.0.0"
    CONFIG.write_text(json.dumps({"language": "en", "appearance": "light"}))
    with window(2) as wid:
        title(wid, "Session 2")
        press("GladTerm 99.0.0 is available.")
        shown("- Terminals start faster.")
        capture("update-light")
        x("key", "Escape")
        assert len(releases.requests) == 2
        x("key", "ctrl+comma")
        settings_window(wid, "GladTerm · Settings")
        x("key", "ctrl+0", *["ctrl+Tab"] * 3)
        shown("Check for updates", Atspi.Role.CHECK_BOX)
        press("Check now")
        wait("manual check", lambda: len(releases.requests) == 3)
        shown("Open release page")
        capture("update-settings-light")
        press("Check for updates", Atspi.Role.CHECK_BOX)
        x("key", "ctrl+s")
        return_to_main(wid)
        wait("no icon without checks", lambda: not icon("99.0.0"))
        assert json.loads(CONFIG.read_text())["check_updates"] is False

    due()
    CONFIG.write_text(json.dumps({"language": "en", "check_updates": False}))
    with window(2) as wid:
        title(wid, "Session 2")
        sleep(QUIET)
        assert not icon("99.0.0")
        assert len(releases.requests) == 3, "asked with the checks off"

        def check_now(expected):
            x("key", "ctrl+shift+p")
            title(wid, "Command palette")
            send("updates.check")
            title(wid, "Session 2")
            shown(expected)

        check_now("GladTerm 99.0.0 is available.")
        capture("update-notice")
        press("Details")
        shown("- Terminals start faster.")
        x("key", "Escape")
        releases.status = 403
        check_now("Could not check for updates. ")
        capture("update-failure")
        releases.status, releases.tag = 200, "v0.0.1"
        check_now("GladTerm is up to date.")
        assert len(releases.requests) == 6
        x("key", "ctrl+comma")
        settings_window(wid, "GladTerm · Settings")
        x("key", "ctrl+0", *["ctrl+Tab"] * 3)
        shown("Check now")
        capture("update-settings-dark")

    # A failure nobody asked for stays silent and also counts for the day.
    due()
    CONFIG.write_text(json.dumps({"language": "en"}))
    releases.status = 500
    with window(2) as wid:
        title(wid, "Session 2")
        wait("automatic check", lambda: len(releases.requests) == 7)
        sleep(1)
        assert not find("Could not check for updates.")
    with window(2) as wid:
        title(wid, "Session 2")
        sleep(QUIET)
        assert len(releases.requests) == 7


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    releases = Releases()
    Thread(target=releases.serve_forever, daemon=True).start()
    os.environ["GLADTERM_UPDATE_PORT"] = str(releases.server_port)
    bus = accessibility_bus()
    Atspi.init()
    try:
        with serve() as (_, api):
            exercise(api, releases)
    finally:
        Atspi.exit()
        bus.down()
    print(
        "Update icon, notes, dismissal, daily limit, switch and manual checks passed."
    )
