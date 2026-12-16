"""Drive actual X11 actions through ./gladterm and compare with a second PTY observer."""

import os
import shutil
import signal
import subprocess as sp
import unittest
from contextlib import contextmanager
from pathlib import Path
from time import monotonic, sleep

from PIL import ImageGrab

from ui.wire import Connection

ROOT = Path.cwd()
SOCKET = str(Path.home() / "control")
PLUGIN = Path.home() / "local.py"
CLI = [ROOT / "gladterm", "--socket", SOCKET]
TERMINAL_X = 763
READER_X = 795


def x(*args):
    return sp.check_output(["xdotool", *map(str, args)], timeout=15, text=True).strip()


def click(xpos, ypos):
    x("mousemove", xpos, ypos, "click", "1", "mousemove", 1200, 980)


def wait(what, test, *, timeout=12):
    deadline = monotonic() + timeout
    while not (value := test()):
        if monotonic() >= deadline:
            raise TimeoutError(what)
        sleep(0.06)
    return value


def screen():
    return ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=(0, 0, 940, 866))


def count(color, bounds):
    return sum(n for n, rgb in screen().crop(bounds).getcolors(100000) if rgb == color)


def _mode_active(button, other, left, top):
    image = ImageGrab.grab(
        xdisplay=os.environ["DISPLAY"],
        bbox=(left + TERMINAL_X - 16, top + 10, left + READER_X + 16, top + 42),
    )

    def selected(center):
        x0 = center - TERMINAL_X
        tile = image.crop((x0, 0, x0 + 32, 32))
        return sum(n for n, rgb in tile.getcolors(1024) if rgb == (56, 189, 248)) > 500

    # Paste once covers both segments during review.
    return selected(button) and not selected(other)


def terminal_active(left=0, top=0):
    return _mode_active(TERMINAL_X, READER_X, left, top)


def reader(left=0, top=0):
    return _mode_active(READER_X, TERMINAL_X, left, top)


def take_control():
    click(675, 25)


def editable():
    return count((56, 189, 248), (780, 683, 925, 738)) > 600


def review():
    image = screen()
    return all(image.getpixel((x, 24)) == (56, 189, 248) for x in (710, 805))


def confirm_paste():
    click(760, 26)


def capture(name):
    if os.getenv("GLADTERM_CAPTURE"):
        sleep(0.2)
        screen().save(ROOT / "docs/images" / f"native-{name}.png")


def discard_draft():
    def discard_button():
        img = screen()
        return next(
            (
                (x, y)
                for y in range(390, 600, 4)
                for x in range(560, 740, 4)
                if img.getpixel((x, y)) == (67, 39, 51)
            ),
            None,
        )

    x0, y0 = wait("explicit discard action", discard_button)
    click(x0 + 10, y0 + 10)


