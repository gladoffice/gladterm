"""One session in trouble must not disturb the others or leave anything behind."""

import contextlib
import fcntl
import json
import os
import resource
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

from tests.dead_mount import dead_mount
from tests.processes import LINUX, PATH, descriptors
from ui.wire import Connection

DAEMON = Path(__file__).resolve().parents[1] / "target/release/gladtermd"
HOOK = DAEMON.with_name("gladterm-claude")


def visible(frame):
    return "\n".join("".join(run[1] for run in row) for row in frame["lines"])


def stopped(pid):
    return ") T" in Path(f"/proc/{pid}/stat").read_text()


class Service(unittest.TestCase):
    def setUp(self):
        home = tempfile.TemporaryDirectory()
        self.addCleanup(home.cleanup)
        self.home = Path(home.name)
        self.path = home.name + "/gladterm.sock"
        self.addCleanup(self.stop)
        self.start()

    def start(self, daemon=DAEMON):
        env = {"HOME": str(self.home), "PATH": PATH, "LANG": "C.UTF-8"}
        self.server = subprocess.Popen(
            # Only the test for a full disk needs the trap. ENOSPC kills nobody.
            ["/bin/sh", "-c", "trap '' XFSZ; exec \"$@\"", "sh", daemon, self.path],
            cwd=self.home,
            env=env,
            stderr=subprocess.DEVNULL,
        )
        self.until("the service", self.listens)

    def listens(self):
        # The socket file appears a moment before it takes connections.
        with contextlib.suppress(OSError):
            Connection(self.path).close()
            return True

    def stop(self):
        if self.server.poll() is None:
            self.server.kill()
            self.server.wait()

    def until(self, what, ready, seconds=5):
        deadline = time.monotonic() + seconds
        while not (result := ready()):
            self.assertLess(time.monotonic(), deadline, f"No sign of {what}")
            time.sleep(0.02)
        return result

    def connect(self):
        connection = Connection(self.path)
        self.addCleanup(connection.close)
        return connection

    def call(self, op, **fields):
        with contextlib.closing(Connection(self.path)) as connection:
            return connection.call(op, **fields)

    def spawn(self, *argv, **fields):
        fields = {"cols": 80, "rows": 8, **fields}
        return self.call("spawn", argv=list(argv), **fields)["id"]

    def screen(self, session):
        return visible(self.call("poll", id=session, after=0, wait=0))

    def later(self, op, **fields):
        """Send a request that can take long. Returns a function for its result."""
        result = []
        connection = Connection(self.path)
        connection.socket.settimeout(30)

        def run():
            try:
                result.append(connection.call(op, **fields))
            except (OSError, RuntimeError, ValueError) as error:
                result.append(error)
            finally:
                connection.close()

        thread = threading.Thread(target=run, daemon=True)
        thread.start()

        def answer(seconds):
            thread.join(seconds)
            self.assertTrue(result, f"No answer to {op}")
            return result[0]

        return answer

    def open_files(self):
        """A window that stays connected, and the process ID of its helper."""
        window = self.connect()
        window.call("files")
        window.call("open", folder=str(self.home))
        rows = subprocess.check_output(["ps", "-Ao", "pid=,ppid=,args="], text=True)
        rows = [row.split(None, 2) for row in rows.splitlines()]
        own = [row for row in rows if "--internal-files" in row[-1]]
        [helper] = [pid for pid, up, _ in own if up == str(self.server.pid)]
        return helper

    def check_end_with_service(self, helper):
        self.server.kill()
        self.server.wait()

        def ended():
            row = subprocess.run(
                ["ps", "-o", "stat=", "-p", helper],
                check=False,
                capture_output=True,
                text=True,
            ).stdout
            return not row.strip() or row.startswith("Z")

        # The connection of the window is still open.
        self.until("the end of the helper", ended)


class Helpers(Service):
    def test_a_helper_for_files_ends_with_a_killed_service(self):
        self.check_end_with_service(self.open_files())


