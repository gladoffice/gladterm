"""X11 integration driver. Use run.sh to start a fresh private X server."""
import os
import re
import subprocess as sp
import sys
import tempfile
import time
from pathlib import Path


def command(*args):
    return sp.check_output(args, timeout=5, text=True).strip()


def wait_for(get, seconds=30):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if result := get():
            return result
        time.sleep(0.1)
    raise TimeoutError("Timed out waiting for the GUI or input method")


def measure(executable, mode, ime):
    print(Path(executable).name, mode, flush=True)
    with tempfile.TemporaryDirectory() as temp:
        path = Path(temp) / "output"
        if ime:
            wait_for(lambda: "@server=fcitx" in command("xprop", "-root", "XIM_SERVERS"))
            # A fresh Rime profile can block XIM replies during dictionary compilation.
            wait_for((Path.home() / ".local/share/fcitx5/rime/user.yaml").exists, 60)
            command("fcitx5-remote", "--check")
            # Xvfb uses PointerRoot focus. Keep it off the new window until XIM opens.
            command("xdotool", "mousemove", "0", "0")
        with path.open("w") as stream:
            app = sp.Popen([executable, mode], stdout=stream)

        def find(pattern):
            if app.poll() is not None:
                raise RuntimeError(f"Program exited with {app.returncode}, before {pattern}")
            return re.search(pattern, path.read_text())

        try:
            wait_for(lambda: find("ready Pss:"))
            start = wait_for(lambda: find(r"running=false click=(\d+),(\d+) suffix=([\d.]+)"))
            tree = command("xwininfo", "-root", "-tree")
            window = re.search(r"(0x[0-9a-f]+).*?\s+9\d\dx6\d\d\+", tree).group(1)
            if ime:
                time.sleep(float(os.getenv("PROBE_FOCUS_DELAY", "6")))
            command("xdotool", "windowfocus", window)
            time.sleep(0.5)

            def click(info):
                command("xdotool", "mousemove", "--window", window, info[1], info[2],
                        "sleep", "0.12", "click", "1")

            if mode == "inline" and not ime:
                click(find(r"copy=(\d+),(\d+)"))
                copied = wait_for(lambda: sp.run(
                    ("xclip", "-selection", "clipboard", "-o"), timeout=3,
                    capture_output=True, text=True, check=False
                ).stdout, 5)
                assert copied == "https://example.org/00", copied
                print("copied", copied)
            if ime:
                command("fcitx5-remote", "-s", "rime")
                time.sleep(1.0)
                # An XIM input context can stay inactive after the D-Bus switch.
                if command("fcitx5-remote", "-n") != "rime":
                    command("xdotool", "key", "--delay", "175", "ctrl+space")
                    time.sleep(1.0)
                print("Active input method", repr(command("fcitx5-remote", "-n")))
                command("xdotool", "key", "--delay", "125", "n", "i", "h", "a", "o", "space")
                wait_for(lambda: find("committed=你好"), 5)
                time.sleep(0.5)
            if (dest := os.getenv("PROBE_SCREEN")) and mode == "inline":
                command("import", "-window", window, dest)
            click(start)
            end = wait_for(lambda: find(r"running=true click=\d+,\d+ suffix=([\d.]+)"), 5)
            assert float(end[1]) > float(start[3]), "following text should move right"
            code = app.wait(timeout=60)
            assert code == 0, code
            assert "interval_us" in path.read_text()
        finally:
            if app.poll() is None:
                app.kill()
                app.wait()
            for line in dict.fromkeys(path.read_text().splitlines()):
                print(line)


if __name__ == "__main__":
    print("ticks/s", os.sysconf("SC_CLK_TCK"))
    for name in sys.argv[1:]:
        if name == "--ime":
            continue
        modes = ["inline"] if "--ime" in sys.argv else ["rows", "inline"]
        if "gpui-probe" in name and "--ime" not in sys.argv:
            modes.extend(["grid", "cells"])
        for mode in modes:
            measure(name, mode, "--ime" in sys.argv)
