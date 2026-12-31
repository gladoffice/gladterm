#!/usr/bin/python3
"""Measure repeated GPUI window handoffs without launching more shells."""

import argparse
import os
import sys
from contextlib import closing
from pathlib import Path
from statistics import median
from time import monotonic, sleep

from daemon import cpu_ms, memory, report, resources
from gui import process

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "native-ui/tests"))
from automation import APP, HOME, panes
from crash import shell, window
from flow import (
    Connection,
    child_window,
    count,
    drag_to_new_window,
    title,
    visible_windows,
    wait,
    x,
)
from sessions import close_window
from workspace import send

from tests.processes import listens

# The test runner makes XDG_RUNTIME_DIR equal to its disposable HOME.
RUNTIME = HOME / f"gladterm-{os.getuid()}"


def exercise(api, server, main, pids, cycles):
    gui = int(x("getwindowpid", main))
    endpoints = RUNTIME / "windows"
    previous = set()

    def sockets():
        return {int(path.name) for path in endpoints.iterdir() if path.is_socket()}

    def sessions():
        return {s["id"]: s for s in api.call("list")["sessions"]}

    def owners():
        return {i for i, s in sessions().items() if s["controlled"]}

    def sample(phase, settle=2):
        # Let any outstanding terminal poll and the last paint finish.
        sleep(settle)
        processes = [gui, server, *pids.values()]
        before = list(map(cpu_ms, processes))
        start = monotonic()
        sleep(3)
        elapsed = monotonic() - start
        idle = [
            round((cpu_ms(pid) - t) / elapsed / 10, 2)
            for pid, t in zip(processes, before)
        ]
        children = {
            int(pid)
            for parent in (gui, server)
            for path in Path(f"/proc/{parent}/task").glob("*/children")
            for pid in path.read_text().split()
        }
        assert children == set(pids.values())
        gui_mem = memory(gui)
        report(
            phase,
            windows=len(visible_windows(main)),
            control_sockets=len(sockets()),
            controlled=len(owners()),
            shells=len(children),
            gui_pss_kib=gui_mem["Pss"],
            gui_anon_kib=gui_mem["Pss_Anon"],
            gui_shmem_kib=gui_mem["Pss_Shmem"],
            gui_file_kib=gui_mem["Pss_File"],
            gui_rss_kib=gui_mem["Rss"],
            gui_threads=len(os.listdir(f"/proc/{gui}/task")),
            gui_fd=len(os.listdir(f"/proc/{gui}/fd")),
            gui_idle_pct=idle[0],
            daemon_idle_pct=idle[1],
            shells_idle_pct=sum(idle[2:]),
            **resources(server, pids),
        )

    title(main, "Session 1")
    assert sockets() == {gui}
    # Software Vulkan can still be compiling shaders after mapping the window.
    sample("start", settle=8)
    send("seq 1 5000")

    def full_history():
        frame = api.call("poll", id=1, after=0, wait=0)
        return frame["history"] == 4000 and "bracketed" in frame["modes"]

    wait("first shell with full scrollback", full_history)
    sample("full scrollback")
    times = []
    for n in range(1, cycles + 1):
        start = monotonic()
        x("key", "ctrl+shift+o")
        title(main, "Sessions")
        x("key", "End", "Return")
        title(main, "Session 2")
        wait("both controllers", lambda: owners() == {1, 2})
        drag_to_new_window(260, 26, tabs=2)
        child = child_window(main, "Session 2")
        assert x("getwindowname", main) == "GladTerm · Session 1"
        (endpoint,) = sockets() - {gui}
        assert endpoint not in previous and panes(endpoint)[0]["session"] == 2
        previous.add(endpoint)
        # The color changes only if the existing Bash still has its function
        # and counter, the moved tab receives the keys and GPUI paints the reply.
        if n == 1:
            # Clear scrollback as well so each cycle leaves the same workload.
            send(
                r"mark(){ printf '\e[H\e[2J\e[3J\e[48;2;70;90;%dm              \e[0m\n' $((++n%256)); }"
            )
        send("mark")
        wait(
            "same Bash painted",
            lambda n=n: count((70, 90, n % 256), (0, 53, 200, 105)) > 500,
        )
        assert api.call("poll", id=2, after=0, wait=0)["history"] == 0
        if n == 1:
            sample("two windows")
        x("key", "ctrl+comma")
        title(child, "Settings")
        if n == 1:
            sample("two windows and Settings")
        x("key", "Escape")
        wait(
            "Settings closed",
            lambda child=child: set(visible_windows(main)) == {main, child},
        )
        x("windowfocus", child)
        close_window(child)
        title(child, "Close window")
        x("key", "Return")  # Keep running
        wait("only main", lambda: visible_windows(main) == [main])
        wait("controller released", lambda: owners() == {1})
        # Inspect the directory before any CLI discovery can clear stale sockets.
        wait("child control socket removed", lambda: sockets() == {gui})
        x("windowfocus", main)
        title(main, "Session 1")
        assert {k: s["pid"] for k, s in sessions().items()} == pids
        x("key", "ctrl+shift+o")
        title(main, "Sessions")
        x("key", "Escape")
        title(main, "Session 1")
        if n > 1:
            times.append(monotonic() - start)
        if n in (1, 10, cycles // 2, cycles):
            assert full_history()
            sample(f"after {n}")
    close_window(main)
    title(main, "Close window")
    x("key", "Return")
    wait("last controller released", lambda: not owners())
    wait("last control socket removed", lambda: not sockets())
    assert {k: s["pid"] for k, s in sessions().items()} == pids
    report(
        "driver",
        cycles=cycles,
        warm_cycle_median_s=round(median(times), 3) if times else None,
        control_sockets=len(sockets()),
        shells=len(pids),
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        sys.exit("Run via native-ui/tests/run.sh on a private display.")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cycles", type=int, default=100)
    args = parser.parse_args()
    if args.cycles < 1:
        parser.error("--cycles must be positive")
    # Use the normal local launcher to include workspace control sockets.
    control = RUNTIME / "control"
    with process(
        APP, "serve", "--engine", os.environ["GLADTERM_ENGINE"], cwd=HOME
    ) as daemon:
        wait("private service", lambda: listens(control))
        with closing(Connection(str(control))) as api:
            pids = {i: shell(api)["pid"] for i in (1, 2)}
            with window(1, cli=[APP]) as wid:
                exercise(api, daemon, wid, pids, args.cycles)
