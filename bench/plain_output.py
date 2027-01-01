#!/usr/bin/python3
"""Compare the plain text speed of release builds of gladtermd. See daemon.md.

bench/plain_output.py BEFORE AFTER...
"""

import statistics
import sys
from contextlib import ExitStack
from pathlib import Path

import daemon as bench
from engines import readers, server, urls, write_and_wait

ROUNDS = 20
WORKLOADS = {
    "ascii": "".join("\r\n" + urls(i) for i in range(16_000)),
    "chinese": "".join(f"\r\n{i:06d}{'任务完成' * 9}.." for i in range(16_000)),
    "colors": "".join(
        "\r\n" + "".join(f"\x1b[3{(i + n) % 7 + 1}m{i:06d}.." for n in range(10)) + "\x1b[0m"
        for i in range(16_000)
    ),
}


def main():
    binaries = sys.argv[1:]
    if len(binaries) < 2:
        sys.exit(__doc__)
    with ExitStack() as stack:
        servers = []
        for binary in binaries:
            # The service starts in a folder of its own.
            c, pid, home = stack.enter_context(server(Path(binary).resolve(), "alacritty"))
            sessions = bench.spawn(c, pid, 1, idle=False)
            readers(c, sessions, home)
            servers.append((c, pid, home, sessions))
        for name, text in WORKLOADS.items():
            costs = [[] for _ in binaries]
            for _, _, home, _ in servers:
                (home / name).write_text(text, newline="")
            for i in range(ROUNDS + 2):
                # Alternate the order. The first two rounds fill the scrollback.
                turns = list(zip(servers, costs))
                for (c, pid, home, sessions), cost in reversed(turns) if i % 2 else turns:
                    result = write_and_wait(c, pid, home, name, sessions)
                    if i >= 2:
                        cost.append(result)
            for binary, cost in zip(binaries, costs):
                times = {
                    key: [round(q, 1) for q in statistics.quantiles([r[key] for r in cost])]
                    for key in ("daemon_ms", "wall_ms")
                }
                bench.report(name, binary=binary, bytes=cost[0]["bytes"], quartiles=times)


if __name__ == "__main__":
    main()
