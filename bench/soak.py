#!/usr/bin/python3
"""Exercise a private gladtermd on Linux. See soak.md."""

import argparse
import ctypes
import fcntl
import json
import os
import select
import shutil
import signal
import socket
import subprocess
import tempfile
from contextlib import closing
from datetime import UTC, datetime
from pathlib import Path
from time import monotonic as now
from time import process_time, sleep

import daemon as bench
from engines import has_ghostty

TARGET = Path(__file__).resolve().parents[1] / "target"
HISTORY_LIMIT = 4000  # Keep in step with src/screen.rs and native/ghostty.c.
SHELL = ["/bin/bash", "--noprofile", "--norc"]
FRONT = r"""
printf 'ready>\n'
while IFS= read -rsn1 key; do
    printf 'key-%06d-%s\n' "$((++i))" "$key"
done
"""
LINES = HISTORY_LIMIT + 40
HISTORY = r"""
printf 'ready>\n'
while read -r n; do
    printf "history-$n-%04d\n" {1..LINES}
    printf 'end/%s\n' "$n"
done
""".replace("LINES", str(LINES))
PAINTER = r"""
import sys, time
print("ready>", flush=True)
for command in sys.stdin:
    n = int(command)
    start = time.monotonic()
    for i in range(12):
        rows = "".join(
            f"\033[{r};1H\033[38;2;43;154;95m任务 {n}/{r}/{i} " + "=" * (i+1) + "\033[0m\033[K"
            for r in range(1, 24)
        )
        print(rows + f"\033[24;1H\033[Kframe/{n}/{i:02d}", end="", flush=True)
        time.sleep(max(0, start + (i+1)/30 - time.monotonic()))
"""
stopping = False


def stop(*_):
    global stopping
    stopping = True


def check(ok, message):
    if not ok:
        raise AssertionError(message)


def wait_for(ready, message, seconds=5):
    deadline = now() + seconds
    while not ready():
        if now() > deadline:
            raise TimeoutError(message)
        sleep(0.02)


def text(row):
    return "".join(run[1] for run in row)


def cpu_ms(pid):
    # Include reaped Bash processes. Live child times are added separately.
    stat = Path(f"/proc/{pid}/stat").read_text().split()
    return sum(map(int, stat[13:17])) * 1000 // os.sysconf("SC_CLK_TCK")


