"""Pair the app with a real service. Use the dedicated gladterm-test AVD only.

The connection uses the network of the emulator, so airplane mode cuts it. The
keyboard in ime/ marks and commits text as a Chinese input method does.
"""

import re
import shlex
import signal
import socket
import sys
import time
import unittest
from base64 import urlsafe_b64decode, urlsafe_b64encode
from contextlib import contextmanager
from urllib.parse import urlsplit

from android import (
    APP,
    ART,
    adb,
    capture,
    center,
    changed_prompt,
    click,
    device,
    find,
    keyboard,
    paste,
    readable,
    screen,
    settled,
    turn,
    wait,
)
from host import ROOT, daemon, fill_screen, invitation, text, unconfirmed
from PIL import Image

IME = "dev.gladterm.ime"
# Count what arrives, because a second copy could scroll the first one away.
COUNTER = r"""
import os, tty
tty.setraw(0)
seen = b""
while True:
    os.write(1, b"lines %d\r\n" % seen.count(b"kept line"))
    seen += os.read(0, 4096)
"""


def encode(data):
    return urlsafe_b64encode(data).decode().rstrip("=")


def reachable(port, secret):
    """An invitation to this computer as the emulator sees it."""
    return f"gladterm://pair/{encode(f'ws://10.0.2.2:{port}/'.encode())}#{secret}"


@contextmanager
def share(path):
    with invitation(path, control=True) as (process, code):
        start, secret = code.split("#")
        endpoint = urlsafe_b64decode(urlsplit(start).path.lstrip("/") + "==")
        yield process, reachable(urlsplit(endpoint.decode()).port, secret)


@contextmanager
def paused(process):
    """Hold back the replies of the computer, as a slow network does."""
    process.send_signal(signal.SIGSTOP)
    try:
        yield
    finally:
        process.send_signal(signal.SIGCONT)


def shell(command):
    """Report the exit status, which adb hides behind an exception."""
    return int(adb("shell", f"{command} >/dev/null 2>&1; echo $?"))


def online():
    return shell("ping -c 1 -W 1 10.0.2.2") == 0


def airplane(on):
    adb("shell", "cmd", "connectivity", "airplane-mode", "enable" if on else "disable")
    wait(lambda: online() is not on, timeout=60)


def ime(**command):
    """Send one command to the keyboard. Return how often it was hidden so far."""
    args = ["am", "broadcast", "-a", f"{IME}.TYPE", "-p", IME]
    for name, value in command.items():
        kind = "--ei" if isinstance(value, int) else "--es"
        args += [kind, name, shlex.quote(str(value))]
    reply = adb("shell", *args)
    result = re.search(r'result=(\d), data="(\d+)"', reply)
    assert result and result[1] == "1", reply
    return int(result[2])


def field():
    return next(n for n in screen() if n["class"].endswith("EditText"))


def draft():
    return field()["text"]


@contextmanager
def keyboard_moves_the_field():
    """Android reports a keyboard up to a second before the app makes room for it."""
    before = field()["bounds"]
    yield
    wait(lambda: field()["bounds"] != before)


def shown(text):
    return any(text in n["text"] for n in screen())


