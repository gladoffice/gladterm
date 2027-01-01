"""Use an empty, dedicated Android AVD named gladterm-test. No real host."""

import os
import re
import signal
import socket
import struct
import subprocess as sp
import time
import xml.etree.ElementTree as ET
from base64 import urlsafe_b64decode
from contextlib import contextmanager
from functools import cache
from pathlib import Path
from urllib.parse import urlsplit

import uiautomator2
from host import (
    ROOT,
    approval_session,
    daemon,
    fill_screen,
    invitation,
    ssh_host,
    text,
)
from host import wait as wait_for

SDK = Path(os.environ.get("ANDROID_HOME", Path.home() / "Android/Sdk"))
SERIAL = os.environ.get("ANDROID_SERIAL", "emulator-5582")
APP = "dev.gladterm.mobile"
ART = ROOT / "target/mobile-ui"
ART.mkdir(parents=True, exist_ok=True)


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


def wait(check, timeout=10):
    """Wait, and show the app when that was in vain."""
    try:
        return wait_for(check, timeout)
    except TimeoutError as error:
        capture("error timeout")
        raise TimeoutError([n["text"] for n in screen()]) from error


def find(text, exact=False):
    end = time.monotonic() + 55
    while True:
        nodes = screen()
        for item in nodes:
            same = text in (item["text"], item.get("content-desc"))
            if same or not exact and text in item["text"]:
                return item
        if time.monotonic() > end:
            capture("error " + re.sub(r"\W+", " ", text).strip()[:40])
            raise AssertionError((text, [n["text"] for n in nodes]))
        time.sleep(0.25)


def settled(text, exact=False):
    """Find a node that no longer moves. Take the position of every touch from here."""
    node = find(text, exact)
    for _ in range(60):
        time.sleep(0.3)
        last, node = node, find(text, exact)
        if node["bounds"] == last["bounds"]:
            return node
    raise AssertionError(f"{text} keeps moving")


def find_rows(text):
    """Wait for whole rows of the terminal. Each row is a node of its own."""

    def shown():
        rows = "\n".join(n["text"] for n in screen() if n["text"])
        return rows if text in f"\n{rows}\n" else None

    return wait(shown, timeout=55)


def center(node):
    x, y, x1, y1 = map(int, re.findall(r"\d+", node["bounds"]))
    return (x + x1) // 2, (y + y1) // 2


def tap(node):
    device().click(*center(node))


def click(text):
    tap(settled(text))
    print(text, flush=True)


def fill(index, value):
    field = device()(className="android.widget.EditText", instance=index)
    field.set_text(value)
    wait(lambda: field.get_text() == value)


@contextmanager
def stopped(path):
    """Hold the service that listens at PATH."""
    with socket.socket(socket.AF_UNIX) as client:
        client.connect(str(path))
        peer = client.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12)
    service = struct.unpack("3i", peer)[0]
    os.kill(service, signal.SIGSTOP)
    try:
        yield
    finally:
        os.kill(service, signal.SIGCONT)


@contextmanager
def loopback(host_port):
    # Keep the temporary sshd reachable even on images without a network route.
    # adb keeps one target for tcp:0. A second one makes its server abort when the
    # phone uses the first, so name the port.
    port = f"tcp:{host_port}"
    adb("reverse", "--no-rebind", port, port)
    try:
        yield str(host_port)
    finally:
        adb("reverse", "--remove", port)


def secure():
    """Report whether the system hides the app window from screenshots."""
    windows = adb("shell", "dumpsys", "window", "windows").split("Window #")
    window = next(w for w in windows if f"{APP}/{APP}.MainActivity" in w[:200])
    flags = re.search(r"\bfl=([A-Z_ ]+)", window)
    return "SECURE" in flags[1].split()


def protects_terminal():
    """Before Android 13 only a secure window hides the recent apps preview."""
    return int(adb("shell", "getprop", "ro.build.version.sdk")) < 33


def replace_key():
    first = find("restrict,command=")["text"]
    click("Create new key")
    click("Cancel")
    time.sleep(1)
    assert not any("New key created" in n["text"] for n in screen())
    assert find("restrict,command=")["text"] == first
    click("Create new key")
    click("Replace key")
    find("New key created")
    second = find("restrict,command=")["text"]
    assert second != first and "--control" not in second


