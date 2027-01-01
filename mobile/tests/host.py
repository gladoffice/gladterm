"""Private PTY plus loopback-only sshd. No real account or keys are used."""

import json
import os
import socket
import subprocess as sp
import threading
import time
from base64 import urlsafe_b64decode, urlsafe_b64encode
from contextlib import closing, contextmanager, suppress
from pathlib import Path
from select import select
from tempfile import TemporaryDirectory
from urllib.parse import urlsplit, urlunsplit

from tests.ssh_tunnel import SSHD, server_config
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


def connect(path):
    """Connect, or return None while the service does not listen yet."""
    try:
        return Connection(str(path))
    except ConnectionRefusedError:
        return None


@contextmanager
def daemon(argv=None):
    """Run ARGV as session 1, or Bash until it is ready for input."""
    with TemporaryDirectory() as tmp:
        path = Path(tmp) / "control"
        with sp.Popen(
            [BIN / "gladtermd", path],
            cwd=tmp,
            env={"LANG": "C.UTF-8", "HOME": tmp, "PATH": "/bin:/usr/bin", "PS1": "$ "},
        ) as process:
            try:
                wait(path.is_socket)
                with closing(wait(lambda: connect(path))) as client:
                    reply = client.call(
                        "spawn",
                        argv=argv or ["bash", "--noprofile", "--norc", "-i"],
                        cols=44,
                        rows=12,
                    )
                    assert reply["id"] == 1
                    wait(
                        lambda: (
                            argv
                            or "bracketed"
                            in client.call("poll", id=1, after=0, wait=0)["modes"]
                        )
                    )
                    yield path, client
            finally:
                process.terminate()


def text(client, session=1):
    frame = client.call("poll", id=session, after=0, wait=0)
    return "\n".join("".join(run[1] for run in row) for row in frame["lines"])


def fill_screen(path, client):
    """Print rows, so that a test can measure how much of the terminal is visible."""
    # Only a connection that ends gives control back and leaves CLIENT its own.
    with closing(Connection(str(path))) as other:
        other.call("input", id=1, data=list(b"seq 9\r"))
        wait(lambda: "\n9\n$" in text(client))
    wait(lambda: not client.call("list")["sessions"][0]["controlled"])


def read_line(process):
    if not select([process.stdout], [], [], 10)[0]:
        raise TimeoutError("The host did not report its pairing state")
    return process.stdout.readline().strip()


@contextmanager
def invitation(path, *, control=False, prefix=(), address="127.0.0.1"):
    """Share as the desktop panel does. Closing the input revokes the share."""
    args = [*prefix, BIN / "gladterm", "--socket", path, "share", "--pipe"]
    args += ["--lan", address]
    if control:
        args.append("--control")
    with sp.Popen(args, stdin=sp.PIPE, stdout=sp.PIPE, text=True) as process:
        try:
            code = read_line(process)
            assert code.startswith("gladterm://pair/")
            yield process, code
        finally:
            process.stdin.close()
            try:
                process.wait(timeout=5)
            except sp.TimeoutExpired:
                process.kill()
                raise


@contextmanager
def unconfirmed(code):
    """Yield an invitation like CODE for one connection that loses an answer.

    A line of more than 300 bytes still reaches the computer. Nothing comes back from
    then on, and the connection ends with this context.
    """
    start, secret = code.split("#")
    url = urlsplit(urlsafe_b64decode(urlsplit(start).path.lstrip("/") + "=="))
    silent = threading.Event()

    def forward(source, target, answers):
        # An end of the connection in any form ends both directions.
        try:
            while data := source.recv(65536):
                if answers and silent.is_set():
                    continue
                if not answers and len(data) > 300:
                    silent.set()
                target.sendall(data)
        except OSError:
            pass
        for end in (source, target):
            with suppress(OSError):
                end.shutdown(socket.SHUT_RDWR)

    with socket.create_server(("127.0.0.1", 0)) as listener:
        # A Mac does not wake a waiting accept when the listener ends.
        listener.settimeout(120)

        def serve():
            try:
                phone = listener.accept()[0]
            except OSError:
                return
            with phone, socket.create_connection(("127.0.0.1", url.port)) as host:
                ends.extend((phone, host))
                back = threading.Thread(target=forward, args=(host, phone, True))
                back.start()
                forward(phone, host, False)
                back.join()

        ends = [listener]
        thread = threading.Thread(target=serve)
        thread.start()
        port = listener.getsockname()[1]
        address = url._replace(netloc=f"{url.hostname.decode()}:{port}".encode())
        path = urlsafe_b64encode(urlunsplit(address)).decode().rstrip("=")
        try:
            yield f"gladterm://pair/{path}#{secret}"
        finally:
            for end in ends:
                with suppress(OSError):
                    end.shutdown(socket.SHUT_RDWR)
            thread.join()


