"""Drive actual X11 actions through ./gladterm and compare with a second PTY observer."""

import errno
import json
import os
import shutil
import signal
import subprocess as sp
import unittest
from contextlib import chdir, contextmanager, suppress
from itertools import groupby, pairwise
from pathlib import Path
from time import monotonic, sleep

import classic
from editor import set_clipboard
from PIL import ImageChops, ImageFilter, ImageGrab

from tests.processes import wait_for_service
from ui.wire import Connection

# Tests write to the home folder, type and use the clipboard. Every one of them
# imports this file before it does anything.
if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
    raise SystemExit("Run via native-ui/tests/run.sh")

ROOT = Path.cwd()
SOCKET = str(Path.home() / "control")

CLI = [ROOT / "gladterm", "--socket", SOCKET]
CHAT_X = 763
TERMINAL_X = 795


def keep_sessions(profile=None):
    """Use the noninteractive detach policy for tests that reconnect existing PTYs."""
    directory = profile or Path.home() / ".config/gladterm"
    directory.mkdir(parents=True, exist_ok=True)
    (directory / "settings.json").write_text(
        '{"close_tab":"keep","close_window":"keep"}'
    )


def chat_in_rows():
    """Show Chat in rows that always look alike, so that a test finds its buttons.

    chat_bubbles.py tests what Chat looks like without this."""
    path = Path.home() / ".config/gladterm/settings.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    saved = json.loads(path.read_text()) if path.exists() else {}
    rows = dict.fromkeys(("chat_one_side", "chat_wide_bubbles", "chat_buttons"), True)
    path.write_text(json.dumps(saved | rows))


def x(*args):
    return sp.check_output(["xdotool", *map(str, args)], timeout=60, text=True).strip()


def focused():
    """The window with the keyboard. There is none right after it closed."""
    try:
        return x("getwindowfocus")
    except sp.CalledProcessError:
        return None


def click(xpos, ypos):
    x("mousemove", xpos, ypos, "click", "1", "mousemove", 1200, 980)


def double_click(xpos, ypos, delay=120):
    """Two clicks at the speed of a hand. The next question can come between them."""
    x("mousemove", xpos, ypos, "click", "--repeat", 2, "--delay", delay, 1)
    x("mousemove", 1200, 980, "sleep", 0.4)  # The next click is a new one.
    at_rest()


def wait(what, test, *, timeout=30):
    deadline = monotonic() + timeout
    while not (value := test()):
        if monotonic() >= deadline:
            # CI keeps the pictures of a failed run.
            with suppress(OSError, KeyError):
                name = "".join(c if c.isalnum() else "-" for c in str(what))
                screen().save(ROOT / "native-ui/target" / f"failed-{name[:60]}.png")
            raise TimeoutError(what)
        sleep(0.06)
    return value


def hold_reader(path):
    """Wait for a reader of a private FIFO. It gets EOF when the caller closes."""

    def connect():
        try:
            return os.fdopen(os.open(path, os.O_WRONLY | os.O_NONBLOCK), "w")
        except OSError as error:
            if error.errno != errno.ENXIO:
                raise
            return None

    return wait(f"reader of {path.name}", connect)


SETTINGS_TITLES = {"Settings", "Keyboard shortcuts", "Hosts", "Plugins"}
SEARCH_TITLES = {"Find", "File", "AI conversations", "Command palette", "Help"}


def compositor_window():
    """The window of a nested compositor, which can follow its socket later."""
    sleep(0.6)
    command = ["xdotool", "search", "--onlyvisible", "--name", ".*"]

    def find():
        result = sp.run(command, check=False, capture_output=True, text=True)
        return result.stdout.splitlines()

    return wait("window of the compositor", find)[-1]


def visible_windows(wid, pid=None):
    # Pass the process ID when this window can close before the call.
    pid = pid or x("getwindowpid", wid)
    # A child can disappear between XQueryTree and XGetWindowAttributes.
    result = sp.run(
        ["xdotool", "search", "--onlyvisible", "--pid", pid],
        check=False,
        capture_output=True,
        text=True,
        timeout=15,
    )
    return result.stdout.splitlines() if result.returncode == 0 else []


def settings_window(wid, name=None):
    # Xvfb runs without a window manager. Give the new top-level window focus.
    def find():
        return next(
            (
                child
                for child in visible_windows(wid)
                if child != wid and (not name or window_name(child) == name)
            ),
            None,
        )

    child = wait(name or "Settings window", find)
    x("windowraise", child, "windowfocus", "--sync", child, "sleep", 0.15)
    return child


# The bell in the title bar while the window has one tab without Chat.
BELL = 368


