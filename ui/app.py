import argparse
import time
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GdkPixbuf, GLib, Gtk, Pango

from .document import Document, logical_lines
from .grid import Grid
from .wire import View
from .worker import Worker


def button(text, fn):
    obj = Gtk.Button(label=text, focus_on_click=False)
    obj.connect("clicked", lambda _: fn())
    return obj


def row(parent, name, spacing=10):
    box = Gtk.Box(spacing=spacing, name=name)
    parent.pack_start(box, False, False, 0)
    return box


def text_of(editor):
    buf = editor.get_buffer()
    return buf.get_text(*buf.get_bounds(), False)


class Window(Gtk.Window):
    def __init__(self, path, session, plugin, rich, instance=None):
        super().__init__(title=f"GladTerm · Session {session}")
        self.set_default_size(964, 890)
        self.plugin = plugin
        self.frame = self.worker = None
        self.sending = False
        self.last_handoff = None
        self.handoff = False
        self.rendered = 0
        self.preedit = ""
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, name="base")
        self.add(box)
        self.build_toolbar(box, session)
        self.build_pages(box)
        footer = row(box, "footer")
        self.notice = Gtk.Label(
            name="status", xalign=0, ellipsize=Pango.EllipsizeMode.END
        )
        footer.pack_start(self.notice, True, True, 0)
        self.meter = Gtk.Label(name="meter")
        footer.add(self.meter)
        self.connect("key-press-event", self.key)
        self.view = View(path, session, self.update, self.failed, instance)
        self.connect("destroy", self.quit)
        # X11 window managers can unmap the native surface without hiding
        # the GtkWidget. Follow actual surface events for the poll reader.
        self.connect("unmap-event", lambda *_: self.view.visible.clear())
        self.connect("map-event", lambda *_: self.view.visible.set())
        self.show_all()
        if rich:
            self.enable()
        else:
            self.disable(resume=True)

    def build_toolbar(self, box, session):
        bar = self.bar = row(box, "bar")
        self.review = row(box, "bar")
        self.preview = Gtk.Label(
            xalign=0, selectable=True, wrap=True, wrap_mode=Pango.WrapMode.WORD_CHAR
        )
        draft_scroll = Gtk.ScrolledWindow(
            min_content_height=48, hscrollbar_policy=Gtk.PolicyType.NEVER
        )
        draft_scroll.add(self.preview)
        self.review.pack_start(draft_scroll, True, True, 0)
        self.cancel = button("Cancel", self.disable)
        self.confirm = button("Paste once", self.commit_paste)
        self.confirm.set_can_focus(False)
        self.review.add(self.cancel)
        self.review.add(self.confirm)
        self.reviewing = None
        root = Path(__file__).resolve().parents[1]
        logo = root / "gladterm.svg"
        if not logo.is_file():
            logo = root / "assets/gladterm.svg"
        image = GdkPixbuf.Pixbuf.new_from_file_at_scale(str(logo), 22, 22, True)
        bar.add(Gtk.Image.new_from_pixbuf(image))
        bar.add(Gtk.Label(label="GladTerm", name="brand"))
        bar.pack_start(
            Gtk.Label(label=f" /   PTY  {session:02}", name="tag", xalign=0),
            True,
            True,
            0,
        )
        self.recover = button("Copy draft", self.copy_draft)
        bar.add(self.recover)
        self.raw = button("Terminal", self.disable)
        self.rich = button("Reader", self.enable)
        self.reload = button("Reload", self.enable)
        self.reload.set_tooltip_text(f"Reload trusted local code · {self.plugin}")
        for obj in self.raw, self.rich, self.reload:
            bar.add(obj)

    def build_pages(self, box):
        self.stack = Gtk.Stack(hhomogeneous=False, vhomogeneous=False)
        box.pack_start(self.stack, True, True, 0)
        self.grid = Grid(self.raw_input, lambda n: self.view.send("scroll", delta=n))
        self.grid.connect("paste-rejected", lambda _, message: self.status(message))
        self.grid.set_halign(Gtk.Align.CENTER)
        self.grid.set_valign(Gtk.Align.CENTER)
        viewport = Gtk.ScrolledWindow()
        viewport.add(self.grid)
        self.stack.add_named(viewport, "grid")
        reader = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.stack.add_named(reader, "reader")
        self.document = Document(self.status)
        scroll = Gtk.ScrolledWindow()
        scroll.add(self.document)
        reader.pack_start(scroll, True, True, 0)
        self.composer = Gtk.Box(
            orientation=Gtk.Orientation.VERTICAL, name="composer", spacing=9
        )
        reader.pack_start(self.composer, False, False, 0)
        controls = row(self.composer, "controls")
        controls.add(Gtk.Label(label="Local draft", name="caption"))
        controls.pack_start(
            Gtk.Label(
                label="   /upper  transforms text   ·   Paste adds no Enter",
                xalign=0,
                name="hint",
            ),
            True,
            True,
            0,
        )
        controls.add(button("Quote selection", self.quote))
        self.apply = button("Transform", self.transform)
        controls.add(self.apply)
        self.paste = button("Review paste", self.paste_draft)
        self.paste.set_name("paste")
        controls.add(self.paste)
        self.editor = Gtk.TextView(
            name="draft",
            wrap_mode=Gtk.WrapMode.WORD_CHAR,
            left_margin=12,
            right_margin=12,
            top_margin=10,
            bottom_margin=10,
        )
        self.editor.connect("preedit-changed", self.composing)
        editor_scroll = Gtk.ScrolledWindow(min_content_height=88)
        editor_scroll.add(self.editor)
        self.composer.add(editor_scroll)

    def status(self, message):
        self.notice.set_text(message)
        self.notice.set_tooltip_text(message)

    def quit(self, *_):
        self.view.close()
        if self.worker:
            self.worker.close()
        if Gtk.main_level():
            Gtk.main_quit()

    def key(self, _, event):
        if self.sending:
            return True
        # Fcitx can requeue the original GdkEvent after a newer F6 reached
        # this window. GDK timestamps are unsigned 32-bit milliseconds.
        if self.last_handoff and event.time:
            stamp, started = self.last_handoff
            if (time.monotonic() - started) * 1000 >= 2**31:
                self.last_handoff = None
            elif (event.time - stamp) & 0x80000000:
                return True
        if self.handoff and event.keyval != Gdk.KEY_F6:
            return True
        if event.keyval == Gdk.KEY_F6:
            if self.reviewing or self.handoff or self.worker:
                if event.time and self.external_im():
                    self.last_handoff = (event.time, time.monotonic())
                self.disable(resume=True)
            elif event.state & Gdk.ModifierType.SHIFT_MASK:
                self.input(b"\x1b[17~")
            else:
                self.enable()
            return True
        if event.keyval == Gdk.KEY_F5 and self.worker:
            self.enable()
            return True
        return False

    def raw_input(self, data):
        if self.reviewing or self.handoff:
            return
        expected = (
            self.frame["seq"] if self.frame and data.startswith(b"\x1b[200~") else None
        )
        self.input(data, expected)

    def input(self, data, expected=None):
        if self.sending:
            return
        if len(data) > 128 * 1024:
            self.status("Paste a smaller selection (128 KiB maximum).")
            return
        if expected is None:
            self.view.send("input", data=list(data))
        elif self.view.send(
            "input", data=list(data), expected=expected, accepted=self.accepted
        ):
            self.sending = True
            self.reviewing = None
            self.set_sensitive(False)
            self.status("Waiting for the terminal to accept the paste…")

    def accepted(self):
        if self.sending:
            self.sending = False
            self.set_sensitive(True)
            self.disable(resume=not self.review.get_visible())
            if not self.handoff:
                self.status(
                    "Check the terminal input before pressing Enter. Local draft retained."
                )

    def reset(self):
        self.handoff = False
        self.reviewing = None
        self.review.hide()
        self.preview.set_text("")
        self.bar.show()
        self.grid.set_sensitive(True)
        if self.worker:
            self.worker.close()
            self.document.render([])
        self.worker = None
        self.rendered = 0

    def external_im(self):
        return self.grid.im.get_context_id() in {"fcitx", "fcitx5", "xim", "ibus"}

    def disable(self, error=None, *, resume=False):
        # A mouse click can overtake a key being processed by an external IM.
        changing = self.worker or self.review.get_visible() or self.handoff or error
        self.reset()
        self.handoff = bool(changing and not resume and self.external_im())
        self.recover.set_visible(self.editor.get_buffer().get_char_count() > 0)
        self.stack.set_visible_child_name("grid")
        self.raw.set_name("selected")
        self.rich.set_name("reader")
        self.reload.set_sensitive(False)
        if self.handoff:
            self.grid.set_sensitive(False)
            self.set_focus(None)
            self.status(f"{error or 'Terminal paused.'}  ·  Press F6 to resume.")
        elif error:
            self.status(f"{error}  ·  Click terminal to resume")
            self.set_focus(None)
        else:
            self.status(
                "F6   Reader     ·     Ctrl Shift C / V   Copy / paste     ·     Close window to detach"
            )
            self.grid.grab_focus()

    def failed(self, reason):
        self.sending = False
        self.set_sensitive(True)
        self.disable(reason)

    def enable(self):
        self.reset()
        self.worker = Worker(self.plugin, self.failed)
        self.raw.set_name("terminal")
        self.rich.set_name("selected")
        self.reload.set_sensitive(True)
        self.stack.set_visible_child_name("reader")
        self.document.set_sensitive(False)
        self.composer.hide()
        self.status("Loading " + Path(self.plugin).name)
        if self.frame:
            self.project()

    def update(self, frame):
        self.frame = frame
        self.grid.update_frame(frame)
        self.meter.set_text(
            f"{frame['cols']} × {frame['rows']}   /   {frame['exit'] or 'LIVE'}   {frame['seq']}"
        )
        if self.reviewing:
            self.disable("Screen changed. Reopen Reader to review.")
        if self.worker:
            self.project()

    def project(self):
        frame = self.frame
        if frame["seq"] == self.rendered:
            return
        if set(frame["modes"]) & {
            "alt",
            "mouse_click",
            "mouse_drag",
            "mouse_motion",
        }:
            self.failed("Interactive screen. Use Terminal.")
        elif not self.worker.busy:
            self.worker.request(
                {"kind": "screen", "lines": logical_lines(frame)},
                lambda result: self.display(frame, result),
            )

    def display(self, frame, result):
        try:
            if type(result["readonly"]) is not bool:
                raise ValueError("Expected readonly flag")
            self.document.render(result["blocks"])
        except (ValueError, KeyError, TypeError, AttributeError) as e:
            self.failed(f"Invalid extension result ({e}). Fix and reopen Reader.")
            return
        self.rendered = frame["seq"]
        self.document.set_sensitive(True)
        locked = (
            result["readonly"]
            or frame["exit"]
            or frame["offset"]
            or "bracketed" not in frame["modes"]
        )
        self.composer.set_visible(not locked)
        self.recover.set_visible(
            bool(locked) and self.editor.get_buffer().get_char_count() > 0
        )
        self.status(
            "Read only   ·   F6 to interact in Terminal"
            if locked
            else "F6   Terminal     ·     F5   Reload     ·     Draft stays local until pasted"
        )
        self.project()

    def composing(self, _, text):
        self.preedit = text

    def copy_draft(self):
        Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).set_text(text_of(self.editor), -1)
        if self.worker:
            self.status("Copied local draft. Terminal input unchanged.")

    def quote(self):
        text = self.document.selection()
        if not text:
            self.status("Select visible text in Reader first.")
            return
        self.editor.get_buffer().insert_at_cursor(
            "\n".join("> " + s for s in text.splitlines()) + "\n"
        )
        self.editor.grab_focus()

    def ready(self):
        if self.preedit:
            self.status("Finish composing or press Escape first.")
        elif self.frame["seq"] != self.rendered or self.worker.busy:
            self.status("Wait for a stable screen and review it.")
        elif not text_of(self.editor):
            self.status("Type a draft first.")
        else:
            return True
        return False

    def transform(self):
        if self.ready():
            draft = text_of(self.editor)
            self.worker.request(
                {"kind": "draft", "text": draft},
                lambda result: self.transformed(draft, result),
            )

    def transformed(self, draft, result):
        text = result.get("text")
        if not isinstance(text, str) or "\0" in text:
            self.failed("Invalid draft. Check the plugin.")
            return
        if text_of(self.editor) == draft and not self.preedit:
            self.editor.get_buffer().set_text(text)
            self.status("Transformed locally. Review before pasting.")
        self.project()

    def paste_draft(self):
        if not self.ready():
            return
        draft = text_of(self.editor)
        if not draft.isprintable():
            self.status(
                "Use one printable line. Newlines and control characters are blocked."
            )
            return
        if len(draft.encode()) > 8192:
            self.status("Shorten the draft to 8 KiB before pasting.")
            return
        seq = self.rendered
        self.reset()
        self.reviewing = (seq, draft)
        self.bar.hide()
        self.recover.set_visible(self.editor.get_buffer().get_char_count() > 0)
        self.stack.set_visible_child_name("grid")
        self.grid.set_sensitive(False)
        self.preview.set_text(draft)
        self.review.show()
        self.cancel.grab_focus()
        self.status(
            "Check the prompt. Paste only into a text editor. No Enter is added."
        )

    def commit_paste(self):
        if self.reviewing:
            seq, draft = self.reviewing
            self.input(b"\x1b[200~" + draft.encode() + b"\x1b[201~", seq)


def run(path, session, plugin, rich, instance=None):
    GLib.set_prgname("gladterm")
    Gdk.set_program_class("gladterm")
    css = Gtk.CssProvider()
    css.load_from_path(str(Path(__file__).with_name("style.css")))
    Gtk.StyleContext.add_provider_for_screen(
        Gdk.Screen.get_default(), css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
    )
    win = Window(path, session, plugin, rich, instance)
    win.present()
    Gtk.main()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("socket")
    parser.add_argument("session", type=int)
    parser.add_argument("--instance")
    parser.add_argument("--plugin", default="plugins/lens.py")
    parser.add_argument("--rich", action="store_true")
    args = parser.parse_args()
    try:
        run(args.socket, args.session, args.plugin, args.rich, args.instance)
    except (OSError, ValueError) as error:
        parser.exit(1, f"Cannot open session {args.session}. {error}\n")
