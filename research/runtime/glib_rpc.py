"""Measure the PoC's own Worker implementation against this synthetic corpus."""

import os
from pathlib import Path
from time import perf_counter_ns, sleep

from gi.repository import GLib

from ui.worker import Worker


def fixture(row):
    line = f'编译 {row:03} "core" 🙂 '
    if row % 8 == 0:
        line += "https://example.test/x"
    return line.encode().ljust(119) + b"\n"


def pss(pid):
    with open(f"/proc/{pid}/smaps_rollup") as f:
        return next(int(line.split()[1]) for line in f if line.startswith("Pss:"))


def blocks(data, rows):
    size = 120 * rows
    for pos in range(0, len(data), size):
        block = data[pos : pos + size]
        expected = sum(
            i + 1 for i in range(len(block)) if block.startswith(b"https://", i)
        )
        yield {"text": block.decode()}, {"sum": expected}


def run():
    data = b"".join(map(fixture, range(128)))
    path = str(Path(__file__).with_name("scan.py"))
    errors = []
    replies = []
    ctx = GLib.MainContext.default()

    def request(worker, event, expected):
        worker.request(event, replies.append)
        while not replies and not errors:
            ctx.iteration(True)
        assert not errors, errors
        assert replies.pop() == expected

    before = pss(os.getpid())
    first = next(blocks(data, 1))
    start = perf_counter_ns()
    worker = Worker(path, errors.append)
    request(worker, *first)
    cold = (perf_counter_ns() - start) // 1000
    instances = [worker]
    try:
        for rows in [1, 16, 128]:
            calls = list(blocks(data, rows))
            times = []
            for n in range(384):
                start = perf_counter_ns()
                for event, expected in calls:
                    request(worker, event, expected)
                if n >= 128:
                    times.append((perf_counter_ns() - start) / 1000)
            times.sort()
            delta = pss(os.getpid()) - before
            child = pss(worker._proc.pid)
            print(
                f"glib-py    {rows:3} {times[127]:8.2f} {times[243]:8.2f} "
                f"{cold:6} {delta:6} {child:6}",
                flush=True,
            )

        for _ in range(7):
            instances.append(Worker(path, errors.append))
            request(instances[-1], *first)
        pids = [w._proc.pid for w in instances]
        print(f"8 worker children total PSS {sum(map(pss, pids))} KiB")
    finally:
        for instance in instances:
            instance.close()

    start = perf_counter_ns()
    while any(Path(f"/proc/{pid}").exists() for pid in pids):
        assert perf_counter_ns() - start < 3_000_000_000, "worker not reaped"
        sleep(0.001)
    print("All 8 worker PIDs reaped")


if __name__ == "__main__":
    run()
