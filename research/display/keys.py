#!/usr/bin/python3
"""Wayland virtual key-down to the first composited GPUI echo in a private Sway."""

import argparse
import os
import random
import re
import subprocess as sp
import sys
from contextlib import ExitStack, closing
from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic_ns, sleep, time_ns

import numpy as np
from run import (
    GLADTERM,
    ROOT,
    Client,
    client_env,
    display,
    drm,
    gpu,
    process,
    report,
    until,
)


def quantiles(seconds):
    return (
        np.quantile(seconds * 1000, [0.5, 0.95, 0.99, 1], method="inverted_cdf")
        .round(2)
        .tolist()
    )


def clock_sample():
    # libwayland logs the low 32 bits of realtime microseconds in ms.
    # Bound the error of matching this sample to CLOCK_MONOTONIC.
    before = monotonic_ns()
    wall = time_ns()
    after = monotonic_ns()
    if after - before > 500_000:
        raise RuntimeError("Preempted during clock calibration")
    return wall // 1000, (before + after) / 2e9


def measure(screen, env, home, client, sid, args, mode):
    def frame():
        stamp, pixels = screen.grab(17, 61, 190, 26)
        return stamp, pixels.tobytes()

    def press(key):
        sp.run(
            ["wtype", "-s", "150", "-k", key, "-s", "200"],
            env=env,
            check=True,
            timeout=5,
        )

    sleep(0.5)
    blank = frame()[1]
    press("x")
    client.see(sid, "$ x")
    typed = frame()[1]
    press("BackSpace")
    initial, erased = frame()
    if blank == typed or erased != blank:
        raise RuntimeError("Expected distinct and repeatable shell images")

    # A single wtype process avoids counting startup and keymap changes per key.
    rng = random.Random(47)
    keys = ["wtype", "-s", "350"]
    for symbol in ["x", "BackSpace"] * args.pairs:
        keys += ["-k", symbol, "-s", str(rng.randrange(210, 271))]
    trace = home / "wtype.log"
    seen = []
    preceding = []
    stamps = [initial]
    core = min(os.sched_getaffinity(0))
    freq = Path(f"/sys/devices/system/cpu/cpu{core}/cpufreq/scaling_cur_freq")
    mhz = []
    epoch, start = clock_sample()
    with (
        trace.open("wb") as stream,
        sp.Popen(
            keys, env=env | {"WAYLAND_DEBUG": "client"}, stderr=stream
        ) as keyboard,
    ):
        while keyboard.poll() is None:
            stamp, picture = frame()
            stamps.append(stamp)
            if stamp >= start + len(mhz) * 0.25:
                mhz.append(int(freq.read_text()) // 1000)
            if picture == (typed if len(seen) % 2 == 0 else blank):
                preceding.append(stamps[-2])
                seen.append(stamp)
            elif picture not in (typed, blank):
                raise RuntimeError("Unexpected image in the prompt region")
        if keyboard.returncode:
            raise RuntimeError(trace.read_text()[-500:])
    epoch_end, end = clock_sample()
    error = abs((epoch_end - epoch) / 1e6 - (end - start))
    if error > 0.001:
        raise RuntimeError(f"Clock offset drifted by {error:.6f}s")
    times = re.findall(
        rb"^\[\s*([\d.]+)\].*zwp_virtual_keyboard_v1[#@]\d+\.key\(\d+, \d+, 1\)",
        trace.read_bytes(),
        re.MULTILINE,
    )
    if len(seen) != len(times) or len(times) != 2 * args.pairs:
        raise RuntimeError(f"{len(seen)} visual changes for {len(times)} key-downs")
    elapsed = np.array([(round(float(t) * 1000) - epoch) % 2**32 for t in times])
    sent = start + elapsed / 1e6
    if np.any(np.diff(sent) <= 0) or sent[-1] > end:
        raise RuntimeError("Unexpected Wayland clock or wrap")
    shown = np.array(seen)
    if np.any(shown < sent):
        raise RuntimeError(
            f"Image before key-down: {np.round(1000 * (shown - sent), 2)}"
        )

    details = {}
    if mode != "bash":
        rows = (home / "keystrokes").read_text().splitlines()[2:]
        echoed, frames, codes = zip(*(r.split() for r in rows), strict=True)
        received = np.array(echoed, dtype=float)
        if (
            codes != ("78", "7f") * args.pairs
            or np.any(received < sent)
            or np.any(received > shown)
        ):
            raise RuntimeError("Unexpected PTY byte order or timestamp")
        details = {
            "to_pty_ms": quantiles(received - sent),
            "from_pty_ms": quantiles(shown - received),
            "redraw_hz": round(
                (int(frames[-1]) - int(frames[0])) / (received[-1] - received[0]), 2
            ),
        }
    report(
        mode,
        events=len(times),
        output_hz=args.refresh,
        visible_ms=quantiles(shown - sent),
        last_unchanged_ms=quantiles(np.maximum(0, np.array(preceding) - sent)),
        sampling_gap_ms=quantiles(np.diff(stamps)),
        over_50ms=int(np.count_nonzero(shown - sent > 0.05)),
        overlap=int(np.count_nonzero(shown[:-1] >= sent[1:])),
        clock_drift_us=round(error * 1e6),
        core=core,
        mhz=[min(mhz), int(np.median(mhz)), max(mhz)],
        load=os.getloadavg()[0],
        **details,
    )


def exercise(home, screen, env, args, mode):
    env.update(GLADTERM_NATIVE_TEST="1", PS1="$ ", SHELL="/bin/bash")
    path = home / "socket"
    log = home / "gui"
    with ExitStack() as stack:
        stack.enter_context(process("wtype", "-k", "Shift_L", "-s", "180000", env=env))
        until(
            lambda: (
                b"wlr_virtual_keyboard_v1"
                in sp.check_output(
                    ["swaymsg", "-t", "get_seats", "-r"], env=env, timeout=4
                )
            )
        )
        stack.enter_context(process(args.daemon, path, env=env, cwd=home))
        until(path.is_socket)
        client = stack.enter_context(closing(Client(path)))
        argv = (
            ["bash", "--noprofile", "--norc", "-i"]
            if mode == "bash"
            else [
                sys.executable,
                str(ROOT / "bench/keystroke.py"),
                "--trace",
                "120" if mode == "flood" else "0",
            ]
        )
        sid = client.call(op="spawn", cols=100, rows=40, argv=argv)["id"]
        client.see(sid, "$")
        with log.open("wb") as stream:
            gui = stack.enter_context(
                process(
                    args.ui,
                    path,
                    str(sid),
                    cwd=home,
                    env=client_env(env, args),
                    stdout=stream,
                    stderr=stream,
                )
            )
        gpu(log, args)
        until(lambda: drm(gui)[0] > 0)
        measure(screen, env, home, client, sid, args, mode)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--bin-dir", type=Path, help="directory with gladtermd and gladterm-ui"
    )
    parser.add_argument("--render", default="/dev/dri/by-path/pci-0000:00:02.0-render")
    parser.add_argument("--refresh", type=int, default=60, choices=[60, 120])
    parser.add_argument("--pairs", type=int, default=50)
    parser.add_argument(
        "--mode",
        nargs="+",
        choices=["bash", "echo", "flood"],
        default=["bash", "echo", "flood"],
    )
    parser.set_defaults(
        platform="wayland", renderer="intel", focus=False, probe=False, labwc=None
    )
    args = parser.parse_args()
    args.render = str(Path(args.render).resolve(strict=True))
    args.daemon = ROOT / "target/release/gladtermd"
    args.ui = GLADTERM
    if args.bin_dir:
        args.daemon = args.bin_dir.resolve() / "gladtermd"
        args.ui = args.bin_dir.resolve() / "gladterm-ui"
    binaries = [(p, p.stat().st_ino) for p in (args.daemon, args.ui)]
    for mode in args.mode:
        with TemporaryDirectory(prefix="gladterm-keys-") as tmp:
            home = Path(tmp)
            with display(home, args) as (screen, env, _):
                exercise(home, screen, env, args, mode)
            if any(path.stat().st_ino != inode for path, inode in binaries):
                raise RuntimeError(
                    "Build changed mid-measurement. Run with stable binaries."
                )
