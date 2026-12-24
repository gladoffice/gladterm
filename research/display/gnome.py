#!/usr/bin/python3
"""Try GladTerm in a private GNOME Wayland session: gnome.py HOME SHOTS SCRIPT

The session has its own HOME (an empty folder or one of an earlier run), buses,
processes and network, no GPU and no input devices. SCRIPT uses the names
below, such as click and shot."""

import os
import runpy
import subprocess as sp
import sys
from contextlib import suppress
from pathlib import Path
from time import monotonic, sleep

ROOT = Path(__file__).resolve().parents[2]
HOME, SHOTS, RUN = "/home/user", "/home/shots", "/run/session"
MARKER = ".gladterm-gnome-session"
BUS = """<busconfig><apparmor mode="disabled"/><type>session</type>
<listen>unix:path={}/{}</listen><policy context="default">
<allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/>
<allow own="*"/></policy></busconfig>"""


def isolate(home, shots, script):
    # The session writes settings and logs. Keep them out of a real home folder.
    marker = Path(home, MARKER)
    if not marker.is_file():
        if any(Path(home).iterdir()):
            sys.exit(f"{home} is not empty. Choose an empty folder for HOME.")
        marker.touch()
    env = {
        "HOME": HOME,
        "XDG_RUNTIME_DIR": RUN,
        "PATH": f"{ROOT}:/usr/bin:/bin",
        "LANG": "C.UTF-8",
        "SHELL": "/bin/bash",
        "PS1": "$ ",
        "PYTHONDONTWRITEBYTECODE": "1",
        "GSETTINGS_BACKEND": "keyfile",
        "XDG_SESSION_TYPE": "wayland",
        "XDG_CURRENT_DESKTOP": "GNOME",
        "WAYLAND_DISPLAY": "private",
        "DBUS_SESSION_BUS_ADDRESS": f"unix:path={RUN}/bus",
        "DBUS_SYSTEM_BUS_ADDRESS": f"unix:path={RUN}/system",
        "LIBGL_ALWAYS_SOFTWARE": "1",
        "VK_DRIVER_FILES": str(next(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*"))),
        "GLADTERM_UPDATE_PORT": "0",
    }
    hidden = [arg for d in ("/run", "/tmp", "/home") for arg in ("--tmpfs", d)]
    # fmt: off
    args = [
        "bwrap", "--unshare-all", "--die-with-parent", "--new-session",
        "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc", *hidden,
        "--ro-bind", str(ROOT), str(ROOT), "--dir", RUN,
        "--bind", home, HOME, "--bind", shots, SHOTS,
        "--ro-bind", script, "/run/script.py", "--chdir", HOME,
        "/usr/bin/python3", __file__,
    ]
    # fmt: on
    os.execve("/usr/bin/bwrap", args, env)


def wait(what, test, timeout=30):
    deadline = monotonic() + timeout
    while not (value := test()):
        if monotonic() > deadline:
            raise TimeoutError(what)
        sleep(0.1)
    return value


def start_desktop():
    for name in "bus", "system":
        conf = Path(RUN, f"{name}.conf")
        conf.write_text(BUS.format(RUN, name))
        sp.Popen(["dbus-daemon", "--nofork", f"--config-file={conf}"])
        wait(name, Path(RUN, name).is_socket)
    for schema, key, value in [
        ("org.gnome.desktop.interface", "enable-animations", "false"),
        ("org.gnome.desktop.interface", "enable-hot-corners", "false"),
        ("org.gnome.desktop.session", "idle-delay", "0"),
        ("org.gnome.shell", "welcome-dialog-last-shown-version", "99"),
    ]:
        sp.run(["gsettings", "set", schema, key, value], check=True)
    command = "gnome-shell --headless --no-x11 --wayland-display private"
    with open(f"{HOME}/gnome-shell.log", "w") as log:
        sp.Popen(
            [*command.split(), "--virtual-monitor", "1600x1100"], stdout=log, stderr=log
        )


if __name__ == "__main__" and len(sys.argv) == 4:
    isolate(*(str(Path(arg).resolve(strict=True)) for arg in sys.argv[1:]))
elif __name__ != "__main__" or os.getenv("XDG_RUNTIME_DIR") != RUN:
    sys.exit(__doc__)

start_desktop()

from gi.repository import Gio, GLib

bus = Gio.bus_get_sync(Gio.BusType.SESSION)


def call(name, path, interface, method, signature="()", *args):
    values = GLib.Variant(signature, args)
    target = name, path, interface, method, values
    return bus.call_sync(*target, None, 0, 20000, None).unpack()


SHELL, REMOTE = "org.gnome.Shell", "org.gnome.Mutter.RemoteDesktop"
# GNOME lets the portal take pictures and list windows. This bus has no portal.
PORTAL = "org.freedesktop.impl.portal.desktop.gnome"
DBUS = "org.freedesktop.DBus"
call(DBUS, "/org/freedesktop/DBus", DBUS, "RequestName", "(su)", PORTAL, 4)


def ready(*target):
    # GNOME adds its objects to the bus one after the other.
    with suppress(GLib.Error):
        return call(*target)


CREATE = REMOTE, "/" + REMOTE.replace(".", "/"), REMOTE, "CreateSession"
(session,) = wait("GNOME", lambda: ready(*CREATE))


def send(method, signature="()", *args):
    call(REMOTE, session, f"{REMOTE}.Session", method, signature, *args)


CODES = {"esc": 1, "backspace": 14, "tab": 15, "enter": 28, "ctrl": 29, "shift": 42}
CODES |= {"alt": 56, " ": 57, "home": 102, "up": 103, "left": 105, "right": 106}
CODES |= {"end": 107, "down": 108, "delete": 111}
for first, row in (2, "1234567890-="), (16, "qwertyuiop[]"), (30, "asdfghjkl;'`"):
    CODES |= {char: first + i for i, char in enumerate(row)}
CODES |= {char: 43 + i for i, char in enumerate("\\zxcvbnm,./")}
SHIFTED = dict(zip('!@#$%^&*()_+{}:"~|<>?', "1234567890-=[];'`\\,./"))
pointer = [0, 0]


def key(*combinations):
    """Press keys of a US keyboard, such as key("ctrl+shift+n", "enter")."""
    for combination in combinations:
        codes = [CODES[name] for name in combination.split("+")]
        for code in codes:
            send("NotifyKeyboardKeycode", "(ub)", code, True)
        for code in reversed(codes):
            send("NotifyKeyboardKeycode", "(ub)", code, False)
        sleep(0.03)


def write(text):
    for char in text:
        lower = SHIFTED.get(char, char.lower())
        name = "enter" if char == "\n" else lower
        key(name if char == lower or char == "\n" else f"shift+{lower}")


def move(x, y, steps=1):
    left, top = pointer
    for step in range(1, steps + 1):
        goal = [
            round(left + (x - left) * step / steps),
            round(top + (y - top) * step / steps),
        ]
        delta = goal[0] - pointer[0], goal[1] - pointer[1]
        send("NotifyPointerMotionRelative", "(dd)", *delta)
        pointer[:] = goal
        sleep(0.03)


def button(down):
    send("NotifyPointerButton", "(ib)", 0x110, down)
    sleep(0.06)


def click(x, y):
    move(x, y)
    button(True)
    button(False)


def drag(x, y, to_x, to_y, drop=True):
    move(x, y)
    button(True)
    move(to_x, to_y, 12)
    sleep(0.3)
    if drop:
        button(False)


def shot(name):
    file = f"{SHOTS}/{name}.png"
    path, interface = "/org/gnome/Shell/Screenshot", f"{SHELL}.Screenshot"
    call(SHELL, path, interface, "Screenshot", "(bbs)", True, False, file)
    return file


def windows():
    path, interface = "/org/gnome/Shell/Introspect", f"{SHELL}.Introspect"
    (found,) = call(SHELL, path, interface, "GetWindows")
    # A new window has no title for a moment.
    return [window["title"] for window in found.values() if "title" in window]


def gladterm(*args):
    """Run a command to its end and return its output."""
    command = ["gladterm", *map(str, args)]
    return sp.run(command, check=True, stdout=sp.PIPE, text=True, timeout=60).stdout


# GNOME starts with the overview, which would take the keyboard.
PROPERTY = SHELL, "OverviewActive"
STATE = SHELL, "/org/gnome/Shell", f"{DBUS}.Properties"
wait("overview", lambda: ready(*STATE, "Get", "(ss)", *PROPERTY) == (True,))
sleep(3)  # Windows get no pointer if the overview ends while GNOME still starts.
call(*STATE, "Set", "(ssv)", *PROPERTY, GLib.Variant("b", False))
send("Start")
send("NotifyPointerMotionRelative", "(dd)", -9000, -9000)
key("shift")  # The first key only adds the keyboard to the seat.
service = sp.Popen(["gladterm", "serve"])
wait("service", Path(RUN, f"gladterm-{os.getuid()}/control").is_socket)
runpy.run_path("/run/script.py", globals())