def notifications_panel():
    """The left edge of the list below the bell, or None while it is closed."""
    # Nothing but the panel is in this line between its title and the first row.
    row = screen().crop((0, 71, 940, 72))
    colors = [row.getpixel((left, 0)) == classic.TOOLBAR for left in range(row.width)]
    left = 0
    for same, run in groupby(colors):
        width = len(list(run))
        if same and 340 <= width <= 356:
            return left
        left += width
    return None


def open_notifications():
    x("key", "ctrl+shift+m")
    return wait("list of notifications", notifications_panel)


def notifications_closed():
    wait("no list of notifications", lambda: notifications_panel() is None)


def clear_all(panel):
    click(panel + 309, 58)


def click_notification(panel, row=0):
    """Click a row above which there are only changes of a status."""
    click(panel + 100, 103 + 64 * row)


def click_in(child, xpos, ypos):
    """Click a point of a window that is not at the corner of the screen."""
    x("mousemove", "--window", child, xpos, ypos, "sleep", 0.1, "click", 1)


def return_to_main(wid):
    wait("settings closed", lambda: visible_windows(wid) == [wid])
    x("windowfocus", "--sync", wid)


def discard_settings(wid):
    """Close Settings and give up the changes of its form."""
    x("key", "Escape", "sleep", 0.4, "key", "Left", "Return")
    return_to_main(wid)


def window_name(wid):
    # A window can close at any moment.
    command = ["xdotool", "getwindowname", wid]
    result = sp.run(command, check=False, capture_output=True, text=True, timeout=15)
    return result.stdout.strip()


def search_window(wid):
    names = {f"GladTerm · {name}" for name in SEARCH_TITLES}
    return next(
        (w for w in visible_windows(wid) if w != wid and window_name(w) in names), None
    )


def title(wid, expected):
    """Wait for a title in the window that shows it and move the keyboard there.

    Return to the main window only after the search or Settings window closed.
    """
    name = f"GladTerm · {expected}"
    if expected in SETTINGS_TITLES | SEARCH_TITLES:
        return settings_window(wid, name)
    if focused() != wid:
        names = {f"GladTerm · {name}" for name in SETTINGS_TITLES | SEARCH_TITLES}
        wait(
            "other window closed",
            lambda: (
                not any(
                    window_name(child) in names
                    for child in visible_windows(wid)
                    if child != wid
                )
            ),
        )
        x("windowfocus", "--sync", wid)
    wait(expected, lambda: x("getwindowname", wid) == name)
    if expected == "Sessions":
        widen_sessions()
    return wid


def pick(wid, expected):
    """Show the selected match, then close the search window it leaves open."""
    x("key", "Return")
    name = f"GladTerm · {expected}"
    wait(expected, lambda: x("getwindowname", wid) == name)
    assert search_window(wid)
    x("key", "Escape")
    title(wid, expected)


def drag(x1, y1, x2, y2):
    """Release the button once the drag shows at its end and rests there."""
    area = (max(x2 - 60, 0), max(y2 - 40, 0), x2 + 60, y2 + 40)

    def end():
        return ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=area).tobytes()

    x("mousemove", x1, y1, "mousedown", 1, "sleep", 0.1)
    before = end()
    x("mousemove", x2, y2)
    # A drag that is too short, for example, shows nothing.
    deadline = monotonic() + 3
    while end() == before and monotonic() < deadline:
        sleep(0.06)
    while True:
        shown = end()
        sleep(0.15)
        if shown == end() or monotonic() > deadline:
            break
    x("mouseup", 1, "mousemove", 1200, 980)


def drag_to_new_window(x1, y1, tabs=1):
    # The second drop target follows the tab strip and New tab.
    drag(x1, y1, 335 + 153 * (tabs - 1), 26)


def child_window(wid, name, pid=None):
    child = wait(
        "second desktop window",
        lambda: next((v for v in visible_windows(wid, pid) if v != wid), None),
    )
    x("windowmove", child, 0, 0, "windowraise", child, "windowfocus", child)
    title(child, name)
    return child


def screen():
    return ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=(0, 0, 940, 866))


def at_rest(bounds=None):
    """Wait until this part of the window keeps its picture."""

    def same():
        before = screen().crop(bounds).tobytes()
        sleep(0.3)
        return screen().crop(bounds).tobytes() == before

    wait("picture at rest", same)


def tab_menu(left):
    """Open the menu of the tab here. Keys that come before it shows are lost."""

    def shown():
        return screen().crop((0, 60, 500, 500)).tobytes()

    # The title of the window changes before its picture.
    at_rest()
    before = shown()
    x("mousemove", left, 28, "click", 3, "mousemove", 1200, 980)
    wait("menu of the tab", lambda: shown() != before)


