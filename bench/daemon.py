#!/usr/bin/python3
"""Measure a private gladtermd and its foreground/hidden PTYs on Linux. See daemon.md."""

import argparse
import contextlib
import json
import math
import os
import shlex
import socket
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from time import clock_gettime, sleep
from time import monotonic as now

HERE = Path(__file__).resolve()
HZ = 30
DURATION = 4
FRAMES = HZ * DURATION
PROBES = 50 * DURATION


def picture(n):
    rows = "".join(
        f"\x1b[{r};1H\x1b[3{(r + n) % 7 + 1}m任务 {r:02d} {n:03d} "
        + "=" * (n % 77)
        + "." * (76 - n % 77)
        for r in range(1, 40)
    )
    return f"{rows}\x1b[0m\x1b[40;1Hframe/{n:03d}\x1b[K".encode()


def wait_until(deadline):
    remaining = deadline - now()
    if remaining > 0:
        sleep(remaining)


def painter():
    # Build identical workloads in advance. The parent accounts for this RSS.
    frames = list(map(picture, range(1, FRAMES + 1)))
    print("painter-ready", flush=True)
    for request in sys.stdin:
        if request.startswith("static "):
            mode = request.split()[1]
            row = {"ascii": "A" * 96, "wide": "中" * 48, "styles": "\x1b[31mA\x1b[32mA" * 48}[mode]
            print("\x1b[2J\x1b[H" + (row + "\n") * 39 + f"\x1b[0mready/{mode}", end="", flush=True)
            continue
        mode, stamp = request.split()
        start = float(stamp)
        print(f"\x1b[2J\x1b[Hwaiting/{mode}", flush=True)
        wait_until(start)
        sent = 0
        if mode == "saturated":
            while now() < start + DURATION:
                sys.stdout.buffer.write(frames[sent % FRAMES])
                sent += 1
        else:
            for i, frame in enumerate(frames):
                wait_until(start + i / HZ)
                sys.stdout.buffer.write(frame)
                sys.stdout.buffer.flush()
                sent += 1
        print(f"\x1b[40;1H{sent}/{mode}/done\x1b[K", end="", flush=True)


def stop(child):
    """End a child process, also one that does not react."""
    child.terminate()
    try:
        child.wait(timeout=10)
    except subprocess.TimeoutExpired:
        child.kill()
        child.wait()


def report(phase, **data):
    print(json.dumps({"phase": phase, **data}), flush=True)


def packet(**req):
    return json.dumps(req).encode() + b"\n"


class Client:
    def __init__(self, path):
        # The socket file appears a moment before it takes connections.
        for wait in (0.05, 0.2, 1, None):
            self.socket = socket.socket(socket.AF_UNIX)
            self.socket.settimeout(4)
            try:
                self.socket.connect(str(path))
                break
            except ConnectionRefusedError:
                self.socket.close()
                if wait is None:
                    raise
                sleep(wait)
        self.reader = self.socket.makefile("rb")
        self.rx = 0

    def close(self):
        self.reader.close()
        self.socket.close()

    def call(self, **req):
        self.socket.sendall(packet(**req))
        line = self.reader.readline()
        self.rx += len(line)
        result = json.loads(line)
        if "error" in result:
            raise RuntimeError(result["error"])
        return result

    def send(self, sid, text):
        self.call(op="input", id=sid, data=list((text + "\r").encode()))

    def poll(self, sid, after=0, wait=0):
        return self.call(op="poll", id=sid, after=after, wait=wait)

    def engine(self, sid):
        """A build without Ghostty quietly uses Alacritty in its place."""
        self.call(op="command", command="terminal get", target={"session": sid})
        return json.loads(self.reader.readline())["ok"]["engine"]

    def see(self, sid, marker, after=0):
        deadline = now() + 5
        while now() < deadline:
            frame = self.poll(sid, after, 250)
            after = frame["seq"]
            for row in frame.get("lines", ()):
                if marker in "".join(run[1] for run in row):
                    return frame
        raise TimeoutError(f"Session {sid} has not displayed {marker!r}: {frame}")


