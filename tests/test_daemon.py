"""Black-box Linux PTY tests. Build target/release/loomd before running."""

import json
import socket
import subprocess
import tempfile
import time
import unittest
from pathlib import Path


def visible(frame):
    return "\n".join("".join(run[1] for run in row) for row in frame["lines"])


def request(op, **fields):
    return json.dumps(dict(op=op, **fields)).encode() + b"\n"


class DaemonTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        home = tempfile.TemporaryDirectory()
        cls.addClassCleanup(home.cleanup)
        cls.path = home.name + "/loom.sock"
        binary = Path(__file__).resolve().parents[1] / "target/release/loomd"
        cls.server = subprocess.Popen(
            [binary, cls.path],
            cwd=home.name,
            env={"HOME": home.name, "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"},
        )
        cls.addClassCleanup(cls.server.wait, timeout=5)
        cls.addClassCleanup(cls.server.terminate)
        deadline = time.monotonic() + 5
        while not Path(cls.path).is_socket():
            if cls.server.poll() is not None or time.monotonic() > deadline:
                raise RuntimeError("loomd did not start")
            time.sleep(0.01)

    def connect(self):
        client = socket.socket(socket.AF_UNIX)
        client.settimeout(3)
        client.connect(self.path)
        return client

    def rpc(self, op, **fields):
        # Disconnect between requests. The daemon must keep the PTY and parser.
        with self.connect() as client, client.makefile("rb") as stream:
            client.sendall(request(op, **fields))
            return json.loads(stream.readline())

    def spawn(self, source, cols=80, rows=8):
        result = self.rpc(
            "spawn", argv=["/usr/bin/python3", "-c", source], cols=cols, rows=rows
        )
        self.assertIn("pid", result)
        self.sid = result["id"]
        self.addCleanup(self.rpc, "close", id=self.sid)
        return result["pid"]

    def wait_for(self, needle="", *, exited=False):
        deadline = time.monotonic() + 3
        seq = 0
        last = ""
        while time.monotonic() < deadline:
            frame = self.rpc("poll", id=self.sid, after=seq, wait=200)
            self.assertNotIn("error", frame)
            if "lines" not in frame:
                continue
            seq = frame["seq"]
            last = visible(frame)
            if needle in last and (not exited or frame["exit"] is not None):
                return frame
            if frame["exit"] is not None:
                break
        self.fail(f"Expected {needle!r}, exited={exited}. Last screen: {last[:400]!r}")

    def type_bytes(self, data, **fields):
        return self.rpc("input", id=self.sid, data=list(data), **fields)

    def test_detached_program_can_query_cursor_and_terminal_size(self):
        self.spawn(r"""
import os, tty
tty.setraw(0)
os.write(1, b'\x1b[3;17H\x1b[6n\x1b[18t')
result = b''
while not result.endswith(b't'):
    result += os.read(0, 1024)
print(repr(result))
""")
        self.wait_for(r"b'\x1b[3;17R\x1b[8;8;80t'", exited=True)

    def test_unclosed_synchronized_update_becomes_visible_without_more_output(self):
        self.spawn(r"""
import os
os.write(1, b'\x1b[?2026hfinished')
input()
""")
        frame = self.wait_for("finished")
        self.assertIsNone(frame["exit"])
        self.assertEqual(frame["cursor"], [8, 0])

    def test_resize_reaches_application_and_stale_paste_is_rejected(self):
        self.spawn("""
import os
print("ready", flush=True)
data = input()
w, h = os.get_terminal_size()
print(f"got {data} at {w}x{h}")
""")
        first = self.wait_for("ready")
        self.assertIn("error", self.rpc("resize", id=self.sid, cols=1, rows=5))
        self.assertIn("ok", self.rpc("resize", id=self.sid, cols=50, rows=7))
        stale = self.type_bytes(b"old\r", expected=first["seq"])
        self.assertIn("review", stale["error"])
        current = self.wait_for("ready")
        self.assertEqual((current["cols"], current["rows"]), (50, 7))
        self.assertIn("ok", self.type_bytes("中文\r".encode(), expected=current["seq"]))
        done = self.wait_for("got 中文 at 50x7", exited=True)
        self.assertNotIn("old", visible(done))
        self.assertIn("error", self.type_bytes(b"\r"))

    def test_split_utf8_and_csi_survive_detach_and_alternate_screen(self):
        self.spawn(r"""
import os, tty
tty.setraw(0)
for chunk in [b'A\xe5\x80', b'\x8bB\x1b[?10', b'49h\x1b[HALT']:
    os.write(1, chunk)
    os.read(0, 1)
os.write(1, b'\x1b[?1049l')
""")
        self.wait_for("A")
        self.type_bytes(b"1")
        primary = self.wait_for("A個B")
        self.assertEqual(primary["cursor"], [4, 0])
        self.assertEqual(primary["lines"][0][1][5], 2)
        self.type_bytes(b"2")
        alt = self.wait_for("ALT")
        self.assertIn("alt", alt["modes"])
        self.assertNotIn("A個B", visible(alt))
        self.type_bytes(b"3")
        restored = self.wait_for("A個B", exited=True)
        self.assertNotIn("alt", restored["modes"])
        self.assertEqual(restored["lines"], primary["lines"])

    def test_scrollback_evicts_oldest_rows_and_typing_returns_to_live_view(self):
        self.spawn(
            """
for i in range(1200):
    print(f"row-{i:04d}")
print("ready", flush=True)
print("received", input())
""",
            rows=5,
        )
        first = self.wait_for("ready")
        self.assertEqual(first["history"], 1000)
        self.rpc("scroll", id=self.sid, delta=1200)
        history = self.wait_for("row-")
        self.assertEqual(history["offset"], 1000)
        self.assertIsNone(history["cursor"])
        self.assertNotIn("row-0000", visible(history))
        self.type_bytes(b"now\r")
        self.assertEqual(self.wait_for("received now", exited=True)["offset"], 0)

    def test_unread_frame_does_not_block_another_application(self):
        self.spawn(
            "print('é' * 25500 + 'done', flush=True); input()", cols=256, rows=100
        )
        self.wait_for("done")
        with self.connect() as slow:
            slow.sendall(request("poll", id=self.sid, after=0, wait=0))
            slow.recv(1)  # Much more than a socket buffer remains unread.
            self.spawn("print('reply:', input())")
            self.type_bytes(b"still responsive\r")
            self.wait_for("reply: still responsive", exited=True)

    def test_close_releases_pty_and_reaps_process_ignoring_hangup(self):
        pid = self.spawn("""
import signal
signal.signal(signal.SIGHUP, signal.SIG_IGN)
print("ready", flush=True)
signal.pause()
""")
        self.wait_for("ready")
        self.assertIn("ok", self.rpc("close", id=self.sid))
        self.assertIn("error", self.rpc("poll", id=self.sid, after=0, wait=0))
        deadline = time.monotonic() + 2
        while Path(f"/proc/{pid}").exists():
            if time.monotonic() > deadline:
                self.fail("closed application was not reaped")
            time.sleep(0.01)

    def test_child_inherits_only_standard_terminal_descriptors(self):
        self.spawn("""
import os
print("tty", [fd for fd in range(64) if os.isatty(fd)])
""")
        self.wait_for("tty [0, 1, 2]", exited=True)

    def test_leader_reaped_even_if_descendant_holds_slave(self):
        pid = self.spawn("""
import os, signal, time
signal.signal(signal.SIGHUP, signal.SIG_IGN)
leader = f"/proc/{os.getpid()}"
if os.fork() == 0:
    deadline = time.monotonic() + 4
    while os.path.exists(leader) and time.monotonic() < deadline:
        time.sleep(0.01)
else:
    print("leader finished", flush=True)
""")
        self.wait_for("leader finished", exited=True)
        self.assertFalse(Path(f"/proc/{pid}").exists())

    @unittest.skipUnless(Path("/usr/bin/vim.tiny").exists(), "install vim-tiny")
    def test_vim_edit_survives_resize_and_saved_file_preserves_unicode(self):
        self.spawn(
            """
import os
os.execv('/usr/bin/vim.tiny', ['vi', '-Nu', 'NONE', '-i', 'NONE', '-n', 'sample.txt'])
""",
            rows=24,
        )
        self.assertIn("alt", self.wait_for("~")["modes"])
        text = "你好 e\u0301"
        self.type_bytes(("i" + text).encode())
        self.wait_for(text)
        self.rpc("resize", id=self.sid, cols=48, rows=12)
        self.type_bytes(b"!")
        resized = self.wait_for(text + "!")
        self.assertEqual(len(resized["lines"]), 12)
        self.type_bytes(b"\x1b:wq\r")
        self.assertNotIn("alt", self.wait_for(exited=True)["modes"])
        saved = Path(self.path).parent / "sample.txt"
        self.assertEqual(saved.read_bytes(), (text + "!\n").encode())

    def test_guarded_paste_refuses_hidden_prompt_during_synchronized_update(self):
        # The child has already moved to another prompt, but the terminal is
        # deliberately holding back the redraw. A matching seq is insufficient.
        self.spawn(r"""
import os, tty
tty.setraw(0)
os.write(1, b'Compose message\r\n\x1b[?2026hChoose 1/2')
key = os.read(0, 1)
os.write(1, b'\x1b[?2026l\r\nReceived: ' + key)
""")
        held = self.wait_for("Compose message")
        self.assertNotIn("Choose", visible(held))
        self.assertIn("error", self.type_bytes(b"1", expected=held["seq"]))
        # The watchdog releases the unfinished redraw. Normal terminal input
        # stays available and should be the only byte received by the menu.
        self.wait_for("Choose 1/2")
        self.type_bytes(b"2")
        self.wait_for("Received: 2", exited=True)
