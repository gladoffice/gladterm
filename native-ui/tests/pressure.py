"""Burst keyboard input via the real GPUI grid while its private service stalls."""

import json
import os
import signal
import socket
import socketserver
import sys
import unittest
from contextlib import suppress
from pathlib import Path
from threading import Thread
from time import monotonic, sleep

from crash import window
from flow import CLI, SOCKET, Desktop, click, count, wait, x

PROBE = r"""
import os, tty
tty.setraw(0)
with open("keys", "wb", buffering=0) as f:
    os.write(1, b'ready')
    while True:
        data = os.read(0, 4096)
        f.write(data)
        os.write(1, str(len(data)).encode()+b' ')
"""


class Delay(socketserver.StreamRequestHandler):
    """Real service, with 30 ms of extra latency before each input reply."""

    def handle(self):
        with socket.socket(socket.AF_UNIX) as upstream:
            upstream.connect(SOCKET)
            # The test window can close during either half of a delayed exchange.
            with upstream.makefile("rb") as frames, suppress(BrokenPipeError, ConnectionResetError):
                for packet in self.rfile:
                    request = json.loads(packet)
                    if request["op"] == "input":
                        self.server.inputs.append(bytes(request["data"]))
                    upstream.sendall(packet)
                    reply = frames.readline()
                    if request["op"] == "input":
                        sleep(0.030)
                    self.wfile.write(reply)


class Pressure(Desktop):
    def setUp(self):
        self.path = Path.home() / "keys"
        self.start(sys.executable, "-IS", "-c", PROBE)
        wait("raw input recorder", lambda: "ready" in self.raw())

    def test_slow_link_preserves_order(self):
        local = str(Path.home() / "proxy")
        with socketserver.ThreadingUnixStreamServer(local, Delay) as relay:
            relay.inputs = []
            thread = Thread(target=relay.serve_forever)
            thread.start()
            try:
                with window(self.sid, [CLI[0], "--socket", local]):
                    wait(
                        "terminal",
                        lambda: count((56, 189, 248), (610, 8, 710, 44)) > 1200,
                    )
                    text = "abcdefghijklmnopqrstuvwxyz" * 3
                    start = monotonic()
                    x("type", "--delay", "2", text)
                    x("key", "Tab", "Return")
                    wait("last byte", lambda: self.path.read_bytes().endswith(b"\r"))
                    print(
                        f"{len(relay.inputs)} input requests, {(monotonic() - start) * 1000:.0f} ms until PTY file contained Return"
                    )
                    self.assertEqual(self.path.read_bytes(), text.encode() + b"\t\r")
                    self.assertEqual(relay.inputs[0], b"a")
                    self.assertEqual(relay.inputs[-1], b"\r")
                    self.assertLess(len(relay.inputs), len(text))
            finally:
                relay.shutdown()
                thread.join()

    def test_return_cannot_execute_an_incomplete_line(self):
        path = self.path
        with self.window():
            x("key", "a")
            wait("first byte", lambda: path.read_bytes() == b"a")
            self.daemon.send_signal(signal.SIGSTOP)
            try:
                os.waitid(os.P_PID, self.daemon.pid, os.WSTOPPED)
                x("type", "--delay", "2", "b" * 210)
                sleep(0.4)
            finally:
                self.daemon.send_signal(signal.SIGCONT)
            wait("accepted prefix", lambda: len(path.read_bytes()) >= 120)
            sleep(0.4)
            x("key", "Return")
            sleep(0.35)
            received = path.read_bytes()
            self.assertNotIn(
                b"\r",
                received,
                f"executed after receiving {len(received) - 1} of 211 bytes",
            )
            self.assertLess(len(received), 211)
            click(155, 164)
            x("key", "ctrl+u", "q")
            wait("explicit resume", lambda: path.read_bytes() == received + b"\x15q")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    unittest.main(verbosity=2)
