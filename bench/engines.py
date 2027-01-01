#!/usr/bin/python3
"""Compare two VT backends in one release build of gladtermd. See engines.md."""

import argparse
import os
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing, contextmanager
from functools import cache
from pathlib import Path
from time import monotonic as now
from time import sleep

import daemon as bench

# The shell writes its result only after the terminal answers CSI 6 n. No polling
# the grid in the throughput window, and no completion based on tty input echo.
READER = r"""
stty raw -echo
printf '\033[Hbench-ready'
while read -r name; do
    cat "$name" || exit 1  # Without an answer the driver fails.
    printf '\033[6n'
    read -r -d R
    printf '%s\n' "$REPLY" >> replies
done
"""
HISTORY = 760
STREAM = 32_000


def mixed(n, ansi=False):
    accent = "中e\u0301"
    if ansi:
        accent = f"\x1b[1;38;2;1;2;3m{accent}\x1b[0m"
    return f"{n:06d} {accent}" + "." * 70


def urls(n, osc=None):
    parts = [f"https://x.test/{4 * n + i:05x}" for i in range(4)]
    if osc:
        parts = [f"\x1b]{osc};;{u}\x1b\\{u}\x1b]{osc};;\x1b\\" for u in parts]
    return "".join(parts)


def fixtures(home):
    files = {
        "fill": "\x1b[H" + "\r\n".join(mixed(i, True) for i in range(40)),
        "first": "\r\n" + mixed(40, True),
        "equal": "".join("\r\n" + mixed(i, True) for i in range(41, HISTORY + 40)),
    }
    for name, text in files.items():
        (home / name).write_bytes(text.encode())
    # OSC 2 titles have the same encoded length and event count as OSC 8 links.
    for name, osc in (("plain", None), ("titles", 2), ("links", 8)):
        with (home / name).open("wb") as stream:
            for i in range(STREAM):
                stream.write(b"\r\n" + urls(i, osc).encode())


def write_and_wait(c, pid, home, name, writers):
    path = home / "replies"
    path.write_bytes(b"")
    start_cpu = bench.cpu_ms(pid)
    start = now()
    for sid in writers:
        c.call(op="input", id=sid, data=list(f"{name}\n".encode()))
    while (answers := path.read_bytes()).count(b"\n") < len(writers):
        if now() - start > 20:
            raise TimeoutError(f"{name}: got {answers!r}, expected {len(writers)} replies")
        sleep(0.001)
    elapsed = now() - start
    cpu = bench.cpu_ms(pid) - start_cpu
    if answers != b"\x1b[40;81\n" * len(writers):
        raise AssertionError(f"{name}: incorrect cursor position {answers!r}")
    return {
        "wall_ms": round(elapsed * 1000, 3),
        "daemon_ms": round(cpu, 3),
        "bytes": (home / name).stat().st_size * len(writers),
    }


def play(c, pid, sessions, home, name, writers):
    cost = write_and_wait(c, pid, home, name, writers)
    bench.report(name, **cost, **bench.resources(pid, sessions))


def inspect(c, sid, end, expected):
    frame = c.poll(sid)
    history = frame["history"]
    offset = 0
    while True:
        if frame["offset"] != offset or frame["wraps"] or len(frame["lines"]) != 40:
            raise AssertionError(f"{sid}: bad viewport at {offset}")
        if frame["cursor"] != (None if offset else [80, 39]):
            raise AssertionError(f"{sid}: incorrect cursor at {offset}")
        for i, row in enumerate(frame["lines"], end - offset - 40):
            if "".join(r[1] for r in row) != expected(i) or sum(r[5] for r in row) != 80:
                raise AssertionError(f"{sid}: incorrect row {i}: {row}")
            if expected is mixed:
                accent = [r for r in row if r[2] == "#010203" and r[4] & 1]
                if "".join(r[1] for r in accent) != "中e\u0301":
                    raise AssertionError(f"{sid}: incorrect styled graphemes {i}: {row}")
        if offset == history:
            c.call(op="scroll", id=sid, delta=-history)
            return history
        step = min(40, history - offset)
        c.call(op="scroll", id=sid, delta=step)
        offset += step
        frame = c.poll(sid)


def readers(c, sessions, home):
    (home / "reader").write_text(READER)
    for sid in sessions:
        c.send(sid, "source reader")
    for sid in sessions:
        if c.see(sid, "bench-ready")["history"]:
            raise AssertionError(f"{sid}: history not empty before first scroll")