class Soak:
    def __init__(self, pid, path, log, engine):
        self.engine = engine
        self.pid = pid
        self.path = path
        self.log = log
        self.sessions = {}
        self.seq = {}
        self.fds = {}
        self.spawned = self.reaped = self.keys = self.completed = 0

    def spawn(self, c, argv):
        item = c.call(op="spawn", argv=argv, cols=100, rows=24)
        sid = item["id"]
        self.sessions[sid] = item["pid"]
        self.spawned += 1
        self.seq[sid] = c.see(sid, "ready>")["seq"]
        return sid

    def see(self, c, sid, marker):
        f = c.see(sid, marker, self.seq[sid])
        check(f["seq"] > self.seq[sid] and f["exit"] is None, "revision or exit")
        self.seq[sid] = f["seq"]
        return f

    def close(self, c, ids):
        for sid in ids:
            c.call(op="close", id=sid)
        wait_for(
            lambda: all(not Path(f"/proc/{self.sessions[s]}").exists() for s in ids),
            "child survived close",
        )
        self.reaped += len(ids)
        for sid in ids:
            del self.sessions[sid], self.seq[sid]

    def exit_and_remove(self, c, sid, command, status):
        c.send(sid, command)
        old = self.seq[sid]
        deadline = now() + 5
        while now() < deadline:
            f = c.poll(sid, old, 250)
            if f.get("exit"):
                check(f["seq"] > old and f["exit"] == status, "unexpected final frame")
                listed = {s["id"]: s["exit"] for s in c.call(op="list")["sessions"]}
                check(listed[sid] == status, "list and final frame disagree")
                self.close(c, [sid])
                return
            old = f["seq"]
        raise TimeoutError("no exit frame")

    def sample(self, c, phase, **fields):
        items = c.call(op="list")["sessions"]
        check({s["id"]: s["pid"] for s in items} == self.sessions, "wrong sessions")
        check(all(s["exit"] is None for s in items), "unexpected exit")
        children = Path(f"/proc/{self.pid}/task/{self.pid}/children")
        pids = self.sessions.values()
        check(
            set(map(int, children.read_text().split())) == set(pids), "wrong child PIDs"
        )
        n = len(items)
        metrics = bench.resources(self.pid, self.sessions)
        self.log(
            phase,
            sessions=n,
            spawned=self.spawned,
            reaped=self.reaped,
            keys=self.keys,
            completed=self.completed,
            gladterm_tree_cpu_ms=cpu_ms(self.pid) + sum(map(cpu_ms, pids)),
            driver_cpu_ms=round(process_time() * 1000),
            **metrics,
            **fields,
        )
        check(
            metrics["fd"] == self.fds.setdefault(n, metrics["fd"]), "FD count changed"
        )
        # Returning free heap pages after a close briefly uses one blocking worker.
        check(metrics["threads"] <= 2, "unexpected thread count")

    def key(self, c):
        self.keys += 1
        key = chr(97 + self.keys % 26)
        start = now()
        c.call(op="input", id=self.front, data=[ord(key)])
        self.see(c, self.front, f"key-{self.keys:06d}-{key}")
        return (now() - start) * 1000

    def scroll(self, c, n):
        sid = self.history
        c.send(sid, str(n))
        end = self.see(c, sid, f"end/{n}")
        check(end["history"] == HISTORY_LIMIT and end["offset"] == 0, "history limit")
        for delta, offset in ((LINES, HISTORY_LIMIT), (-LINES, 0)):
            c.call(op="scroll", id=sid, delta=delta)
            f = c.poll(sid, self.seq[sid])
            check(f["seq"] > self.seq[sid] and f["offset"] == offset, "scroll revision")
            self.seq[sid] = f["seq"]
            if offset:
                # The last two live rows contain the end marker and the empty input line.
                first = LINES - HISTORY_LIMIT - 21
                oldest = [f"history-{n}-{i:04d}" for i in range(first, first + 24)]
                check(list(map(text, f["lines"])) == oldest, "oldest page mismatch")
                if self.engine == "alacritty":
                    snapshot = c.call(op="transcript", id=sid, instance=self.instance)
                    check(
                        snapshot["seq"] == f["seq"] and snapshot["offset"] == offset,
                        "search changed the viewport",
                    )
                    check(
                        snapshot["lines"][0] == [HISTORY_LIMIT, oldest[0]]
                        and snapshot["lines"][-2] == [0, f"end/{n}"],
                        "search missed history or live output",
                    )
            else:
                check(f["lines"] == end["lines"], "live page mismatch")

    def burst(self, c, n):
        sid = self.painter
        c.send(sid, str(n))
        self.see(c, sid, f"frame/{n}/")
        with closing(bench.Client(self.path)) as slow:
            slow.socket.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 4096)
            slow.socket.sendall(bench.packet(op="poll", id=sid, after=0, wait=0) * 160)
            rtt = []
            for _ in range(6):
                rtt.append(self.key(c))
                sleep(0.05)
            f = c.poll(sid)
            if f"frame/{n}/11" != text(f["lines"][-1]):
                f = self.see(c, sid, f"frame/{n}/11")
            check(f["seq"] >= self.seq[sid], "painter revision")
            self.seq[sid] = f["seq"]
            for row, runs in enumerate(f["lines"][:-1], 1):
                expected = f"任务 {n}/{row}/11 " + "=" * 12
                check(text(runs) == expected, "paint text")
                check(sum(r[5] for r in runs) == len(expected) + 2, "wide cells")
                check(all(r[2] == "#2b9a5f" for r in runs), "paint foreground")
            # A new delta reader has no baseline, even with a nonzero after.
            with closing(bench.Client(self.path)) as fresh:
                other = fresh.call(
                    op="poll", id=sid, after=f["seq"] - 1, wait=0, delta=True
                )
                check(other == f, "reconnected reader differs from the original frame")
            self.scroll(c, n)
            # Wait for the 5 s server write timeout without draining the socket.
            poll = select.poll()
            poll.register(slow.socket, select.POLLHUP)
            check(poll.poll(8000), "slow reader retained")
            pending = 0
            try:
                while data := slow.socket.recv(65536):
                    pending += data.count(b"\n")
            except ConnectionResetError:
                pass
            check(0 < pending < 160, "reader did not apply backpressure")
            return {"rtt_ms": bench.percentiles(rtt), "slow_replies": pending}

    def exercise(self, seconds, period):
        with closing(bench.Client(self.path)) as c:
            self.instance = c.call(op="list")["instance"]
            warm = self.spawn(c, SHELL + ["-i"])
            self.exit_and_remove(c, warm, "exit 0", "exit status: 0")
            self.sample(c, "empty")
            self.front = self.spawn(c, SHELL + ["-c", FRONT])
            self.history = self.spawn(c, SHELL + ["-c", HISTORY])
            self.painter = self.spawn(c, ["/usr/bin/python3", "-IS", "-c", PAINTER])
            idle = [self.spawn(c, SHELL + ["-i"]) for _ in range(47)]
            self.sample(c, "base")
        start = now()
        while not stopping and now() < start + seconds:
            n = self.completed + 1
            with closing(bench.Client(self.path)) as c:
                extra = [self.spawn(c, SHELL + ["-i"]) for _ in range(50)]
                self.sample(c, "peak")
                results = self.burst(c, n)
                self.exit_and_remove(c, extra.pop(), "exit 7", "exit status: 7")
                self.exit_and_remove(
                    c, extra.pop(), "kill -KILL $$", "signal: 9 (SIGKILL)"
                )
                sid = self.spawn(c, SHELL + ["-i"])
                c.send(sid, f"printf 'rebuilt/%d\\n' {n}")
                self.see(c, sid, f"rebuilt/{n}")
                self.close(c, extra + [sid])
                for sid in idle:
                    check(
                        c.poll(sid, self.seq[sid]) == {"seq": self.seq[sid]},
                        "idle revision",
                    )
                self.completed = n
                self.sample(c, "steady", front_seq=self.seq[self.front], **results)
                until = start + min(seconds, n * period)
                next_key = now() + 5
                while not stopping and now() < until:
                    sleep(min(1, max(0, until - now())))
                    if now() >= next_key:
                        self.key(c)
                        next_key = now() + 5
        with closing(bench.Client(self.path)) as c:
            self.close(c, list(self.sessions))
            self.sample(c, "drained")


