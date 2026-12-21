"""One ordered command channel and one demand-driven frame reader per view."""

import json
import queue
import socket
import threading
import time


class Connection:
    def __init__(self, path):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(4)
        self.socket.connect(path)
        self.reader = self.socket.makefile("rb")
        self.lines = []

    def call(self, op, **args):
        self.socket.sendall(json.dumps(dict(op=op, **args)).encode() + b"\n")
        line = self.reader.readline()
        if not line:
            raise ConnectionError("Server disconnected. Check gladtermd and reconnect.")
        response = json.loads(line)
        if "error" in response:
            raise ValueError(response["error"])
        if op == "poll" and args.get("delta") and "lines" in response:
            # Rows of a published frame stay immutable, even during text selection.
            lines = []
            for i, row in enumerate(response["lines"]):
                if row is None or isinstance(row, int):
                    source = i if row is None else row
                    if not 0 <= source < len(self.lines):
                        raise ValueError("Invalid previous row in terminal update")
                    row = self.lines[source]
                lines.append(row)
            self.lines = response["lines"] = lines
        return response

    def close(self):
        self.reader.close()
        self.socket.close()


class View:
    def __init__(self, path, session, frame, error, instance):
        self.session, self.frame, self.error = session, frame, error
        self.commands = queue.Queue(128)
        self.stop = threading.Event()
        self.visible = threading.Event()
        self.ready = threading.Event()
        self.ready.set()
        control = Connection(path)
        try:
            claim = control.call("claim", id=session, instance=instance)
            self.instance = claim["instance"]
            frames = Connection(path)
        except (OSError, ValueError):
            control.close()
            raise
        for func, conn in ((self.poll, frames), (self.write, control)):
            threading.Thread(target=self.run, args=(func, conn), daemon=True).start()

    def run(self, fn, conn):
        from gi.repository import GLib

        try:
            fn(conn, GLib.idle_add)
        except (OSError, ValueError) as e:
            if not self.stop.is_set():
                GLib.idle_add(self.disconnected, str(e))
        finally:
            conn.close()

    def disconnected(self, reason):
        if not self.stop.is_set():
            self.close()
            self.error(reason)

    def poll(self, conn, idle):
        seq = 0
        while not self.stop.is_set():
            self.visible.wait()
            if self.stop.is_set():
                break
            start = time.monotonic()
            data = conn.call(
                "poll",
                id=self.session,
                instance=self.instance,
                after=seq,
                wait=1000,
                delta=True,
                row_refs=True,
            )
            if data["seq"] != seq:
                seq = data["seq"]
                self.ready.clear()
                idle(self.deliver, data)
                self.ready.wait()
                self.stop.wait(max(0, start + 1 / 60 - time.monotonic()))

    def deliver(self, data):
        try:
            if not self.stop.is_set():
                self.frame(data)
        finally:
            self.ready.set()

    def write(self, conn, idle):
        while not self.stop.is_set():
            command = self.commands.get()
            if command is None:
                return
            op, args, accepted = command
            try:
                conn.call(op, id=self.session, **args)
            except ValueError as e:
                idle(self.error, str(e))
            else:
                if accepted:
                    idle(accepted)

    def close(self):
        self.stop.set()
        self.visible.set()
        self.ready.set()
        if self.commands.empty():
            self.commands.put_nowait(None)

    def send(self, op, *, accepted=None, **args):
        if self.stop.is_set():
            self.error("Disconnected. Reattach to the session.")
            return
        try:
            self.commands.put_nowait((op, args, accepted))
            return True
        except queue.Full:
            self.error("Input dropped. Wait for the process to catch up.")
