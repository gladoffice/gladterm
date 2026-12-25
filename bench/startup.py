"""Time a real Bash prompt, with the old Python idea as a benchmark-only control."""

import os
from pathlib import Path
from time import monotonic, sleep

from daemon import percentiles, report
from engines import server

BINARY = Path(__file__).resolve().parents[1] / "target/release/gladtermd"
SHELL = ["/bin/bash", "--noprofile", "--norc", "-i"]
PYTHON = """
import os, signal, sys
path, *argv = sys.argv[1:]
scope = dict(__name__="__main__", __file__=path, argv=argv)
with open(path, "rb") as source:
    exec(compile(source.read(), path, "exec"), scope)
argv = scope["argv"]
sys.stdout.flush()
sys.stderr.flush()
signal.signal(signal.SIGPIPE, signal.SIG_DFL)
signal.signal(signal.SIGXFSZ, signal.SIG_DFL)
os.execvp(argv[0], argv)
"""


def measure(engine):
    results = {"plain": [], "rust": [], "lua": [], "python": []}
    launcher = BINARY.parent / "examples/startup"
    with (
        server(BINARY, engine) as (base, _, home),
        server(BINARY, engine, startup=launcher) as (native, _, _),
    ):
        script = home / ".config/gladterm/startup.lua"
        script.parent.mkdir(parents=True)
        comparison = script.with_suffix(".py")
        comparison.write_text('import os\nos.environ["PS1"] = "ready> "\n')
        python = ["/usr/bin/python3", "-I", "-B", "-c", PYTHON, str(comparison), *SHELL]
        for i in range(22):
            for mode in (*results, *reversed(results)):
                client = native if mode == "rust" else base
                if mode == "lua":
                    script.write_text('env.PS1 = "ready> "\n')
                else:
                    script.unlink(missing_ok=True)
                prompt = "bench>" if mode == "plain" else "ready>"
                argv = python if mode == "python" else SHELL
                start = monotonic()
                job = client.call(op="spawn", argv=argv, cols=100, rows=40)
                client.see(job["id"], prompt)
                elapsed = (monotonic() - start) * 1000
                if i >= 2:
                    results[mode].append(elapsed)
                client.call(op="close", id=job["id"])
                deadline = monotonic() + 3
                while Path(f"/proc/{job['pid']}").exists():
                    if monotonic() > deadline:
                        raise TimeoutError("Bash not reaped after close")
                    sleep(0.002)
    for mode, samples in results.items():
        report(
            mode, engine=engine, n=len(samples), p50_p95_p99_max_ms=percentiles(samples)
        )


if __name__ == "__main__":
    report("start", load=os.getloadavg(), cores=sorted(os.sched_getaffinity(0)))
    measure("alacritty")
    measure("libghostty")
