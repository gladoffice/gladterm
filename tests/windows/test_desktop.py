"""The desktop on Windows with real windows, keys and shells.

Build both release programs first. Everything runs from a copy with folders of
its own. The test moves the mouse, types and uses the clipboard, so run it on a
computer that nobody uses. GLADTERM_DISPOSABLE=1 says that this is one. Pictures
of the whole screen go to target/desktop-pictures.
"""

import ctypes
import json
import os
import shutil
import subprocess
import tempfile
import time
import unittest
from ctypes import wintypes
from pathlib import Path

import rights
from PIL import Image, ImageGrab

ROOT = Path(__file__).resolve().parents[2]
PICTURES = ROOT / "target/desktop-pictures"
# Programs from another job, or those built here.
PROGRAMS = [ROOT / "target/programs"]
if not PROGRAMS[0].is_dir():
    PROGRAMS = [ROOT / "target/release", ROOT / "native-ui/target/release"]
NO_WINDOW = subprocess.CREATE_NO_WINDOW

user = ctypes.WinDLL("user32", use_last_error=True)
user.SetProcessDpiAwarenessContext.argtypes = [ctypes.c_void_p]
user.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
user.SendMessageW.argtypes = [
    wintypes.HWND,
    wintypes.UINT,
    ctypes.c_size_t,
    ctypes.c_ssize_t,
]
user.SendMessageW.restype = ctypes.c_ssize_t
user.PostMessageW.argtypes = user.SendMessageW.argtypes
user.LoadKeyboardLayoutW.restype = ctypes.c_void_p
user.GetForegroundWindow.restype = ctypes.c_void_p
Callback = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

CTRL, SHIFT, ENTER, ESCAPE, LCTRL, RALT = 0x11, 0x10, 0x0D, 0x1B, 0xA2, 0xA5
WM_CLOSE, WM_NCHITTEST, WM_INPUTLANGCHANGEREQUEST = 0x10, 0x84, 0x50
WM_QUERYENDSESSION, WM_ENDSESSION, ENDSESSION_CRITICAL = 0x11, 0x16, 0x40000000
HTMAXBUTTON, HTTOP = 9, 12


class KeyInput(ctypes.Structure):
    _fields_ = [
        ("key", wintypes.WORD),
        ("scan", wintypes.WORD),
        ("flags", wintypes.DWORD),
        ("time", wintypes.DWORD),
        ("extra", ctypes.c_size_t),
        # The union also holds the larger mouse input.
        ("rest", ctypes.c_byte * 8),
    ]


class Input(ctypes.Structure):
    _fields_ = [("type", wintypes.DWORD), ("key", KeyInput)]


def send(key, scan=0, flags=0):
    event = Input(1, KeyInput(key, scan, flags, 0, 0))
    assert user.SendInput(1, ctypes.byref(event), ctypes.sizeof(event)) == 1


def press(*keys):
    def event(key, up):
        extended = 1 if key == RALT else 0
        send(key, user.MapVirtualKeyW(key, 0), extended | up)

    for key in keys:
        event(key, 0)
    for key in reversed(keys):
        event(key, 2)
    time.sleep(0.05)


def type_text(text):
    data = text.encode("utf-16-le")
    for i in range(0, len(data), 2):
        unit = int.from_bytes(data[i : i + 2], "little")
        send(0, unit, 4)
        send(0, unit, 4 | 2)
    time.sleep(0.05)


def button(down):
    user.mouse_event(2 if down else 4, 0, 0, 0, 0)
    time.sleep(0.05)


def click(x, y, times=1):
    user.SetCursorPos(x, y)
    time.sleep(0.2)
    for _ in range(times):
        button(True)
        button(False)


def until(condition, what, seconds=20):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if result := condition():
            return result
        time.sleep(0.1)
    raise AssertionError(f"Timeout: {what}")


def windows():
    """Handle, process and class of every visible window."""
    found = []

    def add(handle, _):
        if user.IsWindowVisible(handle):
            pid = wintypes.DWORD()
            user.GetWindowThreadProcessId(handle, ctypes.byref(pid))
            name = ctypes.create_unicode_buffer(256)
            user.GetClassNameW(handle, name, 256)
            # Windows gives each program in a terminal a stand-in for its console
            # window. It can count as visible for a moment but never draws.
            if name.value != "PseudoConsoleWindow":
                found.append((handle, pid.value, name.value))
        return True

    user.EnumWindows(Callback(add), 0)
    return found