@unittest.skipUnless(LINUX, "FUSE")
class DeadMounts(Service):
    def setUp(self):
        super().setUp()
        self.typist = self.connect()
        self.other = self.spawn("/bin/cat")
        self.typed = 0

    def check_other(self):
        """A key in an unrelated session still comes back at once."""
        self.typed += 1
        word = f"key{self.typed}"
        self.typist.call("input", id=self.other, data=list(f"{word}\r".encode()))
        self.until(word, lambda: word in self.screen(self.other), 1.5)

    def test_listing_a_running_session_in_a_hung_folder(self):
        with dead_mount(self.home / "share") as share:
            folder = str(share.path) + "/project"
            shell = self.spawn("/bin/cat", cwd=folder)
            share.dead = True
            listing = self.later("list", folders=True)
            self.assertTrue(share.waiting.wait(10))
            self.check_other()
            for result in [listing(10), self.call("list", folders=True)]:
                rows = {row["id"]: row for row in result["sessions"]}
                self.assertEqual(rows[shell]["current_directory"], folder)
                self.assertIn(self.other, rows)
            # Even the terminal on that mount can still use its PTY.
            self.call("input", id=shell, data=list(b"still here\r"))
            self.until("the shell", lambda: "still here" in self.screen(shell))
            self.check_other()
            self.call("close", id=shell)

    def test_new_session_in_a_dead_folder(self):
        with dead_mount(self.home / "share") as share:
            share.dead = True
            answer = self.later(
                "spawn",
                argv=["/bin/cat"],
                cwd=str(share.path) + "/project",
                cols=80,
                rows=8,
            )
            self.assertTrue(share.waiting.wait(3))
            self.check_other()
            # The window gives up after four seconds. No session may appear later.
            self.assertIn("does not respond", str(answer(4)))
            self.check_other()
        time.sleep(0.3)
        rows = self.call("list")["sessions"]
        self.assertEqual([row["id"] for row in rows], [self.other])

    def test_new_session_beside_a_shell_in_a_dead_folder(self):
        with dead_mount(self.home / "share") as share:
            shell = self.spawn("/bin/cat", cwd=str(share.path) + "/project")
            share.dead = True
            answer = self.later(
                "spawn", argv=["/bin/cat"], cwd_from=shell, cols=80, rows=8
            )
            self.assertTrue(share.waiting.wait(3))
            self.check_other()
            self.assertIn("does not respond", str(answer(4)))
            self.call("close", id=shell)

    def test_files_for_a_window_in_a_dead_folder(self):
        with dead_mount(self.home / "share") as share:
            window = self.connect()
            window.call("files")
            window.call("open", folder=str(self.home))
            self.assertTrue(window.call("list", path="share/project")["entries"])
            share.dead = True
            window.socket.settimeout(1)
            with self.assertRaises(OSError):
                window.call("list", path="share/project/src")
            self.assertTrue(share.waiting.is_set())
            self.check_other()
            # Another helper does not wait for the first one.
            other = self.connect()
            other.call("files")
            self.assertEqual(other.call("open", folder="/")["root"], "/")
            other.close()
            window.close()
            self.check_other()
            self.stop()

    def test_a_program_for_files_on_a_dead_disk(self):
        with dead_mount(self.home / "share") as share:
            # The service looks for the program beside its own file.
            self.stop()
            Path(self.path).unlink(missing_ok=True)
            service = self.home / "bin/gladtermd"
            service.parent.mkdir()
            shutil.copy(DAEMON, service)
            program = service.with_name("gladterm")
            program.symlink_to(Path(DAEMON).resolve().with_name("gladterm"))
            self.start(service)
            helper = self.open_files()
            program.unlink()
            program.write_text(f"#!{share.path}/project/program\n")
            program.chmod(0o755)
            self.typist = self.connect()
            self.other = self.spawn("/bin/cat")
            share.dead = True
            answer = self.later("files")
            self.assertTrue(share.waiting.wait(5))
            self.check_other()
            self.later("files")
            self.check_other()
            share.revive()
            self.assertIn("No such file", str(answer(5)))
            self.check_other()
            # A start that waits must not keep another helper alive.
            share.dead = True
            share.waiting.clear()
            self.later("files")
            self.assertTrue(share.waiting.wait(5))
            self.check_end_with_service(helper)

    def test_agent_command_with_a_path_in_a_dead_folder(self):
        script = self.home / "claude"
        script.write_text(f"{sys.executable} '{self.home}/ask.py'\nread wait\n")
        call = {
            "command": "file open",
            "args": {"path": str(self.home / "share/project/file")},
        }
        (self.home / "ask.py").write_text(f"""
import json, os, socket
s = socket.socket(socket.AF_UNIX)
s.connect({self.path!r})
query = dict(op="authorize", pid=0, level="manage", call={call!r})
s.sendall(json.dumps(query).encode() + b"\\n")
print("ANSWER", s.makefile().readline())
""")
        with dead_mount(self.home / "share") as share:
            share.dead = True
            agent = self.spawn("/bin/bash", str(script))
            self.until(
                "a look at the path",
                lambda: share.waiting.is_set() or "ANSWER" in self.screen(agent),
            )
            self.assertTrue(share.waiting.is_set(), "The service never looked")
            self.check_other()
            self.until("an answer", lambda: "ANSWER" in self.screen(agent))
            self.assertIn("does not respond", self.screen(agent).replace("\n", ""))

    def test_new_session_with_a_dead_profile(self):
        config = self.home / ".config"
        config.mkdir(exist_ok=True)
        with dead_mount(self.home / "share") as share:
            (config / "gladterm").symlink_to(self.home / "share/project")
            share.dead = True
            answer = self.later("spawn", argv=["/bin/cat"], cols=80, rows=8)
            self.assertTrue(share.waiting.wait(3))
            self.check_other()
            self.assertIn("does not respond", str(answer(4)))
            self.check_other()

    def test_requests_that_wait_for_a_dead_profile_take_no_threads(self):
        config = self.home / ".config"
        config.mkdir(exist_ok=True)
        with dead_mount(self.home / "share") as share:
            (config / "gladterm").symlink_to(self.home / "share/project")
            share.dead = True
            call = {"command": "terminal list", "args": {}}
            query = {"op": "authorize", "pid": 0, "level": "read", "call": call}
            # There are 512 threads for slow work.
            waiting = []
            for _ in range(600):
                waiting.append(self.connect())
                waiting[-1].socket.sendall(json.dumps(query).encode() + b"\n")
            self.assertTrue(share.waiting.wait(3))
            self.check_other()
            waiting[-1].socket.settimeout(10)
            self.assertIn(b"does not respond", waiting[-1].socket.recv(4096))
            self.assertIn("sessions", self.later("list", folders=True)(4))

    def test_a_start_that_waits_stays_the_one_of_its_agent(self):
        config = self.home / ".config/gladterm"
        config.mkdir(parents=True, exist_ok=True)
        rules = {f"agent_{name}": "allow" for name in ("read", "input", "manage")}
        (config / "settings.json").write_text(json.dumps(rules))
        (self.home / "ask.py").write_text(f"""
import json, socket, sys
s = socket.socket(socket.AF_UNIX)
s.connect({self.path!r})
s.sendall(json.dumps(json.loads(sys.argv[1])).encode() + b"\\n")
f = s.makefile()
print("ANSWER", f.readline(), f.readline() if len(sys.argv) > 2 else "")
input()
""")
        ask = f"{sys.executable} '{self.home}/ask.py'"
        query = {"op": "authorize", "pid": 0, "level": "read"}
        query["call"] = {"command": "terminal list", "args": {}}
        who = [str(self.home / "ask.py"), json.dumps(query)]

        def answer(session):
            text = lambda: self.screen(session).replace("\n", "")
            self.until("an answer", lambda: "}" in text().partition("ANSWER")[2])
            return text()

        def agent(number, *args):
            script = self.home / f"{number}/claude"
            script.parent.mkdir()
            script.write_text(f"{ask} {' '.join(args)}\nread wait\n")
            return self.spawn("/bin/bash", str(script))

        with dead_mount(self.home / "share") as share:
            shell = self.spawn("/bin/cat", cwd=str(share.path) + "/project")
            # A window asks for the permission and starts the program later, in
            # the folder of another terminal.
            argv = [sys.executable, *who]
            tab = {"command": "tab new", "args": {"argv": argv}}
            tab = {"op": "authorize", "pid": 0, "level": "input", "call": tab}
            self.assertIn("allow", answer(agent(1, f"'{json.dumps(tab)}'")))
            share.dead = True
            start = self.later("spawn", argv=argv, cwd_from=shell, cols=80, rows=8)
            self.assertTrue(share.waiting.wait(3))
            mine = self.spawn(*argv)
            share.revive()
            self.assertNotIn("claude", answer(mine))
            self.assertIn("claude", answer(start(4)["id"]))

            # The service itself starts one whose program is slow to find.
            share.waiting.clear()
            link = self.home / "python"
            link.symlink_to(f"{share.path}/project/../../interpreter")
            (self.home / "interpreter").symlink_to(sys.executable)
            argv = [str(link), *who]
            new = {"op": "command", "command": "terminal new", "args": {"argv": argv}}
            share.dead = True
            before = {s["id"] for s in self.call("list")["sessions"]}
            mover = agent(2, f"'{json.dumps(new)}'", "2")
            self.assertTrue(share.waiting.wait(3))
            start = self.later("spawn", argv=argv, cols=80, rows=8)
            self.check_other()
            share.revive()
            mine = start(4)["id"]
            self.assertNotIn("claude", answer(mine))
            self.assertIn("session", answer(mover))
            after = {s["id"] for s in self.call("list")["sessions"]}
            (new,) = after - before - {mover, mine}
            self.assertIn("claude", answer(new))

    def test_a_script_that_links_into_a_dead_folder(self):
        script = self.home / "mcode"  # An agent known only by its package.
        script.write_text("echo started\nread wait\n")
        with dead_mount(self.home / "share") as share:
            session = self.spawn("/bin/bash", str(script))
            self.until("the script", lambda: "started" in self.screen(session))
            script.unlink()
            script.symlink_to(self.home / "share/project/cli.js")
            share.dead = True
            start = time.monotonic()
            for _ in range(10):
                self.call("overview")
            # Only the first one waits, and only for a moment.
            self.assertLess(time.monotonic() - start, 1.5)
            self.assertTrue(share.waiting.is_set(), "The service never looked")
            self.check_other()

    def test_the_service_ends_while_a_folder_is_dead(self):
        with dead_mount(self.home / "share") as share:
            share.dead = True
            self.later(
                "spawn",
                argv=["/bin/cat"],
                cwd=str(share.path) + "/project",
                cols=80,
                rows=8,
            )
            self.assertTrue(share.waiting.wait(3))
            self.server.terminate()
            # Linux keeps the ended process until the mount answers. The next
            # service does not have to wait for that.
            self.until("the end", lambda: not Path(self.path).exists(), 3)
            following = subprocess.Popen(
                [DAEMON, self.path],
                cwd=self.home,
                env={"HOME": str(self.home), "PATH": PATH},
            )
            self.addCleanup(following.wait)
            self.addCleanup(following.kill)
            self.until("the next service", self.listens)
            self.assertEqual(self.call("list")["sessions"], [])
        self.server.wait(3)


