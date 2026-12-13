"""Private headless tmux / WezTerm mux / gladtermd experiment. Linux, no user config."""

import argparse
import json
import math
import os
import socket
import subprocess as sp
import tempfile
import time
from pathlib import Path

# Each PTY has its own Bash process. Signal an output burst by writing into a
# private FIFO, then wait on the actual PTY for the emulator's CPR before marking
# completion. No GUI is attached. stty raw disables line discipline transforms.
WORK = r"""
cd "$HOME" || exit 1
exec 3<"go$1"
stty raw -echo
echo $$ > "pid$1"
while read -r name <&3; do
    if [[ $name == measure ]]; then
        /usr/bin/python3 -S probe.py
        continue
    fi
    cat "$name"
    printf '\033[5;1HDONE-%s\033[6n' "$name"
    IFS= read -r -t 45 -d R answer
    printf '%sR' "$answer" > "$name$1.part"
    mv "$name$1.part" "$name$1"
done
"""

# One extra role for the last PTY in --latency mode. Time only the path
# PTY -> server parser -> PTY. No clipboard, CLI launches or GUI.
SENTINEL = r"""
import os
import time
with open("timings", "w") as out:
    while not os.path.exists("stop"):
        start = time.perf_counter_ns()
        os.write(1, b"\x1b[3;4H\x1b[6n")
        buf = b""
        while not buf.endswith(b"R"):
            buf += os.read(0, 64)
        assert buf == b"\x1b[3;4R"
        print(start, time.perf_counter_ns() - start, file=out, flush=True)
        time.sleep(0.005)
open("stopped", "w").close()
"""


def until(test):
    deadline = time.perf_counter() + 60
    while not test():
        if time.perf_counter() > deadline:
            raise TimeoutError(
                "PTY synchronization timed out, check installed mux versions"
            )
        time.sleep(0.005)


def pss(pid):
    for line in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines():
        if line.startswith("Pss:"):
            return int(line.split()[1])
    raise RuntimeError("Linux smaps_rollup unavailable")


def cpu(pid):
    stat = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(stat[11]) + int(stat[12])) / os.sysconf("SC_CLK_TCK")


def sample(pid, children):
    proc = Path(f"/proc/{pid}")
    return {
        "daemon_pss_mib": round(pss(pid) / 1024, 2),
        "shells_pss_mib": round(sum(map(pss, children)) / 1024, 2),
        "threads": len(list((proc / "task").iterdir())),
        "fds": len(list((proc / "fd").iterdir())),
    }


def latency_probe(home, gates):
    (home / "probe.py").write_text(SENTINEL)
    os.write(gates[-1], b"measure\n")
    timings = home / "timings"
    until(lambda: timings.exists() and timings.stat().st_size)
    time.sleep(1.0)
    start = time.perf_counter_ns()
    for fd in gates[:-1]:
        os.write(fd, b"lines\n")
    until(lambda: all((home / f"lines{i}").exists() for i in range(len(gates) - 1)))
    stop = time.perf_counter_ns()
    (home / "stop").touch()
    until((home / "stopped").exists)
    data = [tuple(map(int, row.split())) for row in timings.read_text().splitlines()]
    for phase, lo, hi in (("idle", 0, start), ("busy", start, stop)):
        samples = sorted(dt / 1e6 for t, dt in data if lo <= t < hi)
        pct = [
            round(samples[math.ceil(q * len(samples)) - 1], 3)
            for q in (0.5, 0.95, 0.99, 1)
        ]
        print(f"{phase} samples={len(samples)} CPR_ms p50/p95/p99/max={pct}")


def request(endpoint, **args):
    with socket.socket(socket.AF_UNIX) as sock:
        sock.settimeout(8)
        sock.connect(endpoint)
        sock.sendall(json.dumps(args).encode() + b"\n")
        with sock.makefile("rb") as reader:
            return json.loads(reader.readline())


