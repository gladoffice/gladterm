#!/usr/bin/python3
"""Measure GladTerm in a private wlroots compositor. No inherited display, seat or bus."""

import argparse
import json
import os
import re
import socket
import subprocess as sp
import sys
import tempfile
from contextlib import ExitStack, closing, contextmanager
from pathlib import Path
from time import monotonic as now
from time import sleep

import numpy as np

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "bench"))
from daemon import Client, memory, report, wait_until
from gui import BITS, DURATION, HERE, cpu, paint_control, process

CAPTURE = ROOT / "target/display/capture"
PROBE = ROOT / "research/gui/target/release/gpui-probe"
GLADTERM = ROOT / "native-ui/target/release/gladterm-ui"


def until(check, timeout=15, interval=0.05):
    deadline = now() + timeout
    while now() < deadline:
        if result := check():
            return result
        sleep(interval)
    raise TimeoutError("Expected window, plugin, image or daemon was not ready")


class Screen:
    def __init__(self, pipe):
        self.pipe = pipe

    def send(self, line):
        self.pipe.stdin.write((line + "\n").encode())
        self.pipe.stdin.flush()

    def grab(self, x=0, y=0, w=480, h=220):
        start = now()
        self.send(f"g {x} {y} {w} {h}")
        stamp = float(self.pipe.stdout.readline())
        if not start <= stamp <= now():
            raise ValueError("Screencopy clock is not monotonic on this backend")
        data = self.pipe.stdout.read(w * h)
        return stamp, np.frombuffer(data, np.uint8).reshape(h, w)


@contextmanager
def display(home, args):
    w, h = (980, 640) if args.probe else (940, 866)
    if args.labwc:
        (home / "rc.xml").write_text("""
        <labwc_config>
          <desktops number="2"><popupTime>0</popupTime></desktops>
          <keyboard>
            <keybind key="F9"><action name="GoToDesktop" to="2" /></keybind>
            <keybind key="F10"><action name="GoToDesktop" to="1" /></keybind>
          </keyboard>
          <windowRules><windowRule identifier="*" serverDecoration="no">
            <action name="Maximize"/>
          </windowRule></windowRules>
        </labwc_config>
        """)
        command = [args.labwc, "-C", home, "--socket", "private"]
    else:
        xwayland = "enable" if args.platform == "x11" else "disable"
        config = home / "config"
        config.write_text(
            f"xwayland {xwayland}\ndefault_border none\n"
            f"output HEADLESS-1 mode {w}x{h}@{args.refresh}Hz\nexec env > {home}/vars\n"
        )
        command = ["sway", "-c", config]
    env = {
        "HOME": str(home),
        "XDG_RUNTIME_DIR": str(home),
        "LANG": "C.UTF-8",
        "PATH": "/usr/bin",
    }
    if prefix := os.getenv("GLADTERM_WLR"):
        env["PATH"] = f"{prefix}/bin:/usr/bin"
        env["LD_LIBRARY_PATH"] = f"{prefix}/lib/x86_64-linux-gnu"
    wlroots = {
        "WLR_BACKENDS": "headless",
        "WLR_RENDERER": "gles2",
        "WLR_RENDER_DRM_DEVICE": args.render,
        "WLR_LIBINPUT_NO_DEVICES": "1",
    }
    if args.focus:
        wlroots["WAYLAND_DEBUG"] = "server"
    if args.platform == "x11":
        # Xwayland may be reparented. Record only our own PID before exec.
        wrapper = home / "start-xwayland"
        wrapper.write_text(
            '#!/bin/sh\necho "$$" > "$HOME/xwayland.pid"\nexec /usr/bin/Xwayland "$@"\n'
        )
        wrapper.chmod(0o700)
        wlroots["WLR_XWAYLAND"] = str(wrapper)
    log = home / "compositor.log"
    with (
        log.open("wb") as stream,
        process(*command, env=env | wlroots, stderr=stream, cwd=home) as compositor,
    ):
        try:
            if args.labwc:
                env["WAYLAND_DISPLAY"] = "private"
                until((home / "private").is_socket)
                sp.run(
                    [
                        "wlr-randr",
                        "--output",
                        "HEADLESS-1",
                        "--on",
                        "--custom-mode",
                        f"{w}x{h}@{args.refresh}Hz",
                    ],
                    env=env,
                    check=True,
                    timeout=5,
                )
            else:
                until(
                    lambda: (home / "vars").exists() and (home / "vars").stat().st_size
                )
                for line in (home / "vars").read_text().splitlines():
                    key, _, value = line.partition("=")
                    if key in {"SWAYSOCK", "WAYLAND_DISPLAY", "DISPLAY"}:
                        env[key] = value
            path = home / env["WAYLAND_DISPLAY"]
            if path.parent != home or (
                not args.labwc and Path(env["SWAYSOCK"]).parent != home
            ):
                raise RuntimeError("Not a private display")
            with socket.socket(socket.AF_UNIX) as sock:
                sock.connect(str(path))
                fd = sock.fileno()
                with sp.Popen(
                    [CAPTURE, str(fd)],
                    pass_fds=(fd,),
                    env=env,
                    stdin=sp.PIPE,
                    stdout=sp.PIPE,
                ) as pipe:
                    try:
                        yield Screen(pipe), env, compositor
                    finally:
                        pipe.terminate()
        except Exception:
            print(log.read_text(errors="replace")[-2000:], file=sys.stderr)
            raise