def services():
    """Every service on this computer, to see whether one was replaced."""
    rows = subprocess.run(
        ["tasklist", "/fi", "imagename eq gladtermd.exe", "/fo", "csv", "/nh"],
        capture_output=True,
        check=False,
        encoding="utf-8",
        errors="replace",
        creationflags=NO_WINDOW,
    ).stdout
    return sorted(
        row.split('","')[1] for row in rows.splitlines() if row.startswith('"glad')
    )


def crashes():
    """What Windows wrote down about programs that failed."""
    return subprocess.run(
        [
            *("powershell", "-NoProfile", "-Command"),
            (
                "Get-WinEvent -MaxEvents 40 -FilterHashtable @{LogName='Application';Level=2}|"
                "?{$_.Message -match 'gladterm'}|%{$_.Message}"
            ),
        ],
        timeout=60,
        capture_output=True,
        check=False,
        encoding="utf-8",
        errors="replace",
    ).stdout


class Result(unittest.TextTestResult):
    """Keep a picture of the screen when a test fails."""

    def addFailure(self, test, err):
        super().addFailure(test, err)
        self.keep(test)

    def keep(self, test):
        name = test.id().rsplit(".", 1)[-1]
        ImageGrab.grab(all_screens=True).save(PICTURES / f"failed-{name}.png")

    def addError(self, test, err):
        super().addError(test, err)
        self.keep(test)


def area(window):
    rect = wintypes.RECT()
    user.GetWindowRect(window, ctypes.byref(rect))
    return rect.left, rect.top, rect.right, rect.bottom


