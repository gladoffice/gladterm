"""A program that prints what a test asks for and tells what its console shows.

The console host of Windows has a screen of its own. A terminal is right if it
shows the same rows. The argument is a folder for the orders and answers.
"""

import ctypes
import json
import sys
import time
from ctypes import wintypes
from pathlib import Path


class Info(ctypes.Structure):
    _fields_ = [
        ("size", wintypes._COORD),
        ("cursor", wintypes._COORD),
        ("attributes", wintypes.WORD),
        ("window", wintypes.SMALL_RECT),
        ("largest", wintypes._COORD),
    ]


kernel = ctypes.WinDLL("kernel32", use_last_error=True)
kernel.GetStdHandle.restype = wintypes.HANDLE
kernel.GetConsoleScreenBufferInfo.argtypes = [wintypes.HANDLE, ctypes.POINTER(Info)]
kernel.ReadConsoleOutputCharacterW.argtypes = [
    wintypes.HANDLE,
    wintypes.LPWSTR,
    wintypes.DWORD,
    wintypes._COORD,
    ctypes.POINTER(wintypes.DWORD),
]


def screen():
    handle = kernel.GetStdHandle(-11)
    info = Info()
    if not kernel.GetConsoleScreenBufferInfo(handle, ctypes.byref(info)):
        raise ctypes.WinError(ctypes.get_last_error())
    rows = []
    for y in range(info.window.Top, info.window.Bottom + 1):
        text = ctypes.create_unicode_buffer(info.size.X + 1)
        count = wintypes.DWORD()
        start = wintypes._COORD(0, y)
        kernel.ReadConsoleOutputCharacterW(
            handle, text, info.size.X, start, ctypes.byref(count)
        )
        rows.append(text.value.rstrip())
    cursor = [info.cursor.X, info.cursor.Y - info.window.Top]
    return {"cols": info.size.X, "rows": rows, "cursor": cursor}


def patient(action, *args):
    """Windows can hold a new file for a moment, for example to scan it."""
    for _ in range(100):
        try:
            return action(*args)
        except PermissionError:
            time.sleep(0.02)
    return action(*args)


def main():
    folder = Path(sys.argv[1])
    # Processed output, wraps at the end of the row, understands sequences.
    kernel.SetConsoleMode(wintypes.HANDLE(kernel.GetStdHandle(-11)), 7)
    for step in range(1000):
        order = folder / f"order-{step}"
        while not order.exists():
            time.sleep(0.02)
        sys.stdout.write(json.loads(patient(order.read_text, "utf-8")))
        sys.stdout.flush()
        part = folder / "part"
        patient(part.write_text, json.dumps(screen()), "utf-8")
        patient(part.replace, folder / f"answer-{step}")


if __name__ == "__main__":
    main()
