"""Measure the optional Chat functions in 50 pairs of otherwise idle Bash PTYs."""

import shlex
import subprocess
import tempfile
from contextlib import closing
from pathlib import Path
from statistics import median
from time import monotonic, sleep

from daemon import Client, cpu_ms, memory, report

ROOT = Path(__file__).resolve().parents[1]


def sample(client, folder):
    groups = {"plain": [], "chat": []}
    script = shlex.quote(str(ROOT / "shell/gladterm-chat.sh"))
    for name in groups:
        source = f"source {script}\n" if name == "chat" else ""
        check = "" if name == "chat" else "! "
        (folder / name).write_text(
            source + check + "declare -F claude codex >/dev/null && PS1='bench> '"
        )
    for _ in range(50):
        for name, sessions in groups.items():
            argv = ["/bin/bash", "--noprofile", "--rcfile", name, "-i"]
            sessions.append(client.call(op="spawn", argv=argv, cols=100, rows=40))
    for sessions in groups.values():
        for row in sessions:
            client.see(row["id"], "bench>")
    assert len(client.call(op="list")["sessions"]) == 100
    sleep(0.5)
    times = {s["pid"]: cpu_ms(s["pid"]) for group in groups.values() for s in group}
    sleep(3)
    for name, sessions in groups.items():
        pids = [s["pid"] for s in sessions]
        assert all(
            not Path(f"/proc/{p}/task/{p}/children").read_text().strip() for p in pids
        )
        pss = [memory(p)["Pss"] for p in pids]
        report(
            name,
            shells=len(pss),
            total_kib=sum(pss),
            median_kib=median(pss),
            idle_cpu_ms=round(sum(cpu_ms(p) - times[p] for p in pids), 2),
        )


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as home:
        path = Path(home) / "control"
        env = {"HOME": home, "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"}
        with subprocess.Popen(
            [ROOT / "target/release/gladtermd", path], env=env, cwd=home
        ) as server:
            try:
                start = monotonic()
                while not path.exists():
                    if server.poll() is not None or monotonic() - start > 5:
                        raise RuntimeError("Could not start the private service")
                    sleep(0.02)
                with closing(Client(path)) as client:
                    sample(client, Path(home))
            finally:
                server.terminate()