class Desktop(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if os.getenv("GLADTERM_NATIVE_TEST") != "1":
            raise RuntimeError("Run via native-ui/tests/run.sh in an isolated desktop")
        home = Path.home()
        shutil.copy(ROOT / "tests/guide.txt", home / "guide")
        cls.daemon = sp.Popen(
            [*CLI, "serve", "--engine", os.environ["GLADTERM_ENGINE"]],
            cwd=home,
            env={
                "HOME": str(home),
                "PATH": "/usr/bin:/bin",
                "LANG": "C.UTF-8",
                "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1",
                "PS1": "$ ",
            },
        )
        cls.addClassCleanup(cls.daemon.wait, timeout=5)
        cls.addClassCleanup(cls.daemon.terminate)
        wait("daemon", Path(SOCKET).is_socket)
        cls.api = Connection(SOCKET)
        cls.addClassCleanup(cls.api.close)

    def start(self, *argv):
        shutil.copy(ROOT / "plugins/lens.py", PLUGIN)
        self.sid = int(
            sp.check_output([*CLI, "open", "--detach", "--", *argv], timeout=10)
        )
        self.addCleanup(self.api.call, "close", id=self.sid)

    def frame(self):
        return self.api.call("poll", id=self.sid, after=0, wait=0)

    def raw(self):
        return "\n".join("".join(r[1] for r in row) for row in self.frame()["lines"])

    @contextmanager
    def window(self, *args, plugin=None):
        options = ["--plugin", plugin] if plugin else []
        app = sp.Popen([*CLI, "attach", "--ui", "gpui", *options, *args, str(self.sid)])
        try:
            win = x("search", "--sync", "--onlyvisible", "--pid", app.pid).splitlines()[
                0
            ]
            x("windowmove", win, 0, 0, "windowfocus", win, "mousemove", 1200, 980)
            wait("Terminal toolbar", terminal_active)
            yield app
        except Exception:
            screen().save(ROOT / "native-ui/target/failed-flow.png")
            raise
        finally:
            app.terminate()
            app.wait(timeout=5)

    def shell(self):
        self.start("sh", "-c", "cat guide; exec bash --noprofile --norc -i")
        wait("Bash with bracketed paste", lambda: "bracketed" in self.frame()["modes"])

    def output_trigger(self):
        # A PTY job can update the screen without a second input controller.
        path = Path.home() / "trigger"
        os.mkfifo(path)
        self.addCleanup(path.unlink)
        fd = os.open(path, os.O_RDWR | os.O_NONBLOCK)
        self.addCleanup(os.close, fd)
        return fd


class Flow(Desktop):
    def test_inline_copy_transform_and_paste_into_same_shell(self):
        self.copy_transform_and_paste(None)

    def test_lua_reader_and_local_draft(self):
        self.copy_transform_and_paste(ROOT / "plugins/lens.lua")

    @unittest.skipUnless(
        (ROOT / "native-ui/target/release/examples/rust_lens").exists(),
        "build --example rust_lens",
    )
    def test_rust_process_reader_and_local_draft(self):
        self.copy_transform_and_paste(
            ROOT / "native-ui/target/release/examples/rust_lens"
        )

    def copy_transform_and_paste(self, plugin):
        self.shell()
        with self.window(plugin=plugin):
            before = self.frame()
            x("key", "F6")
            wait("Reader editor", editable)
            # Scan the document for the first inline Copy. Card summaries
            # take up space above the link and have their own Copy controls.
            shot = screen()
            pos = next(
                (x, y)
                for y in range(52, 645)
                for x in range(100, 900)
                if shot.getpixel((x, y)) == (33, 55, 83)
            )
            click(pos[0] + 16, pos[1] + 10)
            copied = sp.check_output(
                ["xclip", "-selection", "clipboard", "-o"], timeout=4
            )
            self.assertEqual(
                copied, b"https://invisible-island.net/xterm/ctlseqs/ctlseqs.html"
            )
            click(180, 775)
            x("type", "--delay", 20, "/upper echo preview")
            click(733, 711)

            def copied_preview():
                x("key", "ctrl+a", "ctrl+c")
                return (
                    sp.check_output(
                        ["xclip", "-selection", "clipboard", "-o"], timeout=4
                    )
                    == b"ECHO PREVIEW"
                )

            wait("copy transformed draft", copied_preview)
            x("key", "Right")
            capture("reader")
            click(853, 711)
            wait("Review paste", review)
            self.assertEqual(before["lines"], self.frame()["lines"])
            capture("review")
            confirm_paste()
            wait("pasted draft", lambda: "$ ECHO PREVIEW" in self.raw())
            self.assertEqual(self.frame()["cursor"][0], 14)
            # Bash can echo the text before the GUI leaves the sending state.
            wait("terminal accepts keys after paste", terminal_active)
            x("key", "ctrl+c")
            wait("empty prompt after cancel", lambda: self.raw().rstrip().endswith("$"))
            x("type", "echo $((6*7))")
            x("key", "Return")
            wait("shell still interactive", lambda: "\n42\n" in self.raw())
        with self.window(plugin=plugin):
            x("type", "echo $((7*7))")
            x("key", "Return")
            wait("reattach", lambda: "\n49\n" in self.raw())

    @unittest.skipUnless(Path("/usr/bin/vim.tiny").exists(), "install vim-tiny")
    def test_observer_locks_both_shell_and_alternate_screen(self):
        self.shell()
        with self.window("--observe"):
            x("key", "F6")
            wait(
                "read-only projection",
                lambda: count((21, 54, 48), (10, 100, 930, 650)) > 1500,
            )
            self.assertFalse(editable())
            x("type", "ignored")
            x("key", "F6")
            wait("shell", lambda: not reader())
            self.assertNotIn("ignored", self.raw())
            x("type", "vim.tiny -Nu NONE -i NONE -n guide")
            x("key", "Return")
            wait("Vim", lambda: "alt" in self.frame()["modes"])
            x("key", "F6")
            wait(
                "projected guide",
                lambda: reader() and count((21, 54, 48), (10, 100, 930, 650)) > 1500,
            )
            self.assertFalse(editable())
            x("type", "iignored")
            x("key", "F6")
            wait("Vim grid", lambda: not reader())
            self.assertNotIn("ignored", self.raw())
            x("type", ":q")
            x("key", "Return")
            wait("quit unchanged buffer", lambda: "alt" not in self.frame()["modes"])

    def test_combine_and_reload_reader_rules_without_editing_bash(self):
        self.shell()
        extra = Path.home() / "extra.json"
        extra.write_text(
            '[{"find":"XTerm","style":"removed"},{"find":"中文","readonly":true}]'
        )
        with self.window("--rules", ROOT / "plugins/guide.json", "--rules", extra):
            before = self.frame()
            x("key", "F6")

            def decorated():
                return count((17, 53, 81), (10, 100, 930, 650)) > 1500

            wait("first file wins the style", decorated)
            self.assertFalse(editable())
            # Look up the last Copy by its painted location on the Greek text row.
            shot = screen()
            pos = next(
                (x, y)
                for y in range(600, 180, -1)
                for x in range(900, 40, -1)
                if shot.getpixel((x, y)) == (33, 55, 83)
            )
            capture("rules")
            click(pos[0] - 12, pos[1] - 10)
            self.assertEqual(
                sp.check_output(
                    ["xclip", "-selection", "clipboard", "-o"], timeout=4
                ).decode(),
                "Ελληνικά",
            )
            extra.write_text("[]")
            x("key", "F5")
            wait("lock removed", editable)
            self.assertTrue(decorated())
            extra.write_text('[{"find":"","copy":true}]')
            x("key", "F5")
            wait("invalid rule has paused input", lambda: not reader())
            x("type", "ignored")
            sleep(0.2)
            self.assertEqual(self.frame()["lines"], before["lines"])
            extra.write_text("[]")
            x("key", "F6")
            wait("fixed Reader", editable)
            x("key", "F6")
            wait("original shell", lambda: not reader())
            x("type", "echo $((9*9))")
            x("key", "Return")
            wait("same shell still responds", lambda: "\n81\n" in self.raw())

    def test_recover_local_draft_after_exit_and_plugin_failure(self):
        self.shell()
        with self.window(plugin=PLUGIN):
            x("key", "F6")
            wait("editor", editable)
            x("type", "recover my draft")
            x("key", "F6")
            wait("back to Bash", lambda: not reader())
            x("key", "ctrl+d")
            wait("Bash exit", lambda: self.frame()["exit"])
            x("key", "F6")
            wait(
                "final document",
                lambda: reader() and count((21, 54, 48), (10, 100, 930, 650)) > 1500,
            )
            self.assertFalse(editable())

            def recover():
                sp.run(
                    ["xclip", "-selection", "clipboard", "-i"],
                    input=b"empty",
                    check=True,
                )
                click(680, 25)  # Copy draft
                self.assertEqual(
                    sp.check_output(
                        ["xclip", "-selection", "clipboard", "-o"], timeout=4
                    ),
                    b"recover my draft",
                )
                self.assertNotIn("recover my draft", self.raw())

            recover()
            PLUGIN.write_text("raise RuntimeError('broken')")
            x("key", "F5")
            wait("paused grid", lambda: not reader())
            recover()

    def test_reloading_a_broken_plugin_suspends_input(self):
        self.shell()
        with self.window(plugin=PLUGIN):
            for source in [
                "raise RuntimeError('broken')",
                "import os; os._exit(5)",
                "import time; time.sleep(20)",
            ]:
                shutil.copy(ROOT / "plugins/lens.py", PLUGIN)
                x("key", "F6")
                wait("reloadable Reader", editable)
                PLUGIN.write_text(source)
                x("key", "F5")
                wait("back to Terminal", lambda: not reader())
                x("type", "lost")
                sleep(0.2)
                self.assertNotIn("lost", self.raw())
                click(TERMINAL_X, 25)
                x("type", "echo $((9+7))")
                x("key", "Return")
                wait("raw input resumes", lambda: "\n16\n" in self.raw())
                x("key", "ctrl+l")
                wait("screen cleared", lambda: "\n16\n" not in self.raw())

    def test_lua_loop_releases_the_reader_and_never_takes_over_input(self):
        self.shell()
        script = Path.home() / "projection.lua"
        shutil.copy(ROOT / "plugins/lens.lua", script)
        with self.window(plugin=script):
            x("key", "F6")
            wait("editable Lua projection", editable)
            x("type", "keep this")
            script.write_text("function handle(event) while true do end end")
            x("key", "F5")
            wait("suspended after Lua loop", lambda: not reader())
            x("type", "ignored")
            sleep(0.2)
            self.assertNotIn("ignored", self.raw())
            shutil.copy(ROOT / "plugins/lens.lua", script)
            x("key", "F6")
            wait("corrected plugin", editable)
            x("key", "ctrl+a", "ctrl+c")
            self.assertEqual(
                sp.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=4),
                b"keep this",
            )
            x("key", "F6")
            x("type", "echo $((7*9))")
            x("key", "Return")
            wait("working original shell", lambda: "\n63\n" in self.raw())

    def test_changed_prompt_never_receives_the_following_enter(self):
        trigger = self.output_trigger()
        self.start(
            "sh",
            "-ec",
            r"(read go < trigger; printf '\nbackground update\n') & "
            "exec bash --noprofile --norc -i",
        )
        wait("Bash with bracketed paste", lambda: "bracketed" in self.frame()["modes"])
        with self.window() as app:
            x("type", "echo $((8+9))")
            wait("pending command", lambda: "$ echo $((8+9))" in self.raw())
            x("key", "F6")
            wait("editor", editable)
            x("type", "echo rejected")
            click(853, 711)
            wait("review", review)
            app.send_signal(signal.SIGSTOP)
            try:
                os.write(trigger, b"go\n")
                wait("output during review", lambda: "background update" in self.raw())
                confirm_paste()
                x("key", "Return")
            finally:
                app.send_signal(signal.SIGCONT)
            wait("cancelled review", lambda: not review())
            sleep(0.4)
            self.assertNotIn("rejected", self.raw())
            self.assertNotIn("\n17\n", self.raw())
            click(TERMINAL_X, 25)
            x("key", "Return")
            wait("explicit Return", lambda: "\n17\n" in self.raw())

    @unittest.skipUnless(Path("/usr/bin/vim.tiny").exists(), "install vim-tiny")
    def test_vim_alternate_screen_revokes_editor_and_saves_real_file(self):
        trigger = self.output_trigger()
        self.start(
            "sh",
            "-ec",
            r"printf '\033[?2004hReady\n'; read go < trigger; "
            "vim.tiny -Nu NONE -i NONE -n notes.txt; exec bash --noprofile --norc -i",
        )
        wait("ready to edit", lambda: "Ready" in self.raw())
        path = Path.home() / "notes.txt"
        with self.window():
            x("key", "F6")
            wait("editor", editable)
            x("type", "private draft")
            os.write(trigger, b"go\n")
            wait("Vim in alternate screen", lambda: "alt" in self.frame()["modes"])
            wait("revoked Reader", lambda: not reader())
            x("type", "iwrong")
            sleep(0.2)
            self.assertNotIn("wrong", self.raw())
            click(TERMINAL_X, 25)
            x("key", "i")
            phrase = "中文 é"
            sp.run(
                ["xclip", "-selection", "clipboard", "-i"],
                input=phrase.encode(),
                check=True,
            )
            x("key", "ctrl+shift+v")
            wait("Vim text", lambda: phrase in self.raw())
            x("key", "Escape")
            x("type", ":wq")
            x("key", "Return")
            wait("back to Bash", lambda: "alt" not in self.frame()["modes"])
            self.assertEqual(path.read_bytes(), (phrase + "\n").encode())
            x("key", "F6")
            wait("editor restored", editable)
            click(180, 775)
            x("key", "ctrl+a", "ctrl+c")
            self.assertEqual(
                sp.check_output(["xclip", "-selection", "clipboard", "-o"], timeout=4),
                b"private draft",
            )

    @unittest.skipUnless(os.getenv("GLADTERM_CLAUDE"), "pass the installed executable")
    def test_claude_read_only_preview_preserves_theme_focus(self):
        self.start(os.environ["GLADTERM_CLAUDE"])
        wait(
            "theme picker",
            lambda: "Hello, Claude!" in self.raw() and "Auto" in self.raw(),
        )
        with self.window():

            def focused(name):
                return any(
                    "❯" in line and name in line for line in self.raw().splitlines()
                )

            x("key", "Down")
            wait("Dark mode", lambda: focused("Dark mode"))
            capture("claude-grid")
            x("key", "F6")
            wait(
                "theme diff in Reader",
                lambda: reader() and count((21, 54, 48), (10, 100, 930, 820)) > 1500,
            )
            self.assertFalse(editable())
            self.assertTrue(focused("Dark mode"))
            capture("claude-reader")
            x("key", "F6")
            wait("original theme picker", lambda: not reader())
            x("key", "Up")
            wait("back on Auto", lambda: focused("Auto"))


if __name__ == "__main__":
    unittest.main(verbosity=2)