def history(c, pid, sessions, home, reverse):
    fixtures(home)
    readers(c, sessions, home)
    bench.report("before-scroll", **bench.resources(pid, sessions))
    for name, count in (("fill", 0), ("first", 1), ("equal", HISTORY)):
        play(c, pid, sessions, home, name, sessions)
        retained = [inspect(c, sid, count + 40, mixed) for sid in sessions]
        if set(retained) != {count}:
            raise AssertionError(f"{name}: unequal history {retained}")
        bench.report(f"checked-{name}", rows=len(sessions) * (count + 40))
    writers = [next(iter(sessions))]
    streams = ["plain", "titles", "links"]
    for name in reversed(streams) if reverse else streams:
        play(c, pid, sessions, home, name, writers)
        retained = inspect(c, writers[0], STREAM, urls)
        bench.report(f"checked-{name}", history=retained)


def repaint(c, pid, sessions):
    writers = list(sessions)[-10:]
    bench.painters(c, writers)
    for name in ("hidden", "sampled", "saturated"):
        bench.measure(c, pid, sessions, name, writers, sample=name == "sampled")
    bench.snapshot_cost(c, pid, writers[0])


def page(body, label):
    row = (f"\x1b[31m{body}\x1b[32m{body}" * 48 + "\x1b[0m\r\n").encode()
    return row * 39 + f"status {label}\r\n".encode()


def scroll_cost(c, pid, sid, changed, delta):
    # Each scroll is one revision. The reference pages were written by the PTY.
    frames = {}
    for offset in (40, 80):
        c.call(op="scroll", id=sid, delta=40)
        frames[offset] = c.poll(sid)
    a, b = frames[40]["lines"], frames[80]["lines"]
    if sum(x != y for x, y in zip(a, b)) != changed or sum(map(len, a)) != 3745:
        raise AssertionError("Unexpected number of changed rows or styled runs")
    frame = c.call(op="poll", id=sid, after=0, wait=0, delta=delta)
    rows = frame["lines"]
    timings = []
    rx = c.rx
    before = bench.cpu(pid, {})
    for i in range(120):
        step = 40 if i % 2 else -40
        start = now()
        c.call(op="scroll", id=sid, delta=step)
        frame = c.call(op="poll", id=sid, after=frame["seq"], wait=0, delta=delta)
        if delta:
            rows = [old if new is None else new for old, new in zip(rows, frame["lines"])]
        else:
            rows = frame["lines"]
        timings.append((now() - start) * 1000)
        if sum(r is not None for r in frame["lines"]) != (changed if delta else 40):
            raise AssertionError("Unexpected delta coverage")
        if rows[-1] != (b if i % 2 else a)[-1]:
            raise AssertionError("Wrong status line after scrolling")
    bench.report(
        "scroll",
        changed=changed,
        delta=delta,
        bytes_per_scroll=(c.rx - rx) // len(timings),
        rtt_ms=bench.percentiles(timings),
        **bench.delta(before, bench.cpu(pid, {})),
    )
    if rows != b or frame["offset"] != 80:
        raise AssertionError("Reconstructed page differs from a full snapshot")
    c.call(op="scroll", id=sid, delta=-80)


def base_cost(c, pid, sid, home):
    c.call(op="scroll", id=sid, delta=40)
    c.poll(sid)
    with ExitStack() as stack:
        clients = [stack.enter_context(closing(bench.Client(home / "sock"))) for _ in range(8)]
        for client in clients:
            client.poll(sid)
        baseline = bench.memory(pid)
        # A second cycle distinguishes reusing resident pages from adding more.
        held, released = [], []
        for _ in range(2):
            for client in clients:
                client.call(op="poll", id=sid, after=0, wait=0, delta=True)
            held.append(bench.memory(pid))
            for client in clients:
                client.poll(sid)
            released.append(bench.memory(pid))
        # Slow consumers may each retain a distinct revision of one session.
        for i, client in enumerate(clients):
            c.call(op="scroll", id=sid, delta=-40 if i % 2 else 40)
            frame = client.call(op="poll", id=sid, after=0, wait=0, delta=True)
            if frame["offset"] != (40 if i % 2 else 80):
                raise AssertionError("Reader saw the wrong revision")
        bench.report(
            "bases-8",
            before=baseline,
            held=held,
            released=released,
            staggered=bench.memory(pid),
        )


