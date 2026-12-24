"""Fixed-cell, read-only projection of the server's visible screen."""

from functools import lru_cache
from typing import ClassVar

import cairo
import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
gi.require_version("PangoCairo", "1.0")
from gi.repository import Gdk, GObject, Gtk, Pango, PangoCairo

CW, CH = 9, 19
SHIFT = Gdk.ModifierType.SHIFT_MASK
ALT = Gdk.ModifierType.MOD1_MASK
CTRL = Gdk.ModifierType.CONTROL_MASK
ARROWS = {"Up": "A", "Down": "B", "Right": "C", "Left": "D", "Home": "H", "End": "F"}
TILDE = {
    "Insert": 2,
    "Delete": 3,
    "Page_Up": 5,
    "Page_Down": 6,
    "F5": 15,
    "F6": 17,
    "F7": 18,
    "F8": 19,
    "F9": 20,
    "F10": 21,
    "F11": 23,
    "F12": 24,
}
SPECIAL = {
    "Return": b"\r",
    "BackSpace": b"\x7f",
    "Escape": b"\x1b",
    "Tab": b"\t",
    "ISO_Left_Tab": b"\x1b[Z",
}


def _key(name, codepoint, state, modes):
    mod = 1 + bool(state & SHIFT) + 2 * bool(state & ALT) + 4 * bool(state & CTRL)
    name = name.removeprefix("KP_")
    if name == "Enter":
        name = "Return"
    if name in ARROWS or name in ("F1", "F2", "F3", "F4"):
        prefix = "O" if name not in ARROWS or "app_cursor" in modes else "["
        if mod != 1:
            prefix = f"[1;{mod}"
        suffix = ARROWS[name] if name in ARROWS else "PQRS"[int(name[1]) - 1]
        return f"\x1b{prefix}{suffix}".encode()
    if name in TILDE:
        suffix = "" if mod == 1 else f";{mod}"
        return f"\x1b[{TILDE[name]}{suffix}~".encode()
    if name in SPECIAL:
        data = SPECIAL[name]
    elif not codepoint:
        return None
    elif state & CTRL:
        if codepoint in (32, 50):
            data = b"\x00"
        elif 64 <= codepoint <= 95 or 97 <= codepoint <= 122:
            data = bytes([codepoint & 31])
        elif codepoint == 47:
            data = b"\x1f"
        else:
            return None
    else:
        data = chr(codepoint).encode()
    return (b"\x1b" if state & ALT else b"") + data


def _rgb(cr, color):
    n = int(color[1:], 16)
    cr.set_source_rgb((n >> 16) / 255, (n >> 8 & 255) / 255, (n & 255) / 255)