class Paired(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        assert adb("emu", "avd", "name").splitlines()[0] == "gladterm-test"
        adb("install", "-r", ROOT / "target/test-keyboard/keyboard.apk")
        wait(lambda: shell(f"ime enable {IME}/.Keyboard") == 0)
        assert shell(f"ime set {IME}/.Keyboard") == 0
        adb("shell", "settings", "put", "global", "hide_error_dialogs", "1")
        adb("shell", "setprop", "debug.hwui.drawing_enabled", "1")

    def setUp(self):
        self.path, self.client = self.enterContext(daemon())
        self.addCleanup(device().set_orientation, "natural")
        assert "Success" in adb("shell", "pm", "clear", APP)
        adb("shell", "input", "keyevent", "KEYCODE_WAKEUP")
        adb("shell", "wm", "dismiss-keyguard")
        self.launch()
        find("Connect to your first host")
        wait(online, timeout=60)

    def launch(self):
        adb("shell", "am", "start", "-W", "-n", f"{APP}/.MainActivity")

    def text(self):
        return text(self.client)

    def controlled(self, session=1):
        sessions = self.client.call("list")["sessions"]
        return next(s for s in sessions if s["id"] == session)["controlled"]

    def control(self, code, session=1):
        paste(code)
        find("Control allowed")
        click(f"PTY {session}")
        find("Read only")
        assert not self.controlled(session)
        click("Take control")
        find("In control")
        assert self.controlled(session)

    def edit(self):
        with keyboard_moves_the_field():
            device()(className="android.widget.EditText").click()
            wait(keyboard)

    def lost(self, code, kept=True):
        """The draft can only be copied, and the old invitation is worth nothing."""
        find("Disconnected")
        assert shown("unsent") is kept and "unsent" not in self.text()
        click("Back to pairing")
        paste(code)
        find("Could not connect")
        click("Back to pairing")

    def test_composition_survives_rotation_and_the_keyboard(self):
        fill_screen(self.path, self.client)
        with share(self.path) as (_, code):
            self.control(code)
            self.edit()
            ime(commit="echo ")
            ime(compose="ni hao")
            for side, rotation in [("left", 1), ("natural", 0), ("right", 3)] * 2:
                with self.subTest(side):
                    turn(side, rotation)
                    self.assertEqual(draft(), "echo ni hao")
                    assert keyboard()
                    readable()
            turn("natural", 0)
            for height in (380, 180, 260):
                with self.subTest(height):
                    ime(height=height)
                    time.sleep(1)
                    self.assertEqual(draft(), "echo ni hao")
                    readable()
            before = self.text()
            assert "ni hao" not in before
            click("Enter")
            time.sleep(1)
            self.assertEqual(self.text(), before, "Enter ignored the draft")
            ime(compose="你hao")
            ime(commit="你好")
            wait(lambda: draft() == "echo 你好")
            # The first Back closes only the keyboard.
            with keyboard_moves_the_field():
                adb("shell", "input", "keyevent", "KEYCODE_BACK")
                wait(lambda: not keyboard())
            find("In control")
            self.assertEqual(draft(), "echo 你好")
            click("Send")
            find("$ echo 你好")
            assert "\n你好" not in self.text()
            wait(lambda: draft() != "echo 你好")
            click("Enter")
            wait(lambda: "\n你好\n" in self.text())
            self.assertEqual(self.text().count("你好"), 2)

    def test_send_types_the_visible_text_and_keeps_the_keyboard(self):
        with share(self.path) as (process, code):
            self.control(code)
            self.edit()
            ime(commit="echo ")
            hidden = ime(compose="中")
            with paused(process):
                click("Send")
                ime(commit="a")
                time.sleep(1)
            wait(lambda: "echo 中" in self.text())
            wait(lambda: draft() == "a")
            # The keyboard starts a new composition, not a second copy of the old one.
            ime(compose="文")
            wait(lambda: draft() == "a文")
            click("Send")
            wait(lambda: "echo 中a文" in self.text())
            wait(lambda: draft() != "a文")
            with paused(process):
                click("Left arrow")
                ime(commit="later")
                time.sleep(1)
            time.sleep(1)
            self.assertEqual(draft(), "later")
            assert keyboard()
            self.assertEqual(ime(), hidden, "Sending closed the keyboard")

    def test_a_held_tap_never_answers_a_changed_prompt(self):
        with share(self.path) as (_, code):
            paste(code)
            find("Control allowed")
            changed_prompt(self.path, self.client)

    def test_a_tall_screen_shows_its_end(self):
        """The only row that is not empty is the last one."""
        program = "for i in {1..44}; do echo; done; read -p 'Last row? '"
        argv = ["bash", "-c", program]
        tall = self.client.call("spawn", argv=argv, cols=80, rows=45)["id"]
        with share(self.path) as (_, code):
            paste(code)
            click(f"PTY {tall}")
            self.bright("tall watched")
            click("Take control")
            find("In control")
            self.edit()
            time.sleep(1)
            self.bright("tall keyboard")
            turn("left", 1)
            assert keyboard()
            self.bright("tall landscape")

    def test_a_selection_survives_output_in_other_rows(self):
        program = (
            "echo selectable; echo; echo; echo;"
            "while :; do printf '\\r%s' $((n += 1)); sleep .3; done"
        )
        argv = ["bash", "-c", program]
        busy = self.client.call("spawn", argv=argv, cols=44, rows=12)["id"]
        with share(self.path) as (_, code):
            paste(code)
            click(f"PTY {busy}")
            click("Take control")
            find("In control")
            device().long_click(*center(settled("selectable")), duration=1)
            copy = device()(text="Copy")
            assert copy.wait(timeout=5)
            time.sleep(3)
            assert copy.exists, "Other rows ended the selection"
            copy.click()
            self.edit()
            adb("shell", "input", "keyevent", "KEYCODE_PASTE")
            wait(lambda: "selectable" in draft())

    def bright(self, name):
        node = settled("Last row?")
        box = tuple(int(n) for n in re.findall(r"\d+", node["bounds"]))
        capture(name)
        with Image.open(ART / f"{name}.png") as picture:
            darkest, brightest = picture.convert("L").crop(box).getextrema()
        assert darkest < 60 and brightest > 150, f"{name} shows only empty rows"

    def test_refused_camera_names_the_permission(self):
        click("Scan QR code")
        refuse = device()(resourceIdMatches=".*:id/permission_deny_button")
        assert refuse.wait(timeout=20)
        # Android drops a tap before the first frame of this dialog.
        assert refuse.click_gone()
        find("Allow camera access in Settings")

    def test_cancel(self):
        click("Paste invitation")
        find("Invitation link")
        click("Cancel")
        with socket.socket() as silent:
            silent.bind(("127.0.0.1", 0))
            silent.listen()
            silent.settimeout(20)
            paste(reachable(silent.getsockname()[1], encode(bytes(32))))
            with silent.accept()[0]:
                click("Back")
                wait(lambda: shown("Paste invitation"), timeout=5)
        time.sleep(2)
        assert shown("Paste invitation") and not shown("Disconnected")
        with share(self.path) as (process, code):
            paste(code)
            find("Control allowed")
            with paused(process):
                click("PTY 1")
                click("Back")
                wait(lambda: shown("Paste invitation"), timeout=5)
        with share(self.path) as (_, code):
            self.control(code)
            before = self.text()
            x, y = center(settled("Enter"))
            device().touch.down(x, y).move(x, y - 600).up(x, y - 600)
            time.sleep(1.5)
            self.assertEqual(self.text(), before)
            click("Enter")
            wait(lambda: self.text() != before)

    def test_a_draft_outlives_control_and_the_session(self):
        with share(self.path) as (process, code):
            self.control(code)
            self.edit()
            ime(commit="exit")
            with paused(process):
                click("Release")
                ime(commit=" 0")
                time.sleep(1)
            find("Read only")
            find("Not sent")
            find("exit 0")
            assert not self.controlled()
            click("Take control")
            find("In control")
            self.assertEqual(draft(), "exit 0")
            click("Send")
            find("$ exit 0")
            wait(lambda: "exit" not in draft())
            self.edit()
            ime(commit="unsent")
            # Another window ends the session. The phone keeps the text.
            self.client.call("close", id=1)
            find("Not sent")
            find("unsent")
            click("Back")
            find("Control allowed")

    def test_back_leaves_a_computer_that_does_not_answer(self):
        with share(self.path) as (process, code):
            self.control(code)
            self.edit()
            ime(commit="unsent")
            with paused(process):
                time.sleep(1)
                # The line waits behind a poll without an answer, so it never leaves.
                click("Send")
                ime(commit=" later")
                click("Back")
                find("Not sent")
                find("unsent later")
                assert not shown("Delivery unknown")
            click("Back to pairing")
            time.sleep(1)
            assert "unsent" not in self.text()

    def test_a_line_without_an_answer_stays_as_unknown(self):
        argv = [sys.executable, "-I", "-c", COUNTER]
        counter = self.client.call("spawn", argv=argv, cols=44, rows=12)["id"]

        def received():
            return text(self.client, counter).split()[-2:]

        wait(lambda: received() == ["lines", "0"])
        with share(self.path) as (_, code):
            with unconfirmed(code) as code:
                self.control(code, counter)
                self.edit()
                ime(commit="kept line " + "x" * 300)
                click("Send")
                wait(lambda: received() == ["lines", "1"])
                ime(commit="later")
                wait(lambda: draft() == "later")
            for part in ("Disconnected", "Delivery unknown", "kept line"):
                find(part)
            find("Not sent")
            find("later", exact=True)
            click("Back to pairing")
        with share(self.path) as (_, code):
            self.control(code, counter)
            assert not shown("later") and not shown("Delivery unknown")
            time.sleep(2)
            self.assertEqual(received(), ["lines", "1"])

    def test_airplane_mode(self):
        with share(self.path) as (process, code):
            self.control(code)
            self.edit()
            ime(compose="unsent")
            self.addCleanup(airplane, False)
            airplane(True)
            find("Disconnected")
            # No packet tells the host. It gives up after 30 seconds.
            wait(lambda: not self.controlled(), timeout=45)
            process.wait(timeout=5)
            airplane(False)
            self.lost(code)
        with share(self.path) as (_, code):
            self.control(code)
            assert not shown("unsent")
            self.assertEqual(self.text().strip(), "$")

    def test_waiting_without_a_touch(self):
        with share(self.path) as (_, code):
            paste(code)
            find("Control allowed")
            time.sleep(35)
            click("PTY 1")
            find("Read only")
            self.setting("global", "stay_on_while_plugged_in", 0)
            self.setting("system", "screen_off_timeout", 15000)
            time.sleep(25)
            assert shown("Read only"), "The screen went off"

    def setting(self, table, name, value):
        settings = ("shell", "settings")
        old = adb(*settings, "get", table, name)
        restore = (
            ("delete", table, name) if old == "null" else ("put", table, name, old)
        )
        self.addCleanup(adb, *settings, *restore)
        adb(*settings, "put", table, name, value)

    def test_background(self):
        with share(self.path) as (process, code):
            self.control(code)
            self.edit()
            ime(commit="unsent")
            adb("shell", "input", "keyevent", "KEYCODE_HOME")
            wait(lambda: not self.controlled(), timeout=24)
            process.wait(timeout=5)
            self.launch()
            self.lost(code, kept=False)

    def test_revocation(self):
        with share(self.path) as (process, code):
            self.control(code)
            self.edit()
            ime(commit="unsent")
            process.stdin.close()
            wait(lambda: not self.controlled())
            self.lost(code)


if __name__ == "__main__":
    unittest.main(verbosity=2)
