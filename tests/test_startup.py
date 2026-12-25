"""Start a real daemon with a private home, then open and reconnect to PTYs."""

import os
import signal
import subprocess
import tempfile
import time
import unittest
from contextlib import closing
from pathlib import Path

from tests.processes import LINUX, PATH
from tests.test_daemon import visible
from ui.wire import Connection

ROOT = Path(__file__).resolve().parents[1]
RUST_LAUNCHER = ROOT / "target/release/examples/startup"


class StartupTests(unittest.TestCase):
    def setUp(self):
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.project = self.home / "project"
        self.project.mkdir()
        self.socket = self.home / "control"
        self.script = self.home / ".config/gladterm/startup.lua"
        self.script.parent.mkdir(parents=True)

    def serve(self, **env):
        daemon = subprocess.Popen(
            [
                ROOT / "target/release/gladtermd",
                "--engine",
                os.getenv("GLADTERM_ENGINE", "libghostty"),
                self.socket,
            ],
            env={"HOME": self.home, "LANG": "C.UTF-8", "PATH": PATH, **env},
            cwd=self.project,
        )
        self.addCleanup(daemon.wait, timeout=15)
        self.addCleanup(daemon.terminate)
        deadline = time.monotonic() + 15
        while not self.socket.is_socket():
            self.assertIsNone(daemon.poll())
            self.assertLess(time.monotonic(), deadline, "gladtermd startup")
            time.sleep(0.01)

    def open(self, *command):
        return int(
            subprocess.check_output(
                [
                    ROOT / "gladterm",
                    "--socket",
                    self.socket,
                    "open",
                    "--detach",
                    *(["--"] if command else []),
                    *command,
                ],
                timeout=15,
            )
        )

    def screen(self, sid, expected, *, status="exit status: 0"):
        deadline = time.monotonic() + 15
        seq = 0
        last = ""
        with closing(Connection(str(self.socket))) as client:
            while time.monotonic() < deadline:
                frame = client.call("poll", id=sid, after=seq, wait=200)
                if "lines" not in frame:
                    continue
                seq = frame["seq"]
                last = visible(frame)
                if frame["exit"] is not None or (status is None and expected in last):
                    self.assertEqual(frame["exit"], status, last)
                    self.assertIn(expected, last)
                    return last
        self.fail(f"Expected {expected!r}, saw {last!r}")

    def test_service_startup_gets_the_actual_desktop_shell(self):
        self.serve(SHELL="/bin/bash")
        # macOS opens login shells.
        shell = 'argv[1]' if LINUX else 'argv[1], argv[2]'
        self.script.write_text(f'argv = {{"/bin/echo", "Shell", {shell}, #argv}}')
        sid = self.open(ROOT / "target/release/gladterm", "--internal-shell")
        self.screen(sid, "Shell /bin/bash 1" if LINUX else "Shell /bin/bash -l 2")

    def test_new_shell_inherits_startup_directory_environment_and_argv_once(self):
        self.serve()
        self.script.write_text("""
assert(_VERSION == "Lua 5.4")
cwd = os.getenv("HOME")
env.PROFILE = "蓝色"
table.insert(argv, "two words $HOME")
local parent = assert(io.popen("echo $PPID"))
local out = assert(io.open(cwd .. "/runs", "a"))
out:write(parent:read("*n"), "\\n")
out:close()
parent:close()
print("Welcome")
""")
        sid = self.open(
            "/bin/sh",
            "-c",
            'printf "%s %s %s %s\\n" "$$" "$PROFILE" "$1" "$PWD"; read x; echo "got $x"',
            "sh",
        )
        with closing(Connection(str(self.socket))) as client:
            pid = client.call("list")["sessions"][0]["pid"]
        expected = f"{pid} 蓝色 two words $HOME {self.home}"
        self.assertIn("Welcome", self.screen(sid, expected, status=None))
        self.script.write_text('argv = {"/bin/echo", "new profile"}\n')
        with closing(Connection(str(self.socket))) as client:
            client.call("claim", id=sid)
            client.call("input", id=sid, data=list(b"again\r"))
        self.screen(sid, "got again")
        self.assertEqual((self.home / "runs").read_text(), f"{pid}\n")
        self.screen(self.open("/usr/bin/false"), "new profile")
        self.script.unlink()
        self.screen(self.open("/bin/echo", "plain"), "plain")

    def test_only_absolute_server_config_is_loaded(self):
        config = self.home / "config with spaces"
        (config / "gladterm").mkdir(parents=True)
        (config / "gladterm/startup.lua").write_text('print("chosen profile")')
        self.script.write_text('error("wrong profile")')
        self.serve(XDG_CONFIG_HOME=config)
        self.screen(self.open("/usr/bin/true"), "chosen profile")

    def test_relative_config_cannot_activate_a_project_script(self):
        (self.project / "gladterm").mkdir()
        (self.project / "gladterm/startup.lua").write_text('error("project")')
        self.serve(XDG_CONFIG_HOME=".")
        self.screen(self.open("/bin/echo", "plain"), "plain")

    def test_failure_shows_recovery_and_never_starts_the_command(self):
        self.serve()
        marker = self.home / "ran"
        for bad in [
            'error("broken profile")',
            "argv = {}",
            "argv[2] = nil; argv[3] = 4",
            "cwd = 'no/such/path'",
            "env['bad=key'] = 'bad'",
        ]:
            self.script.write_text(bad)
            sid = self.open("touch", marker)
            screen = self.screen(sid, "GLADTERM_NO_STARTUP=1", status="exit status: 1")
            self.assertIn("startup.lua", screen)
            self.assertFalse(marker.exists())

    def test_recovery_switch_skips_a_broken_script(self):
        self.script.write_text('error("broken profile")')
        self.serve(GLADTERM_NO_STARTUP="1")
        self.screen(self.open("/bin/echo", "recovered"), "recovered")

    @unittest.skipUnless(RUST_LAUNCHER.exists(), "build --release --example startup")
    def test_rust_launcher_sets_bash_prompt_and_preserves_pid_and_arguments(self):
        self.script.write_text('error("two launchers ran")')
        self.serve(GLADTERM_STARTUP_EXEC=RUST_LAUNCHER)
        sid = self.open("/bin/bash", "--noprofile", "--norc", "-i", "-s", "中文 $HOME")
        self.screen(sid, "ready>", status=None)
        with closing(Connection(str(self.socket))) as client:
            pid = client.call("list")["sessions"][0]["pid"]
            client.call("input", id=sid, data=list(b'echo "$$ $1"; exit\r'))
        self.screen(sid, f"{pid} 中文 $HOME")

    def test_invalid_launcher_does_not_run_a_project_program(self):
        self.serve(GLADTERM_STARTUP_EXEC="project-launcher")
        with closing(Connection(str(self.socket))) as client:
            with self.assertRaisesRegex(ValueError, "absolute path"):
                client.call("spawn", argv=["/usr/bin/true"], cols=100, rows=40)
            self.assertEqual(client.call("list")["sessions"], [])

    def test_recovery_also_disables_the_native_launcher(self):
        self.serve(GLADTERM_STARTUP_EXEC="/usr/bin/false", GLADTERM_NO_STARTUP="1")
        self.screen(self.open("/bin/echo", "recovered"), "recovered")

    def test_empty_command_uses_the_servers_shell_before_startup(self):
        shell = self.home / "chosen-shell"
        shell.write_text('#!/bin/sh\necho "server shell $PROFILE"\n')
        shell.chmod(0o700)
        self.serve(SHELL=shell)
        self.script.write_text(
            'assert(argv[1] == os.getenv("SHELL")); env.PROFILE = "ready"'
        )
        self.screen(self.open(), "server shell ready")

    def test_waiting_startup_does_not_block_another_session(self):
        self.serve()
        self.script.write_text('print("Waiting for input"); env.PICK = io.read()')
        sid = self.open("/bin/sh", "-c", 'echo "Selected $PICK"')
        self.screen(sid, "Waiting for input", status=None)
        self.script.unlink()
        self.screen(self.open("/bin/echo", "independent"), "independent")
        with closing(Connection(str(self.socket))) as client:
            client.call("input", id=sid, data=list(b"green\r"))
        self.screen(sid, "Selected green")

    def test_lua_child_restores_sigpipe_for_the_program(self):
        self.serve()
        self.script.write_text('env.PROFILE = "blue"')
        sid = self.open("/bin/bash", "-c", 'yes | head -n1; echo "ended ${PIPESTATUS[0]}"')
        self.screen(sid, f"ended {128 + signal.SIGPIPE}")
