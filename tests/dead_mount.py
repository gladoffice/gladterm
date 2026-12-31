"""A private FUSE folder that stops answering, like a lost network share.

Only the folder `project` does. The mount itself always answers, so `df` and the
desktop of the person who runs the tests never wait for it.
"""

import contextlib
import os
import socket
import struct
import subprocess
import threading
import time

LOOKUP, FORGET, GETATTR, STATFS, INIT, INTERRUPT, BATCH_FORGET = 1, 2, 3, 17, 26, 36, 42
OPENDIR, READDIR = 27, 28
ENOENT, EIO, ENOSYS = 2, 5, 38
# The folders by the number of the one above and their name.
CHILDREN = {(1, b"project"): 2, (2, b"src"): 3}


def _folder(node):
    now = int(time.time())
    times = struct.pack("6Q", node, 0, 0, now, now, now)
    return times + struct.pack(
        "10I", 0, 0, 0, 0o40755, 2, os.getuid(), os.getgid(), 0, 4096, 0
    )


class DeadMount:
    """A folder with the folders `project/src` inside. See `dead`."""

    def __init__(self, path):
        self.path = path
        self.dead = False
        self.waiting = threading.Event()
        self.listed = 0  # How often somebody has read `project`.
        self.unanswered = []
        ours, theirs = socket.socketpair()
        with ours, theirs:
            subprocess.run(
                ["fusermount3", "-o", "fsname=gladterm-test,nosuid,nodev", "--", path],
                env={**os.environ, "_FUSE_COMMFD": str(theirs.fileno())},
                pass_fds=[theirs.fileno()],
                check=True,
            )
            _, [self.device], _, _ = socket.recv_fds(ours, 1, 1)
        self.thread = threading.Thread(target=self._serve, daemon=True)
        self.thread.start()

    def _reply(self, unique, data=b"", error=0):
        os.write(self.device, struct.pack("IiQ", 16 + len(data), -error, unique) + data)

    def _serve(self):
        while True:
            try:
                data = os.read(self.device, 1 << 20)
            except OSError:
                return  # Unmounted.
            self._answer(data)

    def _answer(self, data):
        _, op, unique, node = struct.unpack_from("IIQQ", data)
        if op == INIT:
            reply = struct.pack(
                "4I2H2I2H8I", 7, 31, 0, 0, 0, 0, 65536, 1, 0, 0, *[0] * 8
            )
            self._reply(unique, reply)
        elif op in (FORGET, INTERRUPT, BATCH_FORGET):
            pass
        elif op == STATFS:
            self._reply(unique, bytes(80))
        elif op == GETATTR and node == 1:
            self._reply(unique, struct.pack("QII", 0, 0, 0) + _folder(1))
        elif (
            op == LOOKUP
            and (child := CHILDREN.get((node, data[40:-1]))) is None
            and not (self.dead and node > 1)
        ):
            self._reply(unique, error=ENOENT)
        elif self.dead:
            self.unanswered.append(data)
            self.waiting.set()
        elif op == LOOKUP:
            self._reply(
                unique, struct.pack("4Q2I", child, 0, 0, 0, 0, 0) + _folder(child)
            )
        elif op == GETATTR:
            self._reply(unique, struct.pack("QII", 0, 0, 0) + _folder(node))
        elif op == OPENDIR:
            self._reply(unique, bytes(16))
        elif op == READDIR:
            (offset,) = struct.unpack_from("Q", data, 48)
            entry = struct.pack("2Q2I8s", 3, 1, 3, 4, b"src")
            first = node == 2 and offset == 0
            self.listed += first
            self._reply(unique, entry if first else b"")
        else:
            self._reply(unique, error=ENOSYS)

    def callers(self):
        """The threads that wait for an answer."""
        return {struct.unpack_from("I", data, 32)[0] for data in self.unanswered}

    def revive(self):
        """Answer again, also what has waited."""
        self.dead = False
        waiting, self.unanswered = self.unanswered, []
        for data in waiting:
            with contextlib.suppress(OSError):  # The caller was killed.
                self._answer(data)

    def close(self):
        # The mount stays until every request has an answer.
        self.dead = False
        for data in self.unanswered:
            (unique,) = struct.unpack_from("Q", data, 8)
            with contextlib.suppress(OSError):  # The caller was killed.
                self._reply(unique, error=EIO)
        subprocess.run(["fusermount3", "-u", "-z", "--", self.path], check=False)
        self.thread.join(3)
        os.close(self.device)


@contextlib.contextmanager
def dead_mount(path):
    os.mkdir(path)
    mount = DeadMount(str(path))
    try:
        yield mount
    finally:
        mount.close()