def run(log, args):
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "sock"
        binary = shutil.copy(TARGET / "release/gladtermd", tmp)
        env = {
            "HOME": tmp,
            "PATH": "/usr/bin:/bin",
            "LANG": "C.UTF-8",
            "PS1": "ready> ",
            "HISTFILE": "/dev/null",
            "HISTSIZE": "0",
        }
        parent = os.getpid()
        libc = ctypes.CDLL(None)

        def die_with_driver():
            # Linux PR_SET_PDEATHSIG. gladtermd handles SIGTERM and reaps PTY leaders.
            if libc.prctl(1, signal.SIGTERM, 0, 0, 0) or os.getppid() != parent:
                os._exit(1)

        daemon = subprocess.Popen(
            [binary, "--engine", args.engine, path],
            env=env,
            cwd=tmp,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            process_group=0,  # Ctrl+C stops only the driver, which then ends the daemon.
            preexec_fn=die_with_driver,  # noqa: PLW1509 - single-threaded driver
        )
        test = Soak(daemon.pid, path, log, args.engine)
        try:
            log(
                "start",
                driver=parent,
                engine=args.engine,
                daemon=daemon.pid,
                seconds=args.seconds,
                period=args.period,
                utc=datetime.now(UTC).isoformat(timespec="seconds"),
            )
            os.unlink(binary)
            wait_for(
                path.exists, f"build a release gladtermd with {args.engine} support"
            )
            test.exercise(args.seconds, args.period)
        finally:
            daemon.terminate()
            try:
                status = daemon.wait(timeout=6)
            except subprocess.TimeoutExpired:
                daemon.kill()
                daemon.wait()
                raise
            check(status == 0 and not path.exists(), "daemon shutdown")
            check(
                all(
                    not Path(f"/proc/{pid}").exists() for pid in test.sessions.values()
                ),
                "remaining PTY child",
            )
        log("stopped" if stopping else "finished", completed=test.completed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--engine", choices=("alacritty", "libghostty"), default="alacritty"
    )
    parser.add_argument("--seconds", type=int, default=28800)
    parser.add_argument("--period", type=int, default=60)
    parser.add_argument("--log", choices=("smoke", "long", "candidate"), default="long")
    args = parser.parse_args()
    if not (10 <= args.period <= args.seconds <= 28800):
        parser.error("require 10 <= period <= seconds <= 28800")
    if args.engine == "libghostty" and not has_ghostty(TARGET / "release/gladtermd"):
        parser.error("build a release gladtermd with Ghostty")
    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGINT, stop)
    os.nice(15)
    out = TARGET / "soak"
    out.mkdir(exist_ok=True)

    def no_follow(path, flags):
        return os.open(path, flags | os.O_NOFOLLOW, 0o600)

    with open(out / f"{args.engine}-{args.log}.jsonl", "a", opener=no_follow) as stream:
        fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)
        stream.truncate(0)
        start = now()

        def log(phase, **data):
            record = {"phase": phase, "elapsed_s": round(now() - start, 3), **data}
            print(json.dumps(record), file=stream, flush=True)

        try:
            run(log, args)
        except Exception as error:
            reason = (
                str(error)
                if isinstance(error, AssertionError)
                else type(error).__name__
            )
            log("failed", reason=reason)
            raise


if __name__ == "__main__":
    main()