def client_env(env, args):
    out = env | {
        "GLADTERM_GPU": "1",
        "LP_NUM_THREADS": "3",
    }
    if args.renderer == "gtk":
        out["GDK_BACKEND"] = args.platform
    else:
        out["VK_DRIVER_FILES"] = f"/usr/share/vulkan/icd.d/{args.renderer}_icd.json"
    if args.renderer == "lvp":
        out["LIBGL_ALWAYS_SOFTWARE"] = "1"
    if args.platform == "x11":
        del out["WAYLAND_DISPLAY"]
        if not out.get("DISPLAY"):
            raise RuntimeError("Private Xwayland did not start")
    return out


def gpu(path, args):
    line = until(lambda: re.search(r".*GpuSpecs.*", path.read_text()))
    software = "is_software_emulated: true" in line[0]
    if software != (args.renderer == "lvp"):
        raise ValueError(f"Unexpected GPU fallback {line[0]}")
    report("device", gpu=line[0])


def drm(pid):
    # dup()'d fds have identical counters, shared allocations may span clients.
    clients = {}
    for entry in Path(f"/proc/{pid}/fdinfo").iterdir():
        try:
            text = entry.read_text()
        except FileNotFoundError:
            continue
        if not re.search(r"^drm-driver:\s+i915$", text, re.MULTILINE):
            continue
        values = dict(re.findall(r"^drm-([\w-]+):\s+(\S+)", text, re.MULTILINE))
        clients[values["pdev"], values["client-id"]] = values
    return tuple(
        sum(int(c[field]) for c in clients.values())
        for field in ("engine-render", "resident-system0", "shared-system0")
    )


def probe(home, screen, env, args):
    path = home / "log"
    with (
        path.open("wb") as stream,
        sp.Popen([PROBE, "inline"], env=env, stdout=stream, stderr=stream) as app,
    ):
        try:
            gpu(path, args)
            until(lambda: "ready Pss" in path.read_text())
            sleep(0.6)
            info = re.search(r"click=(\d+),(\d+) suffix=([\d.]+)", path.read_text())
            screen.send(f"c {info[1]} {info[2]} 980 640")
            if app.wait(timeout=45):
                raise RuntimeError(path.read_text())
            after = re.search(r"running=true .*suffix=([\d.]+)", path.read_text())
            if not after or float(after[1]) <= float(info[3]):
                raise RuntimeError("Button did not displace text")
            for line in path.read_text().splitlines():
                if line.startswith(
                    ("interval_us", "ticks=", "end Pss:", "layout running=true")
                ):
                    print(line)
        finally:
            app.kill()


def calibrate(screen, send):
    # Same nine independent bits as bench/gui.py. Scale 1, no decorations.
    def show(value):
        send(f"set {value}")
        sleep(0.25)
        return screen.grab()[1].astype(int)

    baseline = show(0)
    points = []
    for bit in range(BITS):
        image = show(1 << bit)
        delta = abs(baseline - image)
        y, x = np.unravel_index(delta.argmax(), delta.shape)
        if delta[y, x] < 60:
            raise RuntimeError(f"No pixel contrast for bit {bit}")
        points.append((x, y, baseline[y, x], image[y, x]))
    xs, ys, zero, one = np.array(points).T
    left, top = xs.min(), ys.min()

    def serial():
        t, pixels = screen.grab(left, top, np.ptp(xs) + 1, np.ptp(ys) + 1)
        values = pixels[ys - top, xs - left]
        value = sum(
            1 << i for i, b in enumerate(abs(values - zero) > abs(values - one)) if b
        )
        return t, value

    for mask in (511, 85, 0):
        show(mask)
        if serial()[1] != mask:
            raise RuntimeError(f"Marker calibration failed {points}")
    return serial


