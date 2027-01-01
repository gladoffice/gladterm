#!/usr/bin/python3
"""One private native window, real tabs, PTYs, foreground typing and hidden output."""

import argparse
import json
import os
import sys
from contextlib import closing
from pathlib import Path
from time import monotonic as now
from time import sleep

import private
from daemon import Client, cpu_ms, memory, picture, report, resources, wait_until
from desktop import ROOT, controls, fit, keyboard, process, until, xdo
from engines import has_ghostty
from gui import cpu

HOME = Path.home()
PAINTERS = 12


def paint():
    frames = [picture(i) for i in range(120)]
    print("painter-ready", flush=True)
    while not (HOME / "go").exists():
        sleep(0.02)
    start = now()
    count = 0
    while not (HOME / "done").exists():
        sys.stdout.buffer.write(frames[count % len(frames)])
        sys.stdout.buffer.flush()
        count += 1
        wait_until(start + count / 30)
    print(f"\x1b[999;1Hdone/{count}\x1b[K", end="", flush=True)


def exercise(api, server, gui, count, win, press, styles):
    import gi

    gi.require_version("Gdk", "3.0")
    from gi.repository import Gdk

    root = Gdk.get_default_root_window()
    xdo("mousemove", "1400", "990")

    def grab():
        return Gdk.pixbuf_get_from_window(root, 0, 60, 170, 80).get_pixels()

    def sessions():
        return {s["id"]: s for s in api.call(op="list")["sessions"]}

    def type_keys(label):
        before = cpu_ms(gui)
        keyboard(label, press, grab)
        report(label + "-cpu", gui_ms=round(cpu_ms(gui) - before, 2))

    def change(shortcut, target):
        xdo("key", shortcut)
        until(lambda: xdo("getwindowname", win) == f"GladTerm · Session {target}")

    def check(n):
        """Every tab has the size and the content that the results claim."""
        frame = api.poll(n)
        assert (frame["cols"], frame["rows"]) == (100, 40), (
            n,
            frame["cols"],
            frame["rows"],
        )
        assert not styles or sum(map(len, frame["lines"])) >= 3744, n

    def sample(label, n):
        # Allow one outstanding poll and the idle delta base to expire.
        sleep(3.25 if styles else 1.25)
        entries = sessions()
        assert sum(s["controlled"] for s in entries.values()) == n
        pids = {i: s["pid"] for i, s in entries.items() if not s["exit"]}
        before = cpu_ms(gui), cpu_ms(server)
        start = now()
        sleep(2)
        seconds = now() - start
        report(
            label,
            tabs=n,
            gui_threads=len(os.listdir(f"/proc/{gui}/task")),
            gui_fd=len(os.listdir(f"/proc/{gui}/fd")),
            gui_pss_kib=memory(gui)["Pss"],
            idle_pct=[
                round((cpu_ms(pid) - t) / seconds / 10, 2)
                for pid, t in zip((gui, server), before)
            ],
            **resources(server, pids),
        )

    api.see(1, "ready>")
    sleep(1)
    fit(api, 1, win)
    check(1)
    sample("idle", 1)
    if not styles:
        type_keys("one")
    for n in range(2, count + 1):
        change("ctrl+shift+t", n)
        api.see(n, "ready>")
        until(lambda n=n: api.poll(n)["rows"] == 40)
        check(n)
        if n in (50, count):
            sample("idle", n)
    for n in range(1, count + 1):
        check(n)
    if styles:
        change("ctrl+Page_Down", 1)
        xdo("type", "echo $((7*11))")
        xdo("key", "Return")
        api.see(1, "77")
        return
    type_keys("many")

    # Replace the first twelve Bash processes via their own keyboard, keeping
    # their PIDs and control streams. No other client is allowed to write.
    for i in range(1, PAINTERS + 1):
        change("ctrl+Page_Down", i)
        sleep(0.1)
        xdo("type", "exec ./paint")
        xdo("key", "Return")
        api.see(i, "painter-ready")
    change("ctrl+Page_Down", PAINTERS + 1)
    sleep(1.25)
    entries = sessions()
    jobs = [entries[i]["pid"] for i in range(1, PAINTERS + 1)]
    start = now()
    processes = [gui, server, *jobs]
    before = [cpu(pid) for pid in processes]
    (HOME / "go").touch()
    keyboard("hidden-load", press, grab)
    elapsed = now() - start
    usage = [
        round(100 * (cpu(pid) - t) / elapsed, 2) for pid, t in zip(processes, before)
    ]
    (HOME / "done").touch()
    until(
        lambda: all(
            s["exit"] is not None for i, s in sessions().items() if i <= PAINTERS
        )
    )
    counts = []
    for i in range(1, PAINTERS + 1):
        line = "".join(run[1] for run in api.poll(i)["lines"][-1])
        counts.append(int(line.split("done/")[1].strip()))
    report(
        "hidden",
        seconds=round(elapsed, 2),
        min_frames=min(counts),
        max_frames=max(counts),
        gui_pct=usage[0],
        daemon_pct=usage[1],
        cli_pct=round(sum(usage[2:]), 2),
    )
    for i in range(PAINTERS + 1, 1, -1):
        change("ctrl+Page_Up", i - 1)
    for i in range(2, count + 1):
        change("ctrl+shift+w", i)
    sample("detached", 1)
    xdo("type", "echo $((7*11))")
    xdo("key", "Return")
    api.see(count, "77")
    assert len(sessions()) == count
    report("remaining-shell", id=count)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--daemon", type=Path, default=ROOT / "target/release/gladtermd"
    )
    parser.add_argument(
        "--ui", type=Path, default=ROOT / "native-ui/target/release/gladterm-ui"
    )
    parser.add_argument("--tabs", type=int, default=100, choices=(50, 100))
    parser.add_argument(
        "--styles",
        action="store_true",
        help="Measure retained frames with 3744 colored runs per tab",
    )
    args = parser.parse_args()
    sock = HOME / "control"
    config = HOME / ".config/gladterm"
    config.mkdir(parents=True)
    engine = os.environ["GLADTERM_ENGINE"]
    settings = {"close_tab": "keep", "close_window": "keep", "terminal_engine": engine}
    (config / "settings.json").write_text(json.dumps(settings))
    (config / "startup.lua").write_text("""
env.PS1 = "ready> "
argv = {"/bin/bash","--noprofile","--norc","-i"}
""")
    if args.styles:
        (config / "startup.lua").write_text("""
env.PS1 = "ready> "
argv = {"/bin/bash","--noprofile","--rcfile",os.getenv("HOME") .. "/init","-i"}
""")
        row = "\x1b[31mA\x1b[32mA" * 48
        image = "".join(f"\x1b[{i};1H{row}" for i in range(2, 41))
        (HOME / "init").write_text(
            f"PS1='ready> '\nprintf '%s' '{image}\x1b[0m\x1b[H'\n"
        )
    if engine == "libghostty" and not has_ghostty(args.daemon.resolve()):
        sys.exit(f"{args.daemon} was built without Ghostty")
    script = HOME / "paint"
    script.symlink_to(Path(__file__).resolve())
    report(
        "config",
        daemon=str(args.daemon),
        engine=engine,
        ui=str(args.ui),
        cpus=sorted(os.sched_getaffinity(0)),
        styles=args.styles,
    )
    with process(args.daemon.resolve(), "--engine", engine, sock, cwd=HOME) as server:
        until(sock.exists)
        with closing(Client(sock)) as api:
            sid = api.call(op="spawn", argv=[], cols=100, rows=40)["id"]
            with (
                process(args.ui.resolve(), sock, str(sid), cwd=HOME) as gui,
                controls() as (win, press, _, _),
            ):
                exercise(api, server, gui, args.tabs, win, press, args.styles)
                # Last, because asking starts worker threads in the service.
                used = {api.engine(s["id"]) for s in api.call(op="list")["sessions"]}
                assert used == {engine}, used


if __name__ == "__main__":
    if Path(sys.argv[0]).name == "paint":
        paint()
    else:
        private.require()
        main()
