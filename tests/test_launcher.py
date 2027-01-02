"""Run ./gladterm from an unrelated directory with a private runtime directory."""

import contextlib
import fcntl
import json
import os
import pty
import re
import resource
import select
import shlex
import shutil
import signal
import socket
import subprocess as sp
import sys
import tempfile
import time
import unittest
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing
from pathlib import Path

from tests.processes import LINUX, PATH, alive, descriptors, directory, wait_for_service
from tests.test_daemon import visible
from ui.wire import Connection

ROOT = Path(__file__).resolve().parents[1]
needs_desktop = unittest.skipUnless(
    LINUX or (ROOT / "native-ui/target/release/gladterm-ui").exists(),
    "the desktop manages plugins, so build native-ui",
)


# Codex with one app-server connection and a terminal program that reads a line.
CODEX = r"""
import base64, hashlib, json, os, socket, sys

if sys.argv[1] == "app-server":
    listener = socket.socket(socket.AF_UNIX)
    listener.bind(sys.argv[3].removeprefix("unix://"))
    listener.listen()
    with open("server", "w") as file:
        file.write(str(os.getpid()))
    connection, _ = listener.accept()
    wire = connection.makefile("rwb")

    headers = {}
    while line := wire.readline().strip():
        name, _, value = line.decode().partition(": ")
        headers[name.lower()] = value
    key = headers["sec-websocket-key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
    accept = base64.b64encode(hashlib.sha1(key.encode()).digest()).decode()
    wire.write(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
        f"Sec-WebSocket-Accept: {accept}\r\n\r\n".encode()
    )
    wire.flush()

    def read():
        size = wire.read(2)[1] & 127
        if size == 126:
            size = int.from_bytes(wire.read(2), "big")
        mask = wire.read(4)
        data = wire.read(size)
        return json.loads(bytes(byte ^ mask[i % 4] for i, byte in enumerate(data)))

    def send(**message):
        data = json.dumps(message).encode()
        size = bytes([len(data)]) if len(data) < 126 else b"\x7e" + len(data).to_bytes(2, "big")
        wire.write(b"\x81" + size + data)
        wire.flush()

    assert read()["method"] == "initialize"
    send(id=1, result={})
    assert read()["method"] == "initialized"
    send(method="thread/status/changed", params={"threadId": "t", "status": {"type": "active"}})
    request = read()
    assert request["method"] == "thread/read"
    send(id=request["id"], result={"thread": {"id": "t", "ephemeral": False}})
    request = read()
    assert request["method"] == "thread/resume"
    send(id=request["id"], result={"thread": {"id": "t", "status": {"type": "active"}}})
    item = {"id": "a", "type": "agentMessage", "text": "Reply from the server"}
    send(method="item/completed", params={"threadId": "t", "turnId": "1", "item": item})
    wire.read()
    listener.accept()

assert sys.argv[1] == "--remote"
assert os.tcgetpgrp(0) == os.getpgrp()
print("Read", input("Text>"), flush=True)
"""
# A program that stops its own group, as Codex does on Ctrl+Z.
STOPS = """
import os, signal
prompt = "Stop>"
while name := input(prompt):
    os.kill(0, getattr(signal, name))
    prompt = f"Continued {name}>"
"""
WAITS = """
import os, signal
kill = os.kill
def waits(group, number):
    signal.signal(signal.SIGCONT, lambda *_: goes_on.append(1))
    goes_on = []
    kill(group, number)
    while not goes_on:
        signal.pause()
os.kill = waits
"""
# Claude Code that calls its first hook and reads a line.
CLAUDE = r"""
import json, subprocess, sys

assert sys.argv[1] == "--settings"
with open(sys.argv[2]) as file:
    hooks = json.load(file)["hooks"]
command = hooks["SessionStart"][0]["hooks"][0]["command"]
event = {"hook_event_name": "SessionStart", "session_id": "test", "source": "startup"}
subprocess.run(command, shell=True, check=True, text=True, input=json.dumps(event))
print("Read", input("Text>"), flush=True)
"""
# OpenCode 2 whose service command does nothing. It prints its arguments.
OPENCODE = """
import os, sys
if sys.argv[1:] == ["--version"]:
    print("2.0.0")
elif sys.argv[1:] != ["service", "start"]:
    # Without a service this variable would end up in the one it starts.
    assert "OPENCODE_CLI_CONFIG_CONTENT" not in os.environ
    print("ARGS", sys.argv[1:], flush=True)
    input()
"""