def quantiles(xs):
    return [
        round(float(x) * 1000, 2)
        for x in np.quantile(xs, [0.5, 0.95], method="inverted_cdf")
    ]


def interact(screen, env, send, gui, initial_worker):
    """Exercise real virtual-seat input on the private Wayland compositor."""
    from desktop import worker

    def key(name):
        sp.run(
            ["wtype", "-s", "150", "-k", name, "-s", "100"],
            env=env,
            check=True,
            timeout=4,
        )

    def clipboard():
        return sp.run(
            ["wl-paste", "--no-newline"],
            env=env,
            capture_output=True,
            timeout=3,
            check=False,
        ).stdout

    # Locate the first Copy button by its solid 0x213753 background.
    area = screen.grab()[1][90:155]
    ys, xs = np.where(area == 0x37)
    if len(xs) < 400:
        raise RuntimeError("Copy control not rendered")
    x, y = int(np.percentile(xs, 25)), int(np.median(ys)) + 90
    screen.send(f"c {x} {y} 940 866")
    until(lambda: clipboard() == b"https://example.org", 4)
    key("F5")
    until(lambda: worker(gui) not in (initial_worker, None), 4)
    key("F6")
    until(lambda: worker(gui) is None, 4)
    grid = calibrate(screen, send)
    send("set 273")
    until(lambda: grid()[1] == 273, 4)
    report(
        "interaction", copied="https://example.org", reloaded=True, terminal_serial=273
    )


@contextmanager
def keyboard(home, env):
    # Make the keymap on the empty workspace, then return to the same window.
    def switch(n):
        sp.run(["swaymsg", "-q", "workspace", str(n)], env=env, check=True, timeout=4)

    log = home / "compositor.log"
    offset = log.stat().st_size

    def focused():
        with log.open("rb") as stream:
            stream.seek(offset)
            events = re.findall(rb"wl_keyboard[#@]\d+\.(enter|leave)\(", stream.read())
            return events and events[-1] == b"enter"

    switch(2)
    with process("wtype", "-k", "Shift_L", "-s", "180000", env=env):
        until(
            lambda: (
                b"wlr_virtual_keyboard_v1"
                in sp.check_output(["swaymsg", "-t", "get_seats", "-r"], env=env)
            ),
            4,
        )
        switch(1)
        until(focused, 4)
        yield


