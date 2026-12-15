"""Use an empty, dedicated Android AVD named gladterm-test. No real host."""

import os
import re
import subprocess as sp
import time
import xml.etree.ElementTree as ET
from functools import cache
from pathlib import Path

import uiautomator2
from host import ROOT, daemon, ssh_host, wait

SDK = Path(os.environ.get("ANDROID_HOME", Path.home() / "Android/Sdk"))
SERIAL = os.environ.get("ANDROID_SERIAL", "emulator-5582")
APP = "dev.gladterm.mobile"
ART = ROOT / "target/mobile-ui"
ART.mkdir(exist_ok=True)


def adb(*args, binary=False):
    data = sp.check_output(
        [
            SDK / "platform-tools/adb",
            "-s",
            SERIAL,
            *map(str, args),
        ],
        timeout=90,
    )
    return data if binary else data.decode().strip()


def capture(name):
    (ART / f"{name}.png").write_bytes(adb("exec-out", "screencap", "-p", binary=True))


@cache
def device():
    return uiautomator2.connect(SERIAL)


def screen():
    nodes = ET.fromstring(device().dump_hierarchy())
    return [n.attrib for n in nodes.iter("node") if n.get("package") == APP]


def find(text):
    end = time.monotonic() + 55
    while True:
        nodes = screen()
        for item in nodes:
            if text in item["text"]:
                return item
        if time.monotonic() > end:
            capture("error")
            raise AssertionError((text, [n["text"] for n in nodes]))
        time.sleep(0.25)


def tap(node):
    x, y, x1, y1 = map(int, re.findall(r"\d+", node["bounds"]))
    device().click((x + x1) // 2, (y + y1) // 2)


def click(text):
    tap(find(text))
    print(text, flush=True)


def fill(node, value, clear=False):
    tap(node)
    if clear:
        adb("shell", "input keyevent KEYCODE_MOVE_END KEYCODE_DEL KEYCODE_DEL")
    adb("shell", "input", "text", value)
    if "mInputShown=true" in adb("shell", "dumpsys", "input_method"):
        adb("shell", "input", "keyevent", "BACK")


def exercise():
    assert adb("emu", "avd", "name").splitlines()[0] == "gladterm-test"
    assert adb("shell", "getprop", "sys.boot_completed") == "1"
    # AOSP ATD defaults to accessibility-only rendering, producing black screenshots.
    adb("shell", "setprop", "debug.hwui.drawing_enabled", "1")
    assert "Success" in adb("shell", "pm", "clear", APP)
    adb("shell", "input", "keyevent", "KEYCODE_WAKEUP")
    adb("shell", "wm", "dismiss-keyguard")
    adb("shell", "am", "start", "-W", "-n", f"{APP}/.MainActivity")
    find("Connect to your first host")
    capture("welcome")
    click("Device public key")
    assert "--control" not in find("restrict,command=")["text"]
    click("Allow control")
    authorization = find("--control")["text"]
    assert authorization.startswith(
        'restrict,command="~/.local/bin/gladterm mobile --control" ssh-ed25519 '
    )
    click("Back")
    with (
        daemon() as (path, client),
        ssh_host(path, authorization) as (port, fingerprint, children),
    ):

        def controlled():
            return client.call("list")["sessions"][0]["controlled"]

        click("Add host")
        find("Host address")
        fields = [n for n in screen() if n["class"] == "android.widget.EditText"]
        assert len(fields) == 3, fields
        fill(fields[0], "10.0.2.2")
        fill(fields[1], "gladterm")
        fill(fields[2], str(port), clear=True)
        click("Check fingerprint")
        find(fingerprint)
        click("Confirm and connect")
        find("Control allowed")
        assert find("1 session")["text"] == "1 session"
        capture("sessions")
        click("PTY 1")
        find("Read only")
        assert not controlled()
        click("Take control")
        wait(controlled)
        find("In control")
        editor = next(n for n in screen() if n["class"] == "android.widget.EditText")
        fill(editor, "echo%sgladterm42")
        find("Send or clear your draft")
        capture("draft")
        click("Send")
        find("echo gladterm42")

        def text():
            frame = client.call("poll", id=1, after=0, wait=0)
            return "\n".join("".join(r[1] for r in row) for row in frame["lines"])

        assert "\ngladterm42\n" not in text()
        click("Enter")
        wait(lambda: "\ngladterm42\n" in text())
        find("\ngladterm42\n")
        capture("terminal")
        click("Release")
        wait(lambda: not controlled())
        click("Take control")
        wait(controlled)
        children[-1].terminate()
        wait(lambda: not controlled())
        click("Reconnect")
        click("PTY 1")
        find("Read only")
        assert not controlled() and text().count("echo gladterm42") == 1
        click("Take control")
        wait(controlled)
        adb("shell", "input", "keyevent", "HOME")
        wait(lambda: not controlled())
    adb("shell", "am", "force-stop", APP)
    adb("shell", "am", "start", "-W", "-n", f"{APP}/.MainActivity")
    find("gladterm@10.0.2.2")
    click("Remove")
    click("Confirm removal")
    find("Connect to your first host")
    print(
        "Android pairing, output, explicit Enter, handoff, reconnect, background release and host removal OK"
    )


if __name__ == "__main__":
    exercise()
