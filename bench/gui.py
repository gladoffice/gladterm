#!/usr/bin/python3
"""Measure the unmodified GUI on its own Xvfb screen, including visible pixels."""

import itertools
import json
import os
import subprocess
import sys
import tempfile
import termios
from contextlib import closing, contextmanager
from pathlib import Path
from time import monotonic as now
from time import sleep

from daemon import Client, memory, report, wait_until

HERE = Path(__file__).resolve()
ROOT = HERE.parents[1]
DURATION = 4
BITS = 9


def picture(n, value, variant="rich"):
    body = "\x1b[2;1Hhttps://example.org  任务    https://example.net"
    if variant == "text":
        body = body.replace("https:", "Https:")
    elif variant == "churn":
        body = body.replace("example.org", f"{value:03d}.example")
    for r in range(3, 13):
        color = r % 6 + 31
        body += (
            f"\x1b[{r};1H\x1b[{color}m任务 {r:02d} {value:03d} "
            + "=" * (value % 57)
            + "." * (56 - value % 57)
        )
    # Write the visible serial last. No cursor blink or input echo in the image.
    marker = " ".join(f"{n:0{BITS}b}")
    return f"\x1b[?2026h{body}\x1b[0m\x1b[H>>> Frame {marker}\x1b[?2026l".encode()


@contextmanager
def paint_control(home):
    """Direct the producer without competing with the GUI for PTY input."""
    path = home / "paint-input"
    os.mkfifo(path, 0o600)
    try:
        # Linux O_RDWR opens immediately, even before the producer starts.
        with os.fdopen(os.open(path, os.O_RDWR), "wb", buffering=0) as pipe:

            def send(command):
                if isinstance(command, str):
                    command = (command + "\n").encode()
                pipe.write(command)

            yield send
    finally:
        path.unlink()


def painter(commands):
    modes = termios.tcgetattr(0)
    modes[3] &= ~termios.ECHO
    termios.tcsetattr(0, termios.TCSANOW, modes)
    os.write(1, b"\x1b[?25l" + picture(0, 0))
    for line in commands:
        if line.startswith("set "):
            os.write(1, picture(int(line.split()[1]), 0))
            continue
        rate, start, variant = line.split()
        rate = int(rate)
        stamps = []
        for i in range(rate * DURATION):
            frame = picture(i + 1, i + 1, variant)
            wait_until(float(start) + i / rate)
            stamps.append(now())
            os.write(1, frame)
        Path("stamps").write_text(json.dumps(stamps))


def calibrate(send):
    import gi
    import numpy as np

    gi.require_version("Gdk", "3.0")
    from gi.repository import Gdk

    root = Gdk.get_default_root_window()

    def grab(x=0, y=0, width=1200, height=420):
        image = Gdk.pixbuf_get_from_window(root, x, y, width, height)
        rgb = np.frombuffer(image.get_pixels(), np.uint8)
        return rgb.reshape(height, -1)[:, : width * 3].reshape(height, width, 3)[
            :, :, 1
        ]

    # Locate one high-contrast pixel in each bit by showing single-bit masks.
    baseline = grab().astype(int)
    points = []
    for bit in range(BITS):
        send(f"set {1 << bit}")
        sleep(0.2)
        image = grab()
        delta = abs(baseline - image)
        y, x = np.unravel_index(delta.argmax(), delta.shape)
        if delta[y, x] < 60:
            raise RuntimeError("frame marker invisible")
        points.append((int(x), int(y), baseline[y, x], int(image[y, x])))
    xs, ys, zero, one = np.array(points).T
    left, top = int(min(xs)), int(min(ys))

    def serial():
        pixels = grab(left, top, int(max(xs)) - left + 1, int(max(ys)) - top + 1)
        values = pixels[ys - top, xs - left]
        return int(
            np.packbits(abs(values - zero) > abs(values - one), bitorder="little").view(
                "<u2"
            )[0]
        )

    for mask in (511, 85, 0):
        send(f"set {mask}")
        sleep(0.2)
        if serial() != mask:
            raise RuntimeError(f"pixel calibration failed {points}")
    return serial