def experiment(mux, n, rows, home, latency):
    endpoint = str(home / "sock")
    env = {
        "HOME": str(home),
        "PATH": os.defpath,
        "XDG_RUNTIME_DIR": str(home),
        "LANG": "C.UTF-8",
        "SHELL": "/bin/bash",
        "TERM": "xterm-256color",
    }
    options = {"cwd": home, "env": env, "stdin": sp.DEVNULL}
    if mux == "tmux":
        conf = home / "tmux.conf"
        conf.write_text("set -g history-limit 1000\n")
        cli = ["tmux", "-S", endpoint, "-f", str(conf)]
    elif mux == "wezterm":
        env["WEZTERM_UNIX_SOCKET"] = endpoint
        cli = ["wezterm", "--skip-config", "cli", "--no-auto-start"]

    def call(*args):
        return sp.check_output(cli + list(args), **options, timeout=8).decode().strip()

    def screen(i):
        if mux == "tmux":
            return call("capture-pane", "-p", "-t", f"bench:{i}")
        if mux == "gladtermd":
            frame = request(endpoint, op="poll", id=i + 1, after=0, wait=0)
            assert (frame["cols"], frame["rows"]) == (100, 30)
            return "\n".join("".join(run[1] for run in line) for line in frame["lines"])
        return call("get-text", "--pane-id", str(i))

    def cmd(i):
        return ["/bin/bash", "--noprofile", "--norc", str(home / "work.sh"), str(i)]

    (home / "work.sh").write_text(WORK)
    (home / "redraw").write_bytes((b"\x1b[2;1H" + b"m" * 74) * rows)
    (home / "lines").write_bytes((b"x" * 78 + b"\r\n") * rows)
    gates = []
    server = None
    try:
        for i in range(n):
            fifo = home / f"go{i}"
            os.mkfifo(fifo)
            gates.append(os.open(fifo, os.O_RDWR))
        start = time.perf_counter()
        if mux == "tmux":
            pid = int(
                call(
                    "new-session",
                    "-d",
                    "-s",
                    "bench",
                    "-x",
                    "100",
                    "-y",
                    "30",
                    "-P",
                    "-F",
                    "#{pid}",
                    *cmd(0),
                )
            )
        elif mux == "gladtermd":
            binary = Path(__file__).resolve().parents[2] / "target/release/gladtermd"
            server = sp.Popen([str(binary), endpoint], **options)
            pid = server.pid
            until(Path(endpoint).is_socket)
        else:
            conf = home / "config.lua"
            conf.write_text(
                "return {initial_cols=100, initial_rows=30, scrollback_lines=1000, "
                'unix_domains={{name="bench",socket_path=os.getenv("WEZTERM_UNIX_SOCKET")}}}'
            )
            server = sp.Popen(
                ["wezterm-mux-server", "--config-file", str(conf), "--", *cmd(0)],
                **options,
            )
            pid = server.pid
        for i in range(n):
            if mux == "gladtermd":
                result = request(endpoint, op="spawn", cols=100, rows=30, argv=cmd(i))
                assert result["id"] == i + 1, result
            elif i:
                if mux == "tmux":
                    call("new-window", "-d", "-t", f"bench:{i}", *cmd(i))
                else:
                    call("spawn", "--window-id", "0", "--", *cmd(i))
            until(
                lambda i=i: (
                    (home / f"pid{i}").exists() and (home / f"pid{i}").stat().st_size
                )
            )
            if i + 1 in (1, n):
                children = [int((home / f"pid{j}").read_text()) for j in range(i + 1)]
                print(
                    f"{mux} PTYs={i + 1} cli_setup_s={time.perf_counter() - start:.3f}",
                    sample(pid, children),
                    flush=True,
                )
        if mux == "tmux":
            assert set(
                call(
                    "list-panes",
                    "-a",
                    "-F",
                    "#{pane_width}x#{pane_height}/#{history_limit}",
                ).splitlines()
            ) == {"100x30/1000"}
        elif mux == "wezterm":
            panes = json.loads(call("list", "--format", "json"))
            assert len(panes) == n and all(
                (p["size"]["cols"], p["size"]["rows"]) == (100, 30) for p in panes
            )
        if latency:
            return latency_probe(home, gates)
        c0 = cpu(pid)
        time.sleep(2)
        print(f"idle_2s_cpu_s={cpu(pid) - c0:.2f}", flush=True)
        for stage in ("redraw", "lines"):
            done = [home / f"{stage}{i}" for i in range(n)]
            c0 = cpu(pid)
            start = time.perf_counter()
            for fd in gates:
                os.write(fd, (stage + "\n").encode())
            until(lambda done=done: all(d.exists() for d in done))
            elapsed = time.perf_counter() - start
            used = cpu(pid) - c0
            replies = {d.read_bytes() for d in done}
            assert replies == {f"\x1b[5;{len(stage) + 6}R".encode()}, replies
            print(
                f"{stage} {n * rows * 80 / 2**20:.2f}MiB wall_s={elapsed:.3f} "
                f"daemon_cpu_s={used:.2f} CPR={replies}",
                sample(pid, children),
                flush=True,
            )
            for i in range(n):
                assert f"DONE-{stage}" in screen(i), f"pane {i} did not retain marker"
    finally:
        if mux == "tmux":
            sp.run(cli + ["kill-server"], check=False, **options, stderr=sp.DEVNULL)
        elif server:
            server.terminate()
            server.wait(timeout=5)
        for fd in gates:
            os.close(fd)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--count", type=int, default=50)
    parser.add_argument("--rows", type=int, default=13107)
    parser.add_argument(
        "--latency", action="store_true", help="reserve the last PTY for CPR timings"
    )
    choices = ["tmux", "wezterm", "gladtermd"]
    parser.add_argument("--mux", choices=choices, nargs="+", default=choices)
    args = parser.parse_args()
    for mux in args.mux:
        with tempfile.TemporaryDirectory(prefix="mux-", dir="/tmp") as workdir:
            experiment(mux, args.count, args.rows, Path(workdir), args.latency)
