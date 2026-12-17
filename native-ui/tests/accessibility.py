"""Use Linux AT-SPI to operate the title bar, Settings and Sessions on run.sh's private X display."""

import json
import os
import subprocess as sp
import sys
from pathlib import Path
from time import sleep

import gi
from crash import serve, shell, window
from flow import CLI, ROOT, wait, x
from PIL import ImageChops, ImageGrab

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


def contrast(a, b):
    def luminance(rgb):
        def linear(byte):
            c = byte / 255
            return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4

        return sum(linear(c) * w for c, w in zip(rgb, (0.2126, 0.7152, 0.0722)))

    low, high = sorted((luminance(a), luminance(b)))
    return (high + 0.05) / (low + 0.05)


def focused_row(mode):
    # The window has a variable position inside nested Weston. The leftmost
    # accent pixels are the vertical focus marker, to the left of the tab.
    image = ImageGrab.grab(xdisplay=os.environ["DISPLAY"])
    accent = (3, 105, 177) if mode == "light" else (56, 189, 248)
    r, g, b = [
        ch.point([255 if i == c else 0 for i in range(256)])
        for ch, c in zip(image.split(), accent)
    ]
    mask = ImageChops.darker(ImageChops.darker(r, g), b)
    box = mask.getbbox()
    if not box:
        return
    x = box[0]
    _, y, _, bottom = mask.crop((x, 0, x + 2, image.height)).getbbox()
    if bottom - y < 16:
        return
    # Measure rendered colors. Ignore sparse antialiasing fringes on the label.
    label = image.crop((x + 8, y - 2, x + 122, bottom + 2))
    colors = label.getcolors(label.width * label.height)
    background = max(colors)[1]
    text = max(contrast(color, background) for count, color in colors if count >= 4)
    marker = contrast(accent, background)
    assert marker >= 3 and text >= 4.5, (mode, marker, text)
    print(f"{mode} menu contrast: marker {marker:.2f}, label {text:.2f}")
    return y


def exercise(api):
    desktop = Atspi.get_desktop(0)

    def find(role, name, state=None, under=None):
        # Process AT-SPI events before reading the cached tree after an action.
        while GLib.MainContext.default().iteration(False):
            pass
        nodes = (
            (win for app in children(desktop) for win in children(app))
            if role == Atspi.Role.FRAME
            else descendants(under or desktop)
        )
        for node in nodes:
            if node.get_role() != role or node.get_name() != name:
                continue
            if state is None or node.get_state_set().contains(state):
                return node

    def activate(name, role=Atspi.Role.BUTTON, under=None):
        node = wait(f"AT-SPI {name}", lambda: find(role, name, under=under))
        assert node.do_action(0), name

    def choose_language(language, before, after):
        x("key", "ctrl+comma")
        window = before["GladTerm · Settings"]
        wait(window, lambda: find(Atspi.Role.FRAME, window))
        current = "System" if language == "Français" else "Français"
        activate(f"{before['Language']} · {current}")
        option = "Français · French" if language == "Français" else language
        activate(option, Atspi.Role.LIST_ITEM)
        name = f"{before['Language']} · {language}"
        wait(name, lambda: find(Atspi.Role.BUTTON, name))
        activate(before["Save"])
        window = after["GladTerm · {} {}"].format(after["Session"], 1)
        wait(window, lambda: find(Atspi.Role.FRAME, window))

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
    if "--wayland" in sys.argv:
        activate("Maximize", Atspi.Role.TOGGLE_BUTTON)
        activate("Restore down", Atspi.Role.TOGGLE_BUTTON)
        wait("restored", lambda: find(Atspi.Role.TOGGLE_BUTTON, "Maximize"))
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
        "keyboard focus on Plugins",
        lambda: find(Atspi.Role.MENU_ITEM, "Plugins", Atspi.StateType.FOCUSED),
    )
    if mode:
        assert api.call("poll", id=1, after=0, wait=0)["cols"] < 55
        first = wait("visible Plugins focus", lambda: focused_row(mode))
        x("key", "Down")
        wait(
            "Command palette focused",
            lambda: find(
                Atspi.Role.MENU_ITEM, "Command palette", Atspi.StateType.FOCUSED
            ),
        )
        wait("visible focus follows Down", lambda: (focused_row(mode) or 0) > first)
        x("key", "Up")
        item = wait(
            "Plugins refocused",
            lambda: find(Atspi.Role.MENU_ITEM, "Plugins", Atspi.StateType.FOCUSED),
        )
    assert item.do_action(0), "Plugins"
    title("Plugins")
    x("key", "Escape")
    selected(2)
    x("key", "ctrl+shift+o")
    title("Sessions")
    x("key", "Escape")
    selected(2)
    x("key", "ctrl+Tab")
    selected(1)
    x("key", "ctrl+comma")
    title("Settings")
    x("key", "Escape")
    selected(1)

    french = json.loads((ROOT / "native-ui/locales/fr.json").read_text())
    english = {key: key for key in french}
    config = Path.home() / ".config/gladterm/ui.json"
    choose_language("Français", english, french)
    assert json.loads(config.read_text())["language"] == "fr"
    choose_language("English", french, english)
    assert json.loads(config.read_text())["language"] == "en"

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

    # End names its session in the description. Reach it through the list item.
    x("key", "ctrl+shift+o")
    title("Sessions")
    row = wait("Session 2", lambda: find(Atspi.Role.LIST_ITEM, "Session 2"))
    activate("End session", under=row)
    title("End session")
    assert {s["id"] for s in api.call("list")["sessions"]} == {1, 2}
    dialog = wait(
        "End session dialog",
        lambda: find(Atspi.Role.DIALOG, "GladTerm · End session"),
    )
    activate("End session", under=dialog)
    title("Sessions")
    wait(
        "only session 2 ended",
        lambda: {s["id"] for s in api.call("list")["sessions"]} == {1},
    )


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
    mode = next(
        (name for name in ("dark", "light") if f"--large-{name}" in sys.argv), None
    )
    if mode:
        config = Path.home() / ".config/gladterm/ui.json"
        config.parent.mkdir(parents=True)
        config.write_text(
            json.dumps({"ui_size": 17, "font_size": 32, "appearance": mode})
        )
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
    print("AT-SPI tabs, search, menu focus, Settings and ending a session passed.")
