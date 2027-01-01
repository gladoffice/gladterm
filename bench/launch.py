#!/usr/bin/python3
"""Measure a fresh daemon, Bash prompt and first visible prompt on a private X display."""

import os
from contextlib import closing
from pathlib import Path
from statistics import median
from time import monotonic as now

import gi
import private
from daemon import Client, report
from desktop import ROOT, process, until

gi.require_version("Gdk", "3.0")
from gi.repository import Gdk


def main():
    home = Path.home()
    screen = Gdk.get_default_root_window()
    config = home / ".config/gladterm"
    config.mkdir(parents=True)
    (config / "startup.lua").write_text(r"""
env.PS1 = "\027[48;2;11;239;121m  ready>  \027[0m "
argv = {"/bin/bash", "--noprofile", "--norc", "-i"}
""")

    def painted():
        image = Gdk.pixbuf_get_from_window(
            screen, 0, 0, screen.get_width(), screen.get_height()
        )
        return bytes((11, 239, 121)) * 8 in image.get_pixels()

    engine = os.environ["GLADTERM_ENGINE"]
    report("config", engine=engine)
    prompts, windows = [], []
    for i in range(6):
        sock = home / f"launch-{i}"
        until(lambda: not painted())
        start = now()
        daemon = ROOT / "target/release/gladtermd"
        with process(daemon, "--engine", engine, sock, cwd=home):
            until(sock.exists)
            with closing(Client(sock)) as api:
                sid = api.call(op="spawn", argv=[], cols=100, rows=40)["id"]
                api.see(sid, "ready>")
                prompts.append(round((now() - start) * 1000, 1))
                with process(
                    ROOT / "native-ui/target/release/gladterm-ui",
                    sock,
                    str(sid),
                    cwd=home,
                ):
                    # Software Vulkan initialization can exceed the normal
                    # interaction deadline. Include that time in the result.
                    until(painted, timeout=30)
                    windows.append(round((now() - start) * 1000, 1))
    for phase, samples in (("pty", prompts), ("screen", windows)):
        report(
            phase, warmup_ms=samples[0], ms=samples[1:], median_ms=median(samples[1:])
        )


if __name__ == "__main__":
    private.require()
    main()