class Settings(Service):
    def test_settings_that_are_no_file_keep_nobody_waiting(self):
        settings = self.home / ".config/gladterm/settings.json"
        settings.parent.mkdir(parents=True, exist_ok=True)
        # Whoever reads this waits until somebody has written it.
        os.mkfifo(settings)
        call = {"command": "terminal list", "args": {}}
        start = time.monotonic()
        self.assertIn(
            "decision", self.call("authorize", pid=0, level="read", call=call)
        )
        self.assertLess(time.monotonic() - start, 2)


class NewSessions(Service):
    def test_a_program_that_asks_at_once_belongs_to_its_session(self):
        script = self.home / "ask.py"
        script.write_text(f"""
import json, os, socket
s = socket.socket(socket.AF_UNIX)
s.connect({self.path!r})
query = dict(op="authorize", pid=0, level="read", call=dict(command="terminal list", args={{}}))
s.sendall(json.dumps(query).encode() + b"\\n")
print("ANSWER", s.makefile().readline())
input()
""")
        for _ in range(20):
            session = self.spawn(sys.executable, str(script), cols=200)
            self.until("an answer", lambda s=session: "ANSWER" in self.screen(s))
            self.assertIn(f'"session":{session}', self.screen(session))

    def test_a_client_that_leaves_early_leaves_no_session(self):
        connection = Connection(self.path)
        line = {"op": "spawn", "argv": ["/bin/cat"], "cols": 80, "rows": 8}
        connection.socket.sendall(json.dumps(line).encode() + b"\n")
        connection.close()
        time.sleep(1)
        self.assertEqual(self.call("list")["sessions"], [])