def cpu_ms(pid):
    # The CPU clock of a process on Linux. It includes threads that have ended.
    return clock_gettime((~pid << 3) | 2) * 1000


def memory(pid):
    lines = Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines()
    return {
        row.split(":")[0]: int(row.split()[1])
        for row in lines
        if row.startswith(("Pss:", "Rss:", "SwapPss:", "Pss_Anon:", "Pss_Shmem:", "Pss_File:"))
    }


def resources(daemon, sessions):
    mem = memory(daemon)
    return {
        "daemon_pss_kib": mem["Pss"],
        "daemon_rss_kib": mem["Rss"],
        "children_pss_kib": sum(memory(p)["Pss"] for p in sessions.values()),
        "fd": len(os.listdir(f"/proc/{daemon}/fd")),
        "threads": len(os.listdir(f"/proc/{daemon}/task")),
    }


def cpu(daemon, sessions):
    return (cpu_ms(daemon), sum(map(cpu_ms, sessions.values())), cpu_ms(os.getpid()))


def delta(before, after):
    return dict(
        zip(
            ("daemon_ms", "children_ms", "driver_ms"),
            (round(y - x, 2) for x, y in zip(before, after)),
        )
    )


def spawn(c, daemon, count, idle=True):
    start = now()
    sessions = {}
    for _ in range(count):
        result = c.call(
            op="spawn", argv=["/bin/bash", "--noprofile", "--norc", "-i"], cols=100, rows=40
        )
        sessions[result["id"]] = result["pid"]
    for sid in sessions:
        c.see(sid, "bench>")
    if not idle:
        return sessions
    elapsed = now() - start
    before = cpu(daemon, sessions)
    sleep(3)
    report(
        f"idle-{count}",
        spawn_ms=round(elapsed * 1000),
        **delta(before, cpu(daemon, sessions)),
        **resources(daemon, sessions),
    )
    return sessions


def reap(c, daemon, sessions):
    for sid in sessions:
        c.call(op="close", id=sid)
    deadline = now() + 4
    while any(Path(f"/proc/{pid}").exists() for pid in sessions.values()):
        if now() > deadline:
            raise TimeoutError("Some child PIDs are still present after close")
        sleep(0.02)
    if c.call(op="list")["sessions"]:
        raise AssertionError("Session records remain after close")
    report(f"closed-{len(sessions)}", **resources(daemon, {}))


def snapshot_cost(c, daemon, writer):
    for mode in ("ascii", "wide", "styles"):
        c.send(writer, f"static {mode}")
        frame = c.see(writer, f"ready/{mode}")
        if any(sum(r[5] for r in row) != 96 for row in frame["lines"][:-1]):
            raise AssertionError("Expected 96 occupied cells per line")
        before = cpu(daemon, {})
        rx = c.rx
        start = now()
        for _ in range(120):
            c.poll(writer)
        report(
            mode,
            wall_ms=round((now() - start) * 1000, 2),
            bytes_per_frame=(c.rx - rx) // 120,
            runs=sum(map(len, frame["lines"])),
            **delta(before, cpu(daemon, {})),
        )


def read_siblings(c, after):
    snapshots = 0
    for sid in after:
        frame = c.poll(sid, after[sid])
        snapshots += "lines" in frame
        after[sid] = frame["seq"]
    return snapshots


def due(i):
    return (i + 1) * HZ // 50 > i * HZ // 50


def read_thread(path, start, after):
    snapshots = 0
    with contextlib.closing(Client(path)) as c:
        for i in range(PROBES):
            if due(i):
                wait_until(start + i / 50)
                snapshots += read_siblings(c, after)
        return snapshots, c.rx


def percentiles(items):
    ordered = sorted(items)
    return [round(ordered[math.ceil(len(items) * p) - 1], 3) for p in (0.5, 0.95, 0.99, 1)]


