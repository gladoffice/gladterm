"""Private PTY plus loopback-only sshd. No real account or keys are used."""

import json
import os
import socket
import subprocess as sp
import threading
import time
from contextlib import closing, contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory

from tests.ssh_tunnel import CONFIG, SSHD
from ui.wire import Connection

ROOT = Path(__file__).resolve().parents[2]
BIN = ROOT / "target/release"


def wait(check, timeout=10):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if result := check():
            return result
        time.sleep(0.1)
    raise TimeoutError(check)


@contextmanager
def daemon():
    with TemporaryDirectory() as tmp:
        path = Path(tmp) / "control"
        with sp.Popen(
            [BIN / "gladtermd", path],
            cwd=tmp,
            env={"LANG": "C.UTF-8", "HOME": tmp, "PATH": "/bin:/usr/bin", "PS1": "$ "},
        ) as process:
            try:
                wait(path.is_socket)
                with closing(Connection(str(path))) as client:
                    reply = client.call(
                        "spawn",
                        argv=["bash", "--noprofile", "--norc", "-i"],
                        cols=44,
                        rows=12,
                    )
                    assert reply["id"] == 1
                    wait(
                        lambda: (
                            "bracketed"
                            in client.call("poll", id=1, after=0, wait=0)["modes"]
                        )
                    )
                    yield path, client
            finally:
                process.terminate()


@contextmanager
def ssh_host(path, authorization):
    if not (SSHD / "sbin/sshd").exists():
        raise FileNotFoundError("Extract sshd as described in tests/ssh_tunnel.py")
    with TemporaryDirectory() as tmp, socket.socket() as listener:
        home = Path(tmp)
        (home / ".local/bin").mkdir(parents=True)
        (home / ".local/bin/gladterm").touch()
        key = home / "host"
        sp.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", key], check=True)
        fingerprint = sp.check_output(
            ["ssh-keygen", "-lf", home / "host.pub"], text=True
        ).split()[1]
        (home / "client.pub").write_text(authorization + "\n")
        (home / "config").write_text(CONFIG.replace("MaxSessions 0", "MaxSessions 1"))
        (home / "passwd").write_text(
            f"gladterm:x:{os.getuid()}:{os.getgid()}::/home/gladterm:/bin/sh\n"
        )
        (home / "group").write_text(f"gladterm:x:{os.getgid()}:\n")
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        listener.settimeout(0.3)
        port = listener.getsockname()[1]
        # Only the test PTY, a temporary home and the CLI are visible to sshd.
        # fmt: off
        server = [
            "bwrap", "--unshare-all", "--die-with-parent",
            "--ro-bind", "/usr", "/usr", "--symlink", "usr/bin", "/bin",
            "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib64", "/lib64",
            "--dev", "/dev", "--proc", "/proc",
            "--ro-bind", home / "passwd", "/etc/passwd",
            "--ro-bind", home / "group", "/etc/group",
            "--ro-bind", home, "/home/gladterm", "--ro-bind", SSHD, "/sshd",
            "--ro-bind", BIN / "gladterm", "/home/gladterm/.local/bin/gladterm",
            "--ro-bind", path, f"/tmp/gladterm-{os.getuid()}/control",
            "/sshd/sbin/sshd", "-i", "-e", "-f", "/home/gladterm/config",
        ]
        # fmt: on
        stop = threading.Event()
        children = []

        def accept():
            while not stop.is_set():
                try:
                    sock, _ = listener.accept()
                except TimeoutError:
                    continue
                with sock:
                    children.append(
                        sp.Popen(
                            server,
                            stdin=sock,
                            stdout=sock,
                            env={"PATH": "/bin:/usr/bin"},
                        )
                    )

        thread = threading.Thread(target=accept)
        thread.start()
        try:
            yield port, fingerprint, children
        finally:
            stop.set()
            thread.join()
            for child in children:
                if child.poll() is None:
                    child.terminate()
                child.wait(timeout=5)


def rpc(proc, op, **args):
    proc.stdin.write(json.dumps(dict(op=op, **args)).encode() + b"\n")
    proc.stdin.flush()
    return json.loads(proc.stdout.readline())


@contextmanager
def bridge(path, *args):
    with sp.Popen(
        [BIN / "gladterm", "--socket", path, "mobile", *args],
        stdin=sp.PIPE,
        stdout=sp.PIPE,
    ) as proc:
        try:
            yield proc
        finally:
            proc.stdin.close()
            assert proc.wait(timeout=3) == 0


def exercise():
    with daemon() as (path, client):

        def controlled():
            return client.call("list")["sessions"][0]["controlled"]

        with bridge(path) as reader:
            assert not rpc(reader, "sessions")["result"]["writable"]
            first = rpc(reader, "watch", id=1)["result"]
            for op in ("claim", "close", "spawn", "live", "input"):
                assert "error" in rpc(reader, op, id=1)
            assert "error" in rpc(reader, "claim")
            assert "error" in rpc(
                reader, "send", text="bad", revision=first["revision"]
            )
            assert not controlled()
        with bridge(path, "--control") as writer, bridge(path, "--control") as other:
            assert rpc(writer, "sessions")["result"]["writable"]
            rpc(writer, "watch", id=1)
            rpc(other, "watch", id=1)
            screen = rpc(writer, "claim")["result"]
            assert "error" in rpc(other, "claim")
            assert controlled()
            seq = screen["revision"]
            assert "error" in rpc(writer, "send", text="echo hi\n", revision=seq)
            assert rpc(writer, "send", text="echo $((6*7))", revision=seq) == {
                "result": None
            }
            assert "error" in rpc(writer, "send", text="\r", revision=seq)

            def echoed():
                frame = rpc(writer, "poll")["result"]
                if frame and "6*7" in frame["text"]:
                    return frame

            typed = wait(echoed)
            assert "\n42\n" not in typed["text"]
            assert rpc(writer, "send", text="\r", revision=typed["revision"]) == {
                "result": None
            }
            wait(
                lambda: "\n42\n" in (rpc(other, "poll")["result"] or {}).get("text", "")
            )
            assert not rpc(writer, "release")["result"]["controlled"]
            assert rpc(other, "claim")["result"]["controlled"]
        wait(lambda: not controlled())
        print(
            "Read-only, two controllers, single-line input, stale Enter, Bash 42, release on EOF OK"
        )


if __name__ == "__main__":
    exercise()