def measure(home, env, processes, send, serial, mode, state, rate, screen):
    def workspace(n):
        if "SWAYSOCK" not in env:
            sp.run(
                ["wtype", "-k", "F9" if n == 2 else "F10"],
                env=env,
                check=True,
                timeout=4,
            )
            return
        sp.run(["swaymsg", "-q", "workspace", str(n)], env=env, check=True, timeout=4)
        rooms = json.loads(
            sp.check_output(["swaymsg", "-t", "get_workspaces", "-r"], env=env)
        )
        if not any(w["num"] == n and w["visible"] for w in rooms):
            raise RuntimeError("Workspace switch failed")

    send("set 0")
    until(lambda: serial()[1] == 0)
    if state == "hidden":
        workspace(2)
        until(lambda: np.ptp(screen.grab()[1]) == 0, 4)
    sleep(0.5)
    start = now() + 0.3
    if rate:
        send(f"{rate} {start} rich")
    wait_until(start)
    before = {k: cpu(p) for k, p in processes.items()}
    gpu0 = drm(processes["gui"])[0]
    samples = []
    freqs = []
    freq = Path("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq")
    while now() < start + DURATION:
        if now() > start + 0.25 * len(freqs):
            freqs.append(int(freq.read_text()) // 1000)
        if state == "visible":
            samples.append(serial())
        else:
            wait_until(min(start + DURATION, start + 0.25 * len(freqs)))
    duration = now() - start
    cpu_pct = {
        k: round((cpu(p) - before[k]) * 100 / duration, 2) for k, p in processes.items()
    }
    gpu1, resident, shared = drm(processes["gui"])
    pss = {k: memory(p)["Pss"] for k, p in processes.items()}
    metrics = {}
    if rate:
        path = home / "stamps"
        until(lambda: path.exists() and path.stat().st_size)
        stamps = json.loads(path.read_text())
        path.unlink()
        if len(stamps) != rate * DURATION:
            raise RuntimeError("Incomplete PTY workload")
        metrics["last_write_ms"] = round(1000 * (stamps[-1] - start), 2)
        if state == "hidden":
            t0 = now()
            workspace(1)
            until(lambda: serial()[1] == len(stamps), 4, 0)
            metrics["restore_ms"] = round(1000 * (now() - t0), 2)
        else:
            until(lambda: serial()[1] == len(stamps), 4)
        if samples:
            seen = {}
            last = 0
            for t, n in samples:
                if n < last or n > len(stamps):
                    raise RuntimeError(f"Bad serial {last} → {n}")
                if n:
                    seen.setdefault(n, t)
                last = n
            age = [t - stamps[n - 1] for n, t in seen.items()]
            if min(age) < 0:
                raise RuntimeError("Screencopy timestamp predates producer")
            metrics.update(
                visible=len(seen),
                samples=len(samples),
                first_seen_ms=quantiles(age),
                held_ms=quantiles([t - stamps[n - 1] for t, n in samples if n]),
                changed_ms=quantiles(np.diff(list(seen.values()))),
                gap_ms=quantiles(np.diff([t for t, n in samples])),
            )
    report(
        f"{mode}/{state}",
        hz=rate,
        cpu_pct=cpu_pct,
        pss_kib=pss,
        i915_resident_kib=resident,
        i915_shared_kib=shared,
        render_ms=round((gpu1 - gpu0) / 1e6, 2),
        cpu0_mhz=[min(freqs), int(np.median(freqs)), max(freqs)],
        **metrics,
    )


def exercise(home, screen, env, compositor, args, mode):
    path = home / "sock"
    log = home / "gui"
    dashboard = ["--plugin", "plugins/lens.py", "--rich"] if mode == "reader" else []
    # Each invocation uses a fresh daemon, client and PTY. Keep their accounting separate.
    with process(ROOT / "target/release/gladtermd", path, cwd=home, env=env) as daemon:
        until(path.exists)
        with closing(Client(path)) as client, paint_control(home) as send:
            info = client.call(
                op="spawn",
                cols=100,
                rows=40,
                argv=[sys.executable, str(HERE), "--paint"],
            )
            sid = info["id"]
            client.see(sid, ">>> Frame")
            cmd = (
                [sys.executable, "-m", "ui.app"]
                if args.renderer == "gtk"
                else [GLADTERM]
            )
            with (
                log.open("wb") as stream,
                process(
                    *cmd,
                    path,
                    str(sid),
                    *dashboard,
                    cwd=ROOT,
                    env=client_env(env, args),
                    stderr=stream,
                    stdout=stream,
                ) as gui,
            ):
                try:
                    if args.renderer != "gtk":
                        gpu(log, args)
                    # The toolbar and worker can exist while the first page is blank.
                    until(lambda: np.count_nonzero(screen.grab()[1][80:] > 110) > 350)
                    frame = client.see(sid, ">>> Frame")
                    procs = {
                        "gui": gui,
                        "daemon": daemon,
                        "cli": info["pid"],
                        "compositor": compositor,
                    }
                    if dashboard:
                        from desktop import worker

                        procs["worker"] = until(lambda: worker(gui))
                    if args.platform == "x11":
                        procs["xwayland"] = int((home / "xwayland.pid").read_text())
                    report(
                        mode,
                        cols=frame["cols"],
                        rows=frame["rows"],
                        load=os.getloadavg(),
                    )

                    serial = calibrate(screen, send)
                    if args.screenshot:
                        sp.run(["grim", args.screenshot], check=True, env=env)

                    def bench(phase, state, hz):
                        measure(
                            home, env, procs, send, serial, phase, state, hz, screen
                        )

                    if args.interact:
                        interact(screen, env, send, gui, procs["worker"])
                    elif args.focus:
                        bench(mode + "/no-keyboard", "visible", 120)
                        with keyboard(home, env):
                            bench(mode + "/keyboard", "visible", 20)
                            bench(mode + "/keyboard", "visible", 120)
                            bench(mode + "/keyboard", "unobserved", 120)
                    else:
                        bench(mode, "idle", 0)
                        bench(mode, "visible", 20)
                        bench(mode, "visible", 120)
                        bench(mode, "unobserved", 120)
                        bench(mode, "hidden", 120)
                except Exception:
                    print(log.read_text(errors="replace")[-2000:], file=sys.stderr)
                    raise
            client.call(op="close", id=sid)


def tabs(home, screen, env, compositor, args):
    """Measure 1 → 50 → 100 → 1 real tabs on one hardware-accelerated surface."""
    path = home / "sock"
    config = home / ".config/gladterm"
    config.mkdir(parents=True)
    (config / "startup.lua").write_text("""
env.PS1 = "display> "
argv = {"/bin/bash","--noprofile","--norc","-i"}
""")
    with ExitStack() as stack:
        daemon = stack.enter_context(
            process(
                ROOT / "target/release/gladtermd",
                "--engine",
                "ghostty",
                path,
                cwd=home,
                env=env,
            )
        )
        until(path.exists)
        client = stack.enter_context(closing(Client(path)))
        sid = client.call(op="spawn", argv=[], cols=100, rows=40)["id"]
        stack.enter_context(process("wtype", "-k", "Shift_L", "-s", "180000", env=env))
        log = home / "client.log"
        with log.open("wb") as stream:
            gui = stack.enter_context(
                process(
                    GLADTERM,
                    path,
                    str(sid),
                    cwd=home,
                    env=client_env(env, args),
                    stderr=stream,
                    stdout=stream,
                )
            )
        gpu(log, args)
        until(lambda: np.count_nonzero(screen.grab()[1][52:100] > 110) > 40)

        def key(*args):
            sp.run(["wtype", *args, "-s", "30"], env=env, check=True, timeout=5)

        def change(letter, target):
            key("-M", "ctrl", "-M", "shift", "-k", letter, "-m", "shift", "-m", "ctrl")

            def selected():
                tree = sp.check_output(
                    ["swaymsg", "-t", "get_tree", "-r"], env=env, timeout=4
                )
                return f"GladTerm · Session {target}" + '"' in tree.decode()

            until(selected, timeout=5, interval=0.02)

        def sample(n, extra=0):
            client.see(n, "display>")
            sleep(0.35)
            before = screen.grab(20, 64, 200, 76)[1]
            # Check the result line, not the echoed expression or a previous visit.
            key(f"echo $(({n}*7+{extra}))", "-k", "Return")
            until(
                lambda: any(
                    "".join(r[1] for r in row).strip() == str(n * 7 + extra)
                    for row in client.poll(n)["lines"]
                )
            )
            until(lambda: not np.array_equal(before, screen.grab(20, 64, 200, 76)[1]))
            sleep(1.25)
            sessions = client.call(op="list")["sessions"]
            assert sum(s["controlled"] for s in sessions) == n and all(
                s["exit"] is None for s in sessions
            )
            _, resident, shared = drm(gui)
            report(
                "tabs",
                count=n,
                shells=len(sessions),
                gui_pss_kib=memory(gui)["Pss"],
                gui_threads=len(os.listdir(f"/proc/{gui}/task")),
                gui_fd=len(os.listdir(f"/proc/{gui}/fd")),
                i915_resident_kib=resident,
                i915_shared_kib=shared,
                compositor_pss_kib=memory(compositor)["Pss"],
                daemon_pss_kib=memory(daemon)["Pss"],
                shells_pss_kib=sum(memory(s["pid"])["Pss"] for s in sessions),
            )

        sample(1)
        for i in range(2, 101):
            change("t", i)
            if i in (50, 100):
                sample(i)
        if args.screenshot:
            sp.run(["grim", args.screenshot], check=True, env=env)
        for i in range(99, 0, -1):
            change("w", i)
        sample(1, extra=1)


def windows(home, screen, env, compositor, args):
    """Keep the same four interactive shells alive while attaching 1 → 4 → 1 windows."""
    path = home / "sock"
    with ExitStack() as stack:
        daemon = stack.enter_context(
            process(
                ROOT / "target/release/gladtermd",
                path,
                cwd=home,
                env=env | {"PS1": "display> "},
            )
        )
        until(path.exists)
        client = stack.enter_context(closing(Client(path)))
        shells = [
            client.call(
                op="spawn",
                cols=100,
                rows=40,
                argv=["/bin/bash", "--noprofile", "--norc", "-i"],
            )
            for _ in range(4)
        ]
        for shell in shells:
            client.see(shell["id"], "display>")

        def switch(n):
            sp.run(
                ["swaymsg", "-q", "workspace", str(n)], env=env, check=True, timeout=4
            )

        def attach(n, lifetime):
            switch(n)
            log = home / f"gui-{n}"
            with log.open("wb") as stream:
                gui = lifetime.enter_context(
                    process(
                        GLADTERM,
                        path,
                        str(shells[n - 1]["id"]),
                        cwd=ROOT,
                        env=client_env(env, args),
                        stderr=stream,
                        stdout=stream,
                    )
                )
            gpu(log, args)
            # The shell prompt is below the toolbar on the new workspace.
            until(lambda: np.count_nonzero(screen.grab()[1][52:100] > 110) > 40)
            return gui

        def sample(pids):
            sleep(1)
            report(
                "windows",
                count=len(pids),
                gui_pss_kib=[memory(p)["Pss"] for p in pids],
                i915_resident_kib=[drm(p)[1] for p in pids],
                i915_shared_kib=[drm(p)[2] for p in pids],
                compositor_pss_kib=memory(compositor)["Pss"],
                daemon_pss_kib=memory(daemon)["Pss"],
                shells_pss_kib=sum(memory(s["pid"])["Pss"] for s in shells),
            )

        first = attach(1, stack)
        sample([first])
        with ExitStack() as extra:
            sample([first, *(attach(i, extra) for i in range(2, 5))])
        switch(1)
        sample([first])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("platform", choices=["wayland", "x11"])
    parser.add_argument("renderer", choices=["intel", "lvp", "gtk"])
    parser.add_argument(
        "--probe", action="store_true", help="X11 inline layout control"
    )
    parser.add_argument("--mode", choices=["grid", "reader"])
    parser.add_argument("--refresh", type=int, choices=[60, 120], default=60)
    parser.add_argument(
        "--focus",
        action="store_true",
        help="Compare Sway Wayland with and without a virtual keyboard",
    )
    parser.add_argument(
        "--tabs",
        action="store_true",
        help="Measure 100 tabs with real Bash on private Sway (requires Ghostty build and wtype)",
    )
    parser.add_argument(
        "--windows",
        action="store_true",
        help="Measure marginal cost of 1, 4 and 1 clients",
    )
    parser.add_argument(
        "--interact",
        action="store_true",
        help="Wayland GPUI Copy, reload and return to grid",
    )
    parser.add_argument(
        "--screenshot", help="Save the calibrated private output (requires grim)"
    )
    parser.add_argument("--render", default="/dev/dri/by-path/pci-0000:00:02.0-render")
    parser.add_argument(
        "--labwc", help="Path to labwc with --socket and xdg-shell suspended support"
    )
    args = parser.parse_args()
    args.render = str(Path(args.render).resolve(strict=True))
    if args.probe and (args.platform != "x11" or args.renderer == "gtk"):
        parser.error("Phase 1 probe supports GPUI X11 only")
    if args.interact:
        if args.platform != "wayland" or args.renderer == "gtk" or args.mode == "grid":
            parser.error("--interact requires GPUI Wayland Reader")
        args.mode = "reader"
    if args.screenshot and not (args.mode or args.tabs):
        parser.error("--screenshot requires --mode or --tabs")
    if args.labwc and args.platform != "wayland":
        parser.error("--labwc is for Wayland only")
    if args.focus and (
        args.platform != "wayland" or args.labwc or args.interact or args.windows
    ):
        parser.error("--focus requires a Wayland client on Sway")
    if args.tabs and (
        args.platform != "wayland"
        or args.renderer == "gtk"
        or args.mode
        or args.focus
        or args.windows
        or args.labwc
        or args.probe
    ):
        parser.error("--tabs requires GPUI Wayland under Sway")
    if args.windows and (
        args.platform != "wayland" or args.renderer == "gtk" or args.mode or args.labwc
    ):
        parser.error("--windows requires GPUI Wayland under Sway")
    report("config", **vars(args))
    with tempfile.TemporaryDirectory(prefix="gladterm-display-", dir="/tmp") as tmp:
        home = Path(tmp)
        with display(home, args) as (screen, env, compositor):
            if args.probe:
                probe(home, screen, client_env(env, args), args)
            elif args.tabs:
                tabs(home, screen, env, compositor, args)
            elif args.windows:
                windows(home, screen, env, compositor, args)
            else:
                for mode in [args.mode] if args.mode else ["grid", "reader"]:
                    exercise(home, screen, env, compositor, args, mode)


if __name__ == "__main__":
    main()