@unittest.skipUnless(LINUX, "the Bash 3.2 of macOS cannot rebuild a prompt from a key")
class FolderKeyTests(unittest.TestCase):
    """The private key that Files sends to change the folder of a Bash prompt."""

    def setUp(self):
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.folder = self.home / "new folder"
        self.folder.mkdir()
        self.marker = self.home / "marker"
        (self.home / ".bashrc").write_text("PS1='P:\\w> '\n")
        self.output = b""
        self.pid, self.tty = pty.fork()
        if self.pid == 0:
            os.chdir(self.home)
            rc = str(ROOT / "shell/gladterm-bashrc")
            env = {
                "HOME": str(self.home),
                "TERM": "xterm-256color",
                "PATH": "/usr/bin:/bin",
                "GLADTERM_FOLDER_WIDGET": "1",
            }
            os.execve("/bin/bash", ["bash", "--noprofile", "--rcfile", rc, "-i"], env)
        self.addCleanup(os.waitpid, self.pid, 0)
        self.addCleanup(os.close, self.tty)
        self.wait_for(b"P:~> ")

    def wait_for(self, text):
        deadline = time.monotonic() + 15
        while text not in self.output:
            left = deadline - time.monotonic()
            self.assertGreater(left, 0, f"Expected {text!r}, saw {self.output!r}")
            if select.select([self.tty], [], [], left)[0]:
                self.output += os.read(self.tty, 65536)
        self.output = self.output.split(text, 1)[1]

    def change_folder(self):
        path = "".join(f"\\x{byte:02x}" for byte in os.fsencode(self.folder))
        os.write(self.tty, b"\x1b[998~" + path.encode() + b"~")
        deadline = time.monotonic() + 15
        while directory(self.pid) != self.folder.resolve():
            self.assertLess(time.monotonic(), deadline, "folder change")
            time.sleep(0.01)

    def interrupt_and_check_folder(self):
        # Ctrl+C discards unread input. Let Bash finish the private key first.
        time.sleep(0.3)
        os.write(self.tty, b"\x03")
        self.wait_for(b"P:~/new folder> ")
        self.assertFalse(self.marker.exists())

    def test_unfinished_command_is_not_submitted(self):
        os.write(self.tty, b"PS2='more> '\r")
        self.wait_for(b"P:~> ")
        os.write(self.tty, f"touch {self.marker} \\\r".encode())
        self.wait_for(b"\x1b[?2004hmore> ")
        self.change_folder()
        self.interrupt_and_check_folder()

    def test_read_prompt_is_not_answered(self):
        os.write(self.tty, f"read -e -p 'name? ' a; touch {self.marker}\r".encode())
        self.wait_for(b"\x1b[?2004hname? ")
        self.change_folder()
        self.interrupt_and_check_folder()

    def test_typed_text_survives_at_the_new_prompt(self):
        os.write(self.tty, b"echo ke")
        self.wait_for(b"echo ke")
        self.change_folder()
        self.wait_for(b"P:~/new folder> ")
        self.wait_for(b"echo ke")
        os.write(self.tty, b"pt $PWD\r")
        self.wait_for(f"\rkept {self.folder}".encode())


