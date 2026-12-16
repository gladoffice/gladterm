"""Use Linux AT-SPI to operate the title bar on run.sh's private X display."""

import os
import subprocess as sp
import sys
from pathlib import Path
from time import sleep

import gi
from crash import serve, shell, window
from flow import CLI, wait, x

from tests.test_daemon import visible

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, Gio, GLib


def accessibility_bus():
    # Allow AT-SPI alone to start on this bus. Desktop portals can otherwise
    # mount filesystems under the temporary HOME and outlive the test.
    services = Path.home() / "services"
    services.mkdir()
    (services / "org.a11y.Bus.service").symlink_to(
        "/usr/share/dbus-1/services/org.a11y.Bus.service"
    )
    bus = Gio.TestDBus.new(Gio.TestDBusFlags.NONE)
    bus.add_service_dir(str(services))
    # TestDBus clears these variables when starting a session.
    desktop = {key: os.environ[key] for key in ("DISPLAY", "XDG_RUNTIME_DIR")}
    os.environ["GSETTINGS_BACKEND"] = "memory"
    bus.up()
    os.environ.update(desktop)
    props = Gio.DBusProxy.new_for_bus_sync(
        Gio.BusType.SESSION,
        Gio.DBusProxyFlags.NONE,
        None,
        "org.a11y.Bus",
        "/org/a11y/bus",
        "org.freedesktop.DBus.Properties",
    )
    props.Set("(ssv)", "org.a11y.Status", "IsEnabled", GLib.Variant("b", True))
    return bus


def children(node):
    for i in range(node.get_child_count()):
        if child := node.get_child_at_index(i):
            yield child


def descendants(node):
    for child in children(node):
        yield child
        yield from descendants(child)


def exercise(api):
    desktop = Atspi.get_desktop(0)

    def find(role, name, state=None):
        # Process AT-SPI events before reading the cached tree after an action.
        while GLib.MainContext.default().iteration(False):
            pass
        nodes = (
            (win for app in children(desktop) for win in children(app))
            if role == Atspi.Role.FRAME
            else descendants(desktop)
        )
        for node in nodes:
            if node.get_role() != role or node.get_name() != name:
                continue
            if state is None or node.get_state_set().contains(state):
                return node

    def activate(name, role=Atspi.Role.BUTTON):
        node = wait(f"AT-SPI {name}", lambda: find(role, name))
        assert node.do_action(0), name

    def title(label):
        wait(label, lambda: find(Atspi.Role.FRAME, f"GladTerm · {label}"))

    def selected(sid):
        title(f"Session {sid}")

        def selection():
            tabs = find(Atspi.Role.PAGE_TAB_LIST, "Tabs")
            return tabs and [
                tab.get_name()
                for tab in children(tabs)
                if tab.get_state_set().contains(Atspi.StateType.SELECTED)
            ] == [f"PTY {sid}"]

        wait(f"AT-SPI selection of PTY {sid}", selection)

    selected(1)
    activate("New tab")
    selected(2)
    activate("PTY 1", Atspi.Role.PAGE_TAB)
    selected(1)
    activate("Search")
    title("Search tabs")
    x("key", "2", "Return")
    selected(2)

    activate("GladTerm menu")
    wait("expanded menu", lambda: find(Atspi.Role.MENU, "GladTerm menu"))
    x("key", "Home")
    item = wait(
        "keyboard focus on Sessions",
        lambda: find(Atspi.Role.MENU_ITEM, "Sessions", Atspi.StateType.FOCUSED),
    )
    assert item.do_action(0), "Sessions"
    title("Sessions")
    x("key", "Escape")
    selected(2)
    x("key", "ctrl+Tab")
    selected(1)
    x("key", "ctrl+comma")
    title("Settings")
    x("key", "Escape")
    selected(1)

    def shell_text():
        return visible(api.call("poll", id=1, after=0, wait=0))

    # The first line must stay in the bracketed buffer until explicit Return.
    clip = (
        ["wl-copy"] if "--wayland" in sys.argv else ["xclip", "-selection", "clipboard"]
    )
    sp.run(clip, input="echo $((7*19))\necho '中文測試'".encode(), check=True)
    x("key", "ctrl+shift+v")
    wait("multiline paste", lambda: "中文測試" in shell_text())
    # Wait for the guarded paste response before the next physical keystroke.
    sleep(0.6)
    assert "\n133\n" not in shell_text()
    x("key", "Return")
    wait("both pasted lines ran", lambda: "\n133\n中文測試\n" in shell_text())


def wayland(api, bus):
    with sp.Popen(
        [
            "weston",
            "--backend=x11",
            "--renderer=pixman",
            "--width=1440",
            "--height=1020",
            "--socket=wltest",
            "--idle-time=0",
            "--no-config",
        ]
    ) as compositor:
        try:
            wait("weston", (Path.home() / "wltest").is_socket)
            sleep(0.6)
            wid = x("search", "--onlyvisible", "--name", ".*").splitlines()[-1]
            x("windowfocus", wid, "mousemove", 130, 90)
            os.environ["WAYLAND_DISPLAY"] = "wltest"
            env = dict(
                os.environ,
                XDG_SESSION_TYPE="wayland",
                DBUS_SESSION_BUS_ADDRESS=bus.get_bus_address(),
            )
            del env["DISPLAY"]
            with sp.Popen([*CLI, "attach", "1"], env=env) as app:
                try:
                    exercise(api)
                finally:
                    app.terminate()
        finally:
            compositor.terminate()


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    bus = accessibility_bus()
    Atspi.init()
    try:
        with serve() as (_, api):
            shell(api)
            if "--wayland" in sys.argv:
                wayland(api, bus)
            else:
                with window(1):
                    exercise(api)
    finally:
        Atspi.exit()
        bus.down()
    print("AT-SPI tab actions, selection, search and menu focus passed.")
