"""Measure command start to exit for two observers, with no CLI or model."""

import json
import shlex
import statistics
import subprocess as sp
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ADAPTER = HERE.parents[1] / "target/release/gladterm-claude"
WARMUP = 5
N = 100


def measure(directory):
    sock = directory / "viewer.sock"
    env = {
        "HOME": str(directory),
        "LANG": "C.UTF-8",
        "PATH": "/usr/bin:/bin",
        "GLADTERM_CLAUDE_SOCKET": str(sock),
    }
    log = directory / "events.jsonl"
    log.touch(mode=0o600)
    config = json.loads(
        sp.check_output(["/usr/bin/python3", "-I", "-B", HERE / "settings.py"])
    )
    commands = [
        config["hooks"]["MessageDisplay"][0]["hooks"][0]["command"],
        shlex.join([str(ADAPTER), "--hook", str(log)]),
    ]
    delta = "中文 and emoji 😀\n" * 24
    samples = {cmd: [] for cmd in commands}
    with sp.Popen(
        ["/usr/bin/python3", "-I", "-B", HERE / "listen.py", directory], env=env
    ) as server:
        try:
            until = time.monotonic() + 4
            while not sock.is_socket():
                if time.monotonic() > until:
                    raise TimeoutError("Test listener did not start")
                time.sleep(0.01)
            for i in range(WARMUP + N):
                batch = json.dumps(
                    {
                        "hook_event_name": "MessageDisplay",
                        "session_id": "fixture",
                        "message_id": "one",
                        "index": i,
                        "delta": delta,
                        "final": i == WARMUP + N - 1,
                    },
                    ensure_ascii=False,
                ).encode()
                for cmd in commands[:: (-1 if i % 2 else 1)]:
                    start = time.perf_counter_ns()
                    result = sp.run(
                        ["/bin/bash", "-c", cmd],
                        input=batch,
                        cwd=directory,
                        env=env,
                        capture_output=True,
                        check=True,
                        timeout=3,
                    )
                    elapsed = (time.perf_counter_ns() - start) / 1e6
                    assert not result.stdout
                    if i >= WARMUP:
                        samples[cmd].append(elapsed)
            previous = directory / "events"
            until = time.monotonic() + 2
            while previous.read_bytes().count(b"\n") != WARMUP + N:
                if time.monotonic() > until:
                    raise TimeoutError("Incomplete socket log")
                time.sleep(0.01)
        finally:
            server.terminate()

    rows = [json.loads(row) for row in log.read_bytes().splitlines()]
    assert rows == [json.loads(row) for row in previous.read_bytes().splitlines()]
    assert [r["index"] for r in rows] == list(range(WARMUP + N))
    assert all(r["delta"] == delta for r in rows)
    print(f"{N} calls per observer, {len(delta.encode())} bytes of display text")
    for name, times in zip(["jq + socat", "Rust"], samples.values(), strict=True):
        print(
            f"{name}: p50 {statistics.median(times):.3f} ms, p95 {sorted(times)[94]:.3f} ms"
        )


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir="/tmp") as work:
        measure(Path(work))
