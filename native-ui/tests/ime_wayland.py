"""Use native-ui/tests/run.sh native-ui/tests/ime_wayland.py on Linux with Sway."""

import json
import os
import subprocess as sp
import sys
from contextlib import closing, contextmanager
from pathlib import Path
from time import sleep

import classic
from cli import APP, Agent
from crash import serve
from flow import CLI, ROOT, compositor_window, count, screen, wait, x
from toolbar import origin

from tests.processes import wait_for_service
from tests.test_daemon import Connection, visible

HOME = Path.home()


@contextmanager
def process(args, env):
    with sp.Popen(args, env=env, cwd=HOME) as child:
        try:
            yield child
        finally:
            child.terminate()


def permission(env):
    """Only a window of the default service can ask about agents."""
    control = HOME / f"gladterm-{os.getuid()}/control"
    serve = [APP, "serve", "--engine", os.environ["GLADTERM_ENGINE"]]
    with process(serve, os.environ) as service:
        wait_for_service(service, control)
        with closing(Connection(str(control))) as api:
            sid = api.call("spawn", argv=["sleep", "600"], cols=100, rows=40)["id"]
            with process([APP, "attach", str(sid)], env):
                wait(
                    "second window",
                    lambda: any(s["controlled"] for s in api.call("list")["sessions"]),
                )
                wait("toolbar", origin, timeout=30)
                held_enter(api)


def held_enter(api):
    """Fcitx5 repeats a held key itself. No repeat may answer an agent."""
    agent = Agent(api)
    app = "env", f"XDG_RUNTIME_DIR={HOME}", APP
    # No window shows this terminal, so the command names one.
    listed = sp.check_output([*app, "window", "list", "--json"])
    window = json.loads(listed)["windows"][0]["window"]
    base = agent.start("pane", "list", "--window", window, "--json", app=app)
    sleep(2)
    # The first Enter comes too fast and only selects Deny.
    keys = "ctrl+alt+g", "Right", "keydown", "Return", "sleep", 1.5, "keyup", "Return"
    x("key", *keys)
    code = Path(f"{base}.code")
    assert not code.exists(), ("a held Enter answered", agent.finish(base))
    x("key", "Right", "sleep", 1, "key", "Return")
    code, _, err = agent.finish(base)
    assert code == 0, err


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
(until [ -e releases ]; do sleep 0.1; done; printf '\033[>3u') &
exec tee received""",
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

        def expect(text):
            try:
                wait(text, lambda: received.read_bytes() == text.encode())
            except TimeoutError:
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
        # Wait for the echoed key to reach the grid before requesting a guarded paste.
        wait(
            "visible input",
            lambda: screen().crop((60, 64, 68, 83)).getextrema()[0][1] > 170,
        )
        sp.run(["wl-copy"], input="甲\n乙".encode(), env=env, check=True)
        x("key", "ctrl+shift+v")
        expect("x你好z\x1b[200~甲\n乙\x1b[201~")
        x("key", "v")
        expect("x你好z\x1b[200~甲\n乙\x1b[201~v")

        # Exercise keyboard focus after a commit without ever clicking a pane.
        def frame(sid):
            return api.call("poll", id=sid, after=0, wait=0)

        cols = frame(1)["cols"]
        x("key", "ctrl+shift+t")
        wait("second session", lambda: len(api.call("list")["sessions"]) == 2)
        wait("second shell prompt", lambda: "$" in visible(frame(2)))
        wait(
            "second tab active", lambda: count(classic.ACCENT, (210, 8, 350, 14)) > 200
        )
        x("key", "--delay", 120, "p", "w", "d")
        x("key", "Return")
        wait("input reached the second tab", lambda: str(HOME) in visible(frame(2)))
        x("key", "ctrl+Page_Up")
        wait("first tab active", lambda: count(classic.ACCENT, (54, 8, 200, 14)) > 200)
        x("key", "ctrl+shift+o")
        wait("Sessions dock opened", lambda: frame(1)["cols"] < cols)
        wait(
            "selected session",
            lambda: count(classic.SELECTED, (0, 170, 375, 500)) > 2000,
        )
        x("key", "ctrl+f")
        wait("search caret", lambda: count(classic.ACCENT, (47, 130, 65, 160)) >= 30)
        switch("rime")
        x("key", "--delay", 120, *"nihao", "space")
        switch("keyboard-us")
        x("key", "ctrl+a")
        wait(
            "two selected glyphs",
            lambda: count((52, 100, 144), (56, 130, 91, 160)) > 150,
        )
        x("key", "ctrl+c")
        wait(
            "committed search text",
            lambda: sp.check_output(["wl-paste", "-n"], env=env) == "你好".encode(),
        )
        x("key", "Escape", "Escape")
        wait("Sessions dock closed", lambda: frame(1)["cols"] == cols)
        x("key", "w")
        expect("x你好z\x1b[200~甲\n乙\x1b[201~vw")
        # A program that asks for key releases also gets the last one.
        (HOME / "releases").touch()
        sleep(1)
        x("keydown", "Left", "sleep", 1.5, "keyup", "Left", "sleep", 0.5)
        assert received.read_bytes().endswith(b"\x1b[1;1:3D"), received.read_bytes()
        print(
            "Rime, multiline paste, keyboard tab switching, Sessions search and "
            "held keys passed."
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
    settings = HOME / ".config/gladterm/settings.json"
    settings.parent.mkdir(parents=True)
    settings.write_text('{"agent_layout": "ask"}')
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
        sleep(0.4)
        window = compositor_window()
        x("windowfocus", window, "mousemove", 200, 110)
        with process(["fcitx5", "-D", "--disable", "xcb,notificationitem"], env):
            wait("Rime", (rime / "user.yaml").exists, timeout=100)
            with serve() as (_, api):
                try:
                    exercise(api, env)
                    permission(env)
                except TimeoutError:
                    screen().save(ROOT / "native-ui/target/failed-ime-wayland.png")
                    raise


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    if "DBUS_SESSION_BUS_ADDRESS" not in os.environ:
        # Do not let desktop portals mount gvfs in the temporary runtime directory.
        bus = HOME / "bus.conf"
        bus.write_text(
            Path("/usr/share/dbus-1/session.conf")
            .read_text()
            .replace("<standard_session_servicedirs />", "")
        )
        os.execvp(
            "dbus-run-session",
            [
                "dbus-run-session",
                f"--config-file={bus}",
                "--",
                sys.executable,
                __file__,
            ],
        )
    main()
