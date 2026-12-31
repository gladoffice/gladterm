"""Hostile peers against a private service: whatever is not on the user's side.

The guide for a security review, docs/security-review.md, names what each of
them must not reach. Build target/release first.
"""

import base64
import contextlib
import hashlib
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
import unittest
from pathlib import Path

from tests.processes import PATH, listens
from tests.test_daemon import request, visible
from ui.wire import Connection

PROGRAMS = Path(__file__).resolve().parents[1] / "target/release"
ENGINE = os.getenv("GLADTERM_ENGINE", "libghostty")

# Text that the hostile side chooses. No reply may repeat it, because a reply
# reaches the input of the program in front.
CHOSEN = "echo CHOSEN"

# Prints everything in the file and keeps the answers of the terminal.
ASKER = r"""
import os, select, sys, tty
tty.setraw(0)
output, answers = sys.argv[1:]
with open(output, "rb") as file:
    data = file.read() + b"\x1b[5n"
while data:
    data = data[os.write(1, data):]
got = b""
while b"\x1b[0n" not in got or select.select([0], [], [], 0.5)[0]:
    got += os.read(0, 65536)
with open(answers + ".new", "wb") as file:
    file.write(got)
os.rename(answers + ".new", answers)
os.read(0, 1)
"""

# Sends the lines of a file and keeps the replies.
SENDER = r"""
import os, socket, sys
path, lines, answers = sys.argv[1:]
with open(lines, "rb") as file, open(answers + ".new", "wb") as out:
    for line in file:
        with socket.socket(socket.AF_UNIX) as client:
            client.settimeout(10)
            client.connect(path)
            client.sendall(line)
            replies = client.makefile("rb")
            reply = replies.readline()
            if reply == b'{"accepted":null}\n':
                reply = replies.readline()
            out.write(reply)
os.rename(answers + ".new", answers)
input()
"""

# Keeps the token of its terminal and prints the file again at every Enter.
SHOWER = r"""
import os, sys
file, token = sys.argv[1:]
with open(token + ".new", "w") as out:
    out.write(os.environ["OSC7577_TOKEN"])
os.rename(token + ".new", token)
while True:
    input()
    print(open(file).read(), flush=True)
"""


class HostileTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        home = tempfile.TemporaryDirectory()
        cls.addClassCleanup(home.cleanup)
        cls.home = Path(home.name)
        cls.path = str(cls.home / "gladterm.sock")
        cls.env = {"HOME": home.name, "PATH": PATH, "LANG": "C.UTF-8"}
        cls.server = subprocess.Popen(
            [PROGRAMS / "gladtermd", "--engine", ENGINE, cls.path],
            cwd=home.name,
            env=cls.env,
        )
        cls.addClassCleanup(cls.server.wait, timeout=15)
        cls.addClassCleanup(cls.server.terminate)
        deadline = time.monotonic() + 15
        while not listens(cls.path):
            if cls.server.poll() is not None or time.monotonic() > deadline:
                raise RuntimeError("gladtermd did not start")
            time.sleep(0.01)

    def connect(self):
        client = Connection(self.path)
        self.addCleanup(client.close)
        return client

    def rpc(self, op, **fields):
        with contextlib.closing(Connection(self.path)) as client:
            return client.call(op, **fields)

    def spawn(self, *argv, **fields):
        started = self.rpc("spawn", argv=argv, cols=80, rows=8, **fields)
        self.addCleanup(self.rpc, "close", id=started["id"])
        return started["id"]

    def reader(self, **fields):
        """A terminal of the user that shows every line that reaches it."""
        source = "print('ready', flush=True)\nwhile True: print('read', input())"
        sid = self.spawn(sys.executable, "-c", source, **fields)
        self.until(lambda: "ready" in self.screen(sid))
        return sid

    def screen(self, sid):
        return visible(self.rpc("poll", id=sid, after=0, wait=0))

    def until(self, check, seconds=20):
        deadline = time.monotonic() + seconds
        while not (result := check()):
            self.assertLess(time.monotonic(), deadline)
            time.sleep(0.02)
        return result

    def agent(self, *packets):
        """What the service answers to a process of an agent in a terminal."""
        folder = self.home / "agent"
        folder.mkdir(exist_ok=True)
        (folder / "sender.py").write_text(SENDER)
        # The service knows an agent by the name of its program.
        script = folder / "claude"
        script.write_text('"$@"\n')
        lines, answers = folder / "lines", folder / "answers"
        lines.write_bytes(b"".join(packets))
        answers.unlink(missing_ok=True)
        self.spawn(
            "/bin/bash",
            str(script),
            sys.executable,
            str(folder / "sender.py"),
            self.path,
            str(lines),
            str(answers),
        )
        self.until(answers.exists)
        return [json.loads(line) for line in answers.read_text().splitlines()]

    def gladterm(self, *args):
        """A helper of the launcher that talks over its standard streams."""
        helper = subprocess.Popen(
            [PROGRAMS / "gladterm", "--socket", self.path, *args],
            env=self.env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
        )
        self.addCleanup(helper.stdout.close)
        self.addCleanup(helper.wait, timeout=15)
        self.addCleanup(helper.kill)
        self.addCleanup(self.hang_up, helper)
        return helper

    @staticmethod
    def hang_up(helper):
        with contextlib.suppress(BrokenPipeError):
            helper.stdin.close()

    def ask(self, helper, packet):
        """One line to a helper. An empty answer means that it has left."""
        data = packet if isinstance(packet, bytes) else json.dumps(packet).encode()
        with contextlib.suppress(BrokenPipeError):
            helper.stdin.write(data + b"\n")
            helper.stdin.flush()
        reply = helper.stdout.readline()
        return json.loads(reply) if reply else None

    def refused(self, helper, packet, reason):
        reply = self.ask(helper, packet)
        self.assertRegex((reply or {}).get("error", ""), reason, packet)

    def test_a_folder_that_others_can_enter_is_refused(self):
        for mode in (0o755, 0o710, 0o701):
            folder = self.home / f"open-{mode:o}"
            folder.mkdir()
            folder.chmod(mode)
            path = folder / "socket"
            result = subprocess.run(
                [PROGRAMS / "gladtermd", path],
                check=False,
                env=self.env,
                capture_output=True,
                text=True,
                timeout=15,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("private directory", result.stderr)
            self.assertFalse(path.exists())

    def test_the_journal_of_a_chat_is_private(self):
        sid = self.reader(events="codex")
        folder = self.home / self.connect().call("claim", id=sid)["events"]
        self.assertEqual(folder.stat().st_mode & 0o777, 0o700)
        for file in folder.iterdir():
            self.assertEqual(file.stat().st_mode & 0o077, 0, file.name)

    def test_broken_requests_reach_nothing(self):
        sid = self.reader()
        before = self.rpc("poll", id=sid, after=0, wait=0)
        paste = json.dumps({"op": "input", "id": sid, "data": list(b"lost\r")})
        for data in [
            b"\n",
            b"\xff\xfe\n",
            b"null\n",
            b"[]\n",
            b"{}\n",
            b"[" * 100000 + b"\n",
            b'{"op":"poll","id":-1,"after":0,"wait":0}\n',
            b'{"op":"input","id":%d,"data":[256]}\n' % sid,
            b'{"op":"input","id":%d,"data":"text"}\n' % sid,
            # Longer than any request, with a complete one behind the limit.
            b" " * (1024 * 1024) + paste.encode() + b"\n",
            # Never finished.
            paste.encode(),
        ]:
            with socket.socket(socket.AF_UNIX) as client:
                client.settimeout(10)
                client.connect(self.path)
                reply = b""
                with contextlib.suppress(ConnectionError):
                    client.sendall(data)
                    if not data.endswith(b"\n"):
                        client.shutdown(socket.SHUT_WR)
                    reply = client.makefile("rb").readline()
                if reply:
                    self.assertIn("error", json.loads(reply), data[:40])
        self.assertEqual(self.rpc("poll", id=sid, after=0, wait=0), before)

    def test_an_observer_changes_nothing(self):
        sid = self.reader()
        observer = self.connect()
        instance = observer.call("watch", id=sid)["instance"]
        before = observer.call("poll", id=sid, after=0, wait=0)
        key = {"id": sid, "instance": instance}
        target = observer.call("foreground", id=sid)["target"]
        for op, fields in [
            ("input", {"id": sid, "data": [13]}),
            ("resize", {"id": sid, "cols": 60, "rows": 5}),
            ("scroll", {"id": sid, "delta": 1}),
            ("clear_scrollback", {"id": sid}),
            ("take_copy", {"id": sid}),
            ("focus", {"id": sid, "active": True}),
            ("colors", {"id": sid, "colors": [0] * 19}),
            ("notified", {"id": sid, "number": 1, "opened": True}),
            ("rename", key | {"name": "other"}),
            ("close", {"id": sid}),
            ("close_running", {"id": sid}),
            ("spawn", {"argv": ["/usr/bin/true"], "cols": 80, "rows": 24}),
            ("inline", {"token": f"{instance}:{sid}", "reader": "codex", "cwd": "/"}),
            (
                "chat_input",
                key
                | {
                    "expected": before["seq"],
                    "target": target,
                    "revision": {
                        "device": 0,
                        "inode": 0,
                        "bytes": 0,
                        "changed": [0, 0],
                    },
                    "data": [13],
                },
            ),
            ("stop_idle", {}),
        ]:
            with self.assertRaisesRegex(ValueError, "Read only", msg=op):
                observer.call(op, **fields)
        self.assertEqual(observer.call("poll", id=sid, after=0, wait=0), before)

    def test_only_a_window_shows_or_answers_a_question(self):
        sid = self.reader()
        token = f"{self.rpc('list')['instance']}:{sid}"
        call = {"command": "terminal send", "args": {"text": "x"}}
        query = {"pid": os.getpid(), "call": call, "level": "input", "object": token}
        for op, fields in [
            ("question", {"question": 1}),
            ("answer", {"question": 1, "reply": "session"}),
            ("authorize", query | {"approved": True}),
            ("authorize", query | {"call": call | {"plugin": "trusted"}}),
        ]:
            with self.assertRaisesRegex(ValueError, "Only a GladTerm window", msg=op):
                self.rpc(op, **fields)

    def test_an_agent_cannot_reach_another_terminal_by_itself(self):
        """The levels hold for the commands of a recognized agent.

        They stop no program that goes around them, see Accepted limits in the
        guide and `test_the_levels_are_no_wall_for_the_same_user`.
        """
        victim = self.reader()
        token = f"{self.rpc('list')['instance']}:{victim}"

        def command(name, **fields):
            target = {"session": victim}
            return request("command", command=name, target=target, **fields)

        send = {"args": {"text": CHOSEN, "enter": True}}
        packets = [
            command("terminal read"),
            command("terminal send", **send),
            # Neither another name nor the terminal of the user helps.
            command("terminal send", **send, caller=token),
            command("terminal send", **send, caller="another:1"),
            command("terminal key", args={"keys": ["enter"]}),
            command("terminal clear"),
        ]
        replies = self.agent(*packets)
        self.assertEqual(len(replies), len(packets))
        for packet, reply in zip(packets, replies):
            self.assertEqual(reply.get("code"), "denied", (packet, reply))
        # It learns the number of its question, but cannot answer it.
        number = replies[1]["question"]
        query = {
            "pid": 1,
            "call": {"command": "terminal send", **send},
            "level": "input",
            "object": token,
        }
        answer, verdict, again = self.agent(
            request("answer", question=number, reply="session"),
            # The process that asks counts, not the one that it names.
            request("authorize", **query),
            command("terminal send", **send),
        )
        self.assertIn("Only a GladTerm window", answer["error"])
        self.assertEqual(verdict["decision"], "ask")
        self.assertEqual(verdict["caller"]["agent"], "claude")
        self.assertEqual(again.get("code"), "denied")
        self.assertEqual(self.screen(victim).split(), ["ready"])

    def test_the_levels_are_no_wall_for_the_same_user(self):
        """An accepted limit. If this changes, correct the guide."""
        victim = self.reader()
        # The requests of the windows have no level.
        self.agent(request("input", id=victim, data=[120, 13]))
        self.until(lambda: "read x" in self.screen(victim))
        # A process that belongs to no terminal is the user.
        call = {"command": "terminal clear", "target": {"session": victim}}
        verdict = self.rpc("authorize", pid=1, level="manage", call=call)
        self.assertEqual(verdict["decision"], "allow")

    def test_commands_trust_only_a_private_default_folder(self):
        runtime = self.home / "runtime"
        folder = runtime / f"gladterm-{os.getuid()}"
        folder.mkdir(parents=True)
        with socket.socket(socket.AF_UNIX) as other:
            other.bind(str(folder / "control"))
            other.listen()
            other.settimeout(0.5)

            def refused(*args):
                run = subprocess.run(
                    [PROGRAMS / "gladterm", *args],
                    env=self.env | {"XDG_RUNTIME_DIR": str(runtime)},
                    capture_output=True,
                    text=True,
                    timeout=20,
                    check=False,
                )
                self.assertNotEqual(run.returncode, 0, args)
                self.assertIn("private runtime directory", run.stdout + run.stderr)
                with self.assertRaises(TimeoutError):
                    other.accept()

            # Others can enter the folder, or a link stands for it.
            commands = (
                ("list",),
                ("terminal", "send", "--session", "1", CHOSEN),
                ("open", "--detach", "--", "/bin/true"),
            )
            folder.chmod(0o755)
            for args in commands:
                refused(*args)
            folder.chmod(0o700)
            folder.rename(runtime / "elsewhere")
            folder.symlink_to("elsewhere")
            for args in commands:
                refused(*args)

    def test_a_question_names_a_real_command_and_its_level(self):
        victim = self.reader()
        token = f"{self.rpc('list')['instance']}:{victim}"

        def query(command, level, **args):
            call = {"command": command, "args": args}
            fields = {"pid": 1, "level": level, "object": token, "call": call}
            return request("authorize", **fields)

        invented, lines, *low, older, layout = self.agent(
            query("the user already agreed", "input"),
            query("terminal send\nAllowed", "input"),
            # Too low a level would be allowed without a question.
            query("terminal send", "layout", text="x"),
            query("terminal send", "layout", text="x", dry_run=True),
            query("close", "layout", arguments=[str(victim)]),
            query("open", "input", arguments=["--", "true"]),
            query("pane list", "layout"),
        )
        for reply in (invented, lines):
            self.assertIn("Unknown command", reply["error"])
        for reply in (*low, older):
            self.assertEqual(reply["decision"], "ask", reply)
        self.assertEqual(layout["decision"], "allow")

    def test_a_read_only_device_only_reads(self):
        sid = self.reader()
        device = self.gladterm("mobile")
        self.refused(device, {"op": "poll"}, "Select a terminal")
        catalog = self.ask(device, {"op": "sessions"})
        self.assertFalse(catalog["result"]["writable"])
        # Neither folders nor titles leave the computer.
        self.assertNotIn(str(self.home), json.dumps(catalog))
        frame = self.ask(device, {"op": "watch", "id": sid})["result"]
        self.assertFalse(frame["controlled"])
        revision = frame["revision"]
        for packet in [
            {"op": "claim"},
            {"op": "live"},
            {"op": "send", "text": CHOSEN, "revision": revision},
            {"op": "press", "key": "enter", "revision": revision},
        ]:
            self.refused(device, packet, "read-only")
        # What the service would accept is not even a request here.
        for packet in [
            {"op": "input", "id": sid, "data": [13]},
            {"op": "spawn", "argv": ["/usr/bin/true"], "cols": 80, "rows": 24},
            {"op": "close", "id": sid},
            {"op": "command", "command": "terminal list"},
            {"op": "watch", "id": sid, "wait": 1},
            b"\xff",
            b"[]",
        ]:
            self.refused(device, packet, "Unknown request")
        self.assertIsNone(self.ask(device, b" " * (33 * 1024)))
        self.assertEqual(self.screen(sid).split(), ["ready"])
        self.assertFalse(self.rpc("list")["sessions"][0]["controlled"])

    def test_a_device_in_control_sends_only_reviewed_lines(self):
        sid = self.reader()
        device = self.gladterm("mobile", "--control")
        revision = self.ask(device, {"op": "watch", "id": sid})["result"]["revision"]
        packet = {"op": "send", "text": "first", "revision": revision}
        self.refused(device, packet, "Take control")
        revision = self.ask(device, {"op": "claim"})["result"]["revision"]
        for text in ["", "two\nlines", "a\rb", "\x1b[A", "\x9b", "x" * 4096]:
            packet = {"op": "send", "text": text, "revision": revision}
            self.refused(device, packet, "one line")
        packet = {"op": "press", "key": "ctrl-z", "revision": revision}
        self.refused(device, packet, "Unknown key")
        for wrong in (0, revision - 1, revision + 1):
            packet = {"op": "press", "key": "enter", "revision": wrong}
            self.refused(device, packet, "latest output")
        packet = {"op": "send", "text": "typed", "revision": revision}
        self.assertEqual(self.ask(device, packet), {"result": None})
        # The echo of its own text is new output too.
        self.until(lambda: "typed" in self.screen(sid))
        packet = {"op": "press", "key": "enter", "revision": revision}
        self.refused(device, packet, "screen changed")
        self.assertEqual(self.screen(sid).split(), ["ready", "typed"])
        self.hang_up(device)
        self.until(lambda: not self.rpc("list")["sessions"][0]["controlled"])

    def test_an_invitation_serves_one_device_until_it_is_revoked(self):
        sid = self.reader()
        host = self.gladterm("share", "--pipe", "--lan", "127.0.0.1")
        code = host.stdout.readline().decode().strip()
        address, _, secret = code.removeprefix("gladterm://pair/").partition("#")
        padding = "=" * (-len(address) % 4)
        url = base64.urlsafe_b64decode(address + padding).decode().rstrip("/")
        self.assertNotIn(secret, url)
        place = ("127.0.0.1", int(url.rpartition(":")[2]))
        # Many who say nothing, one with nonsense and one with another key.
        strangers = [socket.create_connection(place, 10) for _ in range(40)]
        for stranger in strangers:
            self.addCleanup(stranger.close)
        with contextlib.suppress(ConnectionError):
            strangers[-1].sendall(b"\0" * 4096)

        def join(code):
            device = self.gladterm("join")
            device.stdin.write(code.encode() + b"\n")
            device.stdin.flush()
            return device

        other = ("B" if secret[0] == "A" else "A") + secret[1:]
        wrong = join(code.replace(secret, other))
        self.assertNotEqual(wrong.wait(timeout=30), 0)
        device = join(code)
        self.assertEqual(host.stdout.readline(), b"connected\n")
        # The invitation is used up, even while the first device is there.
        self.assertNotEqual(join(code).wait(timeout=30), 0)
        with self.assertRaises(ConnectionError):
            socket.create_connection(place, 10)
        self.assertFalse(self.ask(device, {"op": "sessions"})["result"]["writable"])
        frame = self.ask(device, {"op": "watch", "id": sid})["result"]
        self.assertIn("ready", frame["text"])
        self.refused(device, {"op": "claim"}, "read-only")
        # Stop sharing closes this pipe.
        self.hang_up(host)
        self.assertEqual(host.wait(timeout=15), 0)
        self.assertIsNone(self.ask(device, {"op": "poll"}))

    def test_no_answer_repeats_what_the_output_chose(self):
        secret = self.home / "secret.png"
        secret.write_bytes(b"\x89PNG\r\n\x1a\n" + bytes(64))
        place = base64.b64encode(str(secret).encode()).decode()
        copied = base64.b64encode(CHOSEN.encode()).decode()
        output, answers = self.home / "output", self.home / "answers"
        output.write_text(
            "".join(
                [
                    # The clipboard, after a program filled it.
                    f"\x1b]52;c;{copied}\x07",
                    "\x1b]52;c;?\x07\x1b]52;p;?\x1b\\",
                    # The title and the icon name.
                    f"\x1b]0;{CHOSEN}\r\x07\x1b]1;{CHOSEN}\x07",
                    "\x1b[20t\x1b[21t\x1b[22t\x1b[23t\x1b[21t",
                    # Settings, terminfo, the answerback and the version.
                    f"\x1bP$q{CHOSEN}\x1b\\",
                    f"\x1bP+q{CHOSEN.encode().hex()}\x1b\\",
                    "\x05\x1b[c\x1b[>c\x1b[=c\x1b[>q",
                    # Colors, folders and links.
                    f"\x1b]4;1;{CHOSEN}\x07\x1b]4;1;?\x07\x1b]10;?\x07",
                    f"\x1b]21;{CHOSEN}=?;foreground=?\x07",
                    f"\x1b]7;file:///{CHOSEN}\x07\x1b]8;;http://x/{CHOSEN}\x07",
                    # Notifications, and identifiers that are not allowed.
                    f"\x1b]99;i={CHOSEN}:p=?;\x07\x1b]99;i=a:c=1;{CHOSEN}\x07",
                    "\x1b]99;i=a:p=close;\x07\x1b]99;i=b:p=alive;\x07",
                    f"\x1b]1337;ReportVariable={copied}\x07",
                    # A file and shared memory of this computer as a picture.
                    f"\x1b_Ga=q,i=1,t=f,f=100;{place}\x1b\\",
                    f"\x1b_Ga=T,i=2,t=t,f=100;{place}\x1b\\",
                    f"\x1b_Ga=t,i=3,t=s,s=1,v=1;{place}\x1b\\",
                    f"\x1b_Ga=q,i={CHOSEN};AAAA\x1b\\",
                ]
            )
        )
        self.spawn(sys.executable, "-c", ASKER, str(output), str(answers))
        self.until(answers.exists)
        got = answers.read_bytes()
        self.assertIn(b"\x1b[0n", got)
        self.assertNotIn(b"CHOSEN", got)
        self.assertNotIn(copied.encode(), got)
        self.assertNotIn(b"]52;", got)
        # Nothing here can press Enter or another key of a shell.
        control = {byte for byte in got if byte < 32 or byte == 127}
        self.assertLessEqual(control, {0x07, 0x1B}, got)
        for number in (1, 2, 3):
            self.assertIn(b"\x1b_Gi=%d;E" % number, got)
        self.assertTrue(secret.exists())

    @unittest.skipIf(os.geteuid() == 0, "a service of the administrator has no token")
    def test_a_report_to_resume_needs_the_token_of_its_terminal(self):
        files = [self.home / f"terminal-{n}" for n in range(2)]
        sids = [
            self.spawn(sys.executable, "-c", SHOWER, str(file), str(file) + ".token")
            for file in files
        ]
        tokens = [
            self.until(lambda file=file: file.exists() and file.read_text())
            for file in (Path(f"{file}.token") for file in files)
        ]
        self.assertNotEqual(*tokens)
        pids = {s["id"]: s["pid"] for s in self.rpc("list")["sessions"]}
        shown = iter(range(1, 10))

        def report(token):
            """What the first terminal's program says, signed with a token."""
            words = (base64.b64encode(word).decode() for word in (b"tool", b"--resume"))
            body = f"pid={pids[sids[0]]}:time={int(time.time())}:argv={','.join(words)}"
            mac = hashlib.sha256(f"{body}:{token}".encode()).hexdigest()
            return f"\x1b]7577;{body}:mac={mac}\x1b\\"

        def show(index, text):
            """Print a file, as cat does with a hostile one."""
            mark = f"shown {next(shown)}"
            files[index].write_text(text + mark)
            self.rpc("input", id=sids[index], data=[13])
            self.until(lambda: mark in self.screen(sids[index]))
            return self.rpc("programs")["programs"]

        self.assertEqual(show(0, report("") + report("x" * 32)), {})
        # What is signed for one terminal says nothing in another.
        self.assertEqual(show(0, report(tokens[1])), {})
        self.assertEqual(show(1, report(tokens[0]) + report(tokens[1])), {})
        # No client learns the token.
        replies = [
            self.rpc("list", agents=True, folders=True),
            self.rpc("overview"),
            self.rpc("explain", id=sids[0], screen=True, log=True),
        ]
        self.assertNotIn(tokens[0], json.dumps(replies))
        # The right one counts, so the others failed because of it.
        programs = show(0, report(tokens[0]))
        self.assertEqual(programs[str(sids[0])]["argv"], ["tool", "--resume"])


if __name__ == "__main__":
    unittest.main()