def colored_mark(rect):
    colors = screen().crop(rect).getcolors(2048)
    return sum(n for n, rgb in colors if max(rgb) - min(rgb) > 60) >= 2


def count(color, bounds):
    return sum(n for n, rgb in screen().crop(bounds).getcolors(100000) if rgb == color)


def area(color, bounds):
    """The inside of all that has this color, without thin lines and text."""
    bands = zip(screen().crop(bounds).split(), color, strict=True)
    red, green, blue = (band.point(lambda v, c=c: 255 * (v == c)) for band, c in bands)
    same = ImageChops.darker(ImageChops.darker(red, green), blue)
    if box := same.filter(ImageFilter.MinFilter(9)).getbbox():
        left, top = bounds[:2]
        return left + box[0], top + box[1], left + box[2], top + box[3]
    return None


# The results in a search window over the middle of the main window.
RESULTS = (46, 255, 894, 725)
MATCH = (101, 80, 43)
SELECTED_MATCH = (255, 223, 140)


def matches():
    return count(MATCH, RESULTS)


def highlighted():
    """Whether the search window marks a match."""
    return matches() > 250


def _mode_active(button, other, left, top):
    image = ImageGrab.grab(
        xdisplay=os.environ["DISPLAY"],
        bbox=(left + CHAT_X - 16, top + 10, left + TERMINAL_X + 16, top + 42),
    )

    def selected(center):
        x0 = center - CHAT_X
        tile = image.crop((x0, 0, x0 + 32, 32))
        return sum(n for n, rgb in tile.getcolors(1024) if rgb == classic.ACCENT) > 500

    # Paste once covers both segments during review.
    return selected(button) and not selected(other)


def terminal_selected(left=0, top=0):
    return _mode_active(TERMINAL_X, CHAT_X, left, top)


def terminal_active(left=0, top=0):
    if terminal_selected(left, top):
        return True
    # Plain shells have no mode switch. Pasting replaces the logo and tabs,
    # while Reconnect appears on the right of an otherwise normal toolbar.
    bar = ImageGrab.grab(
        xdisplay=os.environ["DISPLAY"],
        bbox=(left, top + 16, left + 930, top + 37),
    )
    logo = bar.crop((13, 0, 44, 21)).getcolors(1024)
    # Take control and Copy draft can occupy the same space as the pink
    # Reconnect label while the original screen remains visible.
    actions = bar.crop((708, 0, 811, 21)).getcolors(4096)
    reconnect = sum(n for n, (r, g, b) in actions if r > 200 and r - g > 60 and b > g)
    return (
        sum(n for n, rgb in logo if rgb == (14, 165, 233)) > 100
        and reconnect < 5
        and sum(n for n, rgb in actions if rgb == classic.ACCENT) < 100
        and bar.crop((913, 0, 930, 21)).getextrema()[1][1] > 110
    )


def chat_active(left=0, top=0):
    return _mode_active(CHAT_X, TERMINAL_X, left, top)


def take_control():
    click(745, 25)


def review():
    image = screen()
    return all(image.getpixel((x, 24)) == classic.ACCENT for x in (710, 805))


def dividers():
    """The left edges of the upright lines between docks and panes."""
    image = screen()
    rows = [[image.getpixel((x, y)) for x in range(940)] for y in (56, 180, 300, 420)]
    # A line is 6 pixels wide. It differs from both sides in every row, while a
    # cursor or a glyph changes only one of them.
    columns = list(zip(*rows, strict=True))
    edges = [
        x
        for x, sides in enumerate(pairwise(columns), 1)
        if all(a != b for a, b in zip(*sides, strict=True))
    ]
    return [x for x in edges if x + 6 in edges and len(set(columns[x : x + 6])) == 1]


def move_divider(old, new):
    """Drag a line between docks. The mouse is exact, so its place is, too."""
    x("mousemove", old + 3, 300, "mousedown", 1, "sleep", 0.1)
    x("mousemove", new, 300, "mouseup", 1, "mousemove", 1200, 980)


def editor_at_right():
    """Move a new Editor from the left dock, alone or beside Files, to the right.

    Most tests click at the places of this older layout. The Editor has the
    keyboard afterwards.
    """

    def header():
        lines = dividers()
        return next((a + 70 for a in (-6, *lines) if a + 466 in lines), None)

    x(
        "mousemove",
        wait("Editor in the left dock", header),
        68,
        "click",
        3,
        "key",
        "Home",
        "Return",
    )
    wait("Editor at the right", lambda: 474 in dividers())
    move_divider(474, 580)
    wait("narrower Editor", lambda: 574 in dividers())