def _render(cr, layout, text, x, y, width):
    layout.set_text(text, -1)
    measured = layout.get_pixel_size()[0]
    cr.save()
    cr.rectangle(x, y, width, CH)
    cr.clip()
    cr.translate(
        x + max(0, (width - measured) // 2),
        y + 15 - layout.get_baseline() / Pango.SCALE,
    )
    if measured > width:
        cr.scale(width / measured, 1)
    cr.move_to(0, 0)
    PangoCairo.show_layout(cr, layout)
    cr.restore()


def _glyph(layout, text, width, scale):
    mask = cairo.ImageSurface(cairo.FORMAT_A8, width * scale, CH * scale)
    mask.set_device_scale(scale, scale)
    _render(cairo.Context(mask), layout, text, 0, 0, width)
    return mask


def _slice(line, lo, hi):
    # Runs are ASCII cells, or one indivisible wide/combining cell.
    result = []
    pos = lo
    for x, text, _, _, _, width in line:
        if x + width <= lo or x >= hi:
            continue
        result.append(" " * (x - pos))
        if text.isascii():
            result.append(text[max(0, lo - x) : hi - x])
        else:
            result.append(text)
        pos = x + width
    return "".join(result)


class Grid(Gtk.DrawingArea):
    __gsignals__: ClassVar = {
        "paste-rejected": (GObject.SignalFlags.RUN_LAST, None, (str,))
    }

    def __init__(self, send, scroll):
        super().__init__()
        self.send, self.scroll = send, scroll
        self.cols, self.rows = 100, 40
        self.set_size_request(self.cols * CW, self.rows * CH)
        self.set_can_focus(True)
        self.lines, self.modes, self.cursor, self.offset = [], [], None, 0
        self.wraps = set()
        self.selection = self.button = None
        self.wheel = 0.0
        self.preedit = ""
        self.editing = False
        self.im = Gtk.IMMulticontext()
        self.im.connect("commit", self._commit)
        self.im.connect("preedit-changed", self._preedit)
        self.connect("realize", lambda _: self.im.set_client_window(self.get_window()))
        self.connect("unrealize", lambda _: self.im.set_client_window(None))
        self.connect("focus-in-event", self._focus, True)
        self.connect("focus-out-event", self._focus, False)
        self.connect("key-press-event", self._press)
        self.connect(
            "key-release-event", lambda _, event: self.im.filter_keypress(event)
        )
        self.add_events(
            Gdk.EventMask.BUTTON_PRESS_MASK
            | Gdk.EventMask.BUTTON_RELEASE_MASK
            | Gdk.EventMask.POINTER_MOTION_MASK
            | Gdk.EventMask.SCROLL_MASK
            | Gdk.EventMask.SMOOTH_SCROLL_MASK
        )
        self.connect("button-press-event", self._button)
        self.connect("button-release-event", self._button)
        self.connect("motion-notify-event", self._motion)
        self.connect("scroll-event", self._scroll)
        self.glyph = lru_cache(maxsize=2048)(_glyph)
        self.layouts = []
        for style in ["", "Bold", "Oblique", "Bold Oblique"]:
            font = Pango.FontDescription.from_string("DejaVu Sans Mono " + style)
            font.set_absolute_size(15 * Pango.SCALE)
            layout = self.create_pango_layout("")
            layout.set_auto_dir(False)
            layout.set_font_description(font)
            self.layouts.append(layout)

    def update_frame(self, frame):
        dims = frame["cols"], frame["rows"]
        if dims != (self.cols, self.rows):
            self.cols, self.rows = dims
            self.selection = None
            self.set_size_request(self.cols * CW, self.rows * CH)
        if self.lines != frame["lines"] or self.offset != frame["offset"]:
            self.selection = None
        self.lines, self.modes = frame["lines"], frame["modes"]
        self.wraps = set(frame["wraps"])
        self.cursor, self.offset = frame["cursor"], frame["offset"]
        if self.cursor:
            rect = Gdk.Rectangle()
            rect.x, rect.y = self.cursor[0] * CW, self.cursor[1] * CH
            rect.width, rect.height = CW, CH
            self.im.set_cursor_location(rect)
        self.queue_draw()

    def _range(self, row):
        if not self.selection:
            return 0, 0
        (y0, x0), (y1, x1) = sorted(self.selection)
        if y0 <= row <= y1:
            return x0 if row == y0 else 0, x1 + 1 if row == y1 else self.cols
        return 0, 0

    def copy(self):
        if self.selection:
            start, end = sorted(self.selection)
            parts = []
            for y in range(start[0], end[0] + 1):
                line = _slice(self.lines[y], *self._range(y))
                if y in self.wraps and y < end[0]:
                    parts.append(line)
                else:
                    parts.append(line.rstrip(" ") + ("\n" if y < end[0] else ""))
            Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).set_text("".join(parts), -1)

    def paste(self, text):
        if self.preedit:
            self.error_bell()
            self.emit(
                "paste-rejected", "Finish composing or press Escape before pasting."
            )
            return False
        text = text.replace("\r\n", "\n").replace("\r", "\n")
        bracketed = "bracketed" in self.modes
        if any(
            (ord(c) < 32 or 127 <= ord(c) <= 159) and not (bracketed and c in "\t\n")
            for c in text
        ):
            self.error_bell()
            self.emit(
                "paste-rejected",
                "Paste blocked. Remove control characters or paste one line at a time.",
            )
            return False
        data = text.encode()
        if bracketed:
            data = b"\x1b[200~" + data + b"\x1b[201~"
        self.send(data)
        return True

    def _preedit(self, im):
        self.preedit = im.get_preedit_string()[0]
        self.queue_draw()

    def _commit(self, _, text):
        # Some IMEs commit an unfinished composition as part of focus_out.
        if self.editing:
            if any(ord(c) < 32 or 127 <= ord(c) <= 159 for c in text):
                self.emit(
                    "paste-rejected", "Use Ctrl Shift V to paste control characters."
                )
                return
            self.send(text.encode())

    def _focus(self, _, event, active):
        self.editing = active
        if active:
            self.im.focus_in()
        else:
            self.im.reset()
            self.im.focus_out()
        if "focus" in self.modes:
            self.send(b"\x1b[I" if active else b"\x1b[O")
        self.queue_draw()
        return False

    def _press(self, _, event):
        state = event.state
        name = Gdk.keyval_name(event.keyval) or ""
        if state & CTRL and state & SHIFT:
            if name.lower() == "c":
                self.copy()
                return True
            if name.lower() == "v":
                Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).request_text(
                    lambda _, text, data: (
                        self.has_focus() and text and self.paste(text)
                    ),
                    None,
                )
                return True
        if self.im.filter_keypress(event):
            return True
        if state & SHIFT and name in ("Page_Up", "Page_Down"):
            self.scroll(self.rows * (1 if name == "Page_Up" else -1))
            return True
        data = _key(name, Gdk.keyval_to_unicode(event.keyval), state, self.modes)
        if data is None:
            return False
        self.send(data)
        return True

    def _cell(self, event):
        return (
            max(0, min(self.rows - 1, int(event.y // CH))),
            max(0, min(self.cols - 1, int(event.x // CW))),
        )

    def _report(self, event):
        return not event.state & SHIFT and any(
            m in self.modes for m in ("mouse_click", "mouse_drag", "mouse_motion")
        )

    def _mouse(self, event, button, release=False):
        y, x = self._cell(event)
        pixels = "sgr_pixels" in self.modes
        if pixels:
            y = max(0, min(self.rows * CH - 1, int(event.y)))
            x = max(0, min(self.cols * CW - 1, int(event.x)))
        mods = 8 * bool(event.state & ALT) + 16 * bool(event.state & CTRL)
        if pixels or "sgr_mouse" in self.modes:
            end = "m" if release else "M"
            self.send(f"\x1b[<{button + mods};{x + 1};{y + 1}{end}".encode())
        elif x < 223 and y < 223:
            self.send(
                b"\x1b[M"
                + bytes([32 + mods + (3 if release else button), x + 33, y + 33])
            )

    def _button(self, _, event):
        if event.button > 3 or event.type not in (
            Gdk.EventType.BUTTON_PRESS,
            Gdk.EventType.BUTTON_RELEASE,
        ):
            return False
        release = event.type == Gdk.EventType.BUTTON_RELEASE
        if not release:
            self.grab_focus()
            self.button = event.button - 1 if self._report(event) else None
            self.selection = None
        if self.button is not None:
            self._mouse(event, self.button, release)
            if release:
                self.button = None
        elif event.button == 1 and self.lines:
            if not release:
                pos = self._cell(event)
                self.selection = pos, pos
            self.queue_draw()
        return True

    def _motion(self, _, event):
        if self.selection and event.state & Gdk.ModifierType.BUTTON1_MASK:
            self.selection = self.selection[0], self._cell(event)
            self.queue_draw()
        elif self._report(event) and (
            "mouse_motion" in self.modes
            or ("mouse_drag" in self.modes and self.button is not None)
        ):
            self._mouse(event, 32 + (self.button if self.button is not None else 3))
        return True

    def _scroll(self, _, event):
        if event.direction == Gdk.ScrollDirection.SMOOTH:
            self.wheel -= event.get_scroll_deltas()[2]
        elif event.direction in (Gdk.ScrollDirection.UP, Gdk.ScrollDirection.DOWN):
            self.wheel += 1 if event.direction == Gdk.ScrollDirection.UP else -1
        steps = int(self.wheel)
        self.wheel -= steps
        if not steps:
            return True
        if self._report(event):
            for _ in range(abs(steps)):
                self._mouse(event, 64 if steps > 0 else 65)
        elif (
            "alt" in self.modes
            and "alternate_scroll" in self.modes
            and not event.state & SHIFT
        ):
            self.send(
                _key("Up" if steps > 0 else "Down", 0, 0, self.modes) * abs(steps)
            )
        else:
            self.scroll(steps * 3)
        return True

    def do_draw(self, cr):
        _rgb(cr, "#10151e")
        cr.paint()
        scale = self.get_scale_factor()
        for row, line in enumerate(self.lines):
            y = CH * row
            for col, text, fg, bg, flags, cells in line:
                x, width = CW * col, CW * cells
                if bg != "#10151e":
                    _rgb(cr, bg)
                    cr.rectangle(x, y, width, CH)
                    cr.fill()
                _rgb(cr, fg)
                if text.strip():
                    layout = self.layouts[flags & 3]
                    if cells <= 2 and len(text) == 1:
                        cr.mask_surface(self.glyph(layout, text, width, scale), x, y)
                    else:
                        _render(cr, layout, text, x, y, width)
                if flags & 4:
                    cr.rectangle(x, y + 17, width, 1)
                    cr.fill()
                if flags & 8:
                    cr.rectangle(x, y + 10, width, 1)
                    cr.fill()
            lo, hi = self._range(row)
            if hi > lo:
                cr.set_source_rgba(0.35, 0.6, 1, 0.4)
                cr.rectangle(lo * CW, y, (hi - lo) * CW, CH)
                cr.fill()
        if self.cursor:
            x, y = self.cursor[0] * CW, self.cursor[1] * CH
            if self.preedit:
                layout = self.layouts[0]
                layout.set_text(self.preedit, -1)
                width, height = layout.get_pixel_size()
                x = max(0, min(x, self.cols * CW - width))
                y = min(y, self.rows * CH - height)
                _rgb(cr, "#d9e2ef")
                cr.rectangle(x, y, width, height)
                cr.fill()
                _rgb(cr, "#10151e")
                cr.move_to(x, y)
                PangoCairo.show_layout(cr, layout)
            else:
                _rgb(cr, "#84e6ce")
                cr.set_line_width(1)
                cr.rectangle(x + 0.5, y + 0.5, CW - 1, CH - 1)
                cr.stroke()
                if self.has_focus():
                    cr.rectangle(x, y, 2, CH)
                    cr.fill()
        return False