@contextmanager
def ssh_host(path, authorization, program="/home/gladterm/.local/bin/gladterm"):
    """Offer SSH to a computer that has only PROGRAM installed."""
    if not (SSHD / "sbin/sshd").exists():
        raise FileNotFoundError("Extract sshd as described in tests/ssh_tunnel.py")
    with TemporaryDirectory() as tmp, socket.socket() as listener:
        home = Path(tmp)
        (home / ".local/bin").mkdir(parents=True)
        if program.startswith("/home/gladterm/"):
            (home / ".local/bin/gladterm").touch()
        key = home / "host"
        sp.run(["ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", key], check=True)
        fingerprint = sp.check_output(
            ["ssh-keygen", "-lf", home / "host.pub"], text=True
        ).split()[1]
        (home / "client.pub").write_text(authorization + "\n")
        (home / "config").write_text(
            server_config("AllowStreamLocalForwarding local\nMaxSessions 1")
        )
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
            "--ro-bind", BIN / "gladterm", program,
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


def approval_session(client):
    # A fixture producer announces a prompt, then blocks waiting for input.
    # The catalog can show the status without exporting the path or event data.
    program = r"""
echo '{"event":"permission","data":"private prompt"}' > "$GLADTERM_EVENT_DIR/events.jsonl"
echo 'Awaiting choice'
read choice
echo 'Input received'
"""
    session = client.call(
        "spawn",
        argv=["/bin/sh", "-c", program],
        events="acp:/fixture-private/fixture-agent",
        workspace="private project",
        cols=44,
        rows=12,
    )
    wait(
        lambda: (
            "Awaiting choice"
            in str(client.call("poll", id=session["id"], after=0, wait=0)["lines"])
        )
    )
    return session["id"]


def navigation(path, client):
    # A real raw PTY changes cursor mode and reports each keystroke as hex.
    program = r"""
import sys, tty
tty.setraw(0)
for mode in ("normal", "application"):
    print(("\x1b[?1h" if mode == "application" else "") + mode, end="\r\n", flush=True)
    for _ in range(4):
        print(sys.stdin.buffer.read(3).hex(), end="\r\n", flush=True)
for _ in range(4):
    print(sys.stdin.buffer.read(1).hex(), end="\r\n", flush=True)
print("\x1b[>1ukitty", end="\r\n", flush=True)
for length in (5, 7):
    print(sys.stdin.buffer.read(length).hex(), end="\r\n", flush=True)
"""
    session = client.call(
        "spawn", argv=["python3", "-I", "-c", program], cols=44, rows=20
    )
    with bridge(path, "--control") as writer:
        rpc(writer, "watch", id=session["id"])
        frame = rpc(writer, "claim")["result"]

        def wait_for(marker):
            def contains():
                update = rpc(writer, "poll")["result"]
                if update and marker in update["text"].splitlines():
                    return update

            return wait(contains)

        def press(name, sequence):
            nonlocal frame
            assert rpc(writer, "press", key=name, revision=frame["revision"]) == {
                "result": None
            }
            frame = wait_for(sequence.hex())

        for mode, prefix in [("normal", b"\x1b["), ("application", b"\x1bO")]:
            if mode not in frame["text"]:
                frame = wait_for(mode)
            for name, suffix in zip(["up", "down", "right", "left"], b"ABCD"):
                press(name, prefix + bytes([suffix]))
        for name, key in [
            ("tab", b"\t"),
            ("escape", b"\x1b"),
            ("enter", b"\r"),
            ("interrupt", b"\x03"),
        ]:
            press(name, key)
        if "kitty" not in frame["text"]:
            frame = wait_for("kitty")
        press("escape", b"\x1b[27u")
        press("interrupt", b"\x1b[99;5u")


def interrupt(path, client):
    """Ctrl+C stops a program that never stops drawing. Enter stays strict."""
    program = "trap 'echo stopped; exec cat' INT; while :; do date +%N; sleep .05; done"
    session = client.call("spawn", argv=["bash", "-c", program], cols=44, rows=12)
    with bridge(path, "--control") as writer:
        rpc(writer, "watch", id=session["id"])
        old = rpc(writer, "claim")["result"]["revision"]
        time.sleep(0.5)
        assert "error" in rpc(writer, "press", key="enter", revision=old)
        assert rpc(writer, "press", key="interrupt", revision=old) == {"result": None}
        wait(lambda: "stopped" in text(client, session["id"]))


