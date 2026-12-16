"""Use Linux AT-SPI to operate the title bar on run.sh's private X display."""

import os
from pathlib import Path

import gi
from crash import serve, shell, title, window
from flow import wait, x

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
        yield node.get_child_at_index(i)


def descendants(node):
    for child in children(node):
        yield child
        yield from descendants(child)


def exercise(wid):
    desktop = Atspi.get_desktop(0)

    def find(role, name, state=None):
        # Process AT-SPI events before reading the cached tree after an action.
        while GLib.MainContext.default().iteration(False):
            pass
        for node in descendants(desktop):
            if node.get_role() != role or node.get_name() != name:
                continue
            if state is None or node.get_state_set().contains(state):
                return node

    def activate(name, role=Atspi.Role.BUTTON):
        node = wait(f"AT-SPI {name}", lambda: find(role, name))
        assert node.do_action(0), name

    def selected(sid):
        title(wid, f"Session {sid}")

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
    title(wid, "Search tabs")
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
    title(wid, "Sessions")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    bus = accessibility_bus()
    Atspi.init()
    try:
        with serve() as (_, api):
            shell(api)
            with window(1) as wid:
                exercise(wid)
    finally:
        Atspi.exit()
        bus.down()
    print("AT-SPI tab actions, selection, search and menu focus passed.")
