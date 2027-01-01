"""XTest key to Bash echo pixels. Run inside native-ui/tests/run.sh."""

import os
import select
import sys
import tty
from contextlib import closing
from pathlib import Path
from time import monotonic, sleep

import gi

gi.require_version("Gdk", "3.0")
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "native-ui/tests"))
import private
from classic import CURSOR
from daemon import Client
from desktop import ROOT, controls, fit, keyboard, process, until, xdo
from gi.repository import Gdk
from gui import cpu

SHELL = ["bash", "--noprofile", "--norc", "-i"]


def flood(identical, *, hz=120, trace=None):
    # Echo keys into a stable patch above the 120 Hz redraw workload.
    tty.setraw(0)
    os.write(1, b"\x1b[2J\x1b[H$ ")
    at = monotonic()
    n = 0
    while True:
        if select.select([0], [], [], max(0, at - monotonic()) if hz else None)[0]:
            key = os.read(0, 1)
            received = monotonic()
            assert key in (b"x", b"\x7f", b"\b")
            os.write(1, b"x" if key == b"x" else b"\b \b")
            if trace:
                print(received, n, key.hex(), file=trace, flush=True)
        if hz and monotonic() >= at:
            row = (str(n % 10) * 70).encode()
            os.write(
                1,
                b"\x1b7"
                + b"".join(f"\x1b[{i};1H".encode() + row for i in range(10, 39))
                + b"\x1b8",
            )
            n += int(not identical)
            at += 1 / hz


def measure(label, title, top, session=()):
    root = Gdk.get_default_root_window()

    def grab():
        return Gdk.pixbuf_get_from_window(root, 0, top, 170, 80).get_pixels()

    with controls(title) as (win, press, _, _):
        xdo("mousemove", "1400", "990")
        if session:
            sleep(1)
            fit(*session, win)
        if label.startswith("gpui/"):
            # The first frame can precede keyboard focus. At the default
            # 9x19 cell size the unfocused outline covers only 52 pixels.
            until(lambda: grab().count(bytes(CURSOR)) > 52)
        else:
            sleep(1)
        print(label, xdo("getwindowgeometry", win), flush=True)
        before = grab()
        keyboard(label, press, grab, check=lambda: until(lambda: grab() != before))


def run(label, mode, argv):
    home = Path.home()
    if label == "wezterm":
        config = home / "wezterm.lua"
        config.write_text("""local wezterm = require 'wezterm'
return {
  front_end='Software', enable_tab_bar=false, check_for_updates=false,
  default_cursor_style='SteadyBlock', font_size=11.25, font=wezterm.font('DejaVu Sans Mono'),
  initial_cols=100, initial_rows=40, enable_wayland=false
}""")
        with process(
            "wezterm-gui",
            "--config-file",
            config,
            "start",
            "--always-new-process",
            "--",
            *argv,
            cwd=home,
        ):
            measure(label + "/" + mode, "bash|wezterm|WezTerm|python", 0)
        return
    path = home / "socket"
    with process(ROOT / "target/release/gladtermd", path, cwd=home):
        until(path.exists)
        with closing(Client(path)) as client:
            sid = client.call(op="spawn", cols=100, rows=40, argv=argv)["id"]
            client.see(sid, "$")
            binary = ROOT / (
                "native-ui/target/release/gladterm-ui" if label == "gpui" else label
            )
            with process(binary, path, str(sid), cwd=home) as pid:
                if mode == "redraw":
                    with controls() as (win, *_):
                        sleep(1)
                        fit(client, sid, win)
                    sleep(1)
                    seq = client.poll(sid)["seq"]
                    before = cpu(pid)
                    start = monotonic()
                    sleep(4)
                    usage = (cpu(pid) - before) * 100 / (monotonic() - start)
                    after = client.poll(sid)
                    if after["exit"] is not None or after["seq"] <= seq:
                        raise RuntimeError("Redraw producer stopped")
                    print(
                        label,
                        "identical redraw GUI CPU %",
                        round(usage, 2),
                        "revisions",
                        after["seq"] - seq,
                        flush=True,
                    )
                else:
                    measure(label + "/" + mode, "GladTerm.*Session", 60, (client, sid))


if __name__ == "__main__":
    private.require_home()
    if sys.argv[1:2] == ["--trace"]:
        with (Path.home() / "keystrokes").open("x") as trace:
            flood(False, hz=int(sys.argv[2]), trace=trace)
    if sys.argv[1:] in (["--flood"], ["--repeat"]):
        flood(sys.argv[1] == "--repeat")
    private.require()
    os.environ["PS1"] = "$ "
    for name in sys.argv[1:] or ["gpui", "wezterm"]:
        run(name, "bash", SHELL)
        run(name, "flood", [sys.executable, str(Path(__file__).resolve()), "--flood"])
        if name != "wezterm":
            run(
                name,
                "redraw",
                [sys.executable, str(Path(__file__).resolve()), "--repeat"],
            )