def readable():
    """Three lines of the terminal stay visible beside the keyboard."""
    find("$")
    # fill_screen left these rows: the command, the numbers and the prompt.
    rows = [n["bounds"] for n in screen() if re.match(r"\$|\d$", n["text"])]
    top = int(re.findall(r",(\d+)\]", rows[0])[0])
    bottom = int(re.findall(r",(\d+)\]", rows[-1])[1])
    density = int(re.findall(r"\d+", adb("shell", "wm", "density"))[-1]) / 160
    assert (bottom - top) / density >= 53, rows


def keyboard():
    return "mInputShown=true" in adb("shell", "dumpsys", "input_method")


def turn(side, rotation):
    device().set_orientation(side)
    wait(lambda: device().info["displayRotation"] == rotation)
    time.sleep(1)  # A tap before the end of the animation misses its target.


def landscape():
    """Keep the draft and some terminal lines while typing in landscape."""
    turn("left", 1)
    try:
        device()(className="android.widget.EditText").click()
        if not protects_terminal():
            capture("landscape")
        wait(keyboard)
        time.sleep(1)  # Let the keyboard finish opening.
        find("echo gladterm42")
        readable()
    finally:
        turn("natural", 0)
    find("echo gladterm42")


@contextmanager
def canceled_inspection():
    """Leave the fingerprint form while a host is silent. It stays silent inside."""
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        listener.settimeout(8)
        with loopback(listener.getsockname()[1]) as port:
            click("Add host")
            find("Host address")
            fill(0, "127.0.0.1")
            fill(1, "gladterm")
            fill(2, port)
            click("Check fingerprint")
            with listener.accept()[0]:
                click("Back")
                wait(
                    lambda: any(n["text"] == "Device public key" for n in screen()),
                    timeout=5,
                )
                yield


def silent_host_holds_up_no_other(children):
    """Connect to the saved host while a canceled request still waits for another."""
    adb("shell", "am", "start", "-W", "-n", f"{APP}/.MainActivity")
    find("Disconnected")
    click("Back")
    with canceled_inspection():
        click("gladterm@127.0.0.1")
        wait(
            lambda: any("Control allowed" in n["text"] for n in screen()),
            timeout=5,
        )
        click("Back")
    # The app can leave at once. No connection may open in the background later.
    with canceled_inspection():
        click("gladterm@127.0.0.1")
        adb("shell", "input", "keyevent", "HOME")
        time.sleep(2)
    time.sleep(3)
    # A cold launcher can delay onStop.
    wait(lambda: all(child.poll() is not None for child in children), timeout=24)


def changed_prompt(path, client):
    """Hold each action across a poll. Only a fresh tap may reach the raw PTY."""
    program = r"""
import os, sys, time, tty
tty.setraw(0)
for label in ("Enter", "Send"):
    print("Before " + label, end="\r\n", flush=True)
    while not os.path.exists(os.path.join(sys.argv[1], label)):
        time.sleep(0.05)
    print("After " + label, end="\r\n", flush=True)
    print(label + " received " + os.read(0, 1).hex(), end="\r\n", flush=True)
"""
    session = client.call(
        "spawn",
        argv=["python3", "-I", "-c", program, str(path.parent)],
        cols=44,
        rows=12,
    )
    click("Refresh")
    click(f"PTY {session['id']}")
    click("Take control")
    find("In control")
    for button in ("Enter", "Send"):
        find(f"Before {button}")
        if button == "Send":
            fill(0, "你好")
        x, y = center(settled(button, exact=True))
        device().touch.down(x, y)
        try:
            (path.parent / button).touch()
            find(f"After {button}")
        finally:
            device().touch.up(x, y)
        if button == "Send":
            find("你好")
        click("Esc")
        find(f"{button} received 1b")
    click("Back")
    find("Control allowed")


def paste(code):
    click("Paste invitation")
    find("Invitation link")
    # Without an instance this would tap the field first. The keyboard would then
    # move the dialog away from the tap on Connect.
    device()(className="android.widget.EditText", instance=0).set_text(code)
    tap(settled("Connect", exact=True))