def exports(c, pid, home, reverse):
    sessions = bench.spawn(c, pid, 1, idle=False)
    sid = next(iter(sessions))
    readers(c, sessions, home)
    # Leave the one-line workload on the PTY for the multi-reader trial.
    for changed in (40, 1):
        data = page("A", "A") + page("A" if changed == 1 else "B", "B")
        (home / "pages").write_bytes(b"\x1b[H" + data + b"\r\n" * 39 + b"." * 80)
        play(c, pid, sessions, home, "pages", sessions)
        for delta in (reverse, not reverse):
            scroll_cost(c, pid, sid, changed, delta)
    base_cost(c, pid, sid, home)
    bench.reap(c, pid, sessions)


@cache
def has_ghostty(binary):
    with service(binary, "libghostty") as (c, _, _):
        sid = c.call(op="spawn", argv=["/bin/cat"], cols=100, rows=40)["id"]
        return c.engine(sid) == "libghostty"


def server(binary, engine, *, startup=None):
    if engine == "libghostty" and not has_ghostty(binary):
        raise SystemExit(f"{binary} was built without Ghostty")
    return service(binary, engine, startup=startup)


@contextmanager
def service(binary, engine, *, startup=None):
    with tempfile.TemporaryDirectory() as tmp:
        home = Path(tmp)
        path = home / "sock"
        env = {"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "PS1": "bench> ", "HOME": tmp}
        if startup is not None:
            env["GLADTERM_STARTUP_EXEC"] = startup
        with subprocess.Popen([binary, "--engine", engine, path], cwd=tmp, env=env) as daemon:
            try:
                deadline = now() + 5
                while not path.exists():
                    if daemon.poll() is not None or now() > deadline:
                        raise RuntimeError(f"Could not start {engine}")
                    sleep(0.02)
                with closing(bench.Client(path)) as c:
                    yield c, daemon.pid, home
            finally:
                bench.stop(daemon)


def trial(binary, engine, reverse):
    bench.report("run", engine=engine, links_first=reverse, load=os.getloadavg())
    with server(binary, engine) as (c, pid, home):
        bench.report("empty", **bench.resources(pid, {}))
        sessions = bench.spawn(c, pid, 50)
        history(c, pid, sessions, home, reverse)
        bench.reap(c, pid, sessions)
        sessions = bench.spawn(c, pid, 50, idle=False)
        repaint(c, pid, sessions)
        bench.reap(c, pid, sessions)
    with server(binary, engine) as (c, pid, home):
        exports(c, pid, home, reverse)


def paired_workloads():
    for name, osc in (("plain", None), ("titles", 2), ("links", 8)):
        yield name, b"".join(b"\r\n" + urls(i, osc).encode() for i in range(2000)), 0
    yield "paint", b"".join(bench.picture(i) for i in range(1, 61)) + b"." * 71, 0
    for name, row, count in (
        ("ascii", "A" * 96, 16),
        ("wide", "中" * 48, 4),
        ("styles", "\x1b[31mA\x1b[32mA" * 48, 4),
    ):
        screen = "\x1b[H" + (row + "\x1b[0m\r\n") * 39 + "." * 80
        yield name, screen.encode(), count


def read_cost(c, pid, sid, count, after):
    rx = c.rx
    before = bench.cpu(pid, {})
    for _ in range(count):
        c.poll(sid, after)
    return {"bytes": c.rx - rx, "count": count, **bench.delta(before, bench.cpu(pid, {}))}


def paired(binary):
    # Short, interleaved batches reduce bias when the CPU changes clocks mid-run.
    with ExitStack() as stack:
        servers = {}
        for engine in ("alacritty", "libghostty"):
            c, pid, home = stack.enter_context(server(binary, engine))
            sessions = bench.spawn(c, pid, 1, idle=False)
            readers(c, sessions, home)
            anchor = stack.enter_context(closing(bench.Client(home / "sock")))
            servers[engine] = c, pid, home, sessions, anchor
        for name, payload, count in paired_workloads():
            lines = []
            for c, pid, home, sessions, _ in servers.values():
                (home / name).write_bytes(payload)
                write_and_wait(c, pid, home, name, sessions)
                lines.append(c.poll(next(iter(sessions)))["lines"])
            if lines[0] != lines[1]:
                raise AssertionError(f"Different visible grids for {name}")
            for i in range(8):
                for engine in reversed(servers) if i % 2 else servers:
                    c, pid, home, sessions, anchor = servers[engine]
                    sid = next(iter(sessions))
                    if not count:
                        costs = write_and_wait(c, pid, home, name, sessions)
                        bench.report(name, pair=i, engine=engine, **costs)
                        continue
                    # The other connection holds the exact same immutable frame
                    # for the cached case. Both paths still serialize full JSON.
                    for held in (True, False) if (i // 2) % 2 else (False, True):
                        frame = anchor.call(op="poll", id=sid, after=0, wait=0, delta=held)
                        costs = read_cost(c, pid, sid, count, 0)
                        bench.report(name, pair=i, engine=engine, held=held, **costs)
                    costs = read_cost(c, pid, sid, 32, frame["seq"])
                    bench.report(name + "-unchanged", pair=i, engine=engine, **costs)
        for c, pid, _, sessions, _ in servers.values():
            bench.reap(c, pid, sessions)


def input_probe(binary, engine):
    with server(binary, engine) as (c, pid, _):
        sessions = bench.spawn(c, pid, 1, idle=False)
        sid = next(iter(sessions))
        same = reads = rx = 0
        for i in range(50):
            sleep(0.02)
            old = c.poll(sid)
            seq = old["seq"]
            start = c.rx
            c.send(sid, f"printf 'probe-%04d\\n' {i}")
            deadline = now() + 5
            while now() < deadline:
                frame = c.poll(sid, seq, 250)
                seq = frame["seq"]
                if "lines" not in frame:
                    continue
                reads += 1
                same += frame["lines"] == old["lines"]
                if any(f"probe-{i:04d}" in "".join(r[1] for r in row) for row in frame["lines"]):
                    break
            else:
                raise TimeoutError(f"{engine}: missing formatted response {i}")
            rx += c.rx - start
        bench.report("input", engine=engine, frames=reads, unchanged=same, bytes=rx)
        bench.reap(c, pid, sessions)


def foreground(binary, engine, reverse):
    with server(binary, engine) as (c, pid, _), ThreadPoolExecutor(1) as pool:
        bench.report("run", engine=engine, reverse=reverse)
        sessions = bench.spawn(c, pid, 100, idle=False)
        writers = list(sessions)[-12:]
        bench.painters(c, writers)
        bench.measure(c, pid, sessions, "quiet")
        modes = ["hidden", "observed", "saturated"]
        if reverse:
            modes.reverse()
        for mode in modes:
            bench.measure(
                c, pid, sessions, mode, writers, pool=pool if mode == "observed" else None
            )
        bench.reap(c, pid, sessions)


def reclaim(binary, engine):
    """Reopen immediately after a large batch, then leave the server empty.

    The daemon trims its heap 3 s after every close, so both samples are
    taken after the time of a trim. Whether it has finished is not checked.
    """
    with server(binary, engine) as (c, pid, _):
        bench.report("empty", engine=engine, **bench.resources(pid, {}))
        sessions = bench.spawn(c, pid, 100, idle=False)
        bench.report("peak", **bench.resources(pid, sessions))
        bench.reap(c, pid, sessions)
        active = bench.spawn(c, pid, 1, idle=False)
        sid = next(iter(active))
        c.send(sid, "n=7; echo $((n*8))")
        c.see(sid, "56")
        sleep(3.5)
        c.send(sid, "echo $((n*9))")
        c.see(sid, "63")
        bench.report("reopened", **bench.resources(pid, active))
        bench.reap(c, pid, active)
        sleep(3.5)
        bench.report("idle", **bench.resources(pid, {}))
        fresh = bench.spawn(c, pid, 1, idle=False)
        sid = next(iter(fresh))
        c.send(sid, "echo $((11*7))")
        c.see(sid, "77")
        bench.reap(c, pid, fresh)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bin", type=Path, default=bench.HERE.parents[1] / "target/release/gladtermd")
    group = parser.add_mutually_exclusive_group()
    group.add_argument(
        "--paired", action="store_true", help="Short alternating batches on one core"
    )
    group.add_argument(
        "--input", action="store_true", help="Check for redundant replies after input"
    )
    group.add_argument(
        "--foreground", action="store_true", help="100 PTYs with 12 redraw streams"
    )
    group.add_argument(
        "--reclaim", action="store_true", help="Close 100 shells and test idle heap reclamation"
    )
    args = parser.parse_args()
    bench.report(
        "env",
        affinity=sorted(os.sched_getaffinity(0)),
        frame_bytes=len(bench.picture(1)),
    )
    if args.paired:
        return paired(args.bin.resolve())
    if args.reclaim:
        for engine in ("alacritty", "libghostty"):
            reclaim(args.bin.resolve(), engine)
        return
    if args.input:
        for engine in ("alacritty", "libghostty"):
            input_probe(args.bin.resolve(), engine)
        return
    for index, engine in enumerate(("alacritty", "libghostty", "libghostty", "alacritty")):
        experiment = foreground if args.foreground else trial
        experiment(args.bin.resolve(), engine, index >= 2)


if __name__ == "__main__":
    main()
