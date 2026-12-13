"""Start the stock Codex TUI and a separate observer in a private Linux namespace."""

import argparse
import os
import shutil
import signal
import subprocess as sp
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

BASE = Path(__file__).resolve().parent
ENV = {
    "HOME": "/home/demo",
    "CODEX_HOME": "/home/demo/.codex",
    "TERM": "xterm-256color",
    "LANG": "C.UTF-8",
    "PATH": "/usr/bin:/bin",
    "SHELL": "/bin/bash",
    "USER": "demo",
}


@contextmanager
def bridge(work, port):
    # Only this end of the byte stream has the host's network namespace.
    sock = work / "model.sock"
    with sp.Popen(
        ["socat", f"UNIX-LISTEN:{sock},fork", f"TCP4:127.0.0.1:{port}"],
        stdin=sp.DEVNULL,
        env=ENV,
        start_new_session=True,
    ) as child:
        try:
            until = time.monotonic() + 5
            while not sock.is_socket():
                if child.poll() is not None or time.monotonic() >= until:
                    raise RuntimeError("Cannot create the model socket. Check socat.")
                time.sleep(0.02)
            yield sock
        finally:
            if child.poll() is None:
                os.killpg(child.pid, signal.SIGTERM)


def stop(signum, _frame):
    raise SystemExit(128 + signum)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument(
        "--key-file",
        type=Path,
        required=True,
        help="Disposable key from the local research/inference server only.",
    )
    parser.add_argument(
        "--events", type=Path, required=True, help="New file in a private directory."
    )
    parser.add_argument(
        "--service-dir",
        type=Path,
        help="Create a private directory for a GladTerm daemon inside the sandbox.",
    )
    parser.add_argument(
        "--include-text", action="store_true", help="Include local assistant output."
    )
    parser.add_argument("--codex", default=shutil.which("codex"))
    parser.add_argument("--node", default=shutil.which("node"))
    parser.add_argument(
        "--request", action="store_true", help="Offer request_permissions in this demo."
    )
    parser.add_argument(
        "--hooks", action="store_true", help="Offer optional hook for manual review."
    )
    args = parser.parse_args()
    if not args.codex or not args.node or not (args.service_dir or os.isatty(0)):
        parser.error(
            "Install the original standalone Codex CLI and Node 24 and run this command in a PTY."
        )
    signal.signal(signal.SIGHUP, stop)
    signal.signal(signal.SIGTERM, stop)
    os.umask(0o077)
    if args.service_dir:
        daemon = BASE.parents[1] / "target/release/gladtermd"
        if not daemon.is_file():
            parser.error("Build target/release/gladtermd first.")
        args.service_dir.mkdir()
    args.events.touch(exist_ok=False)
    with tempfile.TemporaryDirectory() as work, bridge(Path(work), args.port) as model:
        # Keep the key out of command lines and leave personal files off the mount list.
        # fmt: off
        cmd = [
            "bwrap", "--unshare-all", "--die-with-parent",
            "--ro-bind", "/usr", "/usr",
            "--symlink", "usr/bin", "/bin",
            "--symlink", "usr/lib", "/lib",
            "--symlink", "usr/lib64", "/lib64",
            "--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp",
            "--ro-bind", args.codex, "/opt/codex",
            "--ro-bind", args.node, "/opt/node",
            "--ro-bind", BASE / "inside.py", "/inside.py",
            "--ro-bind", BASE / "observe.js", "/observe.js",
            "--ro-bind", BASE / "hook.py", "/hook.py",
            "--ro-bind", model, "/model.sock",
            "--bind", args.events, "/events",
            "--dir", ENV["CODEX_HOME"],
            "--dir", "/example", "--chdir", "/example",
        ]
        if args.service_dir:
            cmd.extend([
                "--new-session", "--ro-bind", daemon, "/opt/gladtermd",
                "--bind", args.service_dir, "/service",
            ])
        cmd.extend(["/usr/bin/python3", "-I", "-B", "/inside.py"])
        # fmt: on
        if args.include_text:
            cmd.append("--include-text")
        if args.hooks:
            cmd.append("--hooks")
        if args.request:
            cmd.append("--request")
        with sp.Popen(
            cmd, env=ENV | {"GLADTERM_LOCAL_KEY": args.key_file.read_text().strip()}
        ) as child:
            try:
                return child.wait()
            finally:
                if child.poll() is None:
                    child.terminate()


if __name__ == "__main__":
    raise SystemExit(main())
