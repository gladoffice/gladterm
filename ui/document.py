"""Read-only flow layout. Source offsets in an extension block count Unicode scalars."""

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, Pango

STYLES = {
    "title": {
        "size_points": 22,
        "weight": 700,
        "foreground": "#f2f6ff",
        "pixels_below_lines": 10,
    },
    "label": {
        "size_points": 10,
        "weight": 700,
        "foreground": "#92a8c7",
        "letter_spacing": 1500,
        "pixels_above_lines": 16,
        "pixels_below_lines": 8,
    },
    "body": {"foreground": "#d0dbe9"},
    "accent": {
        "foreground": "#70e3bf",
        "weight": 700,
        "paragraph_background": "#193831",
    },
    "added": {
        "foreground": "#94e9c2",
        "paragraph_background": "#153630",
        "family": "monospace",
    },
    "removed": {
        "foreground": "#ffacb3",
        "paragraph_background": "#38232e",
        "family": "monospace",
    },
    "code": {"foreground": "#b6c8e3", "family": "monospace", "size_points": 11},
}


def logical_lines(frame):
    result, current = [], []
    wraps = set(frame["wraps"])
    for row, runs in enumerate(frame["lines"]):
        current.extend(run[1] for run in runs)
        if row not in wraps:
            result.append("".join(current))
            current.clear()
    if current:
        result.append("".join(current))
    return result


def validate(blocks):
    """Validate a complete extension result before touching the visible buffer."""
    if not isinstance(blocks, list) or len(blocks) > 200:
        raise ValueError("Expected up to 200 paragraphs")
    size = buttons = 0
    for block in blocks:
        text = block["text"]
        size += len(text)
        if not isinstance(text, str) or size > 65536 or block["style"] not in STYLES:
            raise ValueError("Invalid text, style or document size")
        if any(ch in text for ch in ("\0", "\r", "\n", "\u2029")):
            raise ValueError("Supply one paragraph per block")
        pos = 0
        for start, end in block.get("links", []):
            buttons += 1
            if (
                type(start) is not int
                or type(end) is not int
                or not pos <= start < end <= len(text)
                or buttons > 64
            ):
                raise ValueError("Invalid copy range or too many buttons")
            pos = end


class Document(Gtk.TextView):
    def __init__(self, status):
        super().__init__(
            editable=False,
            cursor_visible=False,
            wrap_mode=Gtk.WrapMode.WORD_CHAR,
            left_margin=36,
            right_margin=36,
            top_margin=22,
            bottom_margin=20,
            pixels_above_lines=6,
            pixels_below_lines=6,
        )
        self.set_name("document")
        self.status = status
        self.last = None

    def render(self, blocks):
        if blocks == self.last and self.last is not None:
            return
        validate(blocks)
        if not self.patch_text(blocks):
            self.rebuild(blocks)
        self.last = blocks

    def patch_text(self, blocks):
        """One block per buffer paragraph. Preserve anchors outside edits."""
        if self.last is None or len(blocks) != len(self.last):
            return False
        changes = [i for i, block in enumerate(blocks) if block != self.last[i]]
        if any(blocks[i].get("links") or self.last[i].get("links") for i in changes):
            return False
        buf = self.get_buffer()
        for i in changes:
            start = buf.get_iter_at_line(i)
            end = start.copy()
            if not end.ends_line():
                end.forward_to_line_end()
            buf.delete(start, end)
            buf.insert_with_tags_by_name(start, blocks[i]["text"], blocks[i]["style"])
        return True

    def rebuild(self, blocks):
        buffer = Gtk.TextBuffer()
        for style, attrs in STYLES.items():
            buffer.create_tag(style, **attrs)
        buffer.create_tag(
            "link", foreground="#82baff", underline=Pango.Underline.SINGLE
        )
        buttons = []
        for index, block in enumerate(blocks):
            text, style = block["text"], block["style"]
            if index:
                buffer.insert(buffer.get_end_iter(), "\n")
            pos = 0
            for start, end in block.get("links", []):
                buffer.insert_with_tags_by_name(
                    buffer.get_end_iter(), text[pos:start], style
                )
                buffer.insert_with_tags_by_name(
                    buffer.get_end_iter(), text[start:end], style, "link"
                )
                anchor = buffer.create_child_anchor(buffer.get_end_iter())
                buttons.append((anchor, text[start:end]))
                pos = end
            buffer.insert_with_tags_by_name(buffer.get_end_iter(), text[pos:], style)
        self.set_buffer(buffer)
        for anchor, value in buttons:
            button = Gtk.Button(label="Copy", name="inline")
            button.set_tooltip_text(value)
            button.connect("clicked", self.copy, value)
            self.add_child_at_anchor(button, anchor)
            button.show()

    def copy(self, _, value):
        from gi.repository import Gdk

        Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).set_text(value, -1)
        self.status("Copied visible text to clipboard")

    def selection(self):
        buf = self.get_buffer()
        bounds = buf.get_selection_bounds()
        return buf.get_text(*bounds, False) if bounds else ""
