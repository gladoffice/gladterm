"""Check the real cursor and X11 resize request at each window corner."""

import ctypes as c
import os
import subprocess as sp
from time import sleep

from crash import serve, shell, window
from flow import terminal_active, wait, x


class Cursor(c.Structure):
    _fields_ = [
        ("x", c.c_short),
        ("y", c.c_short),
        ("width", c.c_ushort),
        ("height", c.c_ushort),
        ("hot_x", c.c_ushort),
        ("hot_y", c.c_ushort),
        ("serial", c.c_ulong),
        ("pixels", c.POINTER(c.c_ulong)),
    ]


x11 = c.CDLL("libX11.so.6")
fixes = c.CDLL("libXfixes.so.3")
x11.XOpenDisplay.restype = c.c_void_p
fixes.XFixesGetCursorImage.restype = c.POINTER(Cursor)


def open_display():
    return c.c_void_p(x11.XOpenDisplay(None))


def cursor(display):
    """The pixels of the cursor on screen."""
    image = fixes.XFixesGetCursorImage(display)
    info = image.contents
    pixels = info.pixels[: info.width * info.height]
    x11.XFree(image)
    return pixels


def exercise():
    display = open_display()
    root = x11.XDefaultRootWindow(display)

    def atom(name):
        return x11.XInternAtom(display, name, 0)

    # Advertise support for client-side decorations in the private X server.
    owner = wait(
        "compositor", lambda: x11.XGetSelectionOwner(display, atom(b"_NET_WM_CM_S0"))
    )
    x11.XChangeProperty(
        display,
        root,
        atom(b"_NET_WM_CM_OWNER"),
        33,
        32,
        0,
        c.byref(c.c_ulong(owner)),
        1,
    )
    extents = c.c_ulong(atom(b"_GTK_FRAME_EXTENTS"))
    x11.XChangeProperty(
        display, root, atom(b"_NET_SUPPORTED"), 4, 32, 0, c.byref(extents), 1
    )
    x11.XSelectInput(display, root, 1 << 19)  # SubstructureNotifyMask
    request = atom(b"_NET_WM_MOVERESIZE")
    x11.XSync(display, 0)

    def direction():
        event = (c.c_long * 24)()
        while x11.XCheckTypedEvent(display, 33, event):  # ClientMessage
            if event[5] == request:
                return event[9]
        return None

    with window(1):
        wait("terminal painted", terminal_active)
        arrows = []
        for edge, (left, top) in enumerate([(5, 5), (935, 5), (935, 861), (5, 861)]):
            x("mousemove", 460, 420)
            sleep(0.1)
            center = cursor(display)
            x("mousemove", left, top)
            wait(
                "diagonal resize cursor",
                lambda previous=center: cursor(display) != previous,
            )
            arrows.append(cursor(display))
            x("click", 1)
            wait(
                f"corner resize direction {edge * 2}",
                lambda expected=edge * 2: direction() == expected,
            )
        assert arrows[0] != arrows[1]
        assert arrows[0] == arrows[2], "bottom right should match top left"
        assert arrows[1] == arrows[3], "bottom left should match top right"
    x11.XCloseDisplay(display)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with sp.Popen(["xcompmgr", "-n"]) as compositor, serve() as (_, api):
        try:
            shell(api)
            exercise()
        finally:
            compositor.terminate()
    print("All four resize cursors and resize directions passed.")
