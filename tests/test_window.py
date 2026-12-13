"""Integration with a real PTY, GTK, unmodified programs and a local extension file."""

import os
import shutil
import signal
import subprocess
import tempfile
import time
import unittest
from pathlib import Path

from gi.repository import GLib

from ui.app import Gdk, Gtk, Window, text_of
from ui.document import logical_lines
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
        self.plugin = home / "lens.py"
        shutil.copy(ROOT / "plugins/lens.py", self.plugin)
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
        self.w = Window(path, self.sid, str(self.plugin), False)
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

    def click(self, widget):
        self.until(lambda: widget.get_mapped() and widget.get_allocated_width() > 1)
        x, y = widget.translate_coordinates(self.w, 0, 0)
        self.x(
            "mousemove",
            "--window",
            self.xid,
            str(x + widget.get_allocated_width() // 2),
            str(y + widget.get_allocated_height() // 2),
            "click",
            "1",
        )

    def snapshot(self, name):
        if os.getenv("GLADTERM_CAPTURE"):
            self.x("mousemove", "1200", "920")
            clock = self.w.get_frame_clock()
            frame = clock.get_frame_counter()
            self.w.queue_draw()
            self.until(lambda: clock.get_frame_counter() > frame)
            self.w.get_display().sync()
            window = self.w.get_window()
            image = Gdk.pixbuf_get_from_window(
                window, 0, 0, window.get_width(), window.get_height()
            )
            image.savev(str(ROOT / "docs/images" / (name + ".png")), "png", [], [])

    def raw(self):
        return "\n".join(logical_lines(self.w.frame))

    def test_shell_inline_copy_quote_transform_review_and_resume(self):
        self.start()
        self.until(lambda: "bracketed" in self.w.frame["modes"])
        self.x("type", "cat guide")
        self.x("key", "Return")
        self.until(
            lambda: "Ελληνικά" in self.raw() and "bracketed" in self.w.frame["modes"]
        )
        self.x("key", "F6")
        doc = self.w.document
        self.until(lambda: self.w.editor.get_mapped() and len(doc.get_children()) == 2)
        link = "https://docs.gtk.org/gtk3/class.TextView.html"
        control = next(b for b in doc.get_children() if b.get_tooltip_text() == link)
        self.click(control)
        self.assertEqual(
            Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_text(), link
        )
        buf = doc.get_buffer()
        start, end = buf.get_start_iter().forward_search(
            "+ Parse the grid first, then project its visible text", 0, None
        )
        buf.select_range(start, end)
        self.click(
            next(
                b
                for b in self.w.apply.get_parent().get_children()
                if isinstance(b, Gtk.Button) and b.get_label() == "Quote selection"
            )
        )
        self.x("type", "How does the reader handle a soft wrap?")
        self.assertTrue(text_of(self.w.editor).startswith("> + Parse the grid"))
        self.snapshot("reader")
        self.click(self.w.paste)
        self.assertIn("one printable line", self.w.notice.get_text())
        self.x("key", "ctrl+a")
        self.x("type", "/upper echo test")
        self.click(self.w.apply)
        self.until(lambda: text_of(self.w.editor) == "ECHO TEST")
        self.click(self.w.paste)
        self.assertNotIn("ECHO TEST", self.raw())
        self.assertIn("ECHO TEST", self.w.preview.get_text())
        self.snapshot("review")
        self.click(self.w.confirm)
        self.until(lambda: "$ ECHO TEST" in self.raw())
        self.assertEqual(self.w.frame["cursor"][0], 11)
        self.assertIsNone(self.w.worker)
        self.x("key", "ctrl+c")
        self.x("type", "echo $((6*7))")
        self.x("key", "Return")
        self.until(lambda: "\n42\n" in self.raw())

    def test_recover_local_draft_after_exit(self):
        self.start()
        self.until(lambda: "bracketed" in self.w.frame["modes"])
        self.x("key", "F6")
        self.until(lambda: self.w.editor.get_mapped())
        self.click(self.w.editor)
        self.x("type", "recover my draft")
        self.x("key", "F6")
        self.until(lambda: self.w.grid.has_focus())
        self.x("key", "ctrl+d")
        self.until(lambda: self.w.frame["exit"])
        self.x("key", "F6")
        self.until(lambda: self.w.worker and self.w.rendered == self.w.frame["seq"])
        self.assertFalse(self.w.composer.get_visible())
        self.click(self.w.recover)
        self.assertEqual(
            Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).wait_for_text(),
            "recover my draft",
        )
        self.assertNotIn("recover my draft", self.raw())

    def test_reload_and_plugin_failures_preserve_the_same_shell(self):
        self.start()
        self.until(lambda: "bracketed" in self.w.frame["modes"])
        self.x("type", "name=survived")
        self.x("key", "Return", "F6")
        self.until(lambda: self.w.editor.get_mapped())
        self.plugin.write_text(
            'def handle(x): return {"readonly":True,"blocks":[{"text":"new view","style":"title"}]}'
        )
        self.x("key", "F5")
        self.until(lambda: text_of(self.w.document) == "new view")
        for code, message in [
            ("import os; os._exit(5)", "exited"),
            ("import time; time.sleep(20)", "timed out"),
            ("return {'blocks': []}", "Invalid extension"),
        ]:
            self.plugin.write_text("def handle(x): " + code)
            self.click(self.w.reload if self.w.worker else self.w.rich)
            self.until(lambda message=message: message in self.w.notice.get_text())
            self.assertTrue(self.w.grid.get_mapped())
            self.assertIsNone(self.w.worker)
        self.click(self.w.grid)
        self.x("type", "echo $name")
        self.x("key", "Return")
        self.until(lambda: "\nsurvived\n" in self.raw())

    def test_alternate_screen_rejects_reader_and_keeps_raw_input(self):
        self.start(
            "/usr/bin/python3",
            "-c",
            r"""
import os,tty
tty.setraw(0)
os.write(1,b'main\x1b[?1049h\x1b[Hwaiting')
data=os.read(0,1)
os.write(1,b'\x1b[?1049lreceived '+data)
""",
        )
        self.until(lambda: "waiting" in self.raw())
        self.click(self.w.rich)
        self.assertIn("Interactive screen", self.w.notice.get_text())
        self.click(self.w.grid)
        self.x("key", "a")
        self.until(lambda: "mainreceived a" in self.raw())

    @unittest.skipUnless(
        os.environ.get("GLADTERM_CLAUDE"), "pass the installed Claude executable"
    )
    def test_claude_theme_diff_tracks_pointer_without_confirming(self):
        self.start(os.environ["GLADTERM_CLAUDE"])
        self.until(lambda: "Hello, Claude!" in self.raw() and "Auto" in self.raw())
        self.x("key", "Down")
        self.until(
            lambda: any(
                "❯" in line and "Dark mode" in line
                for line in logical_lines(self.w.frame)
            )
        )
        self.snapshot("claude-grid")
        self.x("key", "F6")
        self.until(lambda: "CODE PREVIEW" in text_of(self.w.document))
        self.assertFalse(self.w.composer.get_visible())
        self.assertIn("✔ Auto", text_of(self.w.document))
        self.assertTrue(
            any(
                "Dark mode" in b["text"] and b["style"] == "accent"
                for b in self.w.document.last
            )
        )
        self.snapshot("claude-reader")
        self.x("key", "F6", "Up")
        self.until(
            lambda: any(
                "❯" in line and "Auto" in line for line in logical_lines(self.w.frame)
            )
        )

    def test_return_cannot_overtake_a_pending_paste(self):
        self.start()
        self.until(lambda: "bracketed" in self.w.frame["modes"])
        self.x("key", "F6")
        self.until(lambda: self.w.editor.get_mapped())
        self.click(self.w.editor)
        self.x("type", "echo $((20+22))")
        self.assertEqual(text_of(self.w.editor), "echo $((20+22))")
        self.click(self.w.paste)
        self.until(self.w.confirm.get_mapped)
        self.daemon.send_signal(signal.SIGSTOP)
        try:
            self.click(self.w.confirm)
            self.x("key", "Return")
        finally:
            self.daemon.send_signal(signal.SIGCONT)
        self.until(
            lambda: "$ echo $((20+22))" in self.raw() and self.w.grid.has_focus()
        )
        pump(0.2)
        self.assertNotIn("\n42\n", self.raw())
        self.x("key", "Return")
        self.until(lambda: "\n42\n" in self.raw())
