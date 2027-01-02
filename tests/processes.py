"""Look at another process of this user on Linux or macOS."""

import os
import socket
import subprocess
import sys
import time
from pathlib import Path

LINUX = sys.platform == "linux"
# The PATH of a private service, including the Python that runs these tests.
PATH = ":".join(dict.fromkeys([str(Path(sys.executable).parent), "/usr/bin", "/bin"]))


def alive(pid):
    """Whether the process still exists, also as a zombie."""
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    return True


def listens(path):
    """Whether a service accepts connections. Its socket file exists a bit earlier."""
    with socket.socket(socket.AF_UNIX) as client:
        try:
            client.connect(str(path))
        except (FileNotFoundError, ConnectionRefusedError):
            return False
        return True


def wait_for_service(process, path):
    deadline = time.monotonic() + 30
    while not listens(path):
        if process.poll() is not None or time.monotonic() > deadline:
            raise RuntimeError(f"gladtermd did not start: {process.poll()}")
        time.sleep(0.01)


def program(pid):
    """The program of a session on Linux. Our launchers stay above their agent."""
    path = Path(f"/proc/{pid}")
    try:
        if not (path / "comm").read_text().startswith("gladterm-"):
            return pid
        started = (path / f"task/{pid}/children").read_text().split()
    except (FileNotFoundError, ProcessLookupError):
        return None  # It has ended.
    return int(started[0]) if started else None


def terminal(pid):
    return subprocess.check_output(
        ["ps", "-o", "tty=", "-p", str(pid)], text=True
    ).strip()


def _lsof(pid, files):
    # lsof can fail for unrelated files after printing the requested ones.
    result = subprocess.run(
        ["/usr/sbin/lsof", "-a", "-p", str(pid), "-d", files, "-Ffn"],
        check=False,
        capture_output=True,
        text=True,
    )
    return result.stdout.splitlines()


def directory(pid):
    if LINUX:
        return Path(f"/proc/{pid}/cwd").resolve()
    return Path(next(line[1:] for line in _lsof(pid, "cwd") if line[0] == "n"))


def descriptors(pid):
    if LINUX:
        return len(os.listdir(f"/proc/{pid}/fd"))
    return sum(line[0] == "f" for line in _lsof(pid, "0-9999"))