def pair_once():
    with daemon() as (path, client), invitation(path) as (_, code):
        client.call("input", id=1, data=list(b"echo paired_screen\r"))
        address = urlsplit(code).path.lstrip("/")
        endpoint = urlsplit(urlsafe_b64decode(address + "==").decode())
        port = f"tcp:{endpoint.port}"
        adb("reverse", "--no-rebind", port, port)
        try:
            paste(code)
            find("Read-only access")
            click("PTY 1")
            find("Read only")
            find_rows("\npaired_screen\n")
            click("Back")
            find("Read-only access")
            click("Back")
            find("SSH hosts · 0")
        finally:
            adb("reverse", "--remove", port)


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
    pair_once()
    with canceled_inspection():
        pass
    click("Device public key")
    assert "--control" not in find("restrict,command=")["text"]
    replace_key()
    click("Allow control")
    authorization = find("--control")["text"]
    assert authorization.startswith("restrict,command=\"sh -c '")
    assert "; exec gladterm mobile --control'\" ssh-ed25519 " in authorization
    click("Back")
    with (
        daemon() as (path, client),
        ssh_host(path, authorization) as (port, fingerprint, children),
        loopback(port) as local_port,
    ):

        def controlled():
            entries = client.call("list")["sessions"]
            return next(s["controlled"] for s in entries if s["id"] == 1)

        fill_screen(path, client)
        approval_session(client)
        click("Add host")
        find("Host address")
        fill(0, "127.0.0.1")
        fill(1, "gladterm")
        fill(2, local_port)
        click("Check fingerprint")
        find(fingerprint)
        click("Confirm and connect")
        find("Control allowed")
        assert find("2 sessions")["text"] == "2 sessions"
        find("PTY 1 · bash")
        find("PTY 2 · fixture-agent")
        find("Needs approval")
        capture("sessions")
        assert not secure()
        click("PTY 2")
        find("Awaiting choice")
        find("Read only")
        click("Back")
        find("Control allowed")
        wait(lambda: not secure())
        changed_prompt(path, client)
        click("PTY 1")
        find("Read only")
        assert not controlled()
        click("Take control")
        wait(controlled)
        find("In control")
        fill(0, "echo gladterm42")
        find("Send or clear your draft")
        assert secure() is protects_terminal()
        # A secure window is black in screenshots.
        if not protects_terminal():
            capture("draft")
        landscape()
        click("Send")
        find("$ echo gladterm42")
        assert "\ngladterm42\n" not in text(client)
        click("Enter")
        wait(lambda: "\ngladterm42\n" in text(client))
        find_rows("\ngladterm42\n$\n")
        click("Up arrow")
        history = find_rows("\ngladterm42\n$ echo gladterm42\n")
        assert history.count("echo gladterm42") == 2
        assert history.count("\ngladterm42\n") == 1
        if not protects_terminal():
            capture("terminal")
        click("Down arrow")
        find_rows("\ngladterm42\n$\n")
        click("Release")
        wait(lambda: not controlled())
        click("Take control")
        wait(controlled)
        find("In control")
        fill(0, "unsent")
        # The bridge gives up on a silent service. The line waits behind a poll then,
        # so it never leaves the phone and is a draft again.
        send = settled("Send", exact=True)
        with stopped(path):
            time.sleep(1)
            tap(send)
            find("Disconnected")
        wait(lambda: not controlled())
        find("Not sent")
        assert not any("Delivery unknown" in n["text"] for n in screen())
        assert secure() is protects_terminal()
        find("unsent")
        # The message above the button also contains this word.
        tap(settled("Reconnect", exact=True))
        find("Control allowed")
        find("unsent")
        click("PTY 1")
        find("Read only")
        assert not controlled() and text(client).count("echo gladterm42") == 1
        click("Take control")
        wait(controlled)
        find("In control")
        assert "unsent" not in text(client)
        assert not any("unsent" in n["text"] for n in screen())
        adb("shell", "input", "keyevent", "HOME")
        # A cold launcher can delay onStop. Stay below the 30s bridge timeout.
        wait(lambda: not controlled(), timeout=24)
        silent_host_holds_up_no_other(children)
    adb("shell", "am", "force-stop", APP)
    adb("shell", "am", "start", "-W", "-n", f"{APP}/.MainActivity")
    find("gladterm@127.0.0.1")
    click("Remove")
    click("Confirm removal")
    find("Connect to your first host")
    print(
        "Android pairing, key replacement, landscape, explicit Enter, history, handoff, reconnect, background release and host removal OK"
    )


if __name__ == "__main__":
    exercise()
