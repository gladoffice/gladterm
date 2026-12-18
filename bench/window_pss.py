"""Compare one GladTerm and one WezTerm window in turn. See window_pss.md."""

import json
import os
import subprocess
import sys
from contextlib import closing, contextmanager
from pathlib import Path
from time import sleep

from daemon import Client, memory, report
from desktop import ROOT, controls, process, until, xdo

HOME = Path.home()
READY = HOME / "ready"
WEZ_CONFIG = HOME / "wezterm.lua"
PROG = '{"/bin/bash", "--noprofile", "--rcfile", os.getenv("HOME") .. "/init", "-i"}'
TABS = 20
TEXT = " abcdefghijklmnopqrstuvwxyz0123456789" * 2 + " abcdefghijklmnopq"


@contextmanager
def gladterm():
    sock = HOME / "control"
    with process(ROOT / "target/release/gladtermd", sock, cwd=HOME) as daemon:
        until(sock.exists)
        with closing(Client(sock)) as api:
            sid = api.call(op="spawn", cols=100, rows=40, argv=[])["id"]
        with (
            process(
                ROOT / "native-ui/target/release/gladterm-ui", sock, str(sid), cwd=HOME
            ) as gui,
            controls() as (win, *_),
        ):
            yield win, gui, daemon
    sock.unlink(missing_ok=True)


@contextmanager
def wezterm():
    with (
        process(
            "wezterm-gui",
            "--config-file",
            WEZ_CONFIG,
            "start",
            "--always-new-process",
            cwd=HOME,
        ) as gui,
        controls("bash|wezterm|WezTerm") as (win, *_),
    ):
        yield win, gui, None


def verify_gladterm(shells, expected):
    with closing(Client(HOME / "control")) as api:
        info = api.call(op="list")
        assert {s["pid"] for s in info["sessions"] if s["controlled"]} == shells
        for session in info["sessions"]:
            sid = session["id"]
            frame = api.poll(sid)
            assert (frame["cols"], frame["rows"]) == (100, 40)
            result = api.call(op="transcript", instance=info["instance"], id=sid)
            assert [text.rstrip() for _, text in result["lines"] if text] == expected


def verify_wezterm(shells, expected):
    socket = (HOME / "wez-socket").read_text()
    assert Path(socket).is_relative_to(HOME)

    def cli(*args):
        return subprocess.check_output(
            ["wezterm", "--config-file", WEZ_CONFIG, "cli", "--no-auto-start", *args],
            env=dict(os.environ, WEZTERM_UNIX_SOCKET=socket),
            text=True,
        )

    panes = json.loads(cli("list", "--format", "json"))
    assert len(panes) == len({p["tab_id"] for p in panes}) == len(shells)
    assert len({p["window_id"] for p in panes}) == 1
    for pane in panes:
        size = pane["size"]
        assert (size["cols"], size["rows"]) == (100, 40)
        text = cli("get-text", "--pane-id", str(pane["pane_id"]), "--start-line=-1000")
        assert text.rstrip().splitlines() == expected


def sample(win, gui, daemon, tabs, lines):
    sleep(4)
    geometry = xdo("getwindowgeometry", win).split()[-1]
    assert geometry == "940x866", geometry
    shells = {int(pid) for pid in READY.read_text().split()}
    children = {
        int(pid)
        for parent in (gui, daemon)
        if parent
        for path in Path(f"/proc/{parent}/task").glob("*/children")
        for pid in path.read_text().split()
    }
    assert len(shells) == tabs and children == shells
    window = memory(gui)["Pss"]
    server = memory(daemon)["Pss"] if daemon else 0
    bash = sum(memory(pid)["Pss"] for pid in shells)
    # Read back every line after sampling so the dump buffers are not counted.
    expected = [f"{i:04d}{TEXT}" for i in range(1, lines + 1)] + ["ready>"]
    (verify_gladterm if daemon else verify_wezterm)(shells, expected)
    report(
        "GladTerm" if daemon else "WezTerm",
        tabs=tabs,
        lines=lines,
        pixels=geometry,
        gui_kib=window,
        daemon_kib=server,
        terminal_kib=window + server,
        bash_kib=bash,
        total_kib=window + server + bash,
    )


def main():
    os.environ["LIBGL_ALWAYS_SOFTWARE"] = "1"
    config = HOME / ".config/gladterm"
    config.mkdir(parents=True)
    (config / "startup.lua").write_text(f"argv = {PROG}\n")
    WEZ_CONFIG.write_text(
        """local wezterm = require 'wezterm'
return {
    front_end='OpenGL', enable_wayland=false, check_for_updates=false,
    font=wezterm.font('DejaVu Sans Mono'), font_size=11.25, line_height=1.06,
    window_padding={left=20, right=20, top=36, bottom=37},
    initial_cols=100, initial_rows=40, scrollback_lines=1000,
    default_prog="""
        + PROG
        + "\n}\n"
    )
    for lines in (0, 1039):
        output = f"printf '%04d{TEXT}\\n' {{1..{lines}}}\n" if lines else ""
        (HOME / "init").write_text(
            output
            + r"""
PS1='ready> '
printf '%s\n' "$$" >> "$HOME/ready"
printf '%s' "$WEZTERM_UNIX_SOCKET" > "$HOME/wez-socket"
"""
        )
        for launch in (gladterm, wezterm):
            READY.write_text("")
            with launch() as (win, gui, daemon):
                for n in range(1, TABS + 1):
                    if n > 1:
                        xdo("key", "ctrl+shift+t")
                    until(lambda n=n: len(READY.read_text().split()) == n)
                    if daemon:
                        until(lambda n=n: xdo("getwindowname", win) == f"GladTerm · Session {n}")
                    if n in (1, TABS):
                        sample(win, gui, daemon, n, lines)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        sys.exit("Run via native-ui/tests/run.sh on a private display.")
    main()
