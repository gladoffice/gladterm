"""Interactive reattach and pressure probes, only against private test sockets."""

import os
import subprocess as sp
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

from compare import request, until


@contextmanager
def session(mux):
    with tempfile.TemporaryDirectory(prefix="probe-", dir="/tmp") as workdir:
        home = Path(workdir)
        sock = str(home / "sock")
        env = {
            "HOME": workdir,
            "PATH": os.defpath,
            "XDG_RUNTIME_DIR": workdir,
            "LANG": "C.UTF-8",
            "SHELL": "/bin/bash",
            "TERM": "xterm-256color",
        }
        options = {"cwd": home, "env": env}
        worker = [
            "/bin/bash",
            "--noprofile",
            "--norc",
            "-c",
            r"""
            cd "$HOME" || exit 1
            stty raw -echo
            touch ready
            while IFS= read -r name; do
                cat "$name"
                touch "$name.done"
            done
        """,
        ]
        if mux == "tmux":
            cli = ["tmux", "-S", sock, "-f", "/dev/null"]
            sp.run(
                cli + ["new-session", "-s", "probe", "-d", *worker],
                check=True,
                **options,
            )
        elif mux == "gladtermd":
            cli = []
            binary = Path(__file__).resolve().parents[2] / "target/release/gladtermd"
            server = sp.Popen([str(binary), sock], stdin=sp.DEVNULL, **options)
        else:
            conf = home / "config.lua"
            conf.write_text(
                'return {unix_domains={{name="probe",socket_path=os.getenv("WEZTERM_UNIX_SOCKET")}}}'
            )
            env["WEZTERM_UNIX_SOCKET"] = sock
            cli = ["wezterm", "--skip-config", "cli", "--no-auto-start"]
            server = sp.Popen(
                ["wezterm-mux-server", "--config-file", str(conf), "--", *worker],
                stdin=sp.DEVNULL,
                **options,
            )

        def call(*args):
            return sp.check_output(cli + list(args), timeout=10, **options)

        def show(name, data):
            (home / name).write_bytes(data)
            if mux == "tmux":
                call("send-keys", "-l", name)
                call("send-keys", "C-j")
            elif mux == "gladtermd":
                assert request(
                    sock, op="input", id=1, data=list((name + "\n").encode())
                )["ok"]
            else:
                call("send-text", "--no-paste", "--pane-id", "0", name + "\n")
            until((home / (name + ".done")).exists)

        def capture():
            if mux == "tmux":
                return call("capture-pane", "-p").rstrip()
            if mux == "gladtermd":
                frame = request(sock, op="poll", id=1, after=0, wait=0)
                return (
                    "\n".join(
                        "".join(run[1] for run in line) for line in frame["lines"]
                    )
                    .rstrip()
                    .encode()
                )
            return call("get-text", "--pane-id", "0").rstrip()

        try:
            if mux == "gladtermd":
                until(Path(sock).is_socket)
                assert (
                    request(sock, op="spawn", cols=80, rows=24, argv=worker)["id"] == 1
                )
            until((home / "ready").exists)
            yield show, capture, cli, options
        finally:
            if mux == "tmux":
                call("kill-server")
            else:
                server.terminate()
                server.wait(timeout=5)


def reattach(mux):
    with session(mux) as (show, screen, _, _):
        # Identical visible cells AND cursor. Only the parser knows about the CSI.
        show("literal", b"\x1b[2J\x1b[Hsample")
        until(lambda: screen() == b"sample")
        show("tail", b"2JZ")
        until(lambda: screen() == b"sample2JZ")
        show("prefix", b"\x1b[2J\x1b[Hsample\x1b[")
        until(lambda: screen() == b"sample")
        show("continuation", b"2JZ")
        until(lambda: screen().strip() == b"Z")
        print(mux, "same visible cells + same tail -> sample2JZ vs", screen())

        show("begin", b"\x1b[2J\x1b[Hbase")
        until(lambda: screen() == b"base")
        show("hold", b"\x1b[?2026h\x1b[Hnext")
        time.sleep(2)
        print(mux, "open synchronized update after 2 seconds:", screen())
        show("finish", b"\x1b[?2026l")
        until(lambda: screen() == b"next")


def truncated():
    # 16-byte complete instructions. Even an aligned cap can lose live cells.
    ring = b"\x1b[2;1H0123456789" * (8 * 1024 * 1024 // 16)
    assert len(ring) == 8 * 1024 * 1024
    for name, prefix in (("full", b"\x1b[1;1Hheader"), ("suffix", b"")):
        with session("tmux") as (show, screen, _, _):
            show(name, prefix + ring)
            show("done", b"\x1b[3;1Hdone")
            until(lambda: screen().endswith(b"done"))
            result = screen()
            print("tmux", name, result)
            assert (b"header" in result) == bool(prefix)


def slow_client():
    with (
        session("tmux") as (show, screen, cli, options),
        # Intentionally stop draining one client while another gets fresh state.
        sp.Popen(
            cli + ["-C", "attach-session", "-t", "probe", "-f", "pause-after=1"],
            stdin=sp.PIPE,
            stdout=sp.PIPE,
            stderr=sp.PIPE,
            **options,
        ) as slow,
    ):
        try:
            until(
                lambda: (
                    b"pause-after"
                    in sp.check_output(
                        cli + ["list-clients", "-F", "#{client_flags}"], **options
                    )
                )
            )
            show("first", b"\x1b[Hx" * 32768)
            time.sleep(1.3)
            show("second", b"\x1b[Hfresh")
            until(lambda: screen() == b"fresh")
            print("tmux while control reader stalled, fresh snapshot:", screen())
            data, err = slow.communicate(input=b"detach-client\n", timeout=5)
            print(
                "tmux control output length, pause observed:",
                len(data),
                b"%pause " in data,
            )
            assert b"%pause " in data, err
        finally:
            if slow.poll() is None:
                slow.terminate()


if __name__ == "__main__":
    for mux in ("tmux", "wezterm", "gladtermd"):
        reattach(mux)
    truncated()
    slow_client()
