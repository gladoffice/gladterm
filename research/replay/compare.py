"""Compare daemon frames with recordings and reduced, bidirectional PTY probes."""

import argparse
import collections
import contextlib
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from ui.wire import Connection

ROOT = Path(__file__).resolve().parents[2]
WRITER = [sys.executable, "-S", str(Path(__file__).with_name("writer.py").resolve())]
PROBES = {
    # All start at 8x4 except mode 3, which starts at 105x4.
    "align": b"\x1b[2;3H\x1b#8",
    "col_ignored": b"AB\x1b[?3hZ",
    "col_132": b"AB\x1b[?40h\x1b[?3hZ",
    "col_80": b"AB\x1b[?40h\x1b[?3lZ",
    "el0": b"12345678\x1b[0Kb",
    "el1": b"12345678\x1b[1Kb",
    "el2": b"12345678\x1b[2Kb",
    "wide_tail": "AB橋DE\x1b[4G\x1b[0KX".encode(),
    "wide_head": "AB橋DE\x1b[3G\x1b[1KX".encode(),
    "graphics": b"\x1b(0x_x",
    "save_alt": b"\x1b(0\x1b[2;8H \x1b[?1049h\x1b7\x1b[?1049l\x1b(B\x1b[H\x1b[?1049h\x1b8xxx",
    "save_alt_short": b"\x1b(0\x1b[2;3H\x1b[?1049h\x1b7\x1b[?1049l\x1b(B\x1b[H\x1b[?1049h\x1b8x",
    "protected": b'A\x1b[1"qB\x1b[2"qC\x1b[?2J',
    "extra_arg": b"abcdef\x1b[4;D\x1b[2;X",
    "single_arg": b"abcdef\x1b[4D\x1b[2X",
}


def corpus_dir():
    metadata = subprocess.check_output(
        [
            "cargo",
            "metadata",
            "--offline",
            "--locked",
            "--format-version=1",
            "--filter-platform=x86_64-unknown-linux-gnu",
        ],
        cwd=ROOT,
    )
    package = next(
        p for p in json.loads(metadata)["packages"] if p["name"] == "alacritty_terminal"
    )
    return Path(package["manifest_path"]).parent / "tests" / "ref"


def recordings():
    for path in sorted(corpus_dir().glob("*/alacritty.recording")):
        size = json.loads(path.with_name("size.json").read_text())
        yield path.parent.name, size["columns"], size["screen_lines"], path.read_bytes()


@contextlib.contextmanager
def daemon(engine, folder):
    path = folder / engine
    with subprocess.Popen(
        [ROOT / "target/release/gladtermd", "--engine", engine, path],
        cwd=folder,
        # Never run the user's startup script or program in the test sessions.
        env={**os.environ, "HOME": str(folder), "GLADTERM_NO_STARTUP": "1"},
    ) as proc:
        try:
            for _ in range(300):
                if path.exists() or proc.poll() is not None:
                    break
                time.sleep(0.01)
            with contextlib.closing(Connection(str(path))) as client:
                yield client
        finally:
            proc.terminate()


def run(client, folder, data, cols, rows, mode="record", *, scroll=False):
    (folder / "input").write_bytes(data)
    sid = client.call(
        "spawn",
        argv=[*WRITER, mode, "columns" if cols == 105 else "plain"],
        cols=cols,
        rows=rows,
    )["id"]
    try:
        deadline = time.monotonic() + 10
        seq = 0
        while time.monotonic() < deadline:
            frame = client.call("poll", id=sid, after=seq, wait=1000)
            seq = frame["seq"]
            if frame.get("exit") is not None:
                if frame["exit"] != "exit status: 0":
                    raise RuntimeError(frame["exit"], text(frame))
                if scroll and frame["history"]:
                    client.call("scroll", id=sid, delta=frame["history"])
                    return client.call("poll", id=sid, after=seq, wait=0)
                return frame
        raise TimeoutError("PTY writer did not exit")
    finally:
        client.call("close", id=sid)


def text(frame):
    return ["".join(run[1] for run in line).rstrip() for line in frame["lines"]]


