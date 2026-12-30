# ruff: noqa
"""Temporary: record what ConPTY writes after a new size."""

import ctypes, json, os, pathlib, subprocess, sys, tempfile, threading, time
from ctypes import wintypes

k = ctypes.WinDLL("kernel32", use_last_error=True)
C = wintypes._COORD
k.CreatePseudoConsole.argtypes = [
    C,
    wintypes.HANDLE,
    wintypes.HANDLE,
    wintypes.DWORD,
    ctypes.POINTER(ctypes.c_void_p),
]
k.ResizePseudoConsole.argtypes = [ctypes.c_void_p, C]
k.UpdateProcThreadAttribute.argtypes = [
    ctypes.c_void_p,
    wintypes.DWORD,
    ctypes.c_size_t,
    ctypes.c_void_p,
    ctypes.c_size_t,
    ctypes.c_void_p,
    ctypes.c_void_p,
]
k.InitializeProcThreadAttributeList.argtypes = [
    ctypes.c_void_p,
    wintypes.DWORD,
    wintypes.DWORD,
    ctypes.POINTER(ctypes.c_size_t),
]


class SI(ctypes.Structure):
    _fields_ = [
        ("cb", wintypes.DWORD),
        ("a", ctypes.c_void_p * 3),
        ("b", wintypes.DWORD * 7),
        ("flags", wintypes.DWORD),
        ("show", wintypes.WORD),
        ("r2", wintypes.WORD),
        ("r", ctypes.c_void_p),
        ("std", ctypes.c_void_p * 3),
        ("list", ctypes.c_void_p),
    ]


class PI(ctypes.Structure):
    _fields_ = [
        ("p", wintypes.HANDLE),
        ("t", wintypes.HANDLE),
        ("pid", wintypes.DWORD),
        ("tid", wintypes.DWORD),
    ]


def pipe():
    r, w = wintypes.HANDLE(), wintypes.HANDLE()
    assert k.CreatePipe(ctypes.byref(r), ctypes.byref(w), None, 0)
    return r, w


def case(name, count, sizes, long=False):
    folder = pathlib.Path(tempfile.mkdtemp())
    ir, iw = pipe()
    orr, ow = pipe()
    pc = ctypes.c_void_p()
    assert k.CreatePseudoConsole(C(80, 24), ir, ow, 0, ctypes.byref(pc)) == 0
    size = ctypes.c_size_t()
    k.InitializeProcThreadAttributeList(None, 1, 0, ctypes.byref(size))
    buf = ctypes.create_string_buffer(size.value)
    assert k.InitializeProcThreadAttributeList(buf, 1, 0, ctypes.byref(size))
    assert k.UpdateProcThreadAttribute(
        buf, 0, 0x20016, pc, ctypes.sizeof(pc), None, None
    )
    si = SI()
    si.cb = ctypes.sizeof(SI)
    si.flags = 0x100
    si.list = ctypes.cast(buf, ctypes.c_void_p).value
    pi = PI()
    here = pathlib.Path(__file__).with_name("screen_program.py")
    line = ctypes.create_unicode_buffer(
        subprocess.list2cmdline([sys.executable, "-X", "utf8", str(here), str(folder)])
    )
    if not k.CreateProcessW(
        None,
        line,
        None,
        None,
        False,
        0x80000,
        None,
        None,
        ctypes.byref(si),
        ctypes.byref(pi),
    ):
        raise ctypes.WinError(ctypes.get_last_error())
    data = bytearray()

    def read():
        b = ctypes.create_string_buffer(65536)
        n = wintypes.DWORD()
        while k.ReadFile(orr, b, 65536, ctypes.byref(n), None) and n.value:
            data.extend(b.raw[: n.value])

    threading.Thread(target=read, daemon=True).start()
    # New consoles ask for the device attributes first.
    n = wintypes.DWORD()
    answer = b"\x1b[?61;4;6;7;14;21;22;23;24;28;32;42c"
    k.WriteFile(iw, answer, len(answer), ctypes.byref(n), None)
    step = 0

    def order(text):
        nonlocal step
        p = folder / "next"
        p.write_text(json.dumps(text), "utf-8")
        p.replace(folder / f"order-{step}")
        a = folder / f"answer-{step}"
        for _ in range(500):
            if a.exists():
                break
            time.sleep(0.02)
        step += 1
        time.sleep(0.4)
        return json.loads(a.read_text("utf-8"))

    def show(what, state):
        print(f"  {what}: {bytes(data)!r}")
        data.clear()
        rows = state["rows"]
        while rows and not rows[-1]:
            rows.pop()
        print(f"    screen cols={state['cols']} cursor={state['cursor']} rows={rows}")

    print(f"== {name}")
    rows = [
        f"row {i}" + (" " + "x" * 95 if long and i % 5 == 0 else "")
        for i in range(1, count + 1)
    ]
    show("start", order("\n".join(rows) + "\n$ "))
    for cols, height in sizes:
        k.ResizePseudoConsole(pc, C(cols, height))
        time.sleep(0.6)
        show(f"resize {cols}x{height}", order(""))
        show("text", order("next\n$ "))
    k.TerminateProcess(pi.p, 0)
    sys.stdout.flush()


print(sys.getwindowsversion(), flush=True)
case("taller", 60, [(80, 34)])
case("taller, few rows", 5, [(80, 34)])
case("shorter", 60, [(80, 14)])
case("shorter, few rows", 5, [(80, 14)])
case("shorter, some rows", 18, [(80, 14)])
case("shorter then taller", 60, [(80, 14), (80, 24)])
case("wider", 60, [(120, 24)], True)
case("narrower", 60, [(60, 24)], True)
case("both", 60, [(120, 34), (60, 20)], True)
os._exit(0)
