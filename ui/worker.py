"""One trusted local Python extension per process. Linux, GLib default context."""

import json
import os
import signal
import socket
import sys
from collections.abc import Callable

if __name__ != "__main__":
    import subprocess
    import threading

    from gi.repository import GLib

LIMIT = 1024 * 1024
COLD_MS = 1000
WARM_MS = 350


def _encode(obj):
    message = json.dumps(obj, ensure_ascii=False, allow_nan=False).encode() + b"\n"
    if len(message) > LIMIT:
        raise ValueError("plugin message exceeds 1 MiB")
    return message


def _serve(path, fd, parent):
    import ctypes
    import resource
    import runpy

    # A plugin stuck in handle() cannot observe EOF when the GTK process dies.
    pr_set_pdeathsig = 1
    if ctypes.CDLL(None).prctl(pr_set_pdeathsig, signal.SIGKILL, 0, 0, 0) != 0:
        raise OSError("could not set parent death signal")
    if os.getppid() != int(parent):
        return
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    memory = 256 * 1024**2
    resource.setrlimit(resource.RLIMIT_AS, (memory, memory))

    with socket.socket(fileno=int(fd)) as channel, channel.makefile("rb") as stream:
        try:
            handle = runpy.run_path(path)["handle"]
            for line in stream:
                result = handle(json.loads(line))
                if not isinstance(result, dict):
                    raise TypeError("handle must return a dict")
                channel.sendall(_encode([None, result]))
        except Exception as exc:  # noqa: BLE001 - extension exceptions cross IPC
            channel.sendall(_encode([f"{type(exc).__name__}: {str(exc)[:240]}", None]))


class Worker:
    """Issue a single request at a time. Errors close the instance."""

    def __init__(self, path: str, on_error: Callable[[str], None]):
        self.path = path
        self.on_error = on_error
        self._closed = False
        self._proc = None
        self._callback = None
        self._read = self._write = self._timer = 0
        self._out = b""
        self._in = bytearray()

    def _start(self):
        channel, child = socket.socketpair()
        with child:
            try:
                self._proc = subprocess.Popen(
                    [
                        sys.executable,
                        "-I",
                        "-B",
                        __file__,
                        self.path,
                        str(child.fileno()),
                        str(os.getpid()),
                    ],
                    pass_fds=(child.fileno(),),
                    start_new_session=True,
                    stdin=subprocess.DEVNULL,
                    stdout=subprocess.DEVNULL,
                    stderr=subprocess.DEVNULL,
                )
            except OSError:
                channel.close()
                raise
        self._channel = channel
        channel.setblocking(False)
        self._read = self._watch(GLib.IO_IN, self._receive)

    def _watch(self, event, callback):
        return GLib.io_add_watch(
            self._channel.fileno(),
            GLib.PRIORITY_DEFAULT,
            event | GLib.IO_HUP | GLib.IO_ERR,
            callback,
        )

    @property
    def busy(self) -> bool:
        return self._callback is not None

    def request(self, payload: dict, callback: Callable[[dict], None]):
        if self._closed or self.busy:
            raise RuntimeError("plugin closed or busy")
        self._callback = callback
        timeout = COLD_MS if self._proc is None else WARM_MS
        self._timer = GLib.timeout_add(
            timeout, self._fail, f"plugin timed out after {timeout} ms"
        )
        try:
            self._out = memoryview(_encode(payload))
            if self._proc is None:
                self._start()
            self._write = self._watch(GLib.IO_OUT, self._send)
        except (ValueError, TypeError, RecursionError, OSError) as exc:
            GLib.source_remove(self._timer)
            self._timer = GLib.idle_add(self._fail, str(exc))

    def _send(self, *_):
        try:
            self._out = self._out[self._channel.send(self._out) :]
        except BlockingIOError:
            return True
        except OSError as exc:
            return self._fail(str(exc))
        if self._out:
            return True
        self._write = 0
        return False

    def _receive(self, *_):
        try:
            data = self._channel.recv(65536)
            if not data:
                return self._fail("plugin process exited")
            self._in += data
            if len(self._in) > LIMIT or not self.busy:
                return self._fail("unexpected plugin output")
            if b"\n" not in data:
                return True
            error, result = json.loads(self._in)
        except BlockingIOError:
            return True
        except (OSError, ValueError, RecursionError) as exc:
            return self._fail(str(exc))
        if error is not None:
            return self._fail(error)

        GLib.source_remove(self._timer)
        self._timer = 0
        self._in.clear()
        callback, self._callback = self._callback, None
        callback(result)
        return not self._closed

    def _fail(self, reason):
        self.close()
        self.on_error(f"{reason}. Fix the plugin and reload.")
        return False

    def close(self):
        if self._closed:
            return
        self._closed = True
        for source in (self._read, self._write, self._timer):
            if source:
                GLib.source_remove(source)
        self._callback = None
        self._out = b""
        self._in = bytearray()
        if self._proc is not None:
            self._channel.close()
            try:
                os.killpg(self._proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            threading.Thread(target=self._proc.wait, daemon=True).start()


if __name__ == "__main__":
    _serve(*sys.argv[1:])
