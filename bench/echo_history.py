"""Does the foreground echo explain memory growth during the soak test?"""

import argparse
from contextlib import ExitStack

import daemon as bench
from engines import server
from soak import FRONT, PAINTER, SHELL, TARGET


def probe(label, command):
    with server(TARGET / "release/gladtermd", "libghostty") as (c, pid, _):
        job = c.call(op="spawn", argv=SHELL + ["-c", command], cols=100, rows=24)
        sid = job["id"]
        frame = c.see(sid, "ready>")
        for n in range(1, 8193):
            key = chr(97 + n % 26)
            c.call(op="input", id=sid, data=[ord(key)])
            frame = c.see(sid, f"key-{n:06d}-{key}", frame["seq"])
            if n in (
                128,
                512,
                1024,
                1536,
                1920,
                2048,
                2304,
                2560,
                3072,
                4096,
                6144,
                8192,
            ):
                print(label, n, frame["history"], bench.memory(pid)["Pss"], flush=True)
        bench.reap(c, pid, {sid: job["pid"]})


def painters():
    # Keep both daemons alive so the PSS denominator stays comparable.
    with ExitStack() as stack:
        jobs = []
        for label in ("echo", "-echo"):
            c, pid, _ = stack.enter_context(server(TARGET / "release/gladtermd", "libghostty"))
            argv = SHELL + [
                "-c",
                f'stty {label}; exec /usr/bin/python3 -IS -c "$1"',
                "paint",
                PAINTER,
            ]
            job = c.call(op="spawn", argv=argv, cols=100, rows=24)
            c.see(job["id"], "ready>")
            jobs.append((c, pid, label, job))
        for n in range(1, 481):
            for c, _, _, job in jobs:
                c.send(job["id"], str(n))
            for c, pid, label, job in jobs:
                frame = c.see(job["id"], f"frame/{n}/11")
                expected = n - 1 if label == "echo" else 0
                assert frame["history"] == expected, (n, label, frame["history"])
                if n in (1, 16, 120, 240, 360, 480):
                    print(
                        label, n, frame["history"], bench.memory(pid)["Pss"], flush=True
                    )
        for c, pid, _, job in jobs:
            bench.reap(c, pid, {job["id"]: job["pid"]})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--paint", action="store_true")
    if parser.parse_args().paint:
        painters()
    else:
        probe("scroll", FRONT)
        probe("overwrite", FRONT.replace(r"key-%06d-%s\n", r"\rkey-%06d-%s"))
