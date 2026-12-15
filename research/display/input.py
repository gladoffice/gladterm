#!/usr/bin/python3
"""Exercise physical GPU rendering and Rime in a private Wayland compositor."""

import argparse
import os
import re
import signal
import subprocess as sp
from contextlib import ExitStack, closing
from pathlib import Path
from tempfile import TemporaryDirectory
from time import sleep

from run import (
    GLADTERM,
    ROOT,
    Client,
    client_env,
    display,
    drm,
    gpu,
    process,
    report,
    until,
)

PROFILE = """[Groups/0]
Name=Default
Default Layout=us
DefaultIM=rime

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=rime
Layout=

[GroupOrder]
0=Default
"""

# Capture the bytes that actually reach the program, including any leaked
# Escape or Enter. Shell echo and the rendered grid alone can't prove this.
ECHO = r"""
stty raw -echo
: >"$HOME/received"
printf '\033[?2004h# Input path\r\nRime + GPUI   https://example.org/\r\nraw> '
exec tee "$HOME/received"
"""


def exercise(home, screen, env, args):
    env.update(
        XDG_SESSION_TYPE="wayland", SHELL="/bin/bash", XDG_CURRENT_DESKTOP="sway"
    )
    profile = home / ".config/fcitx5/profile"
    profile.parent.mkdir(parents=True)
    profile.write_text(PROFILE)
    rime = home / ".local/share/fcitx5/rime"
    rime.mkdir(parents=True)
    (rime / "default.custom.yaml").write_text(
        "patch:\n  schema_list:\n    - schema: luna_pinyin\n"
    )
    # No service activation, config includes or inherited desktop bus.
    config = home / "bus.conf"
    config.write_text(f"""
<busconfig>
  <type>session</type>
  <listen>unix:dir={home}</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*"/>
    <allow receive_sender="*"/>
    <allow own="*"/>
  </policy>
</busconfig>
""")

    def run(*cmd):
        return sp.check_output(cmd, env=env, cwd=home, timeout=6, text=True)

    def key(*keys):
        run("wtype", "-s", "150", *keys, "-s", "180")

    def activate(name):
        run("fcitx5-remote", "-s", name)
        until(lambda: run("fcitx5-remote", "-n").strip() == name)

    def selected(sid):
        return f'GladTerm · Session {sid}"' in run("swaymsg", "-t", "get_tree", "-r")

    def reader():
        # Green channel of the solid active Reader toolbar button.
        return screen.grab(742, 21, 1, 1)[1][0, 0] == 189

    def bytes_received():
        return (home / "received").read_bytes()

    def copy_draft():
        key("-M", "ctrl", "-k", "a", "-k", "c", "-m", "ctrl")
        return run("wl-paste", "--no-newline")

    def click(x, y=24):
        screen.send(f"c {x} {y} 940 866")
        # Roundtrip through the private pointer process before the next key.
        screen.grab(1, 1, 1, 1)

    def delayed_enter(x):
        # Hold only the private Fcitx child while a click overtakes Return.
        # Verify the actual protocol order so a missing IME cannot pass.
        trace = home / "compositor.log"
        offset = trace.stat().st_size
        with os.fdopen(os.pidfd_open(ime), "rb", buffering=0) as fd:
            signal.pidfd_send_signal(fd.fileno(), signal.SIGSTOP)
            try:
                key("-k", "Return")
                click(x)
                sleep(0.35)
            finally:
                signal.pidfd_send_signal(fd.fileno(), signal.SIGCONT)
        until(
            lambda: re.search(
                rb"zwp_input_method_keyboard_grab_v2[#@]\d+\.key\(.*?"
                rb"wl_pointer[#@]\d+\.button\(.*?wl_keyboard[#@]\d+\.key\(",
                trace.read_bytes()[offset:],
                re.DOTALL,
            )
        )
        sleep(0.2)

    new_tab = ("-M", "ctrl", "-M", "shift", "-k", "t", "-m", "shift", "-m", "ctrl")

    def handoff():
        key("-k", "F6")
        until(reader)
        key("draft")
        delayed_enter(665)  # Terminal
        assert bytes_received() == b"", bytes_received()
        assert reader()
        key("-k", "F6")  # Cancel the switch.
        key("a")
        assert copy_draft() == "draft\na"
        click(665)
        # A responsive IME should allow normal clicks without an extra key.
        until(lambda: not reader())
        key("z")
        client.see(sid, "raw> z")
        assert bytes_received() == b"z", bytes_received()

        key(*new_tab)
        until(lambda: selected(sid + 1))
        key("-k", "F6")
        until(reader)
        key("second")
        delayed_enter(86)  # First tab
        assert bytes_received() == b"z", bytes_received()
        assert selected(sid + 1) and reader()
        key("-k", "Escape")
        until(lambda: selected(sid) and not reader())
        key("x")
        client.see(sid, "raw> zx")
        assert bytes_received() == b"zx", bytes_received()

        key("-k", "F6")
        until(reader)
        key("-M", "ctrl", "-k", "a", "-m", "ctrl", "ok")
        assert copy_draft() == "ok"
        click(853, 711)  # Review paste
        until(lambda: (screen.grab(810, 8, 114, 36)[1] == 189).sum() > 1200)
        click(865)  # Paste once
        expected = b"zx\x1b[200~ok\x1b[201~"
        until(lambda: bytes_received() == expected)
        key("-k", "Return")  # Still paused until Escape.
        assert bytes_received() == expected, bytes_received()
        key("-k", "Escape")
        key("q")
        assert bytes_received() == expected + b"q", bytes_received()
        report("wayland-handoff", received=bytes_received().hex())

    def find(expected):
        def searching():
            return 'GladTerm · Find"' in run("swaymsg", "-t", "get_tree", "-r")

        # An empty search would select the last line, not the Chinese match.
        activate("keyboard-us")
        key("-M", "ctrl", "-k", "j", "-m", "ctrl", "tail")
        expected += b"\ntail"
        client.see(sid, "tail")
        assert bytes_received() == expected
        key("-M", "ctrl", "-M", "shift", "-k", "f", "-m", "shift", "-m", "ctrl")
        until(searching)
        activate("rime")
        key("-d", "110", "zhongwen")
        key("-k", "Escape")
        assert searching()  # Escape cancelled preedit, not the search.
        key("-d", "110", "nihao")
        key("-k", "space")
        activate("keyboard-us")
        key("-M", "ctrl", "-M", "shift", "-k", "c", "-m", "shift", "-m", "ctrl")
        assert run("wl-paste", "--no-newline") == "raw> xy你好"
        key("-k", "F5")
        until(searching)
        key("-k", "Return")
        until(lambda: selected(sid))
        key("x")
        assert bytes_received() == expected + b"x"

        # Lose keyboard focus during a second composition in the raw terminal.
        activate("rime")
        trace = home / "compositor.log"
        offset = trace.stat().st_size
        key("-d", "110", "zhongwen")
        assert re.search(
            rb'zwp_text_input_v3[#@]\d+\.preedit_string\("z',
            trace.read_bytes()[offset:],
        )
        run("swaymsg", "-q", "workspace", "2")
        until(
            lambda: re.search(
                rb"wl_keyboard[#@]\d+\.leave\(", trace.read_bytes()[offset:]
            )
        )
        run("swaymsg", "-q", "workspace", "1")
        until(
            lambda: re.search(
                rb"wl_keyboard[#@]\d+\.enter\(", trace.read_bytes()[offset:]
            )
        )
        key("-k", "F6")
        until(reader)
        assert bytes_received() == expected + b"x"
        report("wayland-find", copied="raw> xy你好", received=bytes_received().hex())

    with ExitStack() as stack:
        bus = stack.enter_context(
            sp.Popen(
                [
                    "dbus-daemon",
                    "--nofork",
                    f"--config-file={config}",
                    "--print-address=1",
                ],
                env=env,
                cwd=home,
                stdout=sp.PIPE,
                text=True,
            )
        )
        stack.callback(bus.terminate)
        env["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().strip()
        assert env["DBUS_SESSION_BUS_ADDRESS"].startswith("unix:")
        # Keep a keyboard attached while individual wtype processes exit.
        stack.enter_context(process("wtype", "-k", "Shift_L", "-s", "180000", env=env))
        until(
            lambda: "wlr_virtual_keyboard_v1" in run("swaymsg", "-t", "get_seats", "-r")
        )
        with (home / "ime.log").open("wb") as stream:
            ime = stack.enter_context(
                process(
                    "fcitx5",
                    "-D",
                    "--disable",
                    "xcb,xim,notificationitem",
                    env=env,
                    cwd=home,
                    stderr=stream,
                    stdout=stream,
                )
            )
        path = home / "control"
        stack.enter_context(
            process(ROOT / "target/release/gladtermd", path, env=env, cwd=home)
        )
        until(path.is_socket)
        client = stack.enter_context(closing(Client(path)))
        sid = client.call(op="spawn", argv=["sh", "-ec", ECHO], cols=100, rows=40)["id"]
        client.see(sid, "raw>")
        log = home / "client.log"
        with log.open("wb") as stream:
            gui = stack.enter_context(
                process(
                    GLADTERM,
                    path,
                    str(sid),
                    cwd=home,
                    env=client_env(env, args),
                    stderr=stream,
                    stdout=stream,
                )
            )
        gpu(log, args)
        until(lambda: selected(sid) and drm(gui)[0] > 0)
        until((rime / "user.yaml").exists, timeout=60)
        activate("keyboard-us")
        if args.handoff:
            return handoff()
        key("xy")
        until(lambda: bytes_received() == b"xy")
        activate("rime")
        key("-d", "110", "nihao")
        assert bytes_received() == b"xy"
        key("-k", "space")
        expected = "xy你好".encode()
        until(lambda: bytes_received() == expected)
        client.see(sid, "raw> xy你好")
        report("wayland-raw", received=expected.hex(), i915_render_ns=drm(gui)[0])
        if args.find:
            return find(expected)

        key("-k", "F6")
        until(reader)
        activate("keyboard-us")
        key("draft ")
        activate("rime")
        key("-d", "110", "zhongwen")
        if args.screenshot:
            run("grim", args.screenshot)
        key(*new_tab)
        assert selected(sid) and reader()
        assert len(client.call(op="list")["sessions"]) == 1
        key("-k", "space")
        assert bytes_received() == expected
        activate("keyboard-us")
        assert copy_draft() == "draft 中文"
        key(*new_tab)
        until(lambda: selected(sid + 1))
        key("echo $((7*9))", "-k", "Return")
        client.see(sid + 1, "63")
        key("-M", "ctrl", "-k", "Page_Up", "-m", "ctrl")
        until(lambda: selected(sid) and reader())
        assert copy_draft() == "draft 中文"
        key("-k", "F6")
        until(lambda: not reader())
        key("z")
        client.see(sid, "raw> xy你好z")
        assert bytes_received() == expected + b"z"
        trace = (home / "compositor.log").read_text(errors="replace")
        for text in ("你好", "中文"):
            assert re.search(
                rf'zwp_text_input_v3[#@]\d+\.commit_string\("{text}"\)', trace
            )
        report("wayland-tabs", draft="draft 中文", received=bytes_received().hex())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--render", default="/dev/dri/by-path/pci-0000:00:02.0-render")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--screenshot", type=lambda p: Path(p).absolute())
    mode.add_argument(
        "--find",
        action="store_true",
        help="cancel search preedit and switch workspaces",
    )
    mode.add_argument(
        "--handoff",
        action="store_true",
        help="delay Fcitx Return across pointer clicks",
    )
    parser.set_defaults(
        platform="wayland",
        renderer="intel",
        focus=True,
        probe=False,
        labwc=None,
        refresh=60,
    )
    args = parser.parse_args()
    args.render = str(Path(args.render).resolve(strict=True))
    with TemporaryDirectory(prefix="gladterm-input-") as tmp:
        home = Path(tmp)
        with display(home, args) as (screen, env, _):
            exercise(home, screen, env, args)