def widen_sessions():
    """Drag a new Sessions dock from 220 to 380 pixels.

    The filters then need two rows, as the places in most tests expect.
    """
    deadline = monotonic() + 1
    while not {220, 380} & set(lines := dividers()) and monotonic() < deadline:
        sleep(0.06)
    if 220 in lines and 380 not in lines:
        move_divider(220, 380)
        # A dock at the right can leave less room than that.
        wait("wider Sessions", lambda: 220 not in dividers())


def confirm_paste():
    click(760, 26)


def capture(name):
    if os.getenv("GLADTERM_CAPTURE"):
        sleep(0.2)
        screen().save(ROOT / "native-ui/target" / f"native-{name}.png")


def forget_searches():
    """Start the searches of a test without the options of the last one."""
    memory = Path.home() / ".local/state/gladterm/search.json"
    memory.unlink(missing_ok=True)


class Desktop(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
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
        cls.addClassCleanup(cls.daemon.wait, timeout=15)
        cls.addClassCleanup(cls.daemon.terminate)
        wait_for_service(cls.daemon, SOCKET)
        cls.api = Connection(SOCKET)
        cls.addClassCleanup(cls.api.close)

    def start(self, *argv):

        self.sid = int(
            sp.check_output([*CLI, "open", "--detach", "--", *argv], timeout=10)
        )
        self.addCleanup(self.api.call, "close", id=self.sid)

    def frame(self):
        return self.api.call("poll", id=self.sid, after=0, wait=0)

    def raw(self):
        return "\n".join("".join(r[1] for r in row) for row in self.frame()["lines"])

    @contextmanager
    def window(self, *args):
        forget_searches()
        app = sp.Popen([*CLI, "attach", "--ui", "gpui", *args, str(self.sid)])
        try:
            win = x("search", "--sync", "--onlyvisible", "--pid", app.pid).splitlines()[
                0
            ]
            x("windowmove", win, 0, 0, "windowfocus", win, "mousemove", 1200, 980)
            wait("Terminal toolbar", terminal_active)
            Desktop.wid = win
            yield app
        except Exception:
            screen().save(ROOT / "native-ui/target/failed-flow.png")
            raise
        finally:
            app.terminate()
            app.wait(timeout=15)
            x("mouseup", 1)  # A failed drag can still hold it.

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


def paste(text):
    set_clipboard(text)
    x("key", "ctrl+v")


class PasteReview(Desktop):
    def test_output_during_review_cancels_the_paste_and_the_following_enter(self):
        # These modules import this one, so load them only when it runs as a test.
        from crash import window
        from file_browser import choose, file_visible
        from hosts import local_service

        from tests.test_daemon import visible

        trigger = self.output_trigger()
        project = Path.home() / "project"
        (project / "src").mkdir(parents=True)
        script = (
            r"(while read go; do printf '\nbackground update %s\n' $go; done "
            '< "$HOME/trigger") & exec bash --noprofile --norc -i'
        )
        cli = [CLI[0], "open", "--", "sh", "-ec", script]
        with chdir(project), local_service() as api, window(cli=cli) as wid:

            def raw():
                return visible(api.call("poll", id=1, after=0, wait=0))

            title(wid, "Session 1")
            x("type", "echo $((8+9))")
            wait("pending command", lambda: "$ echo $((8+9))" in raw())
            x("key", "ctrl+shift+b")
            wait("project tree", lambda: file_visible(0))

            def open_review():
                choose(0, "cd", folder=True)
                wait("review", review)

            open_review()
            os.write(trigger, b"1\n")
            wait("output during review", lambda: "background update 1" in raw())
            wait("review canceled by output", lambda: not review())
            click(370, 340)  # Resume typing in the terminal.
            sleep(0.3)

            # Now confirm and press Return before the window can show the output.
            open_review()
            app = int(x("getwindowpid", wid))
            os.kill(app, signal.SIGSTOP)
            try:
                os.write(trigger, b"2\n")
                wait("output behind review", lambda: "background update 2" in raw())
                confirm_paste()
                x("key", "Return")
            finally:
                os.kill(app, signal.SIGCONT)
            wait("canceled review", lambda: not review())
            sleep(0.4)
            self.assertNotIn("cd --", raw())
            self.assertNotIn("\n17\n", raw())
            click(370, 340)
            x("key", "Return")
            wait("explicit Return", lambda: "\n17\n" in raw())


if __name__ == "__main__":
    unittest.main(verbosity=2)
