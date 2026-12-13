"""Measure repeated scrollback eviction and height changes against private daemons."""

import os
import subprocess as sp
import sys
import tempfile
import time
from pathlib import Path

from compare import cpu, pss, request, until

# Establish the same terminal state after each cycle. Child receives commands
# through the PTY, and only marks a burst complete after the parser answers.
CHILD = r"""
import os
from pathlib import Path
import tty

tty.setraw(0)
Path("ready").touch()
block = b"\x1b[3J\x1b[H" + b"x\r\n" * 1030
while os.read(0, 1) == b"g":
    for _ in range(300):
        os.write(1, block)
    os.write(1, b"complete\x1b[6n")
    answer = b""
    while not answer.endswith(b"R"):
        answer += os.read(0, 64)
    assert answer == b"\x1b[30;9R", answer
    Path("done").touch()
"""


def churn(binary, home):
    socket = str(home / "sock")
    server = sp.Popen(
        [str(binary), socket], cwd=home, env={"HOME": str(home), "PATH": os.defpath}
    )
    try:
        until(Path(socket).is_socket)
        session = request(
            socket,
            op="spawn",
            cols=100,
            rows=30,
            argv=["/usr/bin/python3", "-S", "-c", CHILD],
        )
        until((home / "ready").exists)

        def call(**kw):
            return request(socket, id=session["id"], **kw)

        before = cpu(server.pid)
        assert call(op="input", data=[ord("g")])["ok"]
        until((home / "done").exists)
        clear_cpu = cpu(server.pid) - before
        frame = call(op="poll", after=0, wait=0)
        assert frame["history"] == 1000 and frame["lines"][-1][0][1] == "complete"
        initial = pss(server.pid)
        before = cpu(server.pid)
        latencies = []
        for _ in range(500):
            t0 = time.perf_counter_ns()
            for rows in (80, 30):
                assert call(op="resize", cols=100, rows=rows)["ok"]
            latencies.append((time.perf_counter_ns() - t0) / 1e6)
        resize_cpu = cpu(server.pid) - before
        resized = call(op="poll", after=0, wait=0)
        assert (
            resized["lines"] == frame["lines"]
            and resized["history"] == frame["history"]
        )
        print(
            f"{binary.name} clear_cpu={clear_cpu:.2f}s resize_cpu={resize_cpu:.2f}s "
            f"resize_pair_p95={sorted(latencies)[474]:.3f}ms "
            f"pss_kib={initial}->{pss(server.pid)}"
        )
    finally:
        server.terminate()
        server.wait(timeout=5)


if __name__ == "__main__":
    for name in sys.argv[1:]:
        with tempfile.TemporaryDirectory(prefix="churn-", dir="/tmp") as workdir:
            churn(Path(name).resolve(), Path(workdir))