@unittest.skipUnless(rights.DISPOSABLE, "uses the mouse, the keys and the clipboard")
class Desktop(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        PICTURES.mkdir(parents=True, exist_ok=True)
        home = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        cls.addClassCleanup(home.cleanup)
        cls.home = Path(home.name).resolve()
        cls.bin = cls.home / "Glad Term 终端"
        cls.bin.mkdir()
        for folder in PROGRAMS:
            for pattern in ("glad*.exe", "7z.exe", "7z.dll"):
                for file in folder.glob(pattern):
                    shutil.copy(file, cls.bin)
        cls.program = cls.bin / "gladterm.exe"
        cls.work = cls.home / "工作 folder"
        cls.work.mkdir()
        (cls.work / "Makefile").write_text("all:\n\techo 1\n")
        (cls.work / "声音.md").write_text("# 标题\n\nText 😀\n", encoding="utf-8")
        (cls.work / "sub").mkdir()
        Image.new("RGB", (320, 200), (200, 80, 40)).save(cls.work / "picture.png")
        git = ["git", "-c", "user.name=Test", "-c", "user.email=test@example.com"]
        for args in (["init", "-q"], ["add", "Makefile"], ["commit", "-qm", "First"]):
            subprocess.run([*git, *args], cwd=cls.work, check=True)
        (cls.home / "config/gladterm").mkdir(parents=True)
        (cls.home / "config/gladterm/settings.json").write_text(
            '{"close_tab":"end","close_window":"keep","check_updates":false,"notification_sound":"off"}'
        )
        cls.env = {
            name: value
            for name, value in os.environ.items()
            if not name.startswith(("GLADTERM", "CLAUDE", "CODEX"))
        } | {
            "XDG_RUNTIME_DIR": str(cls.home / "run"),
            "XDG_CONFIG_HOME": str(cls.home / "config"),
            "XDG_STATE_HOME": str(cls.home / "state"),
            "GLADTERM_GPU": "1",
        }
        before = {handle for handle, _, _ in windows()}
        done = subprocess.run(
            [cls.program],
            env=cls.env,
            cwd=cls.work,
            capture_output=True,
            timeout=90,
            check=False,
        )
        if done.returncode:
            raise RuntimeError(done.stderr.decode(errors="replace"))
        cls.addClassCleanup(cls.stop)

        def opened():
            new = [window for window in windows() if window[0] not in before]
            if any("Dialog" in kind or kind == "#32770" for _, _, kind in new):
                ImageGrab.grab(all_screens=True).save(PICTURES / "message.png")
                raise AssertionError("The desktop shows a message.")
            return new

        try:
            cls.window, _, _ = until(opened, "window", 60)[0]
            until(lambda: cls.cli("window", "list")["windows"], "window list", 30)
        except AssertionError:
            ImageGrab.grab(all_screens=True).save(PICTURES / "failed-start.png")
            raise
        cls.service = services()
        cls.focus()

    def tearDown(self):
        now = services()
        if now != self.service:
            before, type(self).service = self.service, now
            self.fail(f"The service changed from {before} to {now}.\n{crashes()}")

    @classmethod
    def stop(cls):
        for log in cls.home.rglob("desktop.log"):
            shutil.copy(log, PICTURES)
        for session in cls.cli("terminal", "list")["terminals"]:
            cls.cli("terminal", "close", "--force", "--session", session["session"])
        cls.run_cli("window", "close", "--end")
        cls.run_cli("stop")

    @classmethod
    def focus(cls):
        def front():
            # Another process may only take the foreground after a key.
            press(0x12)
            user.SetForegroundWindow(cls.window)
            time.sleep(0.3)
            if user.GetForegroundWindow() == cls.window:
                return True
            # The Start menu opens by itself after the first sign-in.
            press(ESCAPE)
            return False

        until(front, "foreground")

    @classmethod
    def run_cli(cls, *args):
        return subprocess.run(
            [cls.program, *map(str, args)],
            env=cls.env,
            cwd=cls.work,
            capture_output=True,
            check=False,
            encoding="utf-8",
            timeout=60,
            creationflags=NO_WINDOW,
        )

    @classmethod
    def cli(cls, *args):
        done = cls.run_cli(*args, "--json")
        if done.returncode:
            raise AssertionError(
                f"{args}: {done.returncode} {done.stdout}{done.stderr}"
            )
        return json.loads(done.stdout) if done.stdout.strip() else None

    def picture(self, name, *target):
        """The window as the program gives it, and the screen as people see it."""
        time.sleep(0.6)
        ImageGrab.grab(all_screens=True).save(PICTURES / f"{name}-screen.png")
        path = PICTURES / f"{name}.png"
        self.cli("screenshot", "window", path, "--replace", *target)
        return Image.open(path).convert("RGB")

    def scale(self):
        return user.GetDpiForWindow(self.window) / 96

    def terminal(self):
        """A new tab with the default shell that is ready for keys."""
        sid = self.cli("tab", "new", "--focus", "--directory", self.work)["session"]
        until(
            lambda: (
                self.cli("terminal", "get", "--session", sid).get("shell") == "prompt"
            ),
            "prompt",
            60,
        )
        self.addCleanup(self.cli, "tab", "close", "--end")
        self.focus()
        return sid

    def wait_text(self, sid, text):
        def read():
            return self.cli("terminal", "read", "--history", "--session", sid)["text"]

        try:
            until(lambda: text in read(), text)
        except AssertionError as error:
            raise AssertionError(f"{error}\n{read()}") from None

    def test_keys_reach_the_shell_and_the_window_shows_it(self):
        sid = self.terminal()
        type_text("echo ('typed ' + (40 + 2) + ' 声音 😀')")
        press(ENTER)
        self.wait_text(sid, "typed 42 声音 😀")
        image = self.picture("terminal")
        self.assertGreater(len(set(image.resize((200, 150)).getdata())), 20)

    def test_symbols_and_emoji_keep_their_cells(self):
        sid = self.terminal()
        shutil.copy(ROOT / "native-ui/tests/data/symbols.txt", self.work)
        type_text("cls; Get-Content -Encoding utf8 symbols.txt; 'do' + 'ne'")
        press(ENTER)
        self.wait_text(sid, "\ndone")
        self.picture("symbols")
        self.cli("settings", "set", "font_size=28")
        self.addCleanup(self.cli, "settings", "reset", "font_size")
        time.sleep(1)
        type_text("cls; Get-Content -Encoding utf8 symbols.txt; 'do' + 'ne'")
        press(ENTER)
        self.wait_text(sid, "\ndone")
        image = self.picture("symbols-large")
        text = self.cli("terminal", "read", "--session", sid)["text"]
        (PICTURES / "symbols.txt").write_text(text, encoding="utf-8")
        self.assertIn("|⏺|●|✻|", text)
        self.assertIn("|🇨🇳|🇯🇵|🇺🇸|", text)
        # The fonts of Windows have letters in place of flags.
        reds = sum(r > 200 and g < 70 and b < 70 for r, g, b in image.getdata())
        self.assertGreater(reds, 300)

    def test_the_clipboard_keeps_text_and_pastes_it(self):
        sid = self.terminal()
        subprocess.run(
            [
                "powershell",
                "-NoProfile",
                "-Command",
                "Set-Clipboard 'echo pasted-声音'",
            ],
            check=True,
            timeout=60,
        )
        self.focus()
        press(CTRL, SHIFT, ord("V"))
        self.wait_text(sid, "echo pasted-声音")
        press(ENTER)
        # ConPTY can fill the row of the command, which joins it with the output.
        until(
            lambda: (
                self.cli("terminal", "read", "--history", "--session", sid)[
                    "text"
                ].count("pasted-声音")
                == 2
            ),
            "output of the pasted command",
        )

    def test_a_double_click_selects_a_word_to_copy(self):
        sid = self.terminal()
        type_text("cls; 1..80 | % { 'copyme ' * 12 }")
        press(ENTER)
        self.wait_text(sid, "copyme copyme")
        time.sleep(1)
        left, top, right, bottom = area(self.window)
        click((left + right) // 2, (top + bottom) // 2, 2)
        press(CTRL, SHIFT, ord("C"))

        def copied():
            text = subprocess.run(
                ["powershell", "-NoProfile", "-Command", "Get-Clipboard -Raw"],
                capture_output=True,
                timeout=60,
                check=False,
                encoding="utf-8",
            ).stdout
            return text.strip() == "copyme"

        until(copied, "copied word")

    def test_keys_open_and_close_a_tab(self):
        def sessions():
            return {row["session"] for row in self.cli("terminal", "list")["terminals"]}

        self.terminal()
        before = sessions()
        self.focus()
        press(CTRL, SHIFT, ord("T"))
        until(lambda: len(sessions()) == len(before) + 1, "new tab")
        self.picture("tabs")
        press(CTRL, SHIFT, ord("W"))
        until(lambda: sessions() == before, "closed tab")

    def test_alt_gr_types_a_brace_of_the_german_layout(self):
        sid = self.terminal()
        layout = user.LoadKeyboardLayoutW("00000407", 1)
        self.assertTrue(layout)
        before = user.GetKeyboardLayout(
            user.GetWindowThreadProcessId(self.window, None)
        )
        user.PostMessageW(self.window, WM_INPUTLANGCHANGEREQUEST, 0, layout)
        time.sleep(1)
        press(LCTRL, RALT, ord("7"))
        user.PostMessageW(self.window, WM_INPUTLANGCHANGEREQUEST, 0, before)
        time.sleep(0.5)
        type_text("99")
        self.wait_text(sid, "{99")

    def test_the_title_bar_moves_and_maximizes(self):
        user.ShowWindow(self.window, 9)
        user.SetWindowPos(self.window, 0, 60, 60, 1000, 700, 0)
        self.focus()
        time.sleep(0.5)
        scale = self.scale()
        left, top, right, _ = area(self.window)
        y = top + int(26 * scale)
        maximize = right - int((38 + 19 + 8) * scale)
        # The desktop answers for the last position of the pointer.
        user.SetCursorPos(maximize, y)

        def hit(x, y):
            return user.SendMessageW(self.window, WM_NCHITTEST, 0, (y << 16) | x)

        until(lambda: hit(maximize, y) == HTMAXBUTTON, "maximize button")
        self.picture("title-bar")
        user.SetCursorPos(left + 300, top + 1)
        until(lambda: hit(left + 300, top + 1) == HTTOP, "upper edge")
        click(maximize, y)
        until(lambda: user.IsZoomed(self.window), "maximized window")
        self.picture("maximized")
        self.assertTrue(self.cli("window", "get")["maximized"])
        self.cli("window", "maximize", "off")
        until(lambda: not user.IsZoomed(self.window), "restored window")
        time.sleep(0.6)
        # The free part of the bar is left of the buttons.
        left, top, right, _ = area(self.window)
        grip = right - int(170 * scale)
        user.SetCursorPos(grip, y)
        time.sleep(0.2)
        button(True)
        for step in range(1, 11):
            # To the left, since the edge of the screen would dock the window.
            user.SetCursorPos(grip - 4 * step, y + 6 * step)
            time.sleep(0.04)
        button(False)
        until(lambda: area(self.window)[:2] == (left - 40, top + 60), "moved window")

    def test_the_size_changes(self):
        user.SetWindowPos(self.window, 0, 20, 20, 760, 560, 0)
        self.picture("small")
        user.SetWindowPos(self.window, 0, 20, 20, 1240, 800, 0)
        image = self.picture("large")
        state = self.cli("window", "get")
        self.assertAlmostEqual(state["width"] * self.scale(), image.width, delta=2)

    def test_files_show_rename_and_delete(self):
        self.cli("file", "show", self.work / "picture.png")
        self.picture("files")
        self.cli("file", "rename", self.work / "sub", "Sub")
        self.assertIn("Sub", os.listdir(self.work))
        done = self.run_cli("file", "rename", self.work / "Sub", "con")
        self.assertNotEqual(done.returncode, 0)
        victim = self.work / "old 文件.txt"
        victim.write_text("old")
        self.cli("file", "trash", victim)
        until(lambda: not victim.exists(), "file in the Recycle Bin")
        found = subprocess.run(
            [
                *("powershell", "-NoProfile", "-Command"),
                (
                    "[Console]::OutputEncoding=[Text.Encoding]::UTF8;"
                    "(New-Object -ComObject Shell.Application).Namespace(10).Items()|%{$_.Name}"
                ),
            ],
            timeout=60,
            capture_output=True,
            encoding="utf-8",
            check=True,
        ).stdout
        self.assertIn("old 文件", found)

    def test_the_7_zip_beside_the_programs_makes_and_reads_archives(self):
        self.assertTrue((self.bin / "7z.dll").is_file())
        folder = self.work / "归档"
        folder.mkdir()
        for name in ("one.txt", "二.txt"):
            (folder / name).write_text(name, encoding="utf-8")
        made = self.cli("file", "compress", folder, "--name", "all")["paths"]
        self.assertEqual(made, [str(self.work / "all.zip")])
        (out,) = self.cli("file", "extract", made[0])["paths"]
        for name in ("one.txt", "二.txt"):
            text = (Path(out) / "归档" / name).read_text(encoding="utf-8")
            self.assertEqual(text, name)
        self.cli("file", "open", made[0])
        self.picture("archive")

    def test_the_ffmpeg_beside_the_programs_reads_videos(self):
        self.assertTrue((self.bin / "gladterm-ffmpeg.exe").is_file())
        video = self.work / "视频.mkv"
        shutil.copy(ROOT / "native-ui/tests/data/colors.mkv", video)
        self.cli("file", "open", video)

        def shown():
            document = self.cli("editor", "show", video)
            return document["length"] and document

        document = until(shown, "video")
        self.assertEqual((document["sound"], document["length"]), ("paused", 12))
        self.picture("video")

    def test_the_editor_and_git_show_the_project(self):
        path = self.work / "声音.md"
        self.cli("file", "open", path)
        self.picture("editor")
        self.cli("dock", "new", "git")
        self.picture("git")

    def test_unsaved_text_stops_a_sign_out(self):
        own = next(pid for h, pid, _ in windows() if h == self.window)

        def desktops():
            # Other programs have windows of this class too.
            return {h for h, p, kind in windows() if (p, kind) == (own, "Zed::Window")}

        def may_end(flags=0):
            """Windows asks every window and goes on only if all of them agree."""
            answers = [
                user.SendMessageW(h, WM_QUERYENDSESSION, 0, flags) for h in desktops()
            ]
            return all(answers)

        def decide(ends):
            # Only the hidden window of the program ends it, so it stays here.
            for handle in desktops():
                user.SendMessageW(handle, WM_ENDSESSION, ends, 0)

        def layout():
            files = self.home.rglob("last-window.json")
            return {path: path.stat().st_mtime_ns for path in files}

        def saved(text):
            try:
                return text in path.read_text()
            except OSError:
                # Windows has no file of this name for a moment in a save.
                return False

        first = desktops()
        main = self.cli("window", "list")["windows"][0]["window"]
        opened = self.cli("window", "new", "--window", main)
        both = until(
            lambda: len(desktops()) == len(first) + 1 and desktops(), "second window"
        )
        close = ("window", "close", "--end", "--window", opened["window"])
        self.addCleanup(self.run_cli, *close)

        # Nothing is unsaved. The layout is saved when the end is certain.
        before = layout()
        self.assertTrue(may_end())
        decide(False)
        self.assertEqual(layout(), before)
        self.assertTrue(may_end())
        decide(True)
        self.assertTrue(layout())
        self.assertNotEqual(layout(), before)

        path = self.work / "unsaved.txt"
        path.write_text("old\n")
        self.cli("file", "open", path, "--window", main)
        here = ("--file", path, "--window", main)
        self.cli("editor", "insert", "new", "--line", 1, *here)
        self.assertFalse(may_end())
        self.picture("sign-out", "--window", main)
        decide(False)
        self.assertEqual(desktops(), both)
        self.assertEqual(path.read_text(), "old\n")

        # Nobody can refuse a forced end, and it must not wait for the layout.
        before = layout()
        start = time.monotonic()
        self.assertTrue(may_end(ENDSESSION_CRITICAL))
        self.assertLess(time.monotonic() - start, 1)
        self.assertEqual(layout(), before)
        decide(True)
        self.assertNotEqual(layout(), before)
        self.assertEqual(desktops(), both)

        # Save in the question. Both windows stay.
        self.focus()
        press(ENTER)
        until(lambda: saved("new"), "saved file")
        until(may_end, "agreement")
        decide(False)
        time.sleep(1)
        self.assertEqual(desktops(), both)

        # Discarding counts for the sign-out that asked, not for ever.
        self.cli("editor", "insert", "more", "--line", 1, *here)
        self.assertFalse(may_end())
        decide(False)
        self.focus()
        press(0x25)  # Left, from Save to Discard
        press(ENTER)
        until(may_end, "agreement after discarding")
        decide(False)
        self.assertNotIn("more", path.read_text())
        time.sleep(125)
        self.assertFalse(may_end())
        decide(False)
        self.focus()
        press(ENTER)
        until(lambda: saved("more"), "saved file")

    def test_a_restarted_window_keeps_its_session(self):
        sid = self.terminal()
        before = {handle for handle, _, _ in windows()}
        self.assertEqual(self.cli("restart", "window"), {"state": "restarted"})

        def follows():
            now = windows()
            if any(handle == self.window for handle, _, _ in now):
                return None
            return [w for w in now if w[0] not in before and w[2] == "Zed::Window"]

        type(self).window = until(follows, "next window", 40)[0][0]
        self.focus()

        def sessions():
            done = self.run_cli("pane", "list", "--json")
            if done.returncode:
                return []
            return [pane["session"] for pane in json.loads(done.stdout)["panes"]]

        until(lambda: sid in sessions(), "the same session", 30)

    def test_a_second_start_uses_the_same_service(self):
        self.terminal()
        count = len(self.cli("window", "list")["windows"])
        before = {handle for handle, _, _ in windows()}
        # A click on the desktop program itself starts everything too.
        subprocess.run(
            [self.bin / "gladterm-ui.exe"],
            env=self.env,
            cwd=self.work,
            timeout=60,
            check=False,
        )
        until(
            lambda: len(self.cli("window", "list")["windows"]) > count,
            "second window",
            30,
        )
        new = [window for window in windows() if window[0] not in before]
        # The taskbar and Alt+F4 send this. Settings keep the sessions.
        for handle, _, kind in new:
            if kind == "Zed::Window":
                user.PostMessageW(handle, WM_CLOSE, 0, 0)
        # This includes consoles, which must not appear.
        self.assertEqual(len(new), 1, new)
        until(
            lambda: len(self.cli("window", "list")["windows"]) == count,
            "closed window",
            10,
        )


if __name__ == "__main__":
    unittest.main(testRunner=unittest.TextTestRunner(verbosity=2, resultclass=Result))
