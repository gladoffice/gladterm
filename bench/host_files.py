"""Type in a terminal of an SSH host while a file of that host arrives.

Uses a private service, a real SSH server that only forwards, and a relay that
gives the line a delay and a limited rate in each direction. Prints how long the
echo of one character takes without and with the file, and how long the file
takes. All of it runs for about seven minutes. From the repo root:
    python3 -m bench.host_files DIRECTORY_WITH_GLADTERMD
"""

import json
import os
import random
import re
import socket
import statistics
import subprocess as sp
import sys
from collections import deque
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import Condition, Event, Thread
from time import monotonic, sleep

from bench.daemon import percentiles, stop
from tests.ssh_tunnel import isolated_server
from tests.test_daemon import visible
from ui.wire import Connection

SIZE = 4 * 1024 * 1024
KEYS = 40


class Line:
    """One direction. Bytes wait for the rate and then for the delay."""

    def __init__(self, source, target, rate, delay):
        self.source, self.target, self.rate, self.delay = source, target, rate, delay
        self.waiting, self.ready = deque(), Condition()
        Thread(target=self.take, daemon=True).start()
        Thread(target=self.give, daemon=True).start()

    def take(self):
        free = 0
        while True:
            try:
                data = self.source.recv(1448)
            except OSError:
                data = b""
            now = monotonic()
            free = max(free, now) + len(data) / self.rate
            with self.ready:
                self.waiting.append((free + self.delay, data))
                self.ready.notify()
            if not data:
                return
            # A short queue, as in a router. TCP slows down behind it.
            sleep(max(0, free - monotonic() - 0.05))

    def give(self):
        while True:
            with self.ready:
                self.ready.wait_for(lambda: self.waiting)
                due, data = self.waiting.popleft()
            sleep(max(0, due - monotonic()))
            try:
                if not data:
                    return self.target.shutdown(socket.SHUT_WR)
                self.target.sendall(data)
            except OSError:
                return


def until(what, check, seconds=30):
    deadline = monotonic() + seconds
    while not (value := check()):
        if monotonic() > deadline:
            raise TimeoutError(what)
        sleep(0.05)
    return value


def relay(listener, port, rate, delay):
    client = listener.accept()[0]
    server = socket.create_connection(("127.0.0.1", port))
    for end in (client, server):
        end.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    Line(client, server, rate, delay)
    Line(server, client, rate, delay)


def read(path, folder, name, ahead):
    """Take a file part by part, as the window does. Ask for the first ones at once."""
    reader = Connection(path)
    reader.socket.settimeout(60)
    reader.call("files")
    reader.call("open", folder=folder)
    reader.call("read", path=name, most=SIZE)
    ask = b'{"op":"next"}\n'
    reader.socket.sendall(ask * ahead)
    size, end = 0, False
    while not end:
        part = json.loads(reader.reader.readline())
        size += len(reader.reader.read(part["bytes"]))
        end = part["end"]
        if not end:
            reader.socket.sendall(ask)
    reader.close()
    assert size == SIZE


def count(frames, session, after, wanted=lambda _: True):
    """The number of characters on the first screen where it is as wanted."""
    deadline = monotonic() + 60
    while monotonic() < deadline:
        frame = frames.call("poll", id=session, after=after, delta=True, wait=1000)
        after = frame["seq"]
        if "lines" in frame and wanted(number := visible(frame).count("x")):
            return after, number
    raise TimeoutError("The terminal never showed what was typed")


def clear(terminal, frames, session):
    """Empty the line, so that every trial starts alike."""
    terminal.call("input", id=session, data=[0x15])
    count(frames, session, 0, lambda number: number == 0)


