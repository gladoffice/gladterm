"""Use native-ui/tests/run.sh native-ui/tests/ime_wayland.py on Linux with Sway."""

import os
import subprocess as sp
import sys
from contextlib import contextmanager
from pathlib import Path
from time import sleep

from crash import serve
from flow import CLI, ROOT, screen, wait, x
from toolbar import origin

HOME = Path.home()


@contextmanager
def process(args, env):
    with sp.Popen(args, env=env) as child:
        try:
            yield
        finally:
            child.terminate()


def exercise(api, env):
    received = HOME / "received"
    api.call(
        "spawn",
        argv=[
            "sh",
            "-ec",
            r"""stty raw -echo
: >received
printf '\033[?2004h'
exec tee received >/dev/null""",
        ],
        cols=100,
        rows=40,
    )
    with process([*CLI, "attach", "1"], env):
        wait(
            "terminal",
            lambda: received.exists() and api.call("list")["sessions"][0]["controlled"],
        )
        wait("toolbar", origin, timeout=30)
        x("mousemove", 310, 230, "click", 1)

        def expect(text):
            try:
                wait(text, lambda: received.read_bytes() == text.encode(), timeout=5)
            except TimeoutError:
                screen().save(ROOT / "native-ui/target/failed-ime-wayland.png")
                print("received", received.read_bytes(), flush=True)
                raise

        def switch(engine):
            sp.run(["fcitx5-remote", "-s", engine], env=env, check=True)
            wait(
                engine,
                lambda: (
                    sp.check_output(["fcitx5-remote", "-n"], env=env, text=True).strip()
                    == engine
                ),
            )

        switch("keyboard-us")
        x("key", "x")
        expect("x")
        switch("rime")
        x("key", "--delay", 120, *"niha", "BackSpace", "a", "o")
        expect("x")
        x("key", "space")
        expect("x你好")
        switch("keyboard-us")
        x("key", "z")
        expect("x你好z")
        sp.run(["wl-copy"], input="甲\n乙".encode(), env=env, check=True)
        x("key", "ctrl+shift+v")
        expect("x你好z\x1b[200~甲\n乙\x1b[201~")
        x("key", "v")
        expect("x你好z\x1b[200~甲\n乙\x1b[201~v")
        print(
            "Committed Rime, switched back and pasted a bracketed multiline selection."
        )


def main():
    conf = HOME / "config"
    conf.write_text("xwayland disable\ndefault_border none\noutput * mode 1200x960\n")
    profile = HOME / ".config/fcitx5/profile"
    profile.parent.mkdir(parents=True)
    profile.write_text("""[Groups/0]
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
""")
    rime = HOME / ".local/share/fcitx5/rime"
    rime.mkdir(parents=True)
    (rime / "default.custom.yaml").write_text(
        "patch:\n  schema_list:\n    - schema: luna_pinyin\n"
    )
    with process(
        ["sway", "-c", conf],
        dict(os.environ, WLR_BACKENDS="x11", WLR_RENDERER="pixman"),
    ):
        socket = wait(
            "Sway",
            lambda: next((f for f in HOME.glob("wayland-*") if f.is_socket()), None),
        )
        env = dict(os.environ, WAYLAND_DISPLAY=socket.name, XDG_SESSION_TYPE="wayland")
        del env["DISPLAY"]
        sleep(1)
        window = x("search", "--onlyvisible", "--name", ".*").splitlines()[-1]
        x("windowfocus", window, "mousemove", 200, 110)
        with process(["fcitx5", "-D", "--disable", "xcb,notificationitem"], env):
            wait("Rime", (rime / "user.yaml").exists, timeout=100)
            with serve() as (_, api):
                exercise(api, env)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    if "DBUS_SESSION_BUS_ADDRESS" not in os.environ:
        os.execvp(
            "dbus-run-session", ["dbus-run-session", "--", sys.executable, __file__]
        )
    main()