def corpus_test(a, g, folder):
    counts = collections.Counter()
    total = length = 0
    for name, cols, rows, data in recordings():
        total += 1
        length += len(data)
        left, right = (run(c, folder, data, cols, rows) for c in (a, g))
        for frame in (left, right):
            frame["modes"].sort()
        differences = [
            key
            for key in ("cols", "rows", "cursor", "modes", "history", "wraps")
            if left[key] != right[key]
        ]
        lines = [
            (i, x, y) for i, (x, y) in enumerate(zip(text(left), text(right))) if x != y
        ]
        if left["lines"] != right["lines"]:
            differences.append("runs")
        if lines:
            differences.append("text")
        if lines or "cursor" in differences:
            counts["text_or_cursor"] += 1
        counts.update(differences)
        if differences:
            print(name, ",".join(differences), left["cursor"], right["cursor"])
            for key in ("cols", "history", "modes", "wraps"):
                if key in differences:
                    print(f"  {key} {left[key]} / {right[key]}")
        if lines:
            print(f"  {len(lines)} changed rows; first {lines[0]!r}")
        if name in ("saved_cursor", "saved_cursor_alt"):
            # Keep DECSC, DECRC and both screen swaps. Change only the
            # literal underscore(s) in the shell's prompt and command echo.
            data = data.replace(b"_", b"-")
            pair = [run(c, folder, data, cols, rows) for c in (a, g)]
            print("  no underscore, text equal", text(pair[0]) == text(pair[1]))
        if name in ("vttest_insert", "vttest_cursor_movement_1"):
            pair = [run(c, folder, data, 80, rows) for c in (a, g)]
            print("  at 80 columns, text equal", text(pair[0]) == text(pair[1]))
    if total != 45:
        raise RuntimeError(f"Expected 45 Alacritty recordings, got {total}")
    print(f"{total} recordings, {length} bytes. Differences {dict(counts)}")


def clear_history(a, g, folder):
    marked = b"\x1b]133;A\x07$\x1b]133;B\x07 "
    for name, prompt in [
        ("unmarked", b"$ "),
        ("prompt", marked),
        ("command", marked + b"\x1b]133;C\x07"),
    ]:
        data = b"output\r\n" + prompt + b"\x1b[H\x1b[2J"
        for label, client in [("A", a), ("G", g)]:
            top = run(client, folder, data, 8, 4, scroll=True)
            print(label, name, top["history"], text(top))


def xterm_probe(cols, data, rows=4, *, allow_resize=False):
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work)
        (folder / "input").write_bytes(data)
        subprocess.run(
            [
                "xterm",
                "-ut",
                "-geometry",
                f"{cols}x{rows}",
                "-xrm",
                "*printerCommand: cat > page",
                "-xrm",
                "*printAttributes: 0",
                *(["-xrm", "*allowWindowOps: true"] if allow_resize else []),
                "-e",
                *WRITER,
                "xterm",
                "columns" if cols > 8 else "plain",
            ],
            cwd=folder,
            env={**os.environ, "HOME": work},
            timeout=8,
            check=True,
        )
        return (folder / "reply").read_text().strip(), (
            folder / "page"
        ).read_text().splitlines()


def probes(label, client=None, folder=None):
    for name, data in PROBES.items():
        cols = 105 if name.startswith("col_") else 8
        if client is None:
            reply, lines = xterm_probe(cols, data)
            print(label, name, reply, "-", lines)
        else:
            frame = run(client, folder, data, cols, 4, "probe")
            reply = (folder / "reply").read_text().strip()
            print(label, name, reply, frame["cols"], text(frame))
            if name.startswith("wide_"):
                print("  first row", frame["lines"][0])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--xterm", action="store_true", help="run only the xterm control"
    )
    parser.add_argument(
        "--path", action="store_true", help="print path for the Rust replay test"
    )
    args = parser.parse_args()
    if args.path:
        print(corpus_dir())
        return
    if args.xterm:
        probes("xterm")
        # Only apply the permissive setting to our fixed, isolated mode-3 probe.
        print(
            "xterm allowWindowOps",
            xterm_probe(105, PROBES["col_132"], allow_resize=True),
        )
        for name, cols, rows, data in recordings():
            if name in (
                "saved_cursor",
                "saved_cursor_alt",
                "vttest_insert",
                "vttest_cursor_movement_1",
            ):
                reply, lines = xterm_probe(cols, data, rows)
                print(name, reply, [(i, s) for i, s in enumerate(lines) if s][:8])
        return
    with tempfile.TemporaryDirectory() as work:
        folder = Path(work)
        with daemon("alacritty", folder) as a, daemon("libghostty", folder) as g:
            corpus_test(a, g, folder)
            probes("A", a, folder)
            probes("G", g, folder)
            clear_history(a, g, folder)


if __name__ == "__main__":
    main()
