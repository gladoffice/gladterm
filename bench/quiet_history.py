#!/usr/bin/python3
"""Measure daemon memory and CPU around idle scrollback on private Linux PTYs."""

import argparse
import os
from pathlib import Path
from time import monotonic, sleep

import daemon as bench
from engines import server

# Wait for the cursor reply so all output is parsed before the memory sample.
READER = r"""
sid=${GLADTERM_SESSION##*:}
stty raw -echo
printf 'ready\r'
while read -r phase; do
    cat "$phase.$sid" || exit 1
    printf '\033[6n'
    read -r -d R
    printf '%s\n' "$sid" >> "$phase.done"
done
"""


def row(sid, n, styled=False):
    accent = "abc"
    if n % 40 == 0:
        accent = "中e\u0301"
        if styled:
            accent = f"\x1b[34m{accent}\x1b[0m"
    return f"{sid:04d}-{n:04d} {accent} " + "." * 66


def cpu_ms(pid):
    # Process ticks include workers that exited between samples.
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) * 1000 / os.sysconf("SC_CLK_TCK")


def sample(pid, phase, before):
    cpu = cpu_ms(pid) - before
    mem = bench.memory(pid)
    bench.report(
        phase,
        daemon_pss_kib=mem["Pss"],
        daemon_rss_kib=mem["Rss"],
        daemon_swap_pss_kib=mem.get("SwapPss"),
        daemon_cpu_ms=round(cpu, 3),
    )


def check(c, sessions, instance, end):
    history = min(end - 40, 4000)
    for sid in sessions:
        expected = [row(sid, i) for i in range(end - 40 - history, end)]
        result = c.call(op="transcript", instance=instance, id=sid)
        assert result["offset"] == 0, sid
        assert result["lines"] == [[max(0, history - i), s] for i, s in enumerate(expected)], sid
        for delta, offset, page in [(4200, history, expected[:40]), (-4200, 0, expected[-40:])]:
            c.call(op="scroll", id=sid, delta=delta)
            frame = c.poll(sid)
            assert (frame["history"], frame["offset"]) == (history, offset), sid
            assert ["".join(r[1] for r in line) for line in frame["lines"]] == page, sid


def run(binary, count, idle):
    with server(binary, "alacritty") as (c, pid, home):
        sessions = {}
        for _ in range(count):
            job = c.call(op="spawn", cols=100, rows=40, argv=["/bin/bash", "-c", READER])
            sessions[job["id"]] = job["pid"]
        for sid in sessions:
            c.see(sid, "ready")
        instance = c.call(op="list")["instance"]
        start = 0
        phases = [
            ("screen", 40),
            ("first", 41),
            ("append", 42),
            ("resume-32", 73),
            ("resume-33", 74),
            ("thousand", 1040),
            ("full", 4040),
            ("evict", 4041),
        ]
        for phase, end in phases:
            for sid in sessions:
                data = "\r\n".join(row(sid, i, True) for i in range(start, end))
                if start:
                    data = "\r\n" + data
                (home / f"{phase}.{sid}").write_bytes(data.encode())
            done = home / f"{phase}.done"
            done.touch()
            before = cpu_ms(pid)
            for sid in sessions:
                c.call(op="input", id=sid, data=list(f"{phase}\n".encode()))
            deadline = monotonic() + 30
            while done.read_bytes().count(b"\n") < count:
                if monotonic() > deadline:
                    raise TimeoutError(phase)
                sleep(0.005)
            sample(pid, phase, before)
            assert set(map(int, done.read_text().split())) == sessions.keys()
            check(c, sessions, instance, end)
            if phase in ("first", "full"):
                before = cpu_ms(pid)
                sleep(idle)
                sample(pid, f"{phase}-quiet", before)
                check(c, sessions, instance, end)
            start = end
        before = cpu_ms(pid)
        for sid in sessions:
            c.call(op="claim", id=sid)
            c.call(op="clear_scrollback", id=sid)
            assert c.poll(sid)["history"] == 0
        sample(pid, "clear", before)
        sleep(4)
        sample(pid, "clear-settled", before)
        bench.reap(c, pid, sessions)
        sleep(4)
        sample(pid, "closed-settled", before)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--sessions", type=int, default=20)
    parser.add_argument("--idle", type=float, default=125)
    args = parser.parse_args()
    run(args.binary.resolve(), args.sessions, args.idle)
