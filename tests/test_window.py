"""Integration with a real PTY, GTK, unmodified programs and a private control socket."""

import os
import shutil
import signal
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

from gi.repository import GLib

from ui.app import Gdk, Gtk, Window
from ui.wire import Connection

ROOT = Path(__file__).resolve().parents[1]


def pump(seconds):
    deadline = time.monotonic() + seconds
    context = GLib.MainContext.default()
    while time.monotonic() < deadline:
        if not context.iteration(False):
            time.sleep(0.002)


@unittest.skipUnless(
    os.getenv("GRID_X11_TEST"), "run tests/run.sh in an isolated display"
)
class WindowTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        css = Gtk.CssProvider()
        css.load_from_path(str(ROOT / "ui/style.css"))
        Gtk.StyleContext.add_provider_for_screen(
            Gdk.Screen.get_default(), css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
        )

    def start(self, *argv):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        home = Path(work.name)
        shutil.copy(ROOT / "tests/guide.txt", home / "guide")
        path = str(home / "socket")
        daemon = subprocess.Popen(
            [
                ROOT / "target/release/gladtermd",
                "--engine",
                os.getenv("GLADTERM_ENGINE", "alacritty"),
                path,
            ],
            cwd=home,
            env={
                "HOME": str(home),
                "PATH": "/usr/bin:/bin",
                "PS1": "$ ",
                "LANG": "C.UTF-8",
                "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1",
            },
        )
        self.daemon = daemon
        self.addCleanup(daemon.wait, timeout=4)
        self.addCleanup(daemon.terminate)
        self.until(lambda: Path(path).exists())
        self.conn = Connection(path)
        self.addCleanup(self.conn.close)
        self.sid = self.conn.call(
            "spawn",
            argv=argv or ["/bin/bash", "--noprofile", "--norc", "-i"],
            cols=100,
            rows=40,
        )["id"]
        self.w = Window(path, self.sid)
        self.addCleanup(self.w.destroy)
        self.w.get_display().sync()
        self.xid = str(self.w.get_window().get_xid())
        self.x("windowfocus", self.xid)
        self.until(lambda: self.w.frame and self.w.grid.has_focus())

    def until(self, condition):
        limit = time.monotonic() + 6
        while not condition():
            if time.monotonic() > limit:
                self.fail(
                    self.w.notice.get_text()
                    if hasattr(self, "w")
                    else "startup timeout"
                )
            pump(0.01)

    def x(self, *args):
        subprocess.run(["xdotool", *args], check=True, timeout=5)
        pump(0.09)

    def raw(self):
        return "\n".join("".join(run[1] for run in row) for row in self.w.frame["lines"])


    def test_return_cannot_overtake_a_pending_paste(self):
        self.start()
        self.until(lambda: "bracketed" in self.w.frame["modes"])
        Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).set_text("echo $((20+22))", -1)
        self.daemon.send_signal(signal.SIGSTOP)
        try:
            self.x("key","ctrl+shift+v")
            self.until(lambda:self.w.sending)
            self.x("key","Return")
        finally:
            self.daemon.send_signal(signal.SIGCONT)
        self.until(lambda:"$ echo $((20+22))" in self.raw() and self.w.grid.has_focus())
        pump(0.2)
        self.assertNotIn("\n42\n",self.raw())
        self.x("key","Return")
        self.until(lambda:"\n42\n" in self.raw())