def cpu(pid):
    fields = Path(f"/proc/{pid}/stat").read_text().split(") ")[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def measure(name, rate, processes, send, serial, directory):
    if rate:
        send("set 0")
        sleep(0.2)
    start = now() + 0.2
    if rate:
        send(f"{rate} {start} {name}")
    wait_until(start)
    before = {k: cpu(p) for k, p in processes.items()}
    metrics = {}
    if rate:
        seen = {}
        last = 0
        samples = []
        values = []
        while now() < start + DURATION:
            value = serial()
            samples.append(now())
            values.append(value)
            if value != last:
                if value < last:
                    raise RuntimeError(f"non-monotonic display {last} → {value}")
                seen[value] = samples[-1]
                last = value
            sleep(0.003)
        stampfile = directory / "stamps"
        stamps = json.loads(stampfile.read_text())
        stampfile.unlink()
        latency = sorted((t - stamps[i - 1]) * 1000 for i, t in seen.items())
        ages = sorted((t - stamps[i - 1]) * 1000 for i, t in zip(values, samples) if i)
        metrics = {
            "visible": len(seen),
            "held_p95_ms": round(ages[int(0.95 * (len(ages) - 1))], 2),
            "produced": len(stamps),
            "age_ms": [
                round(latency[int((len(latency) - 1) * p)], 2) for p in (0.5, 0.95)
            ],
            "sample_gap_max_ms": round(
                max(b - a for a, b in itertools.pairwise(samples)) * 1000, 2
            ),
        }
    else:
        wait_until(start + DURATION)
    cpu_pct = {
        k: round((cpu(p) - before[k]) * 100 / DURATION, 2) for k, p in processes.items()
    }
    if rate:
        sleep(0.3)
        if serial() != rate * DURATION:
            raise RuntimeError("last frame missing")
    report(
        name,
        hz=rate,
        cpu_pct=cpu_pct,
        pss_kib={k: memory(p)["Pss"] for k, p in processes.items()},
        **metrics,
    )


@contextmanager
def process(*argv, **kwargs):
    with subprocess.Popen(argv, **kwargs) as child:
        try:
            yield child.pid
        finally:
            child.terminate()


def exercise(mode, directory, daemon, client, send):
    info = client.call(
        op="spawn", cols=100, rows=40, argv=[sys.executable, str(HERE), "--paint"]
    )
    sid = info["id"]
    client.see(sid, ">>> Frame")
    extra = ["--plugin", "plugins/lens.py", "--rich"] if mode != "grid" else []
    with process(
        sys.executable, "-m", "ui.app", directory / "sock", str(sid), *extra, cwd=ROOT
    ) as gui:
        sleep(2)
        processes = {"gladtermd": daemon, "cli": info["pid"], "gui": gui}
        if extra:
            children = Path(f"/proc/{gui}/task/{gui}/children").read_text().split()
            (processes["worker"],) = [
                int(p)
                for p in children
                if b"worker.py" in Path(f"/proc/{p}/cmdline").read_bytes()
            ]

        serial = calibrate(send)
        if mode == "controls":
            for variant in ("rich", "churn", "text", "text", "churn", "rich"):
                measure(variant, 120, processes, send, serial, directory)
        else:
            for rate in (0, 20, 120):
                measure(mode, rate, processes, send, serial, directory)
    client.call(op="close", id=sid)


def run(directory):
    report("env", load=os.getloadavg(), std_frame_bytes=len(picture(1, 1)))
    for mode in ["controls"] if "--controls" in sys.argv else ["grid", "rich"]:
        sock = directory / "sock"
        with process(ROOT / "target/release/gladtermd", sock, cwd=directory) as daemon:
            deadline = now() + 4
            while not sock.exists():
                if now() > deadline:
                    raise TimeoutError("gladtermd startup")
                sleep(0.02)
            with closing(Client(sock)) as client, paint_control(directory) as send:
                exercise(mode, directory, daemon, client, send)


if __name__ == "__main__":
    if "--paint" in sys.argv:
        with (Path.home() / "paint-input").open() as commands:
            painter(commands)
    elif "--inside" in sys.argv:
        run(Path.home())
    else:
        with tempfile.TemporaryDirectory() as home:
            subprocess.run(
                [
                    "xvfb-run",
                    "-a",
                    "-s",
                    "-screen 0 1600x1100x24",
                    sys.executable,
                    str(HERE),
                    "--inside",
                    *sys.argv[1:],
                ],
                check=True,
                env={
                    "HOME": home,
                    "LANG": "C.UTF-8",
                    "PATH": os.environ["PATH"],
                    "GDK_BACKEND": "x11",
                },
            )