class Journals(Service):
    @unittest.skipUnless(LINUX, "macOS refuses so many connections at once")
    def test_a_stopped_writer_of_one_chat_holds_up_nobody_else(self):
        chat = self.call("spawn", argv=["/bin/cat"], events="claude", cols=80, rows=8)
        key = {name: chat[name] for name in ("instance", "id")}
        log = self.home / self.call("claim", **key)["events"] / "events.jsonl"
        log.write_bytes(b'{"event":"submitted"}\n')
        with log.open("ab") as writer:
            # A hook that was suspended in the middle of a rotation.
            fcntl.flock(writer, fcntl.LOCK_EX)
            # A phone on a bad line asks again and again. Every request once
            # took one of the 512 threads for slow work and kept it.
            for _ in range(600):
                connection = Connection(self.path)
                line = {"op": "chat_events", "after": 0, **key}
                connection.socket.sendall(json.dumps(line).encode() + b"\n")
                connection.close()
            time.sleep(0.5)
            overview = self.later("overview")(12)
            self.assertIn("sessions", overview)
        self.until(
            "the released log",
            lambda: "submitted" in self.call("chat_events", after=0, **key)["text"],
        )

    def rotation(self, log):
        """A hook of Claude Code that is frozen while it rewrites its log."""

        def hook(event, **fields):
            process = subprocess.Popen([HOOK, "--hook", log], stdin=subprocess.PIPE)
            line = {"session_id": "test", "hook_event_name": event, **fields}
            process.stdin.write(json.dumps(line).encode())
            process.stdin.close()
            return process

        hook("UserPromptSubmit", prompt="old").wait(5)
        text = {"message_id": "a", "index": 0, "delta": "old " * 9000, "final": True}
        hook("MessageDisplay", **text).wait(5)
        hook("Stop").wait(5)
        turn = log.read_bytes()
        turns = turn * ((3 << 20) // len(turn))
        # The rewrite takes less than a millisecond, so not every try meets it.
        for _ in range(200):
            log.write_bytes(turns)
            writer = hook("UserPromptSubmit", prompt="next")
            while writer.poll() is None:
                if log.stat().st_size > 16 << 20:
                    writer.send_signal(signal.SIGSTOP)
                    self.until("a frozen hook", lambda pid=writer.pid: stopped(pid))
                    if log.stat().st_size > 16 << 20:
                        self.addCleanup(writer.wait)
                        self.addCleanup(writer.kill)
                        return writer
                    writer.send_signal(signal.SIGCONT)
                    writer.wait(5)
            self.assertEqual(writer.returncode, 0)
        self.fail("No hook was caught in the middle of a rotation")

    def check_keys(self, session, word):
        for number in range(10):
            text = f"{word}{number}"
            self.call("input", id=session, data=list(f"{text}\r".encode()))
            self.until(text, lambda text=text: text in self.screen(session), 1.5)

    @unittest.skipUnless(LINUX, "The test finds the moment in /proc")
    def test_a_rotation_that_never_ends_costs_only_its_own_chat(self):
        shell = self.spawn("/bin/cat")
        chat = self.call("spawn", argv=["/bin/cat"], events="claude", cols=80, rows=8)
        key = {name: chat[name] for name in ("instance", "id")}
        log = self.home / self.call("claim", **key)["events"] / "events.jsonl"
        writer = self.rotation(log)
        self.later("chat_events", after=0, **key)
        self.check_keys(shell, "frozen")
        self.assertEqual(len(self.later("overview")(5)["sessions"]), 2)
        writer.kill()
        writer.wait(5)
        # Half a log is never shown. Its terminal and all others go on.
        with self.assertRaisesRegex(ValueError, "Chat log too large"):
            self.call("chat_events", after=0, **key)
        self.check_keys(shell, "killed")
        self.check_keys(chat["id"], "chat")
        self.assertEqual(len(self.later("overview")(5)["sessions"]), 2)

    @unittest.skipUnless(LINUX, "The test finds the moment in /proc")
    def test_the_service_starts_again_after_it_died_in_a_rotation(self):
        chat = self.call("spawn", argv=["/bin/cat"], events="claude", cols=80, rows=8)
        key = {name: chat[name] for name in ("instance", "id")}
        log = self.home / self.call("claim", **key)["events"] / "events.jsonl"
        writer = self.rotation(log)
        self.stop()
        Path(self.path).unlink()  # Clients do this before they start a service.
        self.start()
        chat = self.call("spawn", argv=["/bin/cat"], events="claude", cols=80, rows=8)
        key = {name: chat[name] for name in ("instance", "id")}
        self.check_keys(chat["id"], "again")
        self.assertEqual(self.call("chat_events", after=0, **key)["text"], "")
        # The old hook ends its rewrite in the old log and nowhere else.
        writer.send_signal(signal.SIGCONT)
        self.assertEqual(writer.wait(5), 0)
        self.assertIn(b'"checkpoint"', log.read_bytes()[:200])
        self.assertEqual(self.call("chat_events", after=0, **key)["text"], "")


class Suspended(Service):
    """SIGSTOP freezes a process like a sleeping computer does."""

    def test_the_service_wakes_with_the_same_sessions_and_owner(self):
        owner = self.connect()
        session = owner.call("spawn", argv=["/bin/cat"], cols=80, rows=8)["id"]
        owner.call("claim", id=session)
        waiting = self.later("poll", id=session, after=10**6, wait=1000)
        self.server.send_signal(signal.SIGSTOP)
        time.sleep(6)
        self.server.send_signal(signal.SIGCONT)
        waiting(10)
        row = self.call("list")["sessions"][0]
        self.assertTrue(row["controlled"])
        owner.call("input", id=session, data=list(b"awake\r"))
        self.until("the answer", lambda: "awake" in self.screen(session))

    def test_a_frozen_observer_holds_up_nobody(self):
        noisy = self.spawn("/bin/sh", "-c", "while :; do seq 1000; done")
        quiet = self.spawn("/bin/cat")
        # An observer that asks for frames and never reads the answers.
        frozen = self.connect()
        line = (
            json.dumps({"op": "poll", "id": noisy, "after": 0, "wait": 0}).encode()
            + b"\n"
        )
        frozen.socket.setblocking(False)
        with contextlib.suppress(BlockingIOError):
            for _ in range(20000):
                frozen.socket.send(line)
        for number in range(20):
            self.call("input", id=quiet, data=list(f"key{number}\r".encode()))
            self.until("a key", lambda n=number: f"key{n}" in self.screen(quiet), 2)
        before = self.memory()
        time.sleep(2)
        self.assertLess(self.memory(), before + 16 * 1024)
        self.call("close", id=noisy)

    def test_heavy_redraws_and_long_histories_leave_other_keys_alone(self):
        redraw = "while :; do printf '\\033[H'; seq -s ' ' 2000; done"
        for number in range(6):
            source = redraw if number % 2 else "seq 200000; exec cat"
            noisy = self.spawn("/bin/sh", "-c", source, cols=200, rows=60)
            self.later("poll", id=noisy, after=0, wait=1000)
        quiet = self.spawn("/bin/cat")
        for number in range(30):
            self.call("input", id=quiet, data=list(f"key{number}\r".encode()))
            self.until("a key", lambda n=number: f"key{n}" in self.screen(quiet), 2)

    def memory(self):
        if not LINUX:
            return 0
        status = Path(f"/proc/{self.server.pid}/status").read_text()
        return int(status.split("VmRSS:")[1].split()[0])


@unittest.skipUnless(LINUX, "prlimit")
class FullDisk(Service):
    """A limit of zero bytes for files refuses every write, like a full disk."""

    def limit(self, size):
        resource.prlimit(
            self.server.pid, resource.RLIMIT_FSIZE, (size, resource.RLIM_INFINITY)
        )

    def test_terminals_go_on_without_a_byte_of_space(self):
        chat = self.call("spawn", argv=["/bin/cat"], events="claude", cols=80, rows=8)
        shell = self.spawn("/bin/cat")
        self.limit(0)
        self.call("input", id=shell, data=list(b"full\r"))
        self.until("a key", lambda: "full" in self.screen(shell))
        plain = self.spawn("/bin/cat")
        with contextlib.suppress(Exception):
            self.spawn("/bin/cat", events="claude")
        self.call("input", id=plain, data=list(b"new\r"))
        self.until("a key in the new session", lambda: "new" in self.screen(plain))
        self.call("close", id=chat["id"])
        self.limit(resource.RLIM_INFINITY)
        self.spawn("/bin/cat", events="claude")
        self.assertIsNone(self.server.poll())


class LongLife(Service):
    def usage(self):
        pid = self.server.pid
        status = Path(f"/proc/{pid}/status").read_text() if LINUX else ""
        fields = dict(line.split(":", 1) for line in status.splitlines())
        children = subprocess.run(
            ["pgrep", "-P", str(pid)], check=False, capture_output=True, text=True
        )
        return {
            "files": descriptors(pid),
            "threads": int(fields.get("Threads", 0)),
            "children": len(children.stdout.split()),
            "folders": len(list(self.home.iterdir())),
        }, int(fields.get("VmRSS", "0 kB").split()[0])

    def round(self):
        sessions = []
        for number in range(100):
            events = "claude" if number % 4 == 0 else None
            source = "seq 3000; exec cat"
            sessions.append(self.spawn("/bin/sh", "-c", source, events=events))
        for number, session in enumerate(sessions):
            if number % 2:
                self.until(
                    "output", lambda session=session: "3000" in self.screen(session), 20
                )
        self.call("overview")
        for number, session in enumerate(sessions):
            if number % 3 == 0:
                # Some programs ignore the end of their terminal.
                os.kill(self.pids()[session], signal.SIGSTOP)
            self.call("close", id=session)

    def pids(self):
        return {row["id"]: row["pid"] for row in self.call("list")["sessions"]}

    def test_hundreds_of_sessions_leave_nothing_behind(self):
        self.round()
        self.until("closed sessions", lambda: self.usage()[0]["children"] == 0, 15)
        time.sleep(12)  # Idle threads end, and free memory goes back.
        before, memory = self.usage()
        for _ in range(4):
            self.round()
        self.until("closed sessions", lambda: self.usage()[0]["children"] == 0, 15)
        self.until("the first numbers", lambda: self.usage()[0] == before, 20)
        time.sleep(5)
        _, after = self.usage()
        print(f"resident memory {memory} -> {after} KiB after 400 more sessions")
        self.assertLess(after, memory + 4096)


if __name__ == "__main__":
    unittest.main()