def echo(terminal, frames, session, done=None):
    """Milliseconds until each of some characters is on the screen."""
    times = []
    after, old = count(frames, session, 0)
    for i in range(KEYS):
        if done and done.is_set():
            break
        start = monotonic()
        # The answer comes while the other connection waits for the screen.
        key = {"op": "input", "id": session, "data": [ord("x")]}
        terminal.socket.sendall(json.dumps(key).encode() + b"\n")
        after, old = count(frames, session, after, lambda number, old=old: number > old)
        times.append((monotonic() - start) * 1000)
        assert "error" not in json.loads(terminal.reader.readline())
        sleep(0.05 + i % 7 / 50)
    return times


def report(label, times):
    if not times:
        return print(f"  {label:28}arrived before the first key")
    _, late, _, worst = percentiles(times)
    middle = statistics.median(times)
    print(f"  {label:28}{middle:7.0f}{late:7.0f}{worst:7.0f}  ({len(times)} keys)")


def measure(remote, folder, session, megabits, trip, ahead):
    rate, delay = megabits * 125_000, trip / 2000
    local = folder / f"local-{megabits}-{trip}-{ahead}"
    with isolated_server(remote) as (config, accept), socket.socket() as listener:
        text = re.sub(r"  (Local|Remote)Forward .*\n", "", config.read_text())
        port = re.search(r"Port (\d+)", text)[1]
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(30)
        new = str(listener.getsockname()[1])
        config.write_text(text.replace(port, new))
        known = config.parent / "known"
        known.write_text(known.read_text().replace(port, new))
        # The desktop compresses its tunnel too.
        argv = ["ssh", "-F", config, "-CN", "-L", f"{local}:{remote}", "workstation"]
        env = {"HOME": str(config.parent), "PATH": "/usr/bin:/bin"}
        ssh = sp.Popen(argv, env=env, stdin=sp.DEVNULL)
        try:
            relay(listener, int(port), rate, delay)
            with accept():
                until("tunnel", local.exists)
                line = f"{megabits} Mbit/s, {trip} ms, parts asked for at once: {ahead}"
                print(f"{line}: echo in ms, median, 95 %, worst")
                terminal = Connection(str(local))
                frames = Connection(str(local))
                for connection in (terminal, frames):
                    connection.socket.settimeout(60)
                terminal.call("claim", id=session)
                clear(terminal, frames, session)
                report("no file", echo(terminal, frames, session))
                for name in ("text", "random"):
                    done, took = Event(), []

                    def take(name=name, took=took, done=done):
                        start = monotonic()
                        read(str(local), str(folder), name, ahead)
                        took.append(monotonic() - start)
                        done.set()

                    clear(terminal, frames, session)
                    thread = Thread(target=take)
                    thread.start()
                    times = echo(terminal, frames, session, done)
                    thread.join()
                    report(f"4 MiB {name}, {took[0]:.1f} s", times)
                terminal.close()
                frames.close()
        finally:
            stop(ssh)


def main():
    programs = Path(sys.argv[1]).resolve()
    with TemporaryDirectory(dir=os.environ.get("TMPDIR")) as name:
        folder = Path(name).resolve()
        source = Path(__file__).resolve().parents[1] / "native-ui/src/editor.rs"
        text = source.read_bytes()
        (folder / "text").write_bytes((text * (SIZE // len(text) + 1))[:SIZE])
        (folder / "random").write_bytes(random.Random(1).randbytes(SIZE))
        remote = folder / "run/control"
        remote.parent.mkdir(mode=0o700)
        env = {"HOME": name, "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
        service = sp.Popen([programs / "gladtermd", remote], env=env, cwd=name)
        try:
            until("service", remote.exists)
            api = Connection(str(remote))
            argv = ["/bin/bash", "--norc", "--noprofile"]
            session = api.call("spawn", argv=argv, cwd=name, cols=80, rows=24)["id"]
            api.close()
            for megabits, trip in ((1, 40), (10, 40), (10, 200), (50, 20)):
                for ahead in (1, 4):
                    measure(remote, folder, session, megabits, trip, ahead)
        finally:
            stop(service)


if __name__ == "__main__":
    main()
