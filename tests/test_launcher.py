"""Run ./gladterm from an unrelated directory with a private runtime directory."""

import os
import subprocess as sp
import tempfile
import time
import unittest
from contextlib import closing
from pathlib import Path

from tests.test_daemon import visible
from ui.wire import Connection

ROOT = Path(__file__).resolve().parents[1]


class LauncherTests(unittest.TestCase):
    def setUp(self):
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.env = {
            "HOME": str(self.home),
            "LANG": "C.UTF-8",
            "XDG_RUNTIME_DIR": str(self.home),
            "PATH": "/usr/bin:/bin",
        }
        self.socket = self.home / f"gladterm-{os.getuid()}/control"
        daemon = sp.Popen(
            [ROOT / "gladterm", "serve", "--engine", os.getenv("GLADTERM_ENGINE", "alacritty")],
            cwd=self.home,
            env=self.env,
        )
        self.addCleanup(daemon.wait, timeout=5)
        self.addCleanup(daemon.terminate)
        deadline = time.monotonic() + 4
        while not self.socket.is_socket():
            self.assertIsNone(daemon.poll())
            self.assertLess(time.monotonic(), deadline, "gladtermd startup")
            time.sleep(0.01)

    def cli(self, *args, check=True, cwd=None):
        return sp.run(
            [ROOT / "gladterm", *args],
            env=self.env,
            cwd=cwd or self.home,
            timeout=5,
            capture_output=True,
            text=True,
            check=check,
        )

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
        missing = self.cli("open", "--cd", "missing", "--detach", check=False)
        self.assertIn("working directory", missing.stderr)
        self.assertEqual(self.cli("list").stdout, "")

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
        deadline = time.monotonic() + 6
        while time.monotonic() < deadline:
            frame = control.call("poll", id=int(sid), after=seq, wait=100)
            seq = frame["seq"]
            if "lines" in frame:
                last = visible(frame)
                if text in last:
                    return
        self.fail(f"Missing terminal output {text!r} in {last!r}")

    def test_private_log_cleanup_and_project_error(self):
        private = self.socket.parent
        for app, flag in [("codex", "--remote"), ("claude", "--settings")]:
            with self.subTest(app=app):
                bad = self.cli(app, flag, "unused", check=False)
                self.assertIn(f"Use gladterm {app}", bad.stderr)
                self.assertNotEqual(bad.returncode, 0)
                self.assertEqual(self.cli("list").stdout, "")
                sid = self.cli(app, "--cd", "missing project", "--detach").stdout.strip()
                with closing(Connection(str(self.socket))) as control:
                    self.wait_for_screen(control, sid, "Check the project passed to --cd")
                    directory = private / control.call("claim", id=int(sid))["events"]
                    self.assertTrue((directory / "events.jsonl").is_file())
                self.cli("close", sid)
                deadline = time.monotonic() + 3
                while directory.exists() and time.monotonic() < deadline:
                    time.sleep(0.01)
                self.assertFalse(directory.exists())
        shell = self.cli("open", "--detach", "/bin/sh").stdout.strip()
        with closing(Connection(str(self.socket))) as control:
            self.assertNotIn("events", control.call("claim", id=int(shell)))
        self.assertEqual(list(private.glob("events-*")), [])
        self.cli("close", shell)

    def test_adapter_receives_literal_args_project_and_private_log(self):
        project = self.home / "sample 项目"
        project.mkdir()
        source = self.home / "probe.adapter.lua"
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

    def test_launch_requires_an_installed_regular_file_and_stops_a_busy_script(self):
        source = self.home / "busy.adapter.lua"
        source.write_text("function launch(ctx) while true do end end")
        for name in ("busy", "./busy", "../busy", str(source)):
            self.assertNotEqual(self.cli("run", name, "--detach", check=False).returncode, 0)
        self.cli("plugin", "install", source)
        installed = self.home / ".config/gladterm/plugins" / source.name
        installed.with_name("link.adapter.lua").symlink_to(installed)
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
        self.assertIn("require GPUI", result.stderr)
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
        env["VK_DRIVER_FILES"] = "/usr/share/vulkan/icd.d/lvp_icd.json"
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
                        deadline = time.monotonic() + 8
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