def measure(c, daemon, sessions, name, writers=(), sample=False, pool=None):
    front = next(iter(sessions))
    seq = c.poll(front)["seq"]
    start = now() + 0.2
    for i, sid in enumerate(writers):
        delay = i / len(writers) / HZ if name == "phased" else 0
        c.send(sid, f"{name} {start + delay}")
    # Never mistake an earlier round's last frame for completion.
    after = {sid: c.see(sid, f"waiting/{name}")["seq"] for sid in writers}
    snapshots = wire_bytes = skipped = 0
    timings, scheduled, submit, display = [], [], [], []
    if pool:
        reader = pool.submit(read_thread, c.socket.getpeername(), start, after)
    wait_until(start - 0.01)
    before = cpu(daemon, sessions)
    # A separate socket and thread can fetch siblings in the contention trial.
    # Each probe must see a formatted string distinct from tty echo and prior rows.
    for i in range(PROBES):
        deadline = start + i / 50
        wait_until(deadline)
        sent = now()
        skipped += sent - deadline > 0.02
        c.send(front, f"printf '{name}-%04d\\n' {i}")
        accepted = now()
        seq = c.see(front, f"{name}-{i:04d}", seq)["seq"]
        end = now()
        submit.append((accepted - sent) * 1000)
        display.append((end - accepted) * 1000)
        timings.append((end - sent) * 1000)
        scheduled.append((end - deadline) * 1000)
        if sample and due(i):
            rx = c.rx
            snapshots += read_siblings(c, after)
            wire_bytes += c.rx - rx
    if pool:
        snapshots, wire_bytes = reader.result()
    wait_until(start + DURATION)
    counts = []
    for sid in writers:
        frame = c.see(sid, f"/{name}/done")
        row = "".join(run[1] for run in frame["lines"][-1])
        counts.append(int(row.split("/")[0]))
        if name != "saturated" and counts[-1] != FRAMES:
            raise AssertionError("Incomplete workload")
    duration = now() - start
    report(
        name,
        window_s=round(duration, 3),
        late=skipped,
        rtt_ms=percentiles(timings),
        input_ack_ms=percentiles(submit),
        after_ack_ms=percentiles(display),
        scheduled_ms=percentiles(scheduled),
        snapshots=snapshots,
        sampled_rx_bytes=wire_bytes,
        frames=counts,
        **delta(before, cpu(daemon, sessions)),
        **resources(daemon, sessions),
    )


def painters(c, writers):
    for sid in writers:
        c.send(sid, f"exec /usr/bin/python3 -I {shlex.quote(str(HERE))} --paint")
    for sid in writers:
        c.see(sid, "painter-ready")


def contention(path, daemon):
    with contextlib.closing(Client(path)) as c, ThreadPoolExecutor(1) as pool:
        sessions = spawn(c, daemon, 50, idle=False)
        writers = list(sessions)[-10:]
        painters(c, writers)
        for i, independent in enumerate([False, True, True, False]):
            name = ("thread" if independent else "serial") + str(i)
            measure(
                c,
                daemon,
                sessions,
                name,
                writers,
                sample=not independent,
                pool=pool if independent else None,
            )
        reap(c, daemon, sessions)


def cycles(path, daemon):
    with contextlib.closing(Client(path)) as c:
        # The first session opens a file that stays.
        reap(c, daemon, spawn(c, daemon, 1, idle=False))
        fds = resources(daemon, {})["fd"]
        for i in range(10):
            sessions = spawn(c, daemon, 50, idle=False)
            for sid in list(sessions)[:5]:
                c.send(sid, "printf '%080d\\n' {1..4200}; printf 'filled-%d\\n' 7")
                if c.see(sid, "filled-7")["history"] != 4000:
                    raise AssertionError("Scrollback limit changed")
            report(f"cycle-{i}", **resources(daemon, sessions))
            reap(c, daemon, sessions)
            if resources(daemon, {})["fd"] != fds:
                raise AssertionError("Files stay open after close")


