"""Use GRID_X11_TEST=1 under a dedicated Xvfb only. Tests focus a window and set the clipboard."""

import os
import subprocess
import time
import unittest

if os.getenv("GRID_X11_TEST") == "1":
    os.environ["GDK_BACKEND"] = "x11"

from gi.repository import GLib

from ui.grid import CH, CW, Gdk, Grid, Gtk, _slice


def frame(*modes):
    cells = [(0, "go", 2), (2, "中", 2), (4, "e\u0301", 1), (6, "ok", 2)]
    line = [[x, s, "#d9e2ef", "#10151e", 0, width] for x, s, width in cells]
    return {
        "cols": 20,
        "rows": 4,
        "lines": [line, [], [], []],
        "modes": modes,
        "wraps": [],
        "offset": 0,
        "cursor": [8, 0],
    }


class SelectionTests(unittest.TestCase):
    def test_drag_from_second_cell_of_wide_glyph_to_combining_character(self):
        line = frame()["lines"][0]
        self.assertEqual(_slice(line, 3, 5), "中e\u0301")
        self.assertEqual(_slice(line, 1, 7), "o中e\u0301 o")


@unittest.skipUnless(
    os.getenv("GRID_X11_TEST") == "1", "requires isolated Xvfb with xdotool"
)
class GridInteraction(unittest.TestCase):
    def setUp(self):
        self.sent, self.scrolled = [], []
        self.window = Gtk.Window()
        self.addCleanup(self.window.destroy)
        self.grid = Grid(self.sent.append, self.scrolled.append)
        self.grid.update_frame(frame())
        self.window.add(self.grid)
        self.window.show_all()
        self.grid.grab_focus()
        self.window.get_display().sync()
        self.xid = str(self.window.get_window().get_xid())
        self.clipboard = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
        self.run_x("windowfocus", self.xid, "mousemove", "--window", self.xid, "4", "4")

    def run_x(self, *args):
        subprocess.run(["xdotool", *args], check=True, timeout=5)
        deadline = time.monotonic() + 0.06
        context = GLib.MainContext.default()
        while time.monotonic() < deadline or context.pending():
            if not context.iteration(False):
                time.sleep(0.001)

    def test_wide_glyph_and_combining_mark_do_not_shift_next_word(self):
        image = Gdk.pixbuf_get_from_window(self.grid.get_window(), 0, 0, CW * 9, CH)
        stride = image.get_rowstride()
        channels = image.get_n_channels()
        pixels = image.get_pixels()

        def ink(col):
            return any(
                pixels[y * stride + x * channels] > 70
                for x in range(col * CW, (col + 1) * CW)
                for y in range(CH)
            )

        self.assertEqual([ink(x) for x in range(9)], [True] * 5 + [False] + [True] * 3)

    def test_keyboard_tracks_cursor_mode_and_editing_shortcuts(self):
        self.run_x("key", "a", "Up", "Return", "ctrl+c", "BackSpace", "alt+x")
        self.assertEqual(b"".join(self.sent), b"a\x1b[A\r\x03\x7f\x1bx")
        self.grid.update_frame(frame("app_cursor"))
        self.run_x("key", "Up", "ctrl+Right", "shift+Page_Up")
        self.assertEqual(self.sent[-2:], [b"\x1bOA", b"\x1b[1;5C"])
        self.assertEqual(self.scrolled, [4])

    def test_drag_copy_and_bracketed_paste(self):
        self.run_x(
            "mousedown",
            "1",
            "mousemove",
            "--window",
            self.xid,
            "39",
            "6",
            "mouseup",
            "1",
            "key",
            "ctrl+shift+c",
        )
        self.assertEqual(self.clipboard.wait_for_text(), "go中e\u0301")
        self.grid.update_frame(frame("bracketed"))
        self.run_x("key", "ctrl+shift+v")
        self.assertEqual(self.sent, ["\x1b[200~go中e\u0301\x1b[201~".encode()])

    def test_soft_wrap_copy_preserves_space_and_only_inserts_hard_breaks(self):
        view = frame()
        view["wraps"] = [0]
        for row, text in enumerate(["https://example.com ", "中", "ok"]):
            view["lines"][row] = [
                [0, text, "#d9e2ef", "#10151e", 0, 20 if row == 0 else 2]
            ]
        self.grid.update_frame(view)
        self.run_x(
            "mousedown",
            "1",
            "mousemove",
            "--window",
            self.xid,
            "15",
            "44",
            "mouseup",
            "1",
            "key",
            "ctrl+shift+c",
        )
        self.assertEqual(self.clipboard.wait_for_text(), "https://example.com 中\nok")

    def test_paste_does_not_inject_return_or_bracket_terminator(self):
        errors = []
        self.grid.connect("paste-rejected", lambda _, msg: errors.append(msg))
        self.clipboard.set_text("echo hello\n", -1)
        self.run_x("key", "ctrl+shift+v")
        self.grid.update_frame(frame("bracketed"))
        self.clipboard.set_text("hello\x1b[201~\n", -1)
        self.run_x("key", "ctrl+shift+v")
        self.assertEqual(self.sent, [])
        self.assertEqual(len(errors), 2)
        self.clipboard.set_text("echo hello\r\nworld", -1)
        self.run_x("key", "ctrl+shift+v")
        self.assertEqual(self.sent, [b"\x1b[200~echo hello\nworld\x1b[201~"])

    def test_wheel_and_click_track_application_mouse_mode(self):
        self.run_x("click", "4")
        self.assertEqual(self.scrolled, [3])
        self.grid.update_frame(frame("mouse_click", "sgr_mouse"))
        self.run_x("click", "1", "click", "5")
        self.assertEqual(
            self.sent, [b"\x1b[<0;1;1M", b"\x1b[<0;1;1m", b"\x1b[<65;1;1M"]
        )


def benchmark():
    """Warm and cold full paint CPU time. No IPC, GTK compositing or display waits."""
    import statistics

    import cairo

    grid = Grid(print, print)
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, 100 * CW, 40 * CH)
    context = cairo.Context(surface)
    print("Cairo ARGB32 · 100x40 · thread CPU milliseconds · full redraw")
    cases = [
        ("ascii", 100, lambda i: "fgwy" * 25),
        ("alternating colors", 1, lambda i: chr(65 + i % 26)),
        ("2000 CJK", 2, lambda i: chr(0x4E00 + i)),
    ]
    for name, width, glyph in cases:
        view = frame()
        view.update(cols=100, rows=40)
        view["lines"] = [
            [
                [
                    x,
                    glyph((row * 100 + x) // width),
                    "#dbeef6" if x % 2 else "#d9e2ef",
                    "#10151e",
                    0,
                    width,
                ]
                for x in range(0, 100, width)
            ]
            for row in range(40)
        ]
        grid.update_frame(view)
        grid.glyph.cache_clear()
        samples = []
        for _ in range(16):
            start = time.thread_time_ns()
            grid.do_draw(context)
            samples.append((time.thread_time_ns() - start) / 1e6)
        print(
            f"{name:20} cold {samples[0]:7.2f} warm median (15) {statistics.median(samples[1:]):7.2f}"
        )


if __name__ == "__main__":
    import sys

    if sys.argv[1:] == ["--bench"]:
        benchmark()
    else:
        unittest.main()
