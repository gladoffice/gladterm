#!/usr/bin/python3
"""Compare two local daemons with separate CPU affinity for each source of load."""

import argparse
import os
from contextlib import ExitStack
from pathlib import Path

import daemon as bench
from engines import server


def waiting(pid):
    # Time in which the main thread could run but waited for a CPU. Excludes PTY
    # and socket sleeps. In the daemon this thread serves all PTYs.
    return int(Path(f"/proc/{pid}/schedstat").read_text().split()[1]) / 1e6


def compare(args):
    daemon, front, driver, writers = args.cpus
    if len(set(args.cpus)) != 4 or not set(args.cpus) <= os.sched_getaffinity(0):
        raise SystemExit("Pass four distinct available CPU numbers with --cpus")
    if not 0 < args.painters < args.sessions:
        raise SystemExit("Use at least one painter and leave a foreground Bash")
    with ExitStack() as stack:
        runs = []
        for label, binary in (("A", args.before), ("B", args.after)):
            c, pid, _ = stack.enter_context(server(binary.resolve(), "alacritty"))
            sessions = bench.spawn(c, pid, args.sessions, idle=False)
            keys = list(sessions)
            painters = keys[-args.painters :]
            bench.painters(c, painters)
            # Also the workers that exist by now. Later ones inherit it.
            for task in Path(f"/proc/{pid}/task").iterdir():
                os.sched_setaffinity(int(task.name), {daemon})
            os.sched_setaffinity(sessions[keys[0]], {front})
            for sid in painters:
                os.sched_setaffinity(sessions[sid], {writers})
            runs.append((label, c, pid, sessions, painters))
            bench.report(
                "ready",
                label=label,
                binary=str(binary),
                sessions=args.sessions,
                painters=args.painters,
                cpus=args.cpus,
                **bench.resources(pid, sessions),
            )

        os.sched_setaffinity(0, {driver})
        for mode in args.modes:
            # One live producer group at a time, then swap the order.
            for index in (0, 1, 1, 0):
                label, c, pid, sessions, painters = runs[index]
                bench.report("trial", label=label, load=os.getloadavg())
                tasks = {
                    "daemon": pid,
                    "bash": next(iter(sessions.values())),
                    "driver": os.getpid(),
                }
                before = {name: waiting(task) for name, task in tasks.items()}
                bench.measure(
                    c, pid, sessions, mode, () if mode == "quiet" else painters
                )
                bench.report(
                    "main_thread_runqueue_ms",
                    **{
                        name: round(waiting(task) - before[name], 2)
                        for name, task in tasks.items()
                    },
                )
        for _, c, pid, sessions, _ in runs:
            bench.reap(c, pid, sessions)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument(
        "--cpus",
        type=int,
        nargs=4,
        required=True,
        metavar=("DAEMON", "BASH", "DRIVER", "PAINTERS"),
    )
    parser.add_argument("--sessions", type=int, choices=[50, 100], default=50)
    parser.add_argument("--painters", type=int, default=12)
    parser.add_argument(
        "--modes",
        nargs="+",
        choices=["quiet", "hidden", "phased", "saturated"],
        default=["quiet", "hidden", "phased", "saturated"],
    )
    compare(parser.parse_args())