def overview(path, daemon):
    """Match the dashboard's short-lived connection. No frames or user data."""
    with contextlib.closing(Client(path)) as c:
        for count in (1, 50, 100):
            sessions = spawn(c, daemon, count, idle=False)
            for op in ("list", "overview", "overview", "list"):
                timings = []
                for i in range(110):
                    if i == 10:
                        before = cpu_ms(daemon)
                    start = now()
                    with contextlib.closing(Client(path)) as request:
                        rows = request.call(op=op)["sessions"]
                    if i >= 10:
                        timings.append((now() - start) * 1000)
                    assert len(rows) == count
                    if op == "overview":
                        assert all(s["program"] == "bash" and not s["controlled"] for s in rows)
                report(
                    f"{op}-{count}",
                    rtt_ms=percentiles(timings),
                    daemon_us=round(1000 * (cpu_ms(daemon) - before) / len(timings), 2),
                    bytes=request.rx,
                )
            reap(c, daemon, sessions)


def exercise(path, daemon):
    with contextlib.closing(Client(path)) as c:
        report("empty", **resources(daemon, {}))
        one = spawn(c, daemon, 1)
        measure(c, daemon, one, "single")
        reap(c, daemon, one)
        sessions = spawn(c, daemon, 50)
        front, *others = sessions
        c.send(front, "printf 'detach-%04d\\n' 7")
    with contextlib.closing(Client(path)) as c:
        c.see(front, "detach-0007")
        measure(c, daemon, sessions, "many")
        writers = others[-10:]
        painters(c, writers)
        report(
            "paint-input",
            bytes_per_round=len(writers) * sum(len(picture(i)) for i in range(1, FRAMES + 1)),
        )
        measure(c, daemon, sessions, "hidden", writers)
        measure(c, daemon, sessions, "sampled", writers, True)
        with contextlib.closing(Client(path)) as slow:
            slow.socket.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
            slow.socket.sendall(packet(op="poll", id=front, after=0, wait=0) * 500)
            measure(c, daemon, sessions, "unread", writers)
        measure(c, daemon, sessions, "saturated", writers)
        snapshot_cost(c, daemon, writers[0])
        for n in (1, 2):
            start = now()
            for sid in others[:-10]:
                c.send(sid, f"printf '%080d\\n' {{1..4000}}; printf 'batch-%d\\n' {n}")
            history = [c.see(sid, f"batch-{n}")["history"] for sid in others[:-10]]
            report(
                f"history-{n}",
                rows_per_pty=[min(history), max(history)],
                wall_ms=round((now() - start) * 1000),
                **resources(daemon, sessions),
            )
        reap(c, daemon, sessions)
        reap(c, daemon, spawn(c, daemon, 50))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", type=Path, default=HERE.parents[1] / "target/release/gladtermd")
    parser.add_argument(
        "--jemalloc",
        action="store_true",
        help="Use the x86-64 Ubuntu jemalloc package for gladtermd only",
    )
    parser.add_argument(
        "scenario", choices=["main", "contention", "cycles", "overview"], nargs="?", default="main"
    )
    parser.add_argument("--paint", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.paint:
        return painter()
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "sock"
        env = {
            "PATH": "/usr/bin:/bin",
            "LANG": "C.UTF-8",
            "TERM": "xterm-256color",
            "PS1": "bench> ",
            "HOME": tmp,
        }
        command = [args.bin.resolve(), path]
        if args.jemalloc:
            command[:0] = [
                "/lib64/ld-linux-x86-64.so.2",
                "--preload",
                "/usr/lib/x86_64-linux-gnu/libjemalloc.so.2",
            ]
        with subprocess.Popen(command, cwd=tmp, env=env) as daemon:
            try:
                deadline = now() + 5
                while not path.exists():
                    if daemon.poll() is not None or now() > deadline:
                        raise RuntimeError("gladtermd did not start")
                    sleep(0.02)
                report(
                    "env",
                    affinity=sorted(os.sched_getaffinity(0)),
                    load=os.getloadavg(),
                    python=sys.version.split()[0],
                    jemalloc=args.jemalloc,
                )
                if (
                    args.jemalloc
                    and "libjemalloc" not in Path(f"/proc/{daemon.pid}/maps").read_text()
                ):
                    raise RuntimeError("Install libjemalloc2 first")
                scenario = {
                    "main": exercise, "cycles": cycles, "contention": contention, "overview": overview
                }
                scenario[args.scenario](path, daemon.pid)
            finally:
                stop(daemon)


if __name__ == "__main__":
    main()