class LauncherTests(unittest.TestCase):
    def setUp(self):
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.env = {
            "HOME": str(self.home),
            "LANG": "C.UTF-8",
            "XDG_RUNTIME_DIR": str(self.home),
            "PATH": f"{self.home}/.local/bin:{PATH}",
        }
        self.socket = self.home / f"gladterm-{os.getuid()}/control"
        self.daemon = self.start_server()

    def start_server(self, **options):
        daemon = sp.Popen(
            [ROOT / "gladterm", "serve", "--engine", os.getenv("GLADTERM_ENGINE", "libghostty")],
            cwd=self.home,
            env=self.env,
            **options,
        )
        self.addCleanup(daemon.wait, timeout=15)
        self.addCleanup(daemon.terminate)
        wait_for_service(daemon, self.socket)
        return daemon

    def cli(self, *args, check=True, cwd=None):
        return sp.run(
            [ROOT / "gladterm", *args],
            env=self.env,
            cwd=cwd or self.home,
            timeout=15,
            capture_output=True,
            text=True,
            check=check,
        )

    def test_commands_use_the_engine_from_the_settings(self):
        def engine(*command):
            sid = self.cli(*command).stdout.split()[0]
            get = self.cli("terminal", "get", "--session", sid, "--json").stdout
            self.cli("close", sid)
            return json.loads(get)["engine"]

        opened = ("open", "--detach", "--", "/bin/cat")
        created = ("terminal", "new", "--", "/bin/cat")
        default = engine(*opened)
        config = self.home / ".config/gladterm"
        config.mkdir(parents=True)
        for settings, expected in (
            ('{"terminal_engine":"alacritty"}', "alacritty"),
            ('{"terminal_engine":', default),
            ('{"terminal_engine":"other"}', default),
        ):
            (config / "settings.json").write_text(settings)
            for command in (opened, created):
                with self.subTest(settings=settings, command=command):
                    self.assertEqual(engine(*command), expected)

    def test_existing_shell_survives_descriptor_pressure_and_new_connections_recover(self):
        limit = 48
        self.cli("stop")
        self.daemon.wait(timeout=15)
        self.daemon = self.start_server(
            preexec_fn=lambda: resource.setrlimit(
                resource.RLIMIT_NOFILE, (limit, resource.getrlimit(resource.RLIMIT_NOFILE)[1])
            )
        )
        sid = self.cli(
            "open", "--detach", "--", "/bin/sh", "-c",
            'read n; echo "result $((n*2))"; read line',
        ).stdout.strip()
        with closing(Connection(str(self.socket))) as owner:
            owner.call("claim", id=int(sid))
            pid = self.daemon.pid
            with ExitStack() as stack:
                for _ in range(limit):
                    conn = stack.enter_context(socket.socket(socket.AF_UNIX))
                    conn.settimeout(1)
                    conn.connect(str(self.socket))
                deadline = time.monotonic() + 15
                while descriptors(pid) < limit:
                    self.assertIsNone(self.daemon.poll())
                    self.assertLess(time.monotonic(), deadline, "descriptor pressure")
                    time.sleep(0.01)
                owner.call("input", id=int(sid), data=list(b"21\r"))
                self.wait_for_screen(owner, sid, "result 42")
            self.assertIn("running controlled", self.cli("list").stdout)
        self.cli("close", sid)
        self.cli("stop")
        self.assertEqual(self.daemon.wait(timeout=15), 0)

    def test_saturated_socket_reports_busy_without_starting_another_service(self):
        path = self.home / "queue"
        with ExitStack() as stack:
            server = stack.enter_context(socket.socket(socket.AF_UNIX))
            server.bind(str(path))
            server.listen(1)
            # A listener on macOS also marks itself. See control/src/platform/macos.rs.
            mark = stack.enter_context(open(f"{path}.lock", "w"))
            fcntl.flock(mark, fcntl.LOCK_EX)
            with contextlib.suppress(BlockingIOError, ConnectionRefusedError):
                while True:
                    pending = stack.enter_context(socket.socket(socket.AF_UNIX))
                    pending.setblocking(False)
                    pending.connect(str(path))
            result = self.cli("--socket", path, "open", "--detach", check=False)
            self.assertIn("busy", result.stderr)
            self.assertEqual(self.cli("list").stdout, "")

    def test_a_lost_reply_is_unknown_only_if_something_can_have_changed(self):
        path = self.home / "mute"
        asked = []
        with ExitStack() as stack, ThreadPoolExecutor(max_workers=1) as pool:
            server = stack.enter_context(socket.socket(socket.AF_UNIX))
            server.bind(str(path))
            server.listen(4)

            def hang_up():
                peer, _ = server.accept()
                with peer, peer.makefile() as lines:
                    asked.append(json.loads(lines.readline())["op"])

            for args, code in [
                (("close", "1"), 4),
                (("open", "--detach", "--", "/bin/true"), 4),
                (("list",), 1),
                (("explain", "1"), 1),
            ]:
                with self.subTest(args=args):
                    done = pool.submit(hang_up)
                    result = self.cli("--socket", path, *args, check=False)
                    done.result(timeout=15)
                    self.assertEqual(result.returncode, code, result.stderr)
                    self.assertEqual("unknown" in result.stderr, code == 4, result.stderr)
                    self.assertNotIn("os error", result.stderr)
        self.assertEqual(asked, ["close", "spawn", "list", "explain"])

    def test_wrong_words_are_named_with_the_code_for_arguments(self):
        for args, word in [
            (("nonsense",), "nonsense"),
            (("./x.lua",), "gladterm lua"),
            (("list", "--bogus"), "--bogus"),
            (("open", "--bogus"), "--bogus"),
            (("close", "x"), '"x"'),
            (("explain",), "explain"),
            (("attach",), "attach"),
            (("run", "claude", "--native", "--acp"), "one launch mode"),
            (("plugin", "nonsense"), "nonsense"),
            (("mcp", "--bogus"), "mcp"),
        ]:
            with self.subTest(args=args):
                result = self.cli(*args, check=False)
                self.assertEqual(result.returncode, 6, result.stderr)
                self.assertIn(word, result.stderr)
                self.assertLess(result.stderr.count("\n"), 8, result.stderr)
        wrong = self.cli("plugin", "nonsense", "--json", check=False)
        self.assertEqual(json.loads(wrong.stderr)["code"], "usage")
        # Their own table in docs/cli.md says so.
        self.assertEqual(self.cli("wait", "x", check=False).returncode, 1)
        self.assertEqual(self.cli("cli", "nonsense", check=False).returncode, 1)
        self.assertEqual(self.cli("list", "--details").stdout, "")

    def test_a_session_closed_during_the_wait_leaves_the_result_unknown(self):
        with ThreadPoolExecutor(max_workers=1) as pool:
            waiting = pool.submit(
                self.cli, "terminal", "new", "--wait", "--", "/bin/sleep", "60", check=False
            )
            deadline = time.monotonic() + 10
            while not (sessions := self.cli("list").stdout):
                self.assertLess(time.monotonic(), deadline, "start of the program")
                time.sleep(0.05)
            self.cli("close", sessions.split()[0])
            result = waiting.result(timeout=15)
        self.assertEqual(result.returncode, 4, result.stderr)
        self.assertIn("may have run", result.stderr)

    def test_session_targets_and_names_survive_without_a_window(self):
        sid = self.cli("open", "--detach", "--", "/bin/sh").stdout.strip()
        target = "--session", sid
        name = "--计划 甲"
        self.cli("terminal", "rename", *target, "--", name)
        data = self.cli("terminal", "get", *target, "--json")
        self.assertEqual(json.loads(data.stdout)["name"], name)
        wrong = self.cli("terminal", "get", *target, "--session", "99", "--json", check=False)
        self.assertEqual(wrong.returncode, 6, wrong.stderr)
        self.assertEqual(json.loads(wrong.stderr)["code"], "usage")
        # An empty list of a script after -- starts the shell.
        self.cli("close", self.cli("open", "--detach", "--").stdout.strip())
        self.cli("close", sid)
        closed = self.cli("terminal", "get", *target, "--json", check=False)
        self.assertEqual(closed.returncode, 3, closed.stderr)
        self.assertEqual(closed.stdout, "")
        self.assertEqual(json.loads(closed.stderr)["code"], "missing")

    def test_an_unknown_session_has_one_code(self):
        for args in [
            ("close", "99"),
            ("explain", "99"),
            ("wait", "99", "--until", "ready"),
            ("agent", "wait", "--session", "99"),
            ("terminal", "read", "--session", "99"),
        ]:
            with self.subTest(args=args):
                result = self.cli(*args, check=False)
                self.assertEqual(result.returncode, 3, result.stderr)
                self.assertNotIn("use list", result.stderr)

    def test_idle_stop_racing_new_local_shells_keeps_every_opened_session(self):
        with ThreadPoolExecutor(max_workers=3) as pool:
            stop = pool.submit(self.cli, "stop", check=False)
            launches = [
                pool.submit(self.cli, "open", "--detach", "--", "/bin/sh")
                for _ in range(2)
            ]
        with closing(Connection(str(self.socket))) as api:
            sessions = api.call("list")["sessions"]
            try:
                # Either stop won and open started a new daemon, or stop
                # refused to terminate the daemon serving the new sessions.
                if stop.result().returncode:
                    self.assertIn("Sessions remain", stop.result().stderr)
                self.assertEqual(sorted(int(f.result().stdout) for f in launches), [1, 2])
                self.assertEqual(sorted(s["id"] for s in sessions), [1, 2])
                for sid in (1, 2):
                    api.call("claim", id=sid)
                    # The input can arrive before the prompt, which then stands
                    # in front of the first output.
                    api.call("input", id=sid, data=list(b"echo; echo $((6*9))\r"))
                    self.wait_for_screen(api, sid, "\n54\n")
            finally:
                for session in sessions:
                    api.call("close", id=session["id"])
                self.cli("stop")

    def test_stopping_old_service_preserves_replacement_socket_and_shell(self):
        with closing(Connection(str(self.socket))) as old:
            first = self.cli("open", "--detach", "--", "/bin/sh").stdout.strip()
            old_instance = old.call("list")["instance"]
            self.socket.unlink()
            self.start_server()
            second = self.cli("open", "--detach", "--", "/bin/sh").stdout.strip()
            self.assertEqual(first, second)
            old.call("close", id=int(first))
            old.call("stop_idle")
            self.assertEqual(self.daemon.wait(timeout=15), 0)
        with closing(Connection(str(self.socket))) as current:
            self.assertNotEqual(current.call("list")["instance"], old_instance)
            with self.assertRaisesRegex(ValueError, "service changed"):
                current.call("claim", id=int(second), instance=old_instance)
        self.assertIn("running detached", self.cli("list").stdout)
        self.cli("close", second)

    def test_version_matches_package_and_needs_no_socket(self):
        import tomllib

        package = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]
        result = self.cli("--version")
        version = re.escape(package["version"])
        self.assertRegex(result.stdout, rf"\AGladTerm {version}( \([0-9a-f]+\))?\n\Z")

    def test_a_program_that_ends_at_once_keeps_its_output(self):
        with closing(Connection(str(self.socket))) as control:
            for i in range(40):
                text = f"short {i} \u4f60\u597d"
                sid = self.cli("open", "--detach", "--", "/bin/echo", text).stdout.strip()
                self.wait_for_screen(control, sid, text)
                self.cli("close", sid)

    def test_project_paths_are_local_to_each_invocation(self):
        project = self.home / "另一个项目 $HOME"
        project.mkdir()
        socket = ("--socket", str(self.socket))
        cases = [
            (project, ("open",), project),
            (self.home, ("open", "--cd", project.name), project),
            (project, (*socket, "open"), self.home),
            (self.home, (*socket, "open", "--cd", str(project)), project),
        ]
        with closing(Connection(str(self.socket))) as control:
            for cwd, args, expected in cases:
                sid = self.cli(
                    *args, "--detach", "--", "/bin/pwd", "-P", cwd=cwd
                ).stdout.strip()
                self.wait_for_screen(control, sid, str(expected) + "\n")
                self.cli("close", sid)
        relative = self.cli(*socket, "open", "--cd", "relative", "--detach", check=False)
        self.assertIn("absolute host directory", relative.stderr)
        relative = self.cli(*socket, "claude", "--cd", "relative", "--detach", check=False)
        self.assertIn("absolute host directory", relative.stderr)
        sid = self.cli(*socket, "claude", "--cd", project, "--detach").stdout.strip()
        with closing(Connection(str(self.socket))) as control:
            (entry,) = control.call("overview")["sessions"]
            self.assertEqual(entry["directory"], str(project))
        self.cli("close", sid)
        missing = self.cli("open", "--cd", "missing", "--detach", check=False)
        self.assertEqual(missing.returncode, 3)
        self.assertIn("There is no folder", missing.stderr)
        self.assertEqual(self.cli("list").stdout, "")

    def test_workspace_overview_tracks_the_foreground_without_disclosing_terminal_data(self):
        for name in [" ", "bad\nname", "a" * 129]:
            attempt = self.cli("open", "--workspace", name, "--detach", check=False)
            self.assertIn("workspace name", attempt.stderr)
        self.assertEqual(self.cli("list").stdout, "")
        sid = self.cli(
            "open", "--workspace", "搜索服务", "--detach", "--", "/bin/bash",
            "--noprofile", "--norc", "-i",
        ).stdout.strip()
        with closing(Connection(str(self.socket))) as control:
            control.call("claim", id=int(sid))
            control.call("input", id=int(sid), data=list(b"echo private-example; cat -u\r"))
            self.wait_for_screen(control, sid, "private-example")
            deadline = time.monotonic() + 15
            while True:
                data = self.cli("list", "--json").stdout
                entry, = json.loads(data)["sessions"]
                if entry["program"] == "cat":
                    break
                self.assertLess(time.monotonic(), deadline)
                time.sleep(0.05)
            self.assertTrue(entry["controlled"])
            self.assertIsNone(entry["agent"])
            self.assertEqual(entry["directory"], str(self.home))
            self.assertEqual(entry["workspace"], "搜索服务")
            self.assertNotIn("private-example", data)
            self.assertNotIn("argv", entry)
            self.assertIn("搜索服务", self.cli("list", "--details").stdout)
            control.call("input", id=int(sid), data=[4])
            control.call("input", id=int(sid), data=list(b"exit\r"))
            deadline = time.monotonic() + 15
            while "exited" not in self.cli("list", "--details").stdout:
                self.assertLess(time.monotonic(), deadline)
                time.sleep(0.05)
        self.cli("close", sid)
        self.assertEqual(json.loads(self.cli("list", "--json").stdout)["sessions"], [])

    def test_detach_keeps_literal_arguments_and_lists_the_live_owner(self):
        self.assertEqual(self.socket.parent.stat().st_mode & 0o777, 0o700)
        literal = "中文 $HOME 'two words' ; --ui"
        sid = self.cli(
            "open",
            "--detach",
            "--",
            "/bin/sh",
            "-c",
            'printf "%s/%s/%s" "$1" "$2" "$3"; read line',
            "sh",
            literal,
            "--rules",
            "hello",
        ).stdout.strip()
        self.assertIn("running detached", self.cli("list").stdout)
        with closing(Connection(str(self.socket))) as control:
            control.call("claim", id=int(sid))
            self.assertIn("running controlled", self.cli("list").stdout)
            self.wait_for_screen(control, sid, literal + "/--rules/hello")
        self.cli("close", sid)
        self.assertEqual("", self.cli("list").stdout)

    def wait_for_screen(self, control, sid, text):
        seq = 0
        last = ""
        deadline = time.monotonic() + 15
        while time.monotonic() < deadline:
            frame = control.call("poll", id=int(sid), after=seq, wait=100)
            seq = frame["seq"]
            if "lines" in frame:
                last = visible(frame)
                if text in last:
                    return
        # An ended program without output differs from one that never started.
        sessions = control.call("list")["sessions"]
        state = next((s for s in sessions if s["id"] == int(sid)), None)
        self.fail(f"Missing terminal output {text!r} in {last!r}, session {state}")

    def test_private_log_cleanup_and_project_error(self):
        private = self.socket.parent
        for app, flag in [("codex", "--remote"), ("claude", "--settings")]:
            with self.subTest(app=app):
                bad = self.cli(app, flag, "unused", check=False)
                self.assertIn(f"Use gladterm {app}", bad.stderr)
                self.assertNotEqual(bad.returncode, 0)
                self.assertEqual(self.cli("list").stdout, "")
                # The daemon sets cwd before exec, so a missing project cannot
                # create a session or leave a temporary event directory behind.
                missing = self.cli(app, "--cd", "missing project", "--detach", check=False)
                self.assertNotEqual(missing.returncode, 0)
                self.assertEqual(missing.returncode, 3)
                self.assertIn("There is no folder", missing.stderr)
                self.assertEqual(self.cli("list").stdout, "")
                self.assertEqual(list(private.glob("events-*")), [])
                sid = self.cli(app, "--cd", self.home, "--detach").stdout.strip()
                with closing(Connection(str(self.socket))) as control:
                    directory = private / control.call("claim", id=int(sid))["events"]
                    self.assertTrue((directory / "events.jsonl").is_file())
                self.cli("close", sid)
                deadline = time.monotonic() + 15
                while directory.exists() and time.monotonic() < deadline:
                    time.sleep(0.01)
                self.assertFalse(directory.exists())
        shell = self.cli("open", "--detach", "/bin/sh").stdout.strip()
        with closing(Connection(str(self.socket))) as control:
            self.assertNotIn("events", control.call("claim", id=int(shell)))
        self.assertEqual(list(private.glob("events-*")), [])
        self.cli("close", shell)

    def fake_agent(self, name, code):
        agent = self.home / ".local/bin" / name
        agent.parent.mkdir(parents=True, exist_ok=True)
        agent.write_text(f"#!{sys.executable}\n{code}")
        agent.chmod(0o700)

    def check_agent_terminal(self, name, *events):
        """Type into the agent and wait for its events."""
        sid = self.cli(name, "--cd", self.home, "--detach").stdout.strip()
        with closing(Connection(str(self.socket))) as control:
            directory = self.socket.parent / control.call("claim", id=int(sid))["events"]
            self.wait_for_screen(control, sid, "Text>")
            deadline = time.monotonic() + 15
            while True:
                log = (directory / "events.jsonl").read_text()
                if all(event in log for event in events):
                    break
                self.assertLess(time.monotonic(), deadline, log)
                time.sleep(0.01)
            control.call("input", id=int(sid), data=list("你好\r".encode()))
            self.wait_for_screen(control, sid, "Read 你好")
        self.cli("close", sid)

    def test_codex_shares_its_server_and_reads_the_terminal(self):
        self.fake_agent("codex", CODEX)
        self.check_agent_terminal(
            "codex", "observer/listening", "observer/ready", "Reply from the server"
        )
        # The server ends with the terminal program.
        server = int((self.home / "server").read_text())
        deadline = time.monotonic() + 15
        while alive(server):
            self.assertLess(time.monotonic(), deadline)
            time.sleep(0.01)

    def test_codex_continues_a_conversation_and_says_how_to_come_back(self):
        # Codex itself names its server, which ends with it.
        code = CODEX.replace(
            'assert sys.argv[1] == "--remote"',
            """words = sys.argv[1:]
if words.pop(0) == "resume":
    words.pop(0)
words.pop(0)
print("Words", words)""",
        )
        self.fake_agent("codex", code)
        for args, words, hint in [
            ((), "[]", "codex resume t"),
            (("--", "resume"), "[]", "codex resume t"),
            (("--", "resume", "old", "--search"), "['old', '--search']", "codex resume t"),
        ]:
            with self.subTest(args=args):
                # Only a shell passes arguments to the program.
                inline = shlex.join([str(ROOT / "gladterm"), "inline", "codex", *args])
                script = f"{inline}; echo Back in the shell; read line"
                run = self.cli("open", "--detach", "--", "/bin/sh", "-c", script)
                sid = run.stdout.strip()
                with closing(Connection(str(self.socket))) as control:
                    control.call("claim", id=int(sid))
                    self.wait_for_screen(control, sid, f"Words {words}")
                    frame = control.call("poll", id=int(sid), after=0, wait=0)
                    log = self.socket.parent / frame["inline"]["events"] / "events.jsonl"
                    deadline = time.monotonic() + 15
                    while "observer/ready" not in log.read_text():
                        self.assertLess(time.monotonic(), deadline)
                        time.sleep(0.01)
                    control.call("input", id=int(sid), data=list(b"x\r"))
                    self.wait_for_screen(control, sid, hint)
                self.cli("close", sid)

    def test_a_launcher_continues_a_program_after_ctrl_z_but_not_after_a_stop(self):
        read = 'print("Read", input("Text>"), flush=True)'
        self.assertIn(read, CODEX)
        self.assertIn("    input()\n", OPENCODE)
        self.assertIn(read, CLAUDE)
        stops = "".join(f"    {line}\n" for line in STOPS.strip().splitlines())
        for name, code in (
            # Claude Code goes on only after SIGCONT, even if nothing stopped it.
            ("claude", CLAUDE.replace(read, WAITS + STOPS)),
            ("codex", CODEX.replace(read, STOPS)),
            ("opencode", OPENCODE.replace("    input()\n", stops)),
        ):
            with self.subTest(name), closing(Connection(str(self.socket))) as control:
                self.fake_agent(name, code)
                run = self.cli("run", name, "--native", "--cd", self.home, "--detach")
                sid = run.stdout.strip()
                control.call("claim", id=int(sid))
                self.wait_for_screen(control, sid, "Stop>")
                control.call("input", id=int(sid), data=list(b"SIGTSTP\r"))
                self.wait_for_screen(control, sid, "Continued SIGTSTP>")
                control.call("input", id=int(sid), data=list(b"SIGSTOP\r"))
                self.wait_for_screen(control, sid, "Continued SIGTSTP>SIGSTOP")
                time.sleep(0.5)
                frame = control.call("poll", id=int(sid), after=0, wait=0)
                self.assertNotIn("Continued SIGSTOP", visible(frame))
                # The connection of the test controls the terminal.
                self.cli(
                    "terminal", "signal", "continue", "--session", sid, "--shared"
                )
                self.wait_for_screen(control, sid, "Continued SIGSTOP")
                self.cli("close", sid)

    def test_claude_reports_hooks_and_reads_the_terminal(self):
        self.fake_agent("claude", CLAUDE)
        self.check_agent_terminal("claude", '"event":"ready"', '"session_id":"test"')

    def test_claude_ends_with_its_terminal_and_gives_its_exit_code(self):
        read = 'print("Read", input("Text>"), flush=True)'
        # It saves something when the terminal is gone, as Claude Code does.
        saves = """
import os, pathlib, signal, sys
home = pathlib.Path.home()
def save(*_):
    (home / "saved").write_text("yes")
    sys.exit(0)
def size(*_):
    print("Size", os.get_terminal_size(0).columns, flush=True)
signal.signal(signal.SIGHUP, save)
signal.signal(signal.SIGWINCH, size)
(home / "pid").write_text(str(os.getpid()))
sys.exit(int(input("Code>")))
"""
        self.fake_agent("claude", CLAUDE.replace(read, saves))
        with closing(Connection(str(self.socket))) as control:
            sid = self.cli("claude", "--cd", self.home, "--detach").stdout.strip()
            control.call("claim", id=int(sid))
            self.wait_for_screen(control, sid, "Code>")
            pid = int((self.home / "pid").read_text())
            # The service and Chat know Claude Code by its group.
            self.assertEqual(os.getpgid(pid), pid)
            control.call("resize", id=int(sid), cols=91, rows=30)
            self.wait_for_screen(control, sid, "Size 91")
            control.call("input", id=int(sid), data=list(b"7\r"))
            deadline = time.monotonic() + 15
            while control.call("poll", id=int(sid), after=0, wait=0)["exit"] is None:
                self.assertLess(time.monotonic(), deadline)
                time.sleep(0.01)
            frame = control.call("poll", id=int(sid), after=0, wait=0)
            self.assertEqual(frame["exit"], "exit status: 7")
            self.cli("close", sid)
            # Who ends it by a signal did not see it fail.
            sid = self.cli("claude", "--cd", self.home, "--detach").stdout.strip()
            self.wait_for_screen(control, sid, "Code>")
            os.kill(int((self.home / "pid").read_text()), signal.SIGTERM)
            deadline = time.monotonic() + 15
            while control.call("poll", id=int(sid), after=0, wait=0)["exit"] is None:
                self.assertLess(time.monotonic(), deadline)
                time.sleep(0.01)
            frame = control.call("poll", id=int(sid), after=0, wait=0)
            self.assertEqual(frame["exit"], "signal: 15 (SIGTERM)")
            self.cli("close", sid)
            sid = self.cli("claude", "--cd", self.home, "--detach").stdout.strip()
            control.call("claim", id=int(sid))
            self.wait_for_screen(control, sid, "Code>")
            pid = int((self.home / "pid").read_text())
            launcher = int(sp.check_output(["ps", "-o", "ppid=", "-p", str(pid)]))
        self.cli("close", sid)
        deadline = time.monotonic() + 15
        while alive(pid) or alive(launcher):
            self.assertLess(time.monotonic(), deadline)
            time.sleep(0.01)
        self.assertEqual((self.home / "saved").read_text(), "yes")

    def test_the_folder_of_claude_is_known_behind_its_launcher(self):
        tree = (self.home / "worktree").resolve()
        tree.mkdir()
        move = f"import os; os.chdir({str(tree)!r})\n"
        read = 'print("Read", input("Text>"), flush=True)'
        self.fake_agent("claude", CLAUDE.replace(read, move + read))
        with closing(Connection(str(self.socket))) as control:
            sid = int(self.cli("claude", "--cd", self.home, "--detach").stdout)
            self.wait_for_screen(control, sid, "Text>")
            [row] = control.call("list", folders=True)["sessions"]
            self.assertEqual(row["current_directory"], str(tree))
            # A new terminal beside it starts there too.
            shell = control.call("spawn", cwd_from=sid, argv=["/bin/pwd"], cols=200, rows=24)
            self.wait_for_screen(control, shell["id"], str(tree))
        self.cli("close", str(sid))

    def start_opencode(self, control, *args, version="2.0.0"):
        """Its service does not work, so only the program itself runs."""
        self.fake_agent("opencode", OPENCODE.replace("2.0.0", version))
        sid = self.cli("run", "opencode", "--native", "--detach", *args).stdout.strip()
        entry = control.call("claim", id=int(sid))
        return sid, self.socket.parent / entry["events"] / "events.jsonl"

    def test_opencode_gets_its_arguments_once_and_runs_without_chat(self):
        with closing(Connection(str(self.socket))) as control:
            sid, log = self.start_opencode(
                control, "--", "--prompt", "a b", version="1.9.0"
            )
            self.wait_for_screen(control, sid, "ARGS ['--prompt', 'a b']")
            self.assertIn('"event":"issue"', log.read_text())

    def test_a_silent_service_delays_opencode_only_a_little(self):
        with socket.create_server(("127.0.0.1", 0)) as service:
            service.settimeout(15)
            state = self.home / ".local/state/opencode/service.json"
            state.parent.mkdir(parents=True)
            url = f"http://127.0.0.1:{service.getsockname()[1]}"
            service_info = {"version": "2.0.0", "url": url, "password": "x"}
            # macOS checks this process.
            state.write_text(json.dumps(service_info | {"pid": os.getpid()}))
            state.chmod(0o600)
            with closing(Connection(str(self.socket))) as control:
                # Closing the tab does not wait for the service.
                sid, _ = self.start_opencode(control)
                with service.accept()[0] as client:
                    client.settimeout(3)
                    client.recv(4096)
                    self.cli("close", sid)
                    self.assertEqual(client.recv(4096), b"")

                sid, log = self.start_opencode(control)
                self.wait_for_screen(control, sid, "ARGS []")
                self.assertIn("cannot reach", log.read_text())

    def test_inline_opencode_runs_without_its_helper(self):
        self.fake_agent("opencode", OPENCODE)
        alone = self.home / "alone/gladterm"
        alone.parent.mkdir()
        shutil.copy(ROOT / "target/release/gladterm", alone)
        shell = f'"{alone}" inline opencode -- --prompt x; echo "ended $?"; read line'
        sid = self.cli("open", "--detach", "--", "/bin/sh", "-c", shell).stdout.strip()
        with closing(Connection(str(self.socket))) as control:
            control.call("claim", id=int(sid))
            self.wait_for_screen(control, sid, "ARGS ['--prompt', 'x']")
            control.call("input", id=int(sid), data=[13])
            self.wait_for_screen(control, sid, "ended 0")

    @needs_desktop
    def test_chat_replay_never_starts_a_program_and_reports_bad_input(self):
        self.cli("plugin", "install", ROOT / "plugins/length.chat.lua")
        log = self.home / "sample.jsonl"
        events = '{"event":"input"}\n{"event":"length","n":1,"size":7}\n{"event":"ready"}\n'
        log.write_text(events)
        doc = json.loads(self.cli("plugin", "replay", "length", log).stdout)
        self.assertIn("**7**", doc["blocks"][1]["text"])
        self.assertTrue(doc["idle"])
        log.write_text(events + '{"event":"other"}\n')
        error = self.cli("plugin", "replay", "length", log, check=False)
        self.assertIn("record 4", error.stderr)
        log.write_text(events + '{"event":')
        error = self.cli("plugin", "replay", "length", log, check=False)
        self.assertIn("newline", error.stderr)
        self.assertEqual(self.cli("list").stdout, "")


    @needs_desktop
    def test_native_mode_selects_builtin_or_installed_adapter(self):
        self.cli("plugin", "install", ROOT / "plugins/length.chat.lua")
        for app in ("codex", "claude", "length"):
            with self.subTest(app=app), closing(Connection(str(self.socket))) as control:
                sid = self.cli("run", app, "--detach", "--native").stdout.strip()
                reader = control.call("claim", id=int(sid))["reader"]
                if app == "length":
                    self.assertEqual(reader, "length.chat.lua")
                    self.wait_for_screen(control, sid, "Text>")
                    control.call("input", id=int(sid), data=list(b"hello\r"))
                    self.wait_for_screen(control, sid, "5 characters")
                else:
                    self.assertEqual(reader, app)
                self.cli("close", sid)

    @needs_desktop
    def test_invalid_modes_and_missing_acp_bridges_never_spawn(self):
        self.env["PATH"] = "."
        (self.home / "sample").symlink_to("/usr/bin/true")
        cases = [
            (("run", "sample", "--acp"), "absolute directory"),
            (("run", "../sample", "--acp"), "executable name"),
            (("run", "sample.chat.lua", "--acp"), "executable name"),
            (("run", "claude", "--acp"), "@agentclientprotocol/claude-agent-acp"),
            (("run", "codex", "--acp"), "@agentclientprotocol/codex-acp"),
            (("run", "codex", "--native", "--acp"), "one launch mode"),
            (("run", "codex", "--native", "--", "ignored"), "without extra arguments"),
            (("--socket", self.socket, "run", "opencode", "--acp"), "Remove --socket"),
        ]
        for args, message in cases:
            with self.subTest(args=args):
                result = self.cli(*args, check=False)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(message, result.stderr)
        self.assertEqual(self.cli("list").stdout, "")
        self.assertEqual(list(self.socket.parent.glob("events-*")), [])

    def test_acp_uses_callers_path_project_and_literal_argv(self):
        project = self.home / "sample 项目"
        project.mkdir()
        (self.home / "sample").symlink_to("/bin/sh")
        self.env["PATH"] = str(self.home)
        text = "中文 $HOME ; $(echo expanded)"
        sid = self.cli(
            "run", "sample", "--acp", "--detach", "--cd", project.name, "--",
            "-c", 'printf "%s|%s|%s" "$PWD" "$1" "$2" > launch', "probe", text, "--native",
        ).stdout.strip()
        with closing(Connection(str(self.socket))) as control:
            self.assertEqual(control.call("claim", id=int(sid))["reader"], "acp:sample")
        output = project / "launch"
        deadline = time.monotonic() + 15
        while not (output.exists() and output.stat().st_size) and time.monotonic() < deadline:
            time.sleep(0.01)
        self.assertEqual(output.read_text(), f"{project}|{text}|--native")
        self.cli("close", sid)

    @needs_desktop
    def test_adapter_receives_literal_args_project_and_private_log(self):
        project = self.home / "sample 项目"
        project.mkdir()
        source = self.home / "probe.chat.lua"
        source.write_text(
            """function launch(ctx)
                return {
                    argv = {"/bin/sh", "-c", [[
                        test "$PWD" = "$PROJECT" || exit 1
                        printf '{"seen":true}\\n' >> "$LOG"
                        printf '%s|%s|%s|%s' "$1" "$2" "$3" "${GLADTERM_EVENT_DIR-unset}"
                    ]], "test", ctx.args[1], ctx.args[2], ctx.args[3]},
                    env = {PROJECT=ctx.cwd, LOG=ctx.events}
                }
            end"""
        )
        self.cli("plugin", "install", source)
        literal = "中文 $HOME ; $(echo expanded)"
        sid = self.cli(
            "run", "probe", "--cd", project.name, "--detach", "--",
            literal, "", "--rules",
        ).stdout.strip()
        with closing(Connection(str(self.socket))) as control:
            claim = control.call("claim", id=int(sid))
            self.assertEqual(claim["reader"], source.name)
            self.wait_for_screen(control, sid, literal + "||--rules|unset")
            log = self.socket.parent / claim["events"] / "events.jsonl"
            self.assertEqual(log.read_text(), '{"seen":true}\n')
        self.cli("close", sid)

    @needs_desktop
    def test_launch_requires_an_installed_regular_file_and_stops_a_busy_script(self):
        source = self.home / "busy.chat.lua"
        source.write_text("function launch(ctx) while true do end end")
        for name in ("busy", "./busy", "../busy", str(source)):
            self.assertNotEqual(self.cli("run", name, "--detach", check=False).returncode, 0)
        self.cli("plugin", "install", source)
        installed = self.home / ".config/gladterm/plugins" / source.name
        installed.with_name("link.chat.lua").symlink_to(installed)
        self.assertNotEqual(self.cli("run", "link", "--detach", check=False).returncode, 0)
        self.assertEqual(self.cli("list").stdout, "")
        sid = self.cli("run", "busy", "--detach").stdout.strip()
        with closing(Connection(str(self.socket))) as control:
            self.wait_for_screen(control, sid, "Lua execution limit reached")
        self.cli("close", sid)

    def test_invalid_window_options_never_launch_the_program(self):
        result = self.cli(
            "open",
            "--ui",
            "gtk",
            "--rules",
            "guide",
            "--detach",
            "touch",
            "ran",
            check=False,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Unknown option --rules", result.stderr)
        self.assertEqual("", self.cli("list").stdout)
        self.assertFalse((self.home / "ran").exists())

    @unittest.skipUnless(
        os.getenv("GRID_X11_TEST") == "1", "run tests/run.sh on a private display"
    )
    def test_default_native_and_explicit_gtk_can_control_the_same_shell(self):
        import gi

        gi.require_version("Gdk", "3.0")
        from gi.repository import Gdk

        root = Gdk.get_default_root_window()

        def x(*args):
            return sp.check_output(["xdotool", *args], timeout=12, text=True).strip()

        # The current directory of the CLI must not supply Python modules.
        (self.home / "ui").mkdir()
        (self.home / "ui/__init__.py").write_text("raise RuntimeError('wrong ui')")
        sid = self.cli(
            "open", "--detach", "bash", "--noprofile", "--norc", "-i"
        ).stdout.strip()
        env = dict(os.environ, **self.env, PYTHONPATH=str(self.home))
        icd = Path("/usr/share/vulkan/icd.d/lvp_icd.json")
        if not icd.exists():
            icd = icd.with_name(f"lvp_icd.{os.uname().machine}.json")
        env["VK_DRIVER_FILES"] = str(icd)
        with closing(Connection(str(self.socket))) as control:
            for flags, result in [((), 42), (("--ui", "gtk"), 56)]:
                with sp.Popen(
                    [ROOT / "gladterm", "attach", sid, *flags], env=env, cwd=self.home
                ) as gui:
                    try:
                        wid = x(
                            "search", "--sync", "--onlyvisible", "--pid", str(gui.pid)
                        ).splitlines()[0]
                        if not flags:
                            self.assertEqual(
                                Path(f"/proc/{gui.pid}/exe").resolve().name, "gladterm-ui"
                            )
                        x("windowmove", wid, "0", "0", "windowfocus", wid)
                        deadline = time.monotonic() + 15
                        while True:
                            image = Gdk.pixbuf_get_from_window(root, 0, 0, 940, 47)
                            if image is not None and len(set(image.get_pixels())) > 32:
                                break
                            self.assertIsNone(gui.poll())
                            self.assertLess(time.monotonic(), deadline, "first frame")
                            time.sleep(0.03)
                        x("type", f"echo $((7*{result // 7}))")
                        x("key", "Return")
                        self.wait_for_screen(control, sid, f"\n{result}\n")
                    finally:
                        gui.terminate()