def return_to_bottom(path, client):
    """The live screen of a program that never stops drawing is one tap away."""
    program = "seq 40; while :; do date +%N; sleep .05; done"
    session = client.call("spawn", argv=["bash", "-c", program], cols=44, rows=12)
    # A time has nine digits. The numbers before it are in the history now.
    wait(lambda: len(text(client, session["id"]).split("\n")[0]) == 9)
    # The desktop scrolls up. Only a connection that ends gives control back.
    with closing(Connection(str(path))) as desktop:
        desktop.call("scroll", id=session["id"], delta=5)
    with bridge(path, "--control") as writer:
        rpc(writer, "watch", id=session["id"])
        assert "error" in rpc(writer, "live"), "Scrolled without control"
        old = wait(lambda: rpc(writer, "claim").get("result"))
        assert old["offset"] > 0
        assert "error" in rpc(writer, "press", key="interrupt", revision=1)
        time.sleep(0.5)
        live = rpc(writer, "live")["result"]
        assert live["offset"] == 0 and live["revision"] > old["revision"]
        # A key for the earlier view never reaches the live screen.
        assert "error" in rpc(writer, "press", key="enter", revision=old["revision"])
        assert "error" in rpc(writer, "send", text="x", revision=old["revision"])


def exercise():
    with daemon() as (path, client):

        def controlled():
            return client.call("list")["sessions"][0]["controlled"]

        with bridge(path) as reader:
            catalog = rpc(reader, "sessions")["result"]
            assert not catalog["writable"]
            item = catalog["entries"][0]
            assert set(item) == {"id", "pid", "controlled", "program", "state"}
            assert item["program"] == "bash" and item["state"] == "running"
            first = rpc(reader, "watch", id=1)["result"]
            for op in ("claim", "close", "spawn", "live", "input"):
                assert "error" in rpc(reader, op, id=1)
            assert "error" in rpc(reader, "claim")
            assert "error" in rpc(
                reader, "send", text="bad", revision=first["revision"]
            )
            assert "error" in rpc(reader, "press", key="up", revision=first["revision"])
            assert not controlled()
        with bridge(path, "--control") as writer, bridge(path, "--control") as other:
            assert rpc(writer, "sessions")["result"]["writable"]
            rpc(writer, "watch", id=1)
            rpc(other, "watch", id=1)
            screen = rpc(writer, "claim")["result"]
            assert "error" in rpc(other, "claim")
            assert controlled()
            seq = screen["revision"]
            assert "error" in rpc(other, "press", key="enter", revision=seq)
            assert "error" in rpc(writer, "press", key="\x1b[A", revision=seq)
            for text in ("echo hi\n", "\t", "\r", "\x1b[A", "\x03"):
                assert "error" in rpc(writer, "send", text=text, revision=seq)
            assert rpc(writer, "send", text="echo $((6*7))", revision=seq) == {
                "result": None
            }

            def echoed():
                frame = rpc(writer, "poll")["result"]
                if frame and "6*7" in frame["text"]:
                    return frame

            typed = wait(echoed)
            assert "\n42\n" not in typed["text"]
            assert "error" in rpc(writer, "press", key="enter", revision=seq)
            assert rpc(writer, "press", key="enter", revision=typed["revision"]) == {
                "result": None
            }
            wait(
                lambda: "\n42\n" in (rpc(other, "poll")["result"] or {}).get("text", "")
            )
            assert not rpc(writer, "release")["result"]["controlled"]
            assert rpc(other, "claim")["result"]["controlled"]
        wait(lambda: not controlled())
        agent = approval_session(client)
        with bridge(path) as reader:
            catalog = rpc(reader, "sessions")["result"]
            entry = next(s for s in catalog["entries"] if s["id"] == agent)
            assert entry["program"] == "fixture-agent" and entry["state"] == "approval"
            assert "private" not in str(catalog)
            assert "Awaiting choice" in rpc(reader, "watch", id=agent)["result"]["text"]
        navigation(path, client)
        interrupt(path, client)
        return_to_bottom(path, client)
        print(
            "Read-only, handoff, stale Enter, Bash 42, raw keys and both cursor modes OK"
        )


if __name__ == "__main__":
    exercise()
