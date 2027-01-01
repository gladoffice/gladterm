"""Black-box PTY tests. Build target/release/gladtermd before running."""

import contextlib
import fcntl
import hashlib
import json
import os
import re
import resource
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path

from tests.processes import LINUX, PATH, alive, terminal, wait_for_service
from ui.wire import Connection


def visible(frame):
    return "\n".join("".join(run[1] for run in row) for row in frame["lines"])


def version(path):
    """What a window tells the helper about the file that it has read."""
    found = path.stat()
    digest = hashlib.sha256(path.read_bytes()).hexdigest()
    return {"id": [found.st_dev, found.st_ino], "sha256": digest}


def request(op, **fields):
    return json.dumps(dict(op=op, **fields)).encode() + b"\n"


def ignore_signals():
    """As if nohup or a script without job control started the service."""
    for number in (signal.SIGHUP, signal.SIGQUIT, signal.SIGTSTP, signal.SIGUSR1):
        signal.signal(number, signal.SIG_IGN)
    signal.pthread_sigmask(signal.SIG_BLOCK, [signal.SIGHUP, signal.SIGUSR2])


class DaemonTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        home = tempfile.TemporaryDirectory()
        cls.addClassCleanup(home.cleanup)
        cls.path = home.name + "/gladterm.sock"
        binary = Path(__file__).resolve().parents[1] / "target/release/gladtermd"
        cls.server = subprocess.Popen(
            [binary, "--engine", os.getenv("GLADTERM_ENGINE", "libghostty"), cls.path],
            cwd=home.name,
            env={
                "HOME": home.name,
                "PATH": PATH,
                "LANG": "C.UTF-8",
                # As if someone started the service from another terminal.
                "TMUX": "/nowhere,1,0",
                "TERM_PROGRAM": "Other",
                # A choice of the user, which our launcher of Claude Code respects.
                "CLAUDE_CODE_FORCE_TERMINAL_IMAGES": "0",
            },
            preexec_fn=ignore_signals,  # noqa: PLW1509 - no other threads yet
        )
        cls.addClassCleanup(cls.server.wait, timeout=15)
        cls.addClassCleanup(cls.server.terminate)
        wait_for_service(cls.server, cls.path)

    def connect(self, limit=10):
        client = socket.socket(socket.AF_UNIX)
        client.settimeout(limit)
        client.connect(self.path)
        return client

    def rpc(self, op, limit=10, **fields):
        # Disconnect between requests. The daemon must keep the PTY and parser.
        with self.connect(limit) as client, client.makefile("rb") as stream:
            client.sendall(request(op, **fields))
            return json.loads(stream.readline())

    def spawn(self, source, cols=80, rows=8):
        result = self.rpc(
            "spawn", argv=[sys.executable, "-c", source], cols=cols, rows=rows
        )
        self.assertIn("pid", result)
        self.sid = result["id"]
        self.addCleanup(self.rpc, "close", id=self.sid)
        return result["pid"]

    def wait_for(self, needle="", *, exited=False, seconds=10):
        deadline = time.monotonic() + seconds
        seq = 0
        last = ""
        while time.monotonic() < deadline:
            # The first screen of a busy terminal comes when it is whole.
            frame = self.rpc("poll", limit=seconds, id=self.sid, after=seq, wait=200)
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

    def cli(self, *args):
        """Start a command of gladterm for this session."""
        home = str(Path(self.path).parent)
        binary = Path(__file__).resolve().parents[1] / "target/release/gladterm"
        return subprocess.Popen(
            [binary, "--socket", self.path, *args, "--session", str(self.sid)],
            env={"HOME": home, "PATH": PATH, "LANG": "C.UTF-8"},
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )

    def spawn_long_update(self, then, fills=12000):
        """Draw an update that takes the service half a second or more."""
        self.spawn(
            f"""
import os, time
data = b"\\x1b[?2026h" + b"\\x1b#8" * {fills} + b"\\x1b[2J\\x1b[Hafter\\r\\n\\x1b[?2026l"
while data:
    data = data[os.write(1, data):]
open("sent", "w").close()
"""
            + then,
            400,
            200,
        )
        sent = Path(self.path).with_name("sent")
        deadline = time.monotonic() + 30
        while not sent.exists():
            self.assertLess(time.monotonic(), deadline)
            time.sleep(0.01)
        sent.unlink()

    def type_bytes(self, data, **fields):
        return self.rpc("input", id=self.sid, data=list(data), **fields)

    @contextlib.contextmanager
    def files(self, folder=None):
        """A connection that a helper for files has, and a way to ask it."""
        with self.connect() as client, client.makefile("rwb") as stream:

            def ask(op, **fields):
                stream.write(request(op, **fields))
                stream.flush()
                return json.loads(stream.readline())

            self.assertEqual(ask("files"), {"ok": True})
            if folder:
                self.assertEqual(ask("open", folder=str(folder))["root"], str(folder))
            yield ask, stream

    def helpers(self):
        rows = subprocess.check_output(["ps", "-Ao", "ppid=,args="], text=True)
        rows = [row.split(None, 1) for row in rows.splitlines()]
        own = str(self.server.pid)
        return sum(r[0] == own and "--internal-files" in r[-1] for r in rows)

    def wait_for_helpers(self, count):
        deadline = time.monotonic() + 10
        while (found := self.helpers()) != count:
            self.assertLess(time.monotonic(), deadline, f"{found} helpers")
            time.sleep(0.05)

    def test_a_helper_reads_files_below_one_folder(self):
        home = Path(self.path).parent.resolve()
        project = home / "shop"
        (project / "src").mkdir(parents=True)
        self.addCleanup(shutil.rmtree, project)
        (home / "secret").write_text("secret")
        (project / "src/main.rs").write_text("fn main() {}\n")
        (project / "out").symlink_to(home)
        os.mkfifo(project / "pipe")
        before = sorted(p.name for p in project.rglob("*"))
        with self.files(project) as (ask, stream):
            self.assertEqual(self.helpers(), 1)
            listing = ask("list", path="")
            kinds = {e["name"]: e["kind"] for e in listing["entries"]}
            self.assertEqual(kinds, {"src": "folder", "out": "link", "pipe": "other"})
            self.assertIs(listing["left_out"], False)
            found = (project / "src/main.rs").stat()
            self.assertEqual(
                ask("read", path="src/main.rs", most=99),
                {"size": 13, "id": [found.st_dev, found.st_ino]},
            )
            part = ask("next")
            self.assertEqual((part["bytes"], part["end"]), (13, True))
            self.assertEqual(stream.read(13), b"fn main() {}\n")
            for path in ("out/secret", "out", "../secret", str(home / "secret")):
                self.assertIn("error", ask("read", path=path, most=99))
            self.assertIn("Links", ask("list", path="out")["error"])
            # Nobody ever opens the other end of the pipe.
            self.assertIn("regular file", ask("read", path="pipe", most=99)["error"])
            # The connection is not the one of the service any more, and nothing
            # writes without the version that it replaces.
            for op in ("spawn", "list", "write", "files", "open"):
                self.assertIn("error", ask(op, folder="/"))
        self.wait_for_helpers(0)
        self.assertEqual(sorted(p.name for p in project.rglob("*")), before)

    def test_a_window_that_leaves_saves_all_or_nothing(self):
        project = Path(self.path).parent.resolve() / "save"
        project.mkdir()
        self.addCleanup(shutil.rmtree, project)
        file = project / "file"
        size = 64 * 1024
        part = request("put", bytes=size // 2)
        seen = set()
        for turn in range(60):
            old = b"%064d" % turn * (size // 64)
            new = b"n" * size
            file.write_bytes(old)
            with self.files(project) as (ask, stream):
                write = {"path": "file", "expected": version(file), "size": size}
                self.assertEqual(ask("write", **write), "more")
                # It goes before, in the middle of and right after the last part.
                stream.write(part + new[: size // 2])
                if turn % 3 == 1:
                    stream.write(part + new[: size // 2 - 1])
                elif turn % 3 == 2:
                    stream.write(part + new[: size // 2])
                stream.flush()
                # Some leave while the helper saves.
                time.sleep(turn % 10 / 1000)
            self.wait_for_helpers(0)
            self.assertEqual(os.listdir(project), ["file"])
            found = file.read_bytes()
            self.assertIn(found, (old, new))
            if turn % 3 != 2:
                self.assertEqual(found, old, "a text that was not complete")
            seen.add(found == new)
        self.assertIn(True, seen)

    @unittest.skipUnless(LINUX and shutil.which("bwrap"), "needs a small disk")
    def test_a_full_disk_keeps_the_old_file(self):
        program = Path(__file__).resolve().parents[1] / "target/release/gladterm"
        disk = Path(self.path).parent.resolve() / "disk"
        disk.mkdir()
        self.addCleanup(disk.rmdir)
        start = (
            "printf old > file && { cat /dev/zero > full; truncate -s -8192 full;"
            ' stat -c "%d %i" file >&2; exec "$0" --internal-files $PPID; }'
        )
        ours, theirs = socket.socketpair()
        # fmt: off
        command = [
            "bwrap", "--dev-bind", "/", "/", "--size", "262144", "--tmpfs", disk,
            "--chdir", disk, "sh", "-c", start, program,
        ]
        # fmt: on
        helper = subprocess.Popen(
            command, stdout=theirs, stderr=subprocess.PIPE, text=True
        )
        theirs.close()
        ours.settimeout(10)
        with helper, ours, ours.makefile("rwb") as stream:

            def ask(op, data=b"", **fields):
                stream.write(request(op, **fields) + data)
                stream.flush()
                return json.loads(stream.readline())

            self.assertEqual(json.loads(stream.readline()), {"ok": True})
            identity = None
            for line in helper.stderr:
                if re.fullmatch(r"\d+ \d+\n", line):
                    identity = [int(n) for n in line.split()]
                    break
            ask("open", folder=str(disk))
            self.assertEqual(ask("read", path="file", most=9)["id"], identity)
            ask("next")
            self.assertEqual(stream.read(3), b"old")
            expected = {"id": identity, "sha256": hashlib.sha256(b"old").hexdigest()}
            size = 32 * 1024
            write = {"path": "file", "expected": expected, "size": size}
            self.assertEqual(ask("write", **write), "more")
            error = ask("put", b"n" * size, bytes=size)["error"]
            self.assertIn("No space left", error)
            names = [entry["name"] for entry in ask("list", path="")["entries"]]
            self.assertEqual(names, ["file", "full"])
            self.assertEqual(ask("read", path="file", most=9)["id"], identity)
            ask("next")
            self.assertEqual(stream.read(3), b"old")
            # A shorter text still fits.
            write["size"] = 3
            self.assertEqual(ask("write", **write), "more")
            self.assertIn("saved", ask("put", b"new", bytes=3))
            ours.shutdown(socket.SHUT_RDWR)

    def test_helpers_for_files_have_a_limit(self):
        with contextlib.ExitStack() as stack:
            for _ in range(16):
                stack.enter_context(self.files("/"))
            reply = self.rpc("files")
            self.assertIn("Too many folders", reply["error"])
            self.assertIn("sessions", self.rpc("list"))
        self.wait_for_helpers(0)
        with self.files("/"):
            pass

    def test_a_request_for_files_must_wait_for_its_helper(self):
        with self.connect() as client, client.makefile("rb") as stream:
            client.sendall(request("files") + request("open", folder="/"))
            self.assertIn("first", json.loads(stream.readline())["error"])
            self.assertEqual(stream.readline(), b"")
        self.wait_for_helpers(0)

    def test_desktop_close_requires_the_original_controller(self):
        self.spawn("print('ready'); input()")
        self.wait_for("ready")
        owner = Connection(self.path)
        self.addCleanup(owner.close)
        owner.call("claim", id=self.sid)
        self.assertIn("error", self.rpc("close", id=self.sid, require_control=True))
        self.assertIn("error", self.rpc("close_running", id=self.sid))
        self.assertFalse(
            owner.call("foreground", id=self.sid, check_idle=True)["idle_shell"]
        )
        self.assertIn(
            "ready", visible(owner.call("poll", id=self.sid, after=0, wait=0))
        )
        owner.call("close", id=self.sid, require_control=True)
        self.assertNotIn(self.sid, [s["id"] for s in self.rpc("list")["sessions"]])

    def test_programs_learn_the_colors_of_the_window_in_control(self):
        # It asks before a window can attach, then shows every report.
        ask = r"""
import os, tty
tty.setraw(0)
os.write(1, b"\x1b[?2031h\x1b]11;?\x07\x1b[?996n")
while data := os.read(0, 4096):
    os.write(1, data.replace(b"\x1b", b"<").replace(b"\x07", b">"))
"""
        light = [0] * 17 + [0xF5F6F7, 0]
        dark = [0xFFFFFF] * 17 + [0x1B1B1B, 0]
        owner = Connection(self.path)
        self.addCleanup(owner.close)

        def spawn(**fields):
            argv = [sys.executable, "-c", ask]
            self.sid = owner.call("spawn", argv=argv, cols=80, rows=8, **fields)["id"]
            self.addCleanup(self.rpc, "close", id=self.sid)
            shown = visible(self.wait_for("n"))
            owner.call("close", id=self.sid)
            return shown.strip()

        # The one without colors is the command of a script or of an older window.
        answer = "<]11;rgb:f5f5/f6f6/f7f7><[?997;2n"
        self.assertEqual(spawn(colors=light), answer)
        self.assertEqual(spawn(), answer)

        self.spawn(ask)
        self.wait_for(answer)
        owner.call("claim", id=self.sid, colors=light)
        # Only the window in control decides, and each change comes once.
        self.assertIn("error", self.rpc("colors", id=self.sid, colors=[0] * 19))
        for colors in (light, dark, dark):
            owner.call("colors", id=self.sid, colors=colors)
        owner.call("input", id=self.sid, data=list(b"end"))
        self.assertEqual(visible(self.wait_for("end")).strip(), answer + "<[?997;1nend")

    def test_each_session_has_its_engine(self):
        owner = Connection(self.path)
        self.addCleanup(owner.close)

        def engine(**fields):
            argv = [sys.executable, "-c", "input('ready')"]
            self.sid = owner.call("spawn", argv=argv, cols=40, rows=4, **fields)["id"]
            self.addCleanup(self.rpc, "close", id=self.sid)
            self.wait_for("ready")
            output, _ = self.cli("terminal", "get", "--json").communicate(timeout=30)
            return json.loads(output)["engine"]

        default = engine()
        self.assertEqual(engine(engine="alacritty"), "alacritty")
        # A build without libghostty has only the other one.
        self.assertIn(engine(engine="libghostty"), ("libghostty", "alacritty"))
        self.assertEqual(engine(engine="unknown"), default)
        self.assertEqual(engine(), default)

    @unittest.skipUnless(os.getenv("CI"), "takes every terminal of the computer")
    def test_a_computer_without_free_terminals_says_what_to_do(self):
        soft, hard = resource.getrlimit(resource.RLIMIT_NOFILE)
        resource.setrlimit(resource.RLIMIT_NOFILE, (min(hard, 10000), hard))
        self.addCleanup(resource.setrlimit, resource.RLIMIT_NOFILE, (soft, hard))
        taken = []
        try:
            with self.assertRaises(OSError) as full:
                while len(taken) < 9000:
                    taken.append(os.open("/dev/ptmx", os.O_RDWR | os.O_NOCTTY))
            argv = [sys.executable, "-c", ""]
            refused = self.rpc("spawn", argv=argv, cols=80, rows=8)["error"]
            print(len(taken), full.exception, "|", refused)
        finally:
            for device in taken:
                os.close(device)
        self.assertIn("No more terminals can open. Close some", refused)
        self.spawn("print('free again')")
        self.wait_for("free again")

    @unittest.skipIf(LINUX, "a Linux desktop starts the service with the user's PATH")
    def test_new_sessions_find_what_was_installed_after_the_start(self):
        home = Path(self.path).parent
        tools = home / ".cargo/bin"
        tools.mkdir(parents=True)
        self.addCleanup(shutil.rmtree, home / ".cargo")
        tool = tools / "fresh-tool"
        tool.write_text("#!/bin/sh\necho fresh $FROM_PROFILE; read _\n")
        tool.chmod(0o755)
        profile = home / ".zprofile"
        self.addCleanup(profile.unlink)
        profile.write_text("export FROM_PROFILE=profile\n")
        for argv, text in (
            (["fresh-tool"], "fresh"),
            (["/bin/zsh", "-l", "-c", "fresh-tool"], "fresh profile"),
        ):
            started = self.rpc("spawn", argv=argv, cols=80, rows=8)
            self.assertIn("id", started, started)
            self.sid = started["id"]
            self.addCleanup(self.rpc, "close", id=self.sid)
            self.wait_for(text)

    def test_exit_during_close_prompt_keeps_history_until_explicit_deletion(self):
        self.spawn("print('ready'); input(); print('final result')")
        self.wait_for("ready")
        owner = Connection(self.path)
        self.addCleanup(owner.close)
        owner.call("claim", id=self.sid)
        self.assertIsNone(owner.call("foreground", id=self.sid, check_idle=True)["exit"])
        owner.call("input", id=self.sid, data=[13])
        final = self.wait_for("final result", exited=True)
        self.assertEqual(
            owner.call("foreground", id=self.sid, check_idle=True)["exit"], final["exit"]
        )
        owner.call("close_running", id=self.sid)
        self.assertIn(
            "final result", visible(owner.call("poll", id=self.sid, after=0, wait=0))
        )
        owner.call("close", id=self.sid, require_control=True)
        self.assertNotIn(self.sid, [s["id"] for s in self.rpc("list")["sessions"]])

    def test_inline_chat_follows_exec_then_returns_to_same_shell(self):
        agent = """
import json, os, socket
with socket.socket(socket.AF_UNIX) as sock:
    sock.connect(os.environ["GLADTERM_SOCKET"])
    req = dict(op="inline", token=os.environ["GLADTERM_SESSION"],
               reader="acp:sample", cwd=os.getcwd())
    for field in ("dir", "error"):
        sock.sendall(json.dumps(req).encode() + b"\\n")
        assert field in json.loads(sock.makefile("rb").readline())
os.execl("/bin/sh", "sh", "-c", "echo connected; read line")
"""
        self.spawn(
            f"import subprocess; subprocess.run([{sys.executable!r}, '-c', {agent!r}], check=True); "
            "print('resumed'); input()"
        )
        self.wait_for("connected")
        api = Connection(self.path)
        self.addCleanup(api.close)
        frame = api.call("poll", id=self.sid, after=0, wait=0, delta=True)
        binding = frame["inline"]
        self.assertEqual(binding["reader"], "acp:sample")
        folder = Path(self.path).parent / binding["events"]
        self.assertTrue((folder / "events.jsonl").is_file())
        self.assertNotIn("events", api.call("claim", id=self.sid))
        api.call("input", id=self.sid, data=[13])
        for _ in range(10):
            update = api.call(
                "poll", id=self.sid, after=frame["seq"], wait=200, delta=True
            )
            if "lines" in update:
                frame = update
                if "inline" not in frame and "resumed" in visible(frame):
                    break
        self.assertNotIn("inline", frame)
        self.assertIn("resumed", visible(frame))
        self.assertFalse(folder.exists())

    def test_unread_chat_input_is_discarded_before_the_shell_resumes(self):
        # A real inline launcher and shell, with a TUI that exits without
        # reading its input. Exercise both the kernel and daemon queues.
        root = Path(__file__).resolve().parents[1]
        with tempfile.TemporaryDirectory() as tmp:
            agent = Path(tmp) / "bin/claude"
            agent.parent.mkdir()
            shutil.copy("/bin/bash", agent)
            os.mkfifo(agent.with_name("wait"))
            program = Path(tmp) / "claude"
            program.write_text(
                f"#!/bin/sh\nexec {agent} --noprofile --norc -c 'stty raw -echo; "
                f'exec 3<>"{agent.with_name("wait")}"; echo agent-ready; read -t 30 -u 3'
                "'\n"
            )
            program.chmod(0o700)
            shell = (
                f"export PATH={tmp}:/usr/bin:/bin; "
                f'"{root}/gladterm" inline claude; '
                "echo resumed; read -r line; echo result:$line"
            )
            result = self.rpc("spawn", argv=["/bin/bash", "-c", shell], cols=80, rows=8)
            self.sid = result["id"]
            self.addCleanup(self.rpc, "close", id=self.sid)
            frame = self.wait_for("agent-ready")
            target = self.rpc("foreground", id=self.sid)["target"]
            self.assertEqual(target["program"], "claude")
            self.assertNotEqual(terminal(target["group"]), terminal(result["pid"]))
            self.assertTrue(
                self.type_bytes(
                    b"unread\r" * 8000,
                    expected=frame["seq"],
                    target=target,
                )["ok"]
            )
            os.kill(target["group"], signal.SIGKILL)
            self.wait_for("resumed")
            self.type_bytes(b"fresh\r")
            frame = self.wait_for("result:fresh", exited=True)
            self.assertNotIn("unread", visible(frame))

    def test_last_output_of_an_inline_agent_reaches_the_screen_on_a_busy_service(self):
        root = Path(__file__).resolve().parents[1]
        for _ in range(2):
            self.spawn("while True: print('busy' * 200)")
        with tempfile.TemporaryDirectory() as tmp:
            script = Path(tmp) / "agent.py"
            script.write_text(
                "import os\n"
                "data = b'\\x1b[?1049h' + b'x' * 32768 + b'\\x1b[?1049lDONE\\r\\n'\n"
                "while data: data = data[os.write(1, data):]\n"
            )
            program = Path(tmp) / "claude"
            program.write_text(f"#!/bin/sh\nexec {sys.executable} -I {script}\n")
            program.chmod(0o700)
            shell = (
                f"export PATH={tmp}:/usr/bin:/bin; "
                f'"{root}/gladterm" inline claude; echo resumed; read -r line'
            )
            self.sid = self.rpc(
                "spawn", argv=["/bin/bash", "-c", shell], cols=80, rows=8
            )["id"]
            self.addCleanup(self.rpc, "close", id=self.sid)
            frame = self.wait_for("resumed")
            self.assertIn("DONE", visible(frame))
            self.assertNotIn("alt", frame["modes"])

    def test_the_installer_ends_only_the_service_of_its_folder(self):
        home = Path(self.enterContext(tempfile.TemporaryDirectory()))
        release = Path(__file__).resolve().parents[1] / "target/release"
        portable, installed = home / "portable", home / "installed"
        # The name of this folder selects another profile.
        daily = home / "gladterm-daily"
        for folder in (portable, installed, daily):
            folder.mkdir()
            for name in ("gladterm", "gladtermd"):
                shutil.copy(release / name, folder)
        env = {"HOME": str(home), "XDG_RUNTIME_DIR": str(home), "PATH": PATH}

        def run(program, *args):
            return subprocess.run(
                [program / "gladterm", *args],
                env=env,
                capture_output=True,
                text=True,
                timeout=30,
                check=False,
            )

        def end(folder):
            # Setup runs its own copy of the command.
            return run(installed, "--internal-end-sessions", f"{folder}/.")

        self.assertNotEqual(end(installed).returncode, 0)
        opened = run(portable, "open", "--detach", "--", "/bin/cat")
        self.assertEqual(opened.returncode, 0, opened.stderr)
        self.addCleanup(end, portable)
        listed = run(portable, "list").stdout
        self.assertEqual(len(listed.splitlines()), 1)
        refused = end(installed)
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn(f"The service runs from {portable}", refused.stderr)
        self.assertEqual(run(portable, "list").stdout, listed)
        opened = run(daily, "open", "--detach", "--", "/bin/cat")
        self.addCleanup(end, daily)
        self.assertEqual(opened.returncode, 0, opened.stderr)
        ended = end(daily)
        self.assertEqual(ended.returncode, 0, ended.stderr)
        self.assertNotEqual(run(daily, "list").returncode, 0)
        self.assertEqual(run(portable, "list").stdout, listed)
        ended = end(portable)
        self.assertEqual(ended.returncode, 0, ended.stderr)
        self.assertNotEqual(run(portable, "list").returncode, 0)

    def test_a_restart_ends_only_what_the_user_saw(self):
        for now, seen, closes in (
            ("sh", "1-idle-shell", True),
            ("vim", "1-idle-shell", False),
            ("vim", "1-vim", True),
            ("vim", "1-less", False),
            # The desktop of 1.0.0-alpha.1 passes only the number.
            ("vim", "1", True),
        ):
            with self.subTest(now=now, seen=seen):
                self.restart_replaced_service(now, seen, closes)

    def restart_replaced_service(self, now, seen, closes):
        """Another service takes the socket after the list and gets nothing."""
        home = Path(self.enterContext(tempfile.TemporaryDirectory()))
        path, requests = home / "control", []
        release = Path(__file__).resolve().parents[1] / "target/release"
        for name in ("gladterm", "gladtermd"):
            shutil.copy(release / name, home)
        (home / "gladterm-ui").touch()
        listener = self.enterContext(socket.socket(socket.AF_UNIX))
        listener.bind(str(path))
        listener.listen()
        successor = self.enterContext(socket.socket(socket.AF_UNIX))
        program = {"idle_shell": now == "sh", "target": {"program": now}}
        replies = {
            "authorize": {"error": "unknown variant `authorize`"},
            "list": {"instance": "a", "sessions": [{"id": 1}]},
            "foreground": program,
        }

        def serve():
            with contextlib.suppress(OSError):
                while True:
                    client, _ = listener.accept()
                    with client, client.makefile("rb") as stream:
                        for line in stream:
                            op = json.loads(line)["op"]
                            requests.append(op)
                            if op == "list":
                                path.unlink()
                                successor.bind(str(path))
                                successor.listen()
                            reply = json.dumps(replies.get(op, {"ok": True}))
                            client.sendall(reply.encode() + b"\n")

        threading.Thread(target=serve, daemon=True).start()
        result = subprocess.run(
            [home / "gladterm", "--internal-restart-service", path, "a", seen],
            env={"HOME": str(home), "XDG_RUNTIME_DIR": str(home), "PATH": PATH},
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
        self.assertNotEqual(result.returncode, 0)
        reason = "Another service started" if closes else "Another program runs"
        self.assertIn(reason, result.stderr)
        ends = [op for op in requests if op in ("close", "stop_idle")]
        self.assertEqual(ends, ["close", "stop_idle"] if closes else [])
        successor.setblocking(False)
        with contextlib.suppress(BlockingIOError):
            while True:
                client, _ = successor.accept()
                with client:
                    self.assertEqual(client.recv(1024), b"")

    def test_unfinished_output_of_an_inline_agent_asks_nothing_of_the_shell(self):
        root = Path(__file__).resolve().parents[1]
        # Both ask for the kind of terminal, the second one with the first
        # character of the shell.
        for end in ("\\033[c", "\\033["):
            with self.subTest(end), tempfile.TemporaryDirectory() as tmp:
                program = Path(tmp) / "claude"
                program.write_text(f"#!/bin/sh\nprintf 'LAST\\033[?2026h{end}'\n")
                program.chmod(0o700)
                shell = (
                    f"export PATH={tmp}:/usr/bin:/bin; "
                    f'"{root}/gladterm" inline claude; printf "continued\n"; '
                    # An answer has no line end, so do not wait for one.
                    "stty -icanon; read -r -t 3 line; echo result:${#line}"
                )
                self.sid = self.rpc(
                    "spawn", argv=["/bin/bash", "-c", shell], cols=80, rows=8
                )["id"]
                self.addCleanup(self.rpc, "close", id=self.sid)
                screen = visible(self.wait_for("result:", exited=True))
                self.assertIn("LASTcontinued", screen)
                self.assertIn("result:0", screen)

    def test_programs_do_not_see_the_terminal_that_started_the_service(self):
        self.spawn(
            "import os; print([os.getenv(n) for n in"
            " ('LANG', 'TERM', 'TMUX', 'TERM_PROGRAM',"
            " 'CLAUDE_CODE_FORCE_TERMINAL_IMAGES')])"
        )
        shown = visible(self.wait_for("]", exited=True))
        self.assertIn("['C.UTF-8', 'xterm-256color', None, None, '0']", shown)

    def run_inline(self, agent, before, after):
        """A shell that starts this script as an agent, and what it runs around it."""
        root = Path(__file__).resolve().parents[1]
        home = tempfile.TemporaryDirectory()
        self.addCleanup(home.cleanup)
        program = Path(home.name) / "claude"
        program.write_text(f"#!/bin/bash\n{agent}\n")
        program.chmod(0o700)
        shell = (
            f"export PATH={home.name}:/usr/bin:/bin; {before}; "
            f'"{root}/gladterm" inline claude; {after}'
        )
        argv = ["/bin/bash", "-c", shell]
        self.sid = self.rpc("spawn", argv=argv, cols=80, rows=8)["id"]
        self.addCleanup(self.rpc, "close", id=self.sid)

    def test_a_question_of_the_shell_is_not_answered_to_an_agent(self):
        # An update without an end closes by itself after 150 ms, so open one
        # again and again until the agent has started.
        self.run_inline(
            "touch \"$0.on\"; stty -icanon; read -r -t 2 line; echo result:${#line}:",
            "{ while [ ! -e \"${PATH%%:*}/claude.on\" ]; do "
            "printf '\\033[?2026h\\033[c'; sleep 0.03; done & }",
            "wait",
        )
        self.assertIn("result:0:", visible(self.wait_for("result:", exited=True)))

    def test_reports_that_an_agent_left_on_are_not_typed_into_the_shell(self):
        self.run_inline(
            "printf '\\033[?1000;1004;1006;2004h\\033[>4;2m\\033[>1u'",
            ":",
            "stty -icanon; echo ready; read -r -t 3 line; echo result:${#line}:",
        )
        frame = self.wait_for("ready")
        owner = Connection(self.path)
        self.addCleanup(owner.close)
        owner.call("claim", id=self.sid)
        owner.call("focus", id=self.sid, active=False)
        for mode in ("mouse_click", "focus", "sgr_mouse", "bracketed"):
            self.assertNotIn(mode, frame["modes"])
        self.assertFalse(frame["terminal"].get("keyboard"), frame["terminal"])
        self.assertFalse(frame["terminal"].get("modify_keys"), frame["terminal"])
        self.assertIn("result:0:", visible(self.wait_for("result:", exited=True)))

    def spawn_marked_bash(self):
        shell = ["/usr/bin/env", "HISTFILE=/dev/null"]
        shell += ["PS1=\x1b]133;A\x07ready> \x1b]133;B\x07"]
        shell += ["/bin/bash", "--norc", "--noprofile", "-i"]
        self.sid = self.rpc("spawn", argv=shell, cols=80, rows=8)["id"]
        self.addCleanup(self.rpc, "close", id=self.sid)
        self.wait_for("ready>")
        self.wait_idle(True)

    def wait_idle(self, idle):
        deadline = time.monotonic() + 10
        while True:
            reply = self.rpc("foreground", id=self.sid, check_idle=True)
            if reply["idle_shell"] == idle:
                return
            self.assertLess(time.monotonic(), deadline, f"idle is not {idle}")
            time.sleep(0.02)

    def test_a_shell_that_reads_input_itself_is_not_idle(self):
        self.spawn_marked_bash()
        # Bash 3.2 of macOS has no PS0 for this mark.
        self.type_bytes(b"printf '\\033]133;C\\007'; read -r -p 'name? ' value\r")
        self.wait_for("\nname?")
        self.type_bytes(b"unfinished")
        # Bash sleeps here without a child, just as at its prompt.
        self.wait_for("unfinished")
        self.wait_idle(False)
        for args, reason in (
            (("close",), "A program runs in this terminal"),
            (("signal", "kill"), "The shell itself runs this command"),
        ):
            command = self.cli("terminal", *args)
            text = command.communicate(timeout=10)[0]
            self.assertNotEqual(command.returncode, 0, text)
            self.assertIn(reason, text)
        command = self.cli("terminal", "signal", "interrupt")
        text = command.communicate(timeout=10)[0]
        self.assertEqual(command.returncode, 0, text)
        self.wait_idle(True)

    def test_an_automatic_close_spares_a_program_that_just_started(self):
        def sessions():
            return [s["id"] for s in self.rpc("list")["sessions"]]

        self.spawn_marked_bash()
        owner = Connection(self.path)
        self.addCleanup(owner.close)
        owner.call("claim", id=self.sid)
        owner.call("input", id=self.sid, data=list(b"sleep 60\r"))
        self.wait_idle(False)
        with self.assertRaisesRegex(ValueError, "A program started"):
            owner.call("close_running", id=self.sid, idle=True)
        self.assertIn(self.sid, sessions())
        # A desktop from before this field, or after a question.
        owner.call("close_running", id=self.sid)
        self.assertNotIn(self.sid, sessions())
        self.spawn_marked_bash()
        owner.call("claim", id=self.sid)
        owner.call("close_running", id=self.sid, idle=True)
        self.assertNotIn(self.sid, sessions())
        # The program that asks for the end may run here, but nothing beside it.
        for line, ends in (
            (b"sleep 61 & sleep 60", False),
            (b"sleep 60 | sleep 61", False),
            (b"sleep 60", True),
        ):
            self.spawn_marked_bash()
            owner.call("claim", id=self.sid)
            owner.call("input", id=self.sid, data=list(line + b"\r"))

            def target():
                return owner.call("foreground", id=self.sid)["target"]

            deadline = time.monotonic() + 10
            while target()["program"] != "sleep":
                self.assertLess(time.monotonic(), deadline)
                time.sleep(0.02)
            group = target()["group"]
            with self.assertRaisesRegex(ValueError, "A program started"):
                owner.call("close_running", id=self.sid, idle=True, caller=group + 1)
            with self.subTest(line):
                if ends:
                    owner.call("close_running", id=self.sid, idle=True, caller=group)
                else:
                    with self.assertRaisesRegex(ValueError, "A program started"):
                        owner.call(
                            "close_running", id=self.sid, idle=True, caller=group
                        )
                self.assertEqual(self.sid in sessions(), not ends)

    def test_a_look_at_a_terminal_keeps_its_title(self):
        self.spawn("print('\\033]2;Build\\007ready', flush=True); input()")
        self.wait_for("ready")
        for _ in range(2):
            command = self.cli("terminal", "get", "--json")
            text = command.communicate(timeout=10)[0]
            self.assertRegex(text, r'"title": ?"Build"')

    def test_shutdown_does_not_wait_for_an_inline_agent_ignoring_hangup(self):
        home = tempfile.TemporaryDirectory()
        self.addCleanup(home.cleanup)
        path = Path(home.name) / "gladterm.sock"
        binary = Path(__file__).resolve().parents[1] / "target/release/gladtermd"
        server = subprocess.Popen(
            [binary, "--engine", os.getenv("GLADTERM_ENGINE", "libghostty"), path],
            cwd=home.name,
            env={"HOME": home.name, "PATH": PATH, "LANG": "C.UTF-8"},
        )
        self.addCleanup(server.wait, timeout=15)
        self.addCleanup(server.kill)
        wait_for_service(server, path)
        agent = """
import json, os, signal, socket
with socket.socket(socket.AF_UNIX) as sock:
    sock.connect(os.environ["GLADTERM_SOCKET"])
    req = dict(op="inline", token=os.environ["GLADTERM_SESSION"],
               reader="acp:sample", cwd=os.getcwd())
    sock.sendall(json.dumps(req).encode() + b"\\n")
    assert "dir" in json.loads(sock.makefile("rb").readline())
signal.signal(signal.SIGHUP, signal.SIG_IGN)
os.execl("/bin/sh", "sh", "-c", "echo connected $$; exec sleep 10")
"""
        parent = (
            "import subprocess; "
            f"subprocess.run([{sys.executable!r}, '-c', {agent!r}], check=True)"
        )
        api = Connection(str(path))
        self.addCleanup(api.close)
        sid = api.call(
            "spawn", argv=[sys.executable, "-c", parent], cols=80, rows=8
        )["id"]
        deadline = time.monotonic() + 15
        while True:
            frame = api.call("poll", id=sid, after=0, wait=0)
            if started := re.search(r"connected (\d+)", visible(frame)):
                break
            self.assertLess(time.monotonic(), deadline, visible(frame))
            time.sleep(0.02)
        pid = int(started[1])
        self.addCleanup(os.kill, pid, signal.SIGKILL)
        self.assertIn("inline", frame)
        server.terminate()
        self.assertEqual(server.wait(timeout=10), 0)
        # The agent outlived the service, so the service did not wait for it.
        os.kill(pid, 0)

    def test_chat_needs_control_and_current_events_even_without_a_redraw(self):
        # A tiny interactive program with the same foreground executable name.
        app = Path(self.path).parent / "codex"
        shutil.copy("/bin/bash", app)
        self.addCleanup(app.unlink)
        spawned = self.rpc(
            "spawn",
            argv=[str(app), "-c", 'echo ready; read line; echo "got $line"'],
            events="codex",
            cols=80,
            rows=8,
        )
        self.sid = spawned["id"]
        self.addCleanup(self.rpc, "close", id=self.sid)
        frame = self.wait_for("ready")
        key = {"id": self.sid, "instance": spawned["instance"]}
        controller = Connection(self.path)
        self.addCleanup(controller.close)
        watch = Connection(self.path)
        self.addCleanup(watch.close)
        self.assertEqual(watch.call("watch", id=self.sid)["chat"], "codex")
        initial = watch.call("chat_events", **key, after=0)
        send = dict(
            **key,
            target=self.rpc("foreground", id=self.sid)["target"],
            expected=frame["seq"],
            revision=initial["revision"],
            data=list(b"old\n"),
        )
        with self.assertRaisesRegex(ValueError, "Take control"):
            controller.call("chat_input", **send)
        claim = controller.call("claim", **key)
        self.assertEqual(claim["chat"], "codex")
        with self.assertRaisesRegex(ValueError, "Read only"):
            watch.call("chat_input", **send)
        with self.assertRaises(ValueError):
            watch.call("chat_events", instance="another", id=self.sid, after=0)
        log = app.parent / claim["events"] / "events.jsonl"
        line = '{"text":"你好"}\n'.encode()
        with log.open("ab", buffering=0) as writer:
            # A managed writer has started recording the preceding turn. The
            # PTY frame and the last committed log revision are still current.
            fcntl.flock(writer, fcntl.LOCK_EX)
            with self.assertRaisesRegex(ValueError, "Conversation changed"):
                controller.call("chat_input", **send)
            writer.write(b"{}\n" + line[:10])
            fcntl.flock(writer, fcntl.LOCK_UN)
            self.assertEqual(watch.call("chat_events", **key, after=0)["text"], "{}\n")
            writer.write(line[10:])
        batch = watch.call("chat_events", **key, after=3)
        self.assertEqual(batch["text"].encode(), line)
        with self.assertRaisesRegex(ValueError, "Conversation changed"):
            controller.call("chat_input", **send)
        controller.call(
            "chat_input",
            **(send | {"revision": batch["revision"], "data": list(b"new\n")}),
        )
        result = visible(self.wait_for("got new", exited=True))
        self.assertNotIn("old", result)

    def test_the_home_screen_of_opencode_takes_a_message(self):
        app = Path(self.path).parent / "opencode"
        shutil.copy("/bin/bash", app)
        self.addCleanup(app.unlink)
        argv = [str(app), "-c", 'echo ready; read line; echo "got $line"']
        spawned = self.rpc("spawn", argv=argv, events="opencode", cols=80, rows=8)
        self.sid = spawned["id"]
        self.addCleanup(self.rpc, "close", id=self.sid)
        frame = self.wait_for("ready")
        with contextlib.closing(Connection(self.path)) as api:
            key = {"id": self.sid, "instance": spawned["instance"]}
            log = Path(self.path).parent / api.call("claim", **key)["events"] / "events.jsonl"
            info = log.stat()
            changed = divmod(info.st_ctime_ns, 10**9)
            api.call(
                "chat_input",
                **key,
                target=self.rpc("foreground", id=self.sid)["target"],
                expected=frame["seq"],
                revision={
                    "device": info.st_dev,
                    "inode": info.st_ino,
                    "bytes": info.st_size,
                    "changed": changed,
                },
                data=list(b"hello\n"),
            )
        self.wait_for("got hello", exited=True)

    def test_overview_keeps_last_notice_and_refreshes_other_sessions_during_chat_writes(self):
        def managed():
            session = self.rpc("spawn", argv=["/bin/cat"], events="claude", cols=80, rows=8)
            self.addCleanup(self.rpc, "close", id=session["id"])
            key = {k: session[k] for k in ("instance", "id")}
            directory = self.rpc("claim", **key)["events"]
            return key, Path(self.path).parent / directory / "events.jsonl"

        def overview():
            return {
                row["id"]: (row["state"], row["notice"])
                for row in self.rpc("overview")["sessions"]
            }

        first, log = managed()
        second, other = managed()
        after = log.write_bytes(b'{"event":"hook","name":"Stop"}\n')
        previous = ("ready", [after, "completed"])
        self.assertEqual(overview()[first["id"]], previous)

        submitted = '{"event":"submitted"}\n'
        with self.connect() as chat, chat.makefile("rb") as stream:
            with log.open("ab", buffering=0) as writer:
                fcntl.flock(writer, fcntl.LOCK_EX)
                writer.write(submitted.encode())
                self.assertEqual(overview()[first["id"]], previous)
                chat.sendall(request("chat_events", **first, after=after))
                other.write_bytes(submitted.encode())
                rows = overview()
                self.assertEqual(rows[first["id"]], previous)
                self.assertEqual(rows[second["id"]][0], "working")
            self.assertEqual(json.loads(stream.readline())["text"], submitted)
        self.assertEqual(overview()[first["id"]][0], "working")

    def test_remote_chat_cursor_survives_two_rollovers_and_a_late_attach(self):
        session = self.rpc("spawn", argv=["/bin/cat"], events="claude", cols=80, rows=8)
        self.addCleanup(self.rpc, "close", id=session["id"])
        key = {k: session[k] for k in ("instance", "id")}
        events = Path(self.path).parent / self.rpc("claim", **key)["events"] / "events.jsonl"
        producer = Path(__file__).resolve().parents[1] / "target/release/gladterm-claude"

        def hook(name, **fields):
            subprocess.run(
                [producer, "--hook", events],
                input=json.dumps(dict(session_id="test", hook_event_name=name, **fields),
                                 ensure_ascii=False).encode(),
                timeout=15,
                check=True,
            )

        def read(after):
            rows = []
            while True:
                batch = self.rpc("chat_events", after=after, **key)
                data = batch["text"]
                rows.extend(map(json.loads, data.splitlines()))
                after = batch["base"] + batch["offset"] + len(data.encode())
                if not batch["more"]:
                    self.assertEqual(after, batch["base"] + batch["revision"]["bytes"])
                    return rows, after

        after = 0
        rolls = 0
        for i in range(25):
            before = events.stat().st_size
            hook("UserPromptSubmit")
            if events.stat().st_size < before:
                rolls += 1
            hook("MessageDisplay", message_id=str(i), index=0, final=True, delta="中文🙂" * 24_000)
            hook("Stop")
            rows, after = read(after)
            self.assertEqual([e["event"] for e in rows], ["submitted", "message", "hook"])
            self.assertEqual(rows[1]["message_id"], str(i))
        self.assertGreaterEqual(rolls, 2)
        replay, end = read(0)
        self.assertEqual(end, after)
        self.assertEqual(replay[0]["event"], "checkpoint")
        self.assertEqual(replay[0]["prompts"] + sum(e["event"] == "submitted" for e in replay), 25)
        self.assertEqual(replay[-2]["message_id"], "24")
        self.assertEqual(read(end), ([], end))

    def test_custom_reader_is_not_a_remote_chat_source(self):
        session = self.rpc(
            "spawn", argv=["/bin/cat"], events="custom.adapter.lua", cols=80, rows=8
        )
        self.addCleanup(self.rpc, "close", id=session["id"])
        self.assertNotIn("chat", self.rpc("watch", id=session["id"]))
        response = self.rpc(
            "chat_events", id=session["id"], instance=session["instance"], after=0
        )
        self.assertIn("No managed Chat", response["error"])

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

    def test_more_queries_than_the_reply_queue_holds_leave_the_session_alone(self):
        # The same bytes can come from a file that a person prints in a shell.
        self.spawn(r"""
import os, select, tty
tty.setraw(0)
os.write(1, b'\x1b[?2026h' + b'\x1b[c' * 100000 + b'\x1b[?2026l')
result = b''
while select.select([0], [], [], 0.5)[0]:
    result += os.read(0, 65536)
size = len(result)
# Only one of the engines draws pictures and says so with a 4.
reply = result[:result.find(b'c') + 1]
whole = reply in (b'\x1b[?62;4;22c', b'\x1b[?62;22c') and result == reply * (size // len(reply))
os.write(1, b'\x1b[6n')
print("whole" if whole else "cut", len(os.read(0, 100)) > 0)
""")
        self.wait_for("whole True", exited=True)

    def test_output_below_fixed_rows_leaves_an_earlier_view_alone(self):
        self.spawn(r"""
import os, time
print(*range(20), sep="\n", flush=True)
while not os.path.exists("scrolled"):
    time.sleep(0.02)
print("\x1b[2;8r\x1b[8;1H" + "\n" * 9000 + "done", flush=True)
input()
""")
        self.wait_for("19")
        self.rpc("scroll", id=self.sid, delta=1)
        view = self.wait_for("12")
        # Typing would leave the earlier output.
        mark = Path(self.path).with_name("scrolled")
        self.addCleanup(mark.unlink)
        mark.touch()
        frame = self.rpc("poll", id=self.sid, after=view["seq"], wait=2000)
        self.assertEqual((frame["offset"], frame["lines"][0]), (1, view["lines"][0]))
        self.rpc("scroll", id=self.sid, delta=-1)
        self.wait_for("done")

    def test_frame_tells_when_the_terminal_reads_a_line_without_echo(self):
        self.spawn(
            "import getpass; input('name '); getpass.getpass('secret '); input('done ')"
        )
        self.assertNotIn("hidden_input", self.wait_for("name")["modes"])
        self.rpc("claim", id=self.sid)
        self.rpc("input", id=self.sid, data=[13])
        self.assertIn("hidden_input", self.wait_for("secret")["modes"])
        self.rpc("input", id=self.sid, data=[13])
        self.assertNotIn("hidden_input", self.wait_for("done")["modes"])

    def test_echo_changes_reach_a_waiting_client_without_output(self):
        self.spawn(
            "import sys, termios, time\n"
            "def echo(on):\n"
            "    tty = termios.tcgetattr(0)\n"
            "    tty[3] = tty[3] | termios.ECHO if on else tty[3] & ~termios.ECHO\n"
            "    termios.tcsetattr(0, termios.TCSANOW, tty)\n"
            "print('Password: ', end='', flush=True); time.sleep(0.5); echo(False)\n"
            "sys.stdin.readline(); print(flush=True); time.sleep(0.5); echo(True)\n"
            "time.sleep(30)"
        )
        frame = self.wait_for("Password:")
        self.assertNotIn("hidden_input", frame["modes"])

        def change():
            for _ in range(4):
                reply = self.rpc("poll", id=self.sid, after=frame["seq"], wait=1000)
                if "modes" in reply:
                    return reply
            self.fail("The change of echo never arrived.")

        frame = change()
        self.assertIn("hidden_input", frame["modes"])
        # Without another change the client keeps waiting.
        same = self.rpc("poll", id=self.sid, after=frame["seq"], wait=300)
        self.assertNotIn("modes", same)
        self.rpc("claim", id=self.sid)
        self.type_bytes(b"secret\r")
        while "hidden_input" in frame["modes"]:
            frame = change()
        self.assertNotIn("secret", visible(frame))

    def test_notification_report_never_types_at_a_shell_prompt(self):
        argv = ["/bin/bash", "--norc", "--noprofile", "-i"]
        self.sid = self.rpc("spawn", argv=argv, cols=80, rows=8)["id"]
        self.addCleanup(self.rpc, "close", id=self.sid)
        self.wait_for("$")
        owner = Connection(self.path)
        self.addCleanup(owner.close)
        owner.call("claim", id=self.sid)
        with self.connect() as window, window.makefile("rb") as notices:
            window.sendall(request("notices"))
            self.assertIn("instance", json.loads(notices.readline()))
            line = r"printf '\e]99;i=zz:a=report:c=1;hi\e\\'; echo sh''own" + "\r"
            owner.call("input", id=self.sid, data=list(line.encode()))
            notice = json.loads(notices.readline())
            self.assertEqual((notice["name"], notice["title"]), ("notice", "hi"))
            self.wait_for("shown")
            number = notice["number"]
            owner.call("notified", id=self.sid, number=number, opened=True)
            line = "echo af''ter\r"
            owner.call("input", id=self.sid, data=list(line.encode()))
            screen = visible(self.wait_for("\nafter"))
            self.assertIn("$ echo af''ter", screen)
            self.assertEqual(screen.count("i=zz"), 1, screen)

    def test_notification_is_not_left_to_a_window_without_control(self):
        self.spawn(r"""
import os, tty
tty.setraw(0)
print('ready')
os.read(0, 1)
os.write(1, b'\x1b]99;i=zz:c=1;hi\x1b\\')
result = b''
while not result.endswith(b'\\'):
    result += os.read(0, 1024)
print(repr(result))
""")
        self.wait_for("ready")
        listener = """
import socket, sys
client = socket.socket(socket.AF_UNIX)
client.connect(sys.argv[1])
client.sendall(b'{"op":"notices"}\\n')
print(client.recv(4096), flush=True)
client.recv(1)
"""
        argv = [sys.executable, "-c", listener, self.path]
        other = subprocess.Popen(argv, stdout=subprocess.PIPE)
        self.addCleanup(other.stdout.close)
        self.addCleanup(other.wait)
        self.addCleanup(other.kill)
        self.assertIn(b"instance", other.stdout.readline())
        owner = Connection(self.path)
        self.addCleanup(owner.close)
        owner.call("claim", id=self.sid)
        owner.call("input", id=self.sid, data=[ord("x")])
        self.wait_for("99;i=zz:p=close;", exited=True)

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

    def test_foreground_exec_invalidates_review_without_a_redraw(self):
        with tempfile.TemporaryDirectory() as work:
            trigger = Path(work) / "switch"
            os.mkfifo(trigger)
            pid = self.spawn(f"""
import os
print("ready", flush=True)
with open({str(trigger)!r}) as signal:
    signal.read()
os.execl("/bin/cat", "cat")
""")
            frame = self.wait_for("ready")
            before = self.rpc("foreground", id=self.sid)["target"]
            self.assertEqual(before["group"], pid)
            # A framework build of Python on macOS runs from its own application.
            self.assertIn(before["program"], [Path(sys.executable).resolve().name, "Python"])
            trigger.write_text("switch")
            deadline = time.monotonic() + 10
            while (after := self.rpc("foreground", id=self.sid)["target"]) == before:
                self.assertLess(time.monotonic(), deadline)
                time.sleep(0.01)
            self.assertEqual(after, {"group": pid, "program": "cat"})
            guard = {"expected": frame["seq"]}
            stale = self.type_bytes(b"old\r", target=before, **guard)
            self.assertIn("Foreground", stale["error"])
            self.assertIn("ok", self.type_bytes(b"new\r", target=after, **guard))
            self.assertNotIn("old", visible(self.wait_for("new")))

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

    def test_capture_preserves_styles_and_scroll_position(self):
        self.spawn(
            r"""
for i in range(258):
    print(f"\033[31mred-{i}中\033[m")
print("live", flush=True)
input()
""",
            rows=8,
        )
        self.wait_for("live")
        self.rpc("scroll", id=self.sid, delta=17)
        screen = self.wait_for("red-")
        args = {"id": self.sid, "instance": self.rpc("list")["instance"], "seq": screen["seq"]}
        first = self.rpc("capture", **args, start=0)
        self.assertIn("red-0中", visible(first))
        self.assertEqual(first["lines"][0][0][6][0], 1)
        last = self.rpc("capture", **args, start=256)
        self.assertIn("red-257中", visible(last))
        self.assertIn("live", visible(last))
        self.assertEqual(self.wait_for("red-")["offset"], 17)
        self.type_bytes(b"z")
        self.wait_for("live")
        self.assertIn("error", self.rpc("capture", **args, start=0))

    def test_scrollback_evicts_oldest_rows_and_typing_returns_to_live_view(self):
        self.spawn(
            """
for i in range(4200):
    print(f"row-{i:04d}")
print("ready", flush=True)
print("received", input())
""",
            rows=5,
        )
        first = self.wait_for("ready")
        self.assertEqual(first["history"], 4000)
        self.rpc("scroll", id=self.sid, delta=4200)
        history = self.wait_for("row-")
        self.assertEqual(history["offset"], 4000)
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

    def test_slow_reader_gets_a_whole_picture(self):
        self.spawn(r"""
data = "A" * (4 * 1024 * 1024)
size = 32768
for i in range(0, len(data), size):
    head = "a=T,f=24,s=1024,v=1024,c=2,r=2,C=1," if i == 0 else ""
    more = int(i + size < len(data))
    print(f"\x1b_G{head}m={more};{data[i:i + size]}\x1b\\", end="")
print("ready", flush=True)
input()
""")
        self.wait_for("ready")
        with self.connect() as slow, slow.makefile("rb") as stream:
            slow.sendall(request("poll", id=self.sid, after=0, wait=0, graphics=True))
            reply = b""
            # More than five seconds in total, but never without progress.
            while not reply.endswith(b"\n"):
                part = stream.readline(200_000)
                self.assertTrue(part, "service disconnected a slow reader")
                reply += part
                time.sleep(0.3)
        self.assertEqual(len(json.loads(reply)["pictures"][0][1]), 4 * 1024 * 1024)

    def test_foreground_typing_during_hidden_redraws_preserves_each_final_screen(self):
        busy = []
        for _ in range(4):
            self.spawn(r"""
import os, tty
tty.setraw(0)
frame = (b'\x1b[2;1Hbusy ' + b'=' * 60) * 64
while not os.path.exists("stop-painters"):
    os.write(1, frame)
os.write(1, b'\x1b[3;17H\x1b[6n')
reply = b''
while not reply.endswith(b'R'):
    reply += os.read(0, 32)
assert reply == b'\x1b[3;17R', reply
os.write(1, frame + '\x1b[?2026h\x1b[4;1H完成'.encode())
""")
            self.wait_for("busy")
            busy.append(self.sid)

        self.spawn("print('ready', flush=True); print('typed', input())")
        self.wait_for("ready")
        self.type_bytes("中文\r".encode())
        self.wait_for("typed 中文", exited=True)

        (Path(self.path).parent / "stop-painters").touch()
        for self.sid in busy:
            frame = self.wait_for("完成", exited=True)
            self.assertEqual(frame["exit"], "exit status: 0")
            self.assertEqual(frame["cursor"], [4, 3])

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
        deadline = time.monotonic() + 10
        while alive(pid):
            if time.monotonic() > deadline:
                self.fail("closed application was not reaped")
            time.sleep(0.01)

    def test_programs_do_not_inherit_ignored_or_blocked_signals(self):
        self.spawn("""
import signal
# Python itself ignores the last two.
own = {signal.SIGPIPE, signal.SIGXFSZ}
ignored = {s for s in signal.valid_signals() if signal.getsignal(s) == signal.SIG_IGN}
blocked = signal.pthread_sigmask(signal.SIG_BLOCK, [])
print("signals", sorted(ignored - own), sorted(blocked), "end")
""")
        self.assertIn("signals [] [] end", visible(self.wait_for("end", exited=True)))

    def test_close_ends_what_a_program_started(self):
        self.spawn("""
import subprocess
child = subprocess.Popen(["sleep", "1000"])
print("child", child.pid, "ready", flush=True)
child.wait()
""")
        shown = visible(self.wait_for("ready"))
        child = int(re.search(r"child (\d+) ready", shown)[1])
        self.assertIn("ok", self.rpc("close", id=self.sid))
        deadline = time.monotonic() + 10
        while alive(child):
            if time.monotonic() > deadline:
                os.kill(child, signal.SIGKILL)
                self.fail("a program outlived its terminal")
            time.sleep(0.01)

    def test_costly_output_blocks_neither_requests_nor_closing(self):
        busy = """
import os
input()
data = b"\\x1b[?2026h" + b"\\x1b#8" * %d + b"\\x1b[2J\\x1b[Hafter\\x1b[?2026l"
while data:
    data = data[os.write(1, data):]
input()
"""
        self.spawn('print("before", end="", flush=True)' + busy % 5000, 400, 200)
        seq = self.wait_for("before")["seq"]
        self.type_bytes(b"\r")
        deadline = time.monotonic() + 30
        slowest, shown = 0, "before"
        while shown != "after":
            self.assertLess(time.monotonic(), deadline)
            start = time.monotonic()
            self.assertIn("sessions", self.rpc("list"))
            slowest = max(slowest, time.monotonic() - start)
            frame = self.rpc("poll", id=self.sid, after=seq, wait=20)
            if "lines" in frame:
                seq, shown = frame["seq"], visible(frame).strip()
                self.assertIn(shown, ("before", "after"))
        self.assertLess(slowest, 0.5)
        self.rpc("close", id=self.sid)

        pid = self.spawn('print("ready", end="", flush=True)' + busy % 1000000, 400, 200)
        self.wait_for("ready")
        self.type_bytes(b"\r")
        time.sleep(1)
        start = time.monotonic()
        self.assertIn("ok", self.rpc("close", id=self.sid))
        while alive(pid):
            self.assertLess(time.monotonic() - start, 2)
            time.sleep(0.01)

    def test_input_that_waits_for_the_screen_never_reaches_the_next_program(self):
        # The command has to arrive and still be waiting when the program changes,
        # but not for the three seconds after which the service gives up.
        alacritty = os.getenv("GLADTERM_ENGINE") == "alacritty"
        self.spawn_long_update(
            """
while not os.path.exists("go"):
    time.sleep(0.01)
os.remove("go")
os.execlp("cat", "cat")
""",
            fills=12000 if alacritty else 25000,
        )
        name = Path(sys.executable).resolve().name
        sending = self.cli("terminal", "send", "wrong", "--enter", "--program", name)
        time.sleep(0.3)
        Path(self.path).with_name("go").touch()
        output, _ = sending.communicate(timeout=30)
        self.assertNotEqual(sending.returncode, 0, output)
        # A very slow computer can reach that limit.
        self.assertRegex(output, "in the foreground, not|still busy")
        self.wait_for("after", seconds=30)
        self.type_bytes(b"right\r")
        self.assertNotIn("wrong", visible(self.wait_for("right")))

    def spawn_bash(self):
        """A shell that marks its commands."""
        if sys.platform == "darwin":
            self.skipTest("The Bash of macOS is too old for the marks")
        home = Path(self.path).parent
        rc = Path(__file__).resolve().parents[1] / "shell/gladterm-bashrc"
        (home / ".bashrc").write_text("PS1='P> '\nunset HISTFILE\n")
        argv = ["/usr/bin/env", "GLADTERM_SHELL_MARKS=1", "/bin/bash"]
        argv += ["--noprofile", "--rcfile", str(rc), "-i"]
        reply = self.rpc("spawn", argv=argv, cols=80, rows=12)
        self.sid = reply["id"]
        self.addCleanup(self.rpc, "close", id=self.sid)
        self.wait_for("P>")
        return reply["pid"]

    def test_two_commands_never_share_a_prompt(self):
        pid = self.spawn_bash()
        done, _ = self.cli("terminal", "run", "true").communicate(timeout=30)
        self.assertIn("Exit code 0", done)
        # The shell cannot take the first command, so nothing shows it.
        os.kill(pid, signal.SIGSTOP)
        self.addCleanup(os.kill, pid, signal.SIGCONT)
        both = [self.cli("terminal", "run", f"echo r$((6*{n}))") for n in (6, 7)]
        for process in both:
            self.addCleanup(process.wait)
            self.addCleanup(process.kill)
        deadline = time.monotonic() + 15
        while all(process.poll() is None for process in both):
            self.assertLess(time.monotonic(), deadline, "Both commands were sent")
            time.sleep(0.05)
        both.sort(key=lambda process: process.poll() is None)
        self.assertIn("another terminal run", both[0].communicate()[0])
        os.kill(pid, signal.SIGCONT)
        output, _ = both[1].communicate(timeout=30)
        self.assertEqual(both[1].returncode, 0, output)
        self.assertRegex(output, r"\Ar(36|42)\n")
        output, _ = self.cli("terminal", "run", "echo again").communicate(timeout=30)
        self.assertTrue(output.startswith("again\n"), output)

    def test_a_draft_is_not_run_with_the_cursor_at_its_start(self):
        self.spawn_bash()
        self.type_bytes(b"; echo dr''aft\x01")
        self.wait_for("P> ; echo")
        output, _ = self.cli("terminal", "run", "echo x").communicate(timeout=30)
        self.assertIn("Unfinished", output)
        self.assertNotIn("draft", visible(self.wait_for("P>")))
        # One that starts with a space and ends at the right edge looks like the
        # second prompt of Zsh.
        draft = b"\x15 ; echo dr''aft".ljust(77, b"t")
        self.type_bytes(draft + b"\x01")
        self.wait_for("P>  ; echo")
        output, _ = self.cli("terminal", "run", "echo x").communicate(timeout=30)
        self.assertIn("Unfinished", output)
        self.type_bytes(b"\x05\x15")
        output, _ = self.cli("terminal", "run", "echo x").communicate(timeout=30)
        self.assertTrue(output.startswith("x\n"), output)

    def test_a_shell_without_marks_gets_one_command_at_a_time(self):
        argv = ["/bin/bash", "--noprofile", "--norc", "-i"]
        self.sid = self.rpc("spawn", argv=argv, cols=80, rows=12)["id"]
        self.addCleanup(self.rpc, "close", id=self.sid)
        self.wait_for("$")
        first = self.cli("terminal", "run", "read -r value")
        self.addCleanup(first.wait)
        self.addCleanup(first.kill)
        self.wait_for("read -r value")
        time.sleep(0.3)
        output, _ = self.cli("terminal", "run", "echo x").communicate(timeout=30)
        self.assertIn("another terminal run", output)
        self.type_bytes(b"\r")
        first.communicate(timeout=30)
        # Without its `run`, the shell still reads.
        limited = self.cli("terminal", "run", "read -r value", "--timeout", "1")
        output, _ = limited.communicate(timeout=30)
        position = re.search(r"--after (\d+)", output)[1]
        output, _ = self.cli("terminal", "close").communicate(timeout=30)
        self.assertIn("A program runs", output)
        wait = ("terminal", "wait", "--command", "--after", position)
        output, _ = self.cli(*wait, "--timeout", "2").communicate(timeout=30)
        self.assertIn("time limit", output)
        resumed = self.cli(*wait)
        self.addCleanup(resumed.wait)
        self.addCleanup(resumed.kill)
        self.type_bytes(b"\r")
        resumed.communicate(timeout=30)
        self.assertEqual(resumed.returncode, 0)
        output, _ = self.cli("terminal", "run", "echo x").communicate(timeout=30)
        self.assertIn("x\n", output)

    def test_a_wrong_time_limit_changes_nothing(self):
        self.spawn_bash()
        run = self.cli("terminal", "run", "echo on''ce", "--timeout", "-1")
        output, _ = run.communicate(timeout=30)
        self.assertIn("time limit", output)
        self.type_bytes(b"echo la''st\r")
        self.assertNotIn("once", visible(self.wait_for("last")))
        before = self.rpc("list")["sessions"]
        binary = Path(__file__).resolve().parents[1] / "target/release/gladterm"
        new = ("terminal", "new", "--wait", "--timeout", "-1", "--", "/bin/cat")
        result = subprocess.run(
            [binary, "--socket", self.path, *new],
            env={"HOME": str(Path(self.path).parent), "PATH": PATH},
            capture_output=True,
            timeout=30,
            check=False,
        )
        self.assertNotEqual(result.returncode, 0)
        ids = [session["id"] for session in before]
        after = [session["id"] for session in self.rpc("list")["sessions"]]
        self.assertEqual(after, ids)

    def test_a_position_before_the_line_of_the_cursor_includes_it(self):
        self.spawn("""
import os, tty
tty.setraw(0)
os.write(1, b"stage1")
os.read(0, 1)
os.write(1, b" stage2")
os.read(0, 1)
""")
        self.wait_for("stage1")
        output, _ = self.cli("terminal", "key", "a", "--json").communicate(timeout=30)
        before = str(json.loads(output)["position"] - 1)
        self.wait_for("stage2")
        self.rpc("resize", id=self.sid, cols=60, rows=12)
        wait = ("terminal", "wait", "--text", "stage2", "--after", before)
        second = self.cli(*wait, "--timeout", "10")
        output, _ = second.communicate(timeout=30)
        self.assertEqual(second.returncode, 0, output)

    def test_a_wait_goes_on_in_a_line_that_grows(self):
        self.spawn("""
import os, tty
tty.setraw(0)
os.write(1, b"stage1")
os.read(0, 1)
os.write(1, b" stage2")
os.read(0, 1)
""")
        self.wait_for("stage1")
        first, _ = self.cli(
            "terminal", "wait", "--text", "stage1", "--json"
        ).communicate(timeout=30)
        position = json.loads(first)["position"]
        # The same match does not count again.
        again = ("terminal", "wait", "--text", "stage1", "--after", str(position))
        repeated = self.cli(*again, "--timeout", "0.5")
        self.assertIn("time limit", repeated.communicate(timeout=30)[0])
        self.assertNotEqual(repeated.returncode, 0)
        self.type_bytes(b"\r")
        # The position minus 1 includes the line that goes on.
        wait = ("terminal", "wait", "--text", "stage2", "--after", str(position - 1))
        second = self.cli(*wait, "--timeout", "10")
        output, _ = second.communicate(timeout=30)
        self.assertEqual(second.returncode, 0, output)

    def test_pages_of_wrapped_rows_leave_nothing_out(self):
        self.spawn("print('a' * 80 + 'b' * 80 + 'c' * 9 + '\\nend'); input()")
        self.wait_for("end")
        read = ("terminal", "read", "--wrapped", "--limit", "1", "--json")
        rows, start = [], ["--history"]
        for _ in range(4):
            output, _ = self.cli(*read, *start).communicate(timeout=30)
            page = json.loads(output)
            rows.append(page["text"])
            start = ["--after", str(page["position"])]
        self.assertEqual(rows, ["a" * 80, "b" * 80, "c" * 9, "end"])
        self.assertFalse(page["more"])

    def test_pages_reach_the_end_of_a_wrapped_line_with_the_cursor(self):
        self.spawn("input('a' * 80 + 'b' * 80 + 'end')")
        self.wait_for("end")
        read = ("terminal", "read", "--wrapped", "--limit", "1", "--json")
        rows, start = [], ["--history"]
        for _ in range(4):
            output, _ = self.cli(*read, *start).communicate(timeout=30)
            page = json.loads(output)
            rows.append(page["text"])
            start = ["--after", str(page["position"])]
        # The last row can grow, so it comes again.
        self.assertEqual(rows, ["a" * 80, "b" * 80, "end", "end"])
        self.assertFalse(page["more"])

    def test_program_can_end_while_its_output_waits(self):
        self.spawn(
            r"""
import os
data = b"\x1b#8" * 12000 + b"\x1b[2J\x1b[Hafter"
while data:
    data = data[os.write(1, data):]
os._exit(3)
""",
            400,
            200,
        )
        frame = self.wait_for("after", exited=True, seconds=30)
        self.assertEqual(frame["exit"], "exit status: 3")

    def test_commands_judge_only_a_whole_screen(self):
        self.spawn_long_update("input()")
        reading = self.cli("terminal", "read", "--json")
        opening = self.connect()
        self.addCleanup(opening.close)
        opening.settimeout(30)
        opening.sendall(request("poll", id=self.sid, after=0, wait=0))
        quiet = self.cli("terminal", "wait", "--silence", "0.1", "--json")
        text, _ = reading.communicate(timeout=30)
        if reading.returncode == 0:
            self.assertEqual(json.loads(text)["text"], "after")
        else:
            self.assertIn("busy", text)
        output, _ = quiet.communicate(timeout=30)
        self.assertEqual(json.loads(output)["reason"], "silence")
        # Who opens the session meanwhile waits as well and gets no error.
        with opening.makefile("rb") as stream:
            self.assertEqual(visible(json.loads(stream.readline())).strip(), "after")

    def test_redirected_job_finishes_its_file_without_a_terminal(self):
        log = Path(self.path).parent / "build.log"
        self.spawn("""
import os, time
print("starting", flush=True)
with open("build.log", "w") as log:
    for fd in (0,1,2): os.close(fd)
    open("closed", "w").close()
    time.sleep(.65)
    log.write("complete\\n")
""")
        self.wait_for("starting")
        deadline = time.monotonic() + 10
        while not (log.parent / "closed").exists():
            self.assertLess(time.monotonic(), deadline, "descriptors stayed open")
            time.sleep(0.01)
        # The service notices the hangup separately.
        while "error" not in (reply := self.type_bytes(b"")):
            self.assertLess(time.monotonic(), deadline, "input stayed open")
            time.sleep(0.01)
        self.assertIn("closed", reply["error"])
        frame = self.wait_for("starting", exited=True)
        self.assertEqual(frame["exit"], "exit status: 0")
        self.assertEqual(log.read_text(), "complete\n")

    def test_close_reaps_redirected_job(self):
        pid = self.spawn("""
import os, signal, time
signal.signal(signal.SIGHUP, signal.SIG_IGN)
print("starting", flush=True)
for fd in (0,1,2): os.close(fd)
time.sleep(30)
""")
        self.wait_for("starting")
        time.sleep(0.1)
        self.assertIn("ok", self.rpc("close", id=self.sid))
        end = time.monotonic() + 10
        while alive(pid):
            self.assertLess(time.monotonic(), end)
            time.sleep(0.01)

    def test_canonical_line_refuses_truncation_before_accepting_a_shorter_line(self):
        self.spawn(r"""
import os
print("ready", flush=True)
with open("line.txt", "wb") as file:
    file.write(os.read(0, 8192))
""")
        frame = self.wait_for("ready")
        data = ("x" + "故事" * 750 + "收尾").encode()
        self.assertIn("shorten", self.type_bytes(data, expected=frame["seq"])["error"])
        # The longest line that each system keeps before the line ending.
        exact = "中".encode() * (1365 if LINUX else 341)
        self.assertIn("ok", self.type_bytes(exact + b"\r", expected=frame["seq"]))
        self.wait_for(exited=True)
        self.assertEqual(
            (Path(self.path).parent / "line.txt").read_bytes(), exact + b"\n"
        )

    def read_line_after_backspace(self, before=""):
        self.spawn(f"""
import os, subprocess, termios
{before}
print("ready", flush=True)
with open("erased.txt", "wb") as file:
    subprocess.run(["cat"], stdout=file)
mode = termios.tcgetattr(0)[0]
print("flag", bool(mode & {0x4000}), flush=True)
""")
        self.wait_for("ready")
        self.assertIn("ok", self.rpc("resize", id=self.sid, cols=60, rows=12))
        for data in ("ab中".encode(), b"\x7f", b"\r", b"\x04"):
            self.assertIn("ok", self.type_bytes(data))
        shown = visible(self.wait_for("flag", exited=True))
        return (Path(self.path).parent / "erased.txt").read_bytes(), "True" in shown

    def test_backspace_erases_a_whole_character_of_a_line(self):
        # IUTF8 has the same value on Linux and macOS. Python has no name for it.
        self.assertEqual(self.read_line_after_backspace(), (b"ab\n", True))

    def test_a_program_can_turn_off_whole_characters(self):
        # Neither input nor a new size may turn it on again.
        turn_off = f"""
mode = termios.tcgetattr(0)
mode[0] &= ~{0x4000}
termios.tcsetattr(0, termios.TCSANOW, mode)
"""
        line, flag = self.read_line_after_backspace(turn_off)
        self.assertEqual((line, flag), ("ab中".encode()[:-1] + b"\n", False))

    def test_raw_application_still_gets_long_multibyte_input(self):
        self.spawn(r"""
import os, tty
tty.setraw(0)
print("ready", flush=True)
data = bytearray()
while len(data) < 4507:
    data.extend(os.read(0,8192))
with open("raw.txt","wb") as file:
    file.write(data)
""")
        frame = self.wait_for("ready")
        data = ("x" + "故事" * 750 + "收尾").encode()
        self.assertIn("ok", self.type_bytes(data, expected=frame["seq"]))
        self.wait_for(exited=True)
        self.assertEqual((Path(self.path).parent / "raw.txt").read_bytes(), data)

    def test_enter_follows_all_pasted_text_even_when_the_pty_is_full(self):
        # Leave the slave unread until both requests have been accepted. The
        # first write cannot fit the entire paste in the Linux PTY buffer.
        self.spawn(r"""
import os, time, tty
from pathlib import Path
tty.setraw(0)
print("ready", flush=True)
while not Path("resume").exists():
    time.sleep(0.01)
data = bytearray()
while b"\r" not in data:
    data.extend(os.read(0, 8192))
Path("paste.txt").write_bytes(data)
print("saved", flush=True)
""")
        frame = self.wait_for("ready")
        owner = Connection(self.path)
        self.addCleanup(owner.close)
        paste = "".join(f"第{i}行\n" for i in range(6000)).encode()
        owner.call("input", id=self.sid, data=list(paste), expected=frame["seq"])
        owner.call("input", id=self.sid, data=[13])
        home = Path(self.path).parent
        (home / "resume").touch()
        self.wait_for("saved", exited=True)
        self.assertEqual((home / "paste.txt").read_bytes(), paste + b"\r")

    def test_spawn_inherits_live_directory_without_trusting_osc7(self):
        project = Path(self.enterContext(tempfile.TemporaryDirectory()))
        nested = project / "space 单"
        nested.mkdir()
        parent = self.rpc(
            "spawn",
            cwd=str(project),
            workspace="tools",
            argv=["/bin/bash", "--noprofile", "--norc", "-i"],
            cols=100,
            rows=8,
        )
        self.sid = parent["id"]
        self.addCleanup(self.rpc, "close", id=self.sid)
        self.type_bytes(
            "cd 'space 单'; printf '\\033]7;file://localhost/\\007ready=%s\\n' \"$PWD\"\r".encode()
        )
        self.wait_for(f"ready={nested}")

        def inherit(expected):
            child = self.rpc(
                "spawn", cwd_from=parent["id"], argv=["/bin/pwd"], cols=100, rows=8
            )
            self.sid = child["id"]
            self.addCleanup(self.rpc, "close", id=self.sid)
            self.wait_for(str(expected), exited=True)
            entries = self.rpc("list", agents=True)["sessions"]
            row = next(s for s in entries if s["id"] == self.sid)
            self.assertEqual(row["workspace"], "tools")
            self.assertEqual(row["directory"], str(expected))

        inherit(nested)
        nested.rmdir()
        inherit(project)

    def test_list_follows_cd_and_names_the_repository(self):
        home = Path(self.path).parent
        shop = home / "shop"
        (shop / ".git").mkdir(parents=True)
        (shop / "src").mkdir()
        self.spawn(f"""
import os
for folder in {[str(shop / "src"), str(home)]!r}:
    input()
    os.chdir(folder)
    print("now in", os.path.basename(folder))
input()
""")

        def row(**fields):
            entries = self.rpc("list", **fields)["sessions"]
            return next(s for s in entries if s["id"] == self.sid)

        started = row(agents=True)
        # Windows from before this field do not ask and get the old answer.
        self.assertFalse({"current_directory", "project"} & started.keys())
        self.type_bytes(b"\r")
        self.wait_for("now in src")
        moved = row(agents=True, folders=True)
        self.assertEqual(moved["directory"], started["directory"])
        self.assertEqual(moved["current_directory"], str((shop / "src").resolve()))
        self.assertEqual(moved["project"], str(shop.resolve()))
        self.type_bytes(b"\r")
        self.wait_for(f"now in {home.name}")
        moved = row(folders=True)
        self.assertEqual(moved["current_directory"], str(home.resolve()))
        self.assertIsNone(moved["project"])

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
leader = os.getpid()
if os.fork() == 0:
    deadline = time.monotonic() + 4
    try:
        while time.monotonic() < deadline:
            os.kill(leader, 0)
            time.sleep(0.01)
    except ProcessLookupError:
        pass
else:
    print("leader finished", flush=True)
""")
        self.wait_for("leader finished", exited=True)
        self.assertFalse(alive(pid))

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

    def test_partial_frames_reconstruct_two_independent_views_and_erase_rows(self):
        self.spawn(r"""
import os,tty
tty.setraw(0)
os.write(1,"頭部\r\nclear me\r\nstable".encode())
for n, data in enumerate([b'\x1b[2;1H\x1b[2K', 'é🙂'.encode(), b'\x1b[?25l', b'\x1b[?1049h\x1b[HALT', b'\x1b[?1049l'],1):
    os.read(0,1)
    os.write(1,data+f"\x1b[5;1HDONE{n}\x1b[2;1H".encode())
os.read(0,1)
""")
        self.wait_for("stable")
        clients = [Connection(self.path) for _ in range(2)]
        for conn in clients:
            self.addCleanup(conn.close)
        seq = [0, 0]

        def check(i):
            data = clients[i].call(
                "poll", id=self.sid, after=seq[i], wait=500, delta=True
            )
            self.assertEqual(data, self.rpc("poll", id=self.sid, after=0, wait=0))
            seq[i] = data["seq"]
            return data

        before = check(0)
        check(1)
        self.type_bytes(b"1")
        self.wait_for("DONE1")
        cleared = check(0)
        self.assertEqual(cleared["lines"][1], [])
        self.assertIs(before["lines"][2], cleared["lines"][2])
        self.assertIn("clear me", visible(before))
        for key in b"2345":
            self.type_bytes([key])
            self.wait_for("DONE" + chr(key))
            check(0)
        self.assertIn("é🙂", visible(check(1)))
        self.rpc("resize", id=self.sid, cols=55, rows=2)
        smaller = check(0)
        self.assertEqual(smaller["rows"], 2)
        self.rpc("scroll", id=self.sid, delta=1)
        self.assertEqual(check(1), check(0))

    def test_scrolling_moves_styled_rows_in_both_directions(self):
        self.spawn(
            r"""
import os,tty
tty.setraw(0)
os.write(1,"top\r\n\x1b[31m红色\x1b[m\r\nlast".encode())
os.read(0,1)
os.write(1,b"\r\nnew")
os.read(0,1)
""",
            rows=3,
        )
        self.wait_for("last")
        client = Connection(self.path)
        self.addCleanup(client.close)

        def update(after):
            frame = client.call(
                "poll", id=self.sid, after=after, wait=0, delta=True, row_refs=True
            )
            self.assertEqual(frame, self.rpc("poll", id=self.sid, after=0, wait=0))
            return frame

        first = update(0)
        self.type_bytes(b"x")
        self.wait_for("new")
        second = update(first["seq"])
        self.assertIs(second["lines"][0], first["lines"][1])
        self.rpc("scroll", id=self.sid, delta=1)
        third = update(second["seq"])
        self.assertIs(third["lines"][1], second["lines"][0])
        self.assertEqual(third["lines"], first["lines"])

    def test_delta_is_valid_only_for_matching_session_revision_and_connection(self):
        self.spawn("print('alpha',flush=True);input()")
        self.wait_for("alpha")
        a = self.sid
        self.spawn("print('beta',flush=True);input()")
        self.wait_for("beta")
        b = self.sid
        with self.connect() as client, client.makefile("rb") as stream:

            def read(sid, after):
                client.sendall(request("poll", id=sid, after=after, wait=0, delta=True))
                return json.loads(stream.readline())

            first = read(a, 0)
            self.rpc("scroll", id=b, delta=1)
            other = read(b, first["seq"])
            if "lines" not in other:
                self.rpc("scroll", id=b, delta=1)
                other = read(b, first["seq"])
            self.assertIn("beta", visible(other))
            self.rpc("scroll", id=b, delta=1)
            update = read(b, other["seq"])
            self.assertEqual(update["lines"], [None] * 8)
            self.assertEqual(read(b, update["seq"]), {"seq": update["seq"]})
            self.assertNotIn(None, read(b, first["seq"])["lines"])
            self.rpc("scroll", id=b, delta=1)
            fresh = self.rpc("poll", id=b, after=update["seq"], wait=0, delta=True)
            self.assertEqual(visible(fresh), visible(other))

    def test_idle_delta_reader_resumes_mid_request_with_a_complete_screen(self):
        self.spawn(
            "print('kept row',flush=True);print('read '+input(),flush=True);input()"
        )
        self.wait_for("kept row")
        with self.connect() as client, client.makefile("rb") as stream:

            def poll(after):
                return request("poll", id=self.sid, after=after, wait=0, delta=True)

            client.sendall(poll(0))
            first = json.loads(stream.readline())
            pending = poll(first["seq"])
            client.sendall(pending[:9])
            # The cache expires before the rest of the same request arrives.
            time.sleep(2.2)
            self.type_bytes(b"second\r")
            full = self.wait_for("read second")
            client.sendall(pending[9:])
            self.assertEqual(json.loads(stream.readline()), full)
            self.assertIn("kept row", visible(full))
            self.rpc("scroll", id=self.sid, delta=1)
            client.sendall(poll(full["seq"]))
            self.assertEqual(json.loads(stream.readline())["lines"], [None] * 8)

    def test_two_guarded_pastes_at_a_no_echo_prompt_require_fresh_revisions(self):
        self.spawn(r"""
import os, tty
tty.setraw(0)
os.write(1, b"prompt")
first = os.read(0, 1)
second = os.read(0, 1)
os.write(1, b"received " + first + second)
""")
        before = self.wait_for("prompt")
        with self.connect() as observer, observer.makefile("rb") as stream:
            observer.settimeout(0.7)  # Return before the one-second idle poll.
            observer.sendall(
                request("poll", id=self.sid, after=before["seq"], wait=1000)
            )
            self.assertIn("ok", self.type_bytes(b"a", expected=before["seq"]))
            current = json.loads(stream.readline())
        self.assertEqual(current["lines"], before["lines"])
        self.assertGreater(current["seq"], before["seq"])
        self.assertIn("error", self.type_bytes(b"x", expected=before["seq"]))
        self.assertIn("ok", self.type_bytes(b"b", expected=current["seq"]))
        self.wait_for("received ab", exited=True)

    def test_only_one_controller_can_type_at_a_no_echo_prompt_until_disconnect(self):
        self.spawn(r"""
import os,tty
tty.setraw(0)
os.write(1,b"prompt")
first = os.read(0,1)
second = os.read(0,1)
os.write(1,b"received "+first+second)
""")
        before = self.wait_for("prompt")
        clients = [Connection(self.path) for _ in range(2)]
        # Send both requests before reading either reply. Either may win.
        for conn, key in zip(clients, b"ab"):
            self.addCleanup(conn.close)
            conn.socket.sendall(request("input", id=self.sid, data=[key]))
        replies = [json.loads(c.reader.readline()) for c in clients]
        winner = replies.index({"ok": True})
        self.assertIn("already controlled", replies[1 - winner]["error"])
        owner, observer = clients[winner], clients[1 - winner]
        frame = observer.call("poll", id=self.sid, after=0, wait=0)
        self.assertEqual(frame["lines"], before["lines"])
        self.assertGreater(frame["seq"], before["seq"])
        for op, args in [
            ("claim", {}),
            ("input", {"data": [33], "expected": frame["seq"]}),
            ("resize", {"cols": 30, "rows": 4}),
            ("scroll", {"delta": 2}),
        ]:
            with self.assertRaisesRegex(ValueError, "already controlled.*Release"):
                observer.call(op, id=self.sid, **args)
        self.assertEqual(observer.call("poll", id=self.sid, after=0, wait=0), frame)

        def controlled():
            return next(
                s["controlled"]
                for s in observer.call("list")["sessions"]
                if s["id"] == self.sid
            )

        self.assertTrue(controlled())
        owner.close()
        deadline = time.monotonic() + 10
        while controlled():
            self.assertLess(time.monotonic(), deadline, "writer not released")
            time.sleep(0.01)
        observer.call("claim", id=self.sid)
        observer.call("claim", id=self.sid)
        observer.call("input", id=self.sid, data=[ord("z")])
        self.wait_for("received " + "ab"[winner] + "z", exited=True)

    def test_a_client_of_another_device_shares_its_terminal_only_on_request(self):
        pid = self.spawn("print('precious', flush=True)\nwhile True: print('got', input())")
        before = self.wait_for("precious")
        # Only the desktop on this computer counts as a window. This one does not.
        device = Connection(self.path)
        self.addCleanup(device.close)
        device.call("claim", id=self.sid)
        for args in [
            ("send", "x", "--enter"),
            ("key", "enter"),
            ("run", "x"),
            ("clear",),
            ("reset",),
            ("scroll", "start"),
            ("rename", "mine"),
            ("signal", "kill"),
            ("close", "--force"),
        ]:
            with self.subTest(args=args):
                process = self.cli("terminal", *args)
                output, _ = process.communicate(timeout=30)
                self.assertEqual(process.returncode, 5, output)
                self.assertIn("Add --shared", output)
        self.assertTrue(alive(pid))
        after = self.rpc("poll", id=self.sid, after=0, wait=0)
        self.assertEqual(after["lines"], before["lines"])
        session = next(s for s in self.rpc("list")["sessions"] if s["id"] == self.sid)
        self.assertFalse(session.get("name"))
        process = self.cli("terminal", "send", "x", "--enter", "--shared")
        self.assertEqual(process.wait(timeout=30), 0, process.stdout.read())
        process.stdout.close()
        self.wait_for("got x")

    def test_watch_never_reclaims_a_free_terminal_without_explicit_claim(self):
        self.spawn("print('ready',flush=True);print('read',input())")
        self.wait_for("ready")
        first = Connection(self.path)
        other = Connection(self.path)
        self.addCleanup(first.close)
        self.addCleanup(other.close)
        instance = first.call("list")["instance"]
        first.call("claim", id=self.sid, instance=instance)
        other.call("watch")
        with self.assertRaisesRegex(ValueError, "already controlled"):
            other.call("claim", id=self.sid)
        first.call("watch")
        for viewer in (first, other):
            self.assertIn(
                "ready", visible(viewer.call("poll", id=self.sid, after=0, wait=0))
            )
            for op, args in [
                ("input", {"data": [13]}),
                ("resize", {"rows": 10, "cols": 90}),
                ("scroll", {"delta": 1}),
                ("take_copy", {}),
                ("rename", {"instance": instance, "name": "other"}),
                ("close", {}),
                ("spawn", {"argv": ["/usr/bin/true"], "cols": 80, "rows": 24}),
            ]:
                with self.assertRaisesRegex(ValueError, "Read only"):
                    viewer.call(op, id=self.sid, **args)
        other.call("claim", id=self.sid)
        other.call("input", id=self.sid, data=list(b"handover\r"))
        self.assertIn(
            "read handover", visible(self.wait_for("read handover", exited=True))
        )

    def test_a_lost_controller_leaves_no_half_request_and_one_successor(self):
        self.spawn("print('ready',flush=True);print('read',input())")
        before = self.wait_for("ready")
        observers = [Connection(self.path) for _ in range(2)]
        for observer in observers:
            self.addCleanup(observer.close)
            observer.call("watch")
        # Even complete JSON is no request without the end of its line.
        for op, fields in [
            ("input", {"data": list(b"lost\r")}),
            ("resize", {"cols": 61, "rows": 9}),
        ]:
            with contextlib.closing(Connection(self.path)) as owner:
                owner.call("claim", id=self.sid)
                owner.socket.sendall(request(op, id=self.sid, **fields)[:-1])
            deadline = time.monotonic() + 10
            while observers[0].call("list")["sessions"][0]["controlled"]:
                self.assertLess(time.monotonic(), deadline)
                time.sleep(0.01)
            frame = observers[0].call("poll", id=self.sid, after=0, wait=0)
            self.assertEqual(frame, before)
        for observer in observers:
            observer.socket.sendall(request("claim", id=self.sid))
        replies = [json.loads(o.reader.readline()) for o in observers]
        winner = next(i for i, reply in enumerate(replies) if "ok" in reply)
        self.assertIn("already controlled", replies[1 - winner]["error"])
        with self.assertRaisesRegex(ValueError, "Read only"):
            observers[1 - winner].call("input", id=self.sid, data=list(b"wrong\r"))
        observers[winner].call("input", id=self.sid, data=list(b"right\r"))
        self.wait_for("read right", exited=True)

    def test_wrong_service_instance_cannot_spawn_claim_or_read_a_reused_id(self):
        self.spawn("print('ready',flush=True);input()")
        self.wait_for("ready")
        for op, args in [
            ("claim", {}),
            ("rename", {"name": "other"}),
            ("poll", {"after": 0, "wait": 0}),
            ("spawn", {"argv": ["/usr/bin/true"], "cols": 80, "rows": 24}),
        ]:
            response = self.rpc(op, id=self.sid, instance="different", **args)
            self.assertIn("service changed", response["error"])
        self.assertEqual(len(self.rpc("list")["sessions"]), 1)
        self.assertIn("ok", self.type_bytes(b"ok\r"))

    def test_rename_follows_the_session_without_claiming_or_changing_the_terminal(self):
        directory = str(Path(self.path).parent)
        spawned = self.rpc(
            "spawn",
            argv=["/bin/bash", "-c", 'echo ready; read line; echo "got $line"'],
            cwd=directory,
            workspace="Test",
            events="codex",
            cols=80,
            rows=8,
        )
        self.sid = spawned["id"]
        self.addCleanup(self.rpc, "close", id=self.sid)
        frame = self.wait_for("ready")
        key = {"id": self.sid, "instance": spawned["instance"]}
        editor = Connection(self.path)
        owner = Connection(self.path)
        self.addCleanup(editor.close)
        self.addCleanup(owner.close)

        editor.call("rename", **key, name="构建🙂")
        entry = owner.call("list", agents=True)["sessions"][0]
        self.assertEqual(entry["name"], "构建🙂")
        self.assertFalse(entry["controlled"])
        self.assertEqual(entry["workspace"], "Test")
        self.assertEqual(entry["directory"], directory)
        self.assertEqual(entry["program"], "bash")
        self.assertEqual(entry["agent"], "codex")

        owner.call("claim", **key)
        owner.call("rename", **key, name="Mes tests")
        with self.assertRaisesRegex(ValueError, "already controlled"):
            editor.call("rename", **key, name="other")
        for invalid in [" ", "a\nb", "\x1b[2J", "a\u202eb", "字" * 43]:
            with self.assertRaisesRegex(ValueError, "session name"):
                owner.call("rename", **key, name=invalid)
        owner.call("input", id=self.sid, data=list(b"ok\r"), expected=frame["seq"])
        self.wait_for("got ok", exited=True)
        owner.call("watch")
        self.assertEqual(self.rpc("list")["sessions"][0]["name"], "Mes tests")
        editor.call("rename", **key, name="")
        self.assertIsNone(self.rpc("list", agents=True)["sessions"][0].get("name"))

    def test_control_is_per_session_and_rejected_requests_do_not_claim_it(self):
        controller = Connection(self.path)
        self.addCleanup(controller.close)
        probe = Connection(self.path)
        self.addCleanup(probe.close)
        for op, args in [
            ("claim", {}),
            ("resize", {"cols": 60, "rows": 5}),
            ("scroll", {"delta": 1}),
        ]:
            self.spawn("print('ready',flush=True);print('read',input())")
            self.wait_for("ready")
            with self.assertRaisesRegex(ValueError, "review"):
                probe.call("input", id=self.sid, data=[33], expected=0)
            with self.assertRaises(ValueError):
                probe.call("resize", id=self.sid, cols=1, rows=5)
            controller.call(op, id=self.sid, **args)
            with self.assertRaisesRegex(ValueError, "already controlled"):
                probe.call("input", id=self.sid, data=[33])
            controller.call("input", id=self.sid, data=list(b"ok\r"))
            self.wait_for("read ok", exited=True)
            controller, probe = probe, controller

    def test_only_the_same_view_replaces_its_own_lost_connection(self):
        self.spawn("print('ready',flush=True);print('read',input())")
        self.wait_for("ready")
        old, other, new = (Connection(self.path) for _ in range(3))
        for client in (old, other, new):
            self.addCleanup(client.close)
        secret = list(range(16))
        old.call("claim", id=self.sid, secret=secret)
        # Neither another view nor a desktop or phone without a secret gets it.
        for wrong in ({"secret": [0] * 16}, {"secret": None}, {}):
            with self.assertRaisesRegex(ValueError, "already controlled"):
                other.call("claim", id=self.sid, **wrong)
        self.assertNotIn("secret", json.dumps(other.call("list", agents=True)))
        # The service has not noticed that the old connection is dead.
        new.call("claim", id=self.sid, secret=secret)
        with self.assertRaisesRegex(ValueError, "already controlled"):
            old.call("input", id=self.sid, data=list(b"late\r"))
        # Its end does not take control from the new one.
        old.close()
        with self.assertRaisesRegex(ValueError, "already controlled"):
            other.call("claim", id=self.sid)
        new.call("input", id=self.sid, data=list(b"right\r"))
        self.wait_for("read right", exited=True)

    def test_a_controller_without_a_secret_is_never_replaced(self):
        self.spawn("print('ready',flush=True);input()")
        self.wait_for("ready")
        owner, other = Connection(self.path), Connection(self.path)
        self.addCleanup(owner.close)
        self.addCleanup(other.close)
        owner.call("claim", id=self.sid)
        for secret in (None, [0] * 16):
            with self.assertRaisesRegex(ValueError, "already controlled"):
                other.call("claim", id=self.sid, secret=secret)
        owner.call("input", id=self.sid, data=list(b"ok\r"))

    def test_only_the_controller_takes_copied_text_once(self):
        self.spawn(
            r"print('\x1b]52;c;aGk=\x07ready', flush=True); input()",
        )
        frame = self.wait_for("ready")
        self.assertEqual(frame["terminal"]["copies"], 1)
        self.assertNotIn("copy", frame)
        owner, other = Connection(self.path), Connection(self.path)
        self.addCleanup(owner.close)
        self.addCleanup(other.close)
        with self.assertRaisesRegex(ValueError, "Take control"):
            owner.call("take_copy", id=self.sid)
        owner.call("claim", id=self.sid)
        with self.assertRaisesRegex(ValueError, "already controlled"):
            other.call("take_copy", id=self.sid)
        copied = {"primary": False, "text": "hi"}
        self.assertEqual(owner.call("take_copy", id=self.sid)["copy"], copied)
        self.assertIsNone(owner.call("take_copy", id=self.sid)["copy"])

    def test_second_writer_cannot_reuse_a_review_after_unseen_input(self):
        self.spawn(r"""
import os,tty
tty.setraw(0)
os.write(1, b'prompt')
first = os.read(0,1)
second = os.read(0,1)
os.write(1, b'got '+first+second)
""")
        held = self.wait_for("prompt")
        self.assertIn("ok", self.type_bytes(b"a"))
        self.assertIn("error", self.type_bytes(b"b", expected=held["seq"]))
        self.type_bytes(b"c")
        self.wait_for("got ac", exited=True)

    def test_held_output_and_exit_appear_in_one_revision(self):
        self.spawn(r"""
import os,tty,time,signal
signal.signal(signal.SIGHUP,signal.SIG_IGN)
tty.setraw(0)
os.write(1,b"ready")
os.read(0,1)
os.write(1,b"\r\nCompose\x1b[?2026h choice")
os.read(0,1)
for fd in (0,1,2): os.close(fd)
time.sleep(0.25)
""")
        self.wait_for("ready")
        start = time.monotonic()
        self.type_bytes(b"x")
        self.wait_for("Compose")
        self.type_bytes(b"x")
        # EOF alone must not flush the update before its watchdog fires.
        time.sleep(0.08)
        frame = self.rpc("poll", id=self.sid, after=0, wait=0)
        # A delayed poll may correctly see the update its 150 ms watchdog released.
        if frame["exit"] is None and time.monotonic() - start < 0.15:
            self.assertNotIn("choice", visible(frame))
        self.wait_for("Compose choice", exited=True)

    def test_large_viewport_uses_full_frames_then_resumes_deltas_when_small(self):
        self.spawn(
            r"""
import os,tty
tty.setraw(0)
os.write(1, ("界"*4400+"big").encode())
os.read(0,1)
os.write(1,b'\x1b[2J\x1b[Hsmall')
os.read(0,1)
""",
            cols=100,
            rows=100,
        )
        self.wait_for("big")
        with self.connect() as client, client.makefile("rb") as stream:

            def poll(seq):
                client.sendall(
                    request("poll", id=self.sid, after=seq, wait=0, delta=True)
                )
                return json.loads(stream.readline())

            first = poll(0)
            self.rpc("scroll", id=self.sid, delta=-1)
            large = poll(first["seq"])
            self.assertNotIn(None, large["lines"])
            self.assertEqual(large["lines"], first["lines"])
            self.type_bytes(b"x")
            self.wait_for("small")
            small = poll(large["seq"])
            self.assertNotIn(None, small["lines"])
            self.rpc("scroll", id=self.sid, delta=-1)
            self.assertEqual(poll(small["seq"])["lines"], [None] * 100)
