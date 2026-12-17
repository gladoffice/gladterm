import argparse
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, GdkPixbuf, GLib, Gtk, Pango

from .grid import Grid
from .wire import View


def row(parent, name, spacing=10):
    box = Gtk.Box(spacing=spacing, name=name)
    parent.pack_start(box, False, False, 0)
    return box


class Window(Gtk.Window):
    def __init__(self, path, session, instance=None):
        super().__init__(title=f"GladTerm · Session {session}")
        self.set_default_size(964, 890)
        self.frame = None
        self.sending = False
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
        self.view = View(path, session, self.update, self.failed, instance)
        self.connect("destroy", self.quit)
        # X11 window managers can unmap the native surface without hiding
        # the GtkWidget. Follow actual surface events for the poll reader.
        self.connect("unmap-event", lambda *_: self.view.visible.clear())
        self.connect("map-event", lambda *_: self.view.visible.set())
        self.show_all()
        self.grid.grab_focus()
        self.status("Ctrl Shift C / V   Copy / paste     ·     Close window to detach")

    def build_toolbar(self, box, session):
        bar = self.bar = row(box, "bar")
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
    def status(self, message):
        self.notice.set_text(message)
        self.notice.set_tooltip_text(message)

    def quit(self, *_):
        self.view.close()
        if Gtk.main_level():
            Gtk.main_quit()

    def raw_input(self, data):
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
            self.set_sensitive(False)
            self.status("Waiting for the terminal to accept the paste…")

    def accepted(self):
        if self.sending:
            self.sending = False
            self.set_sensitive(True)
            self.grid.grab_focus()
            self.status("Check terminal input before pressing Enter.")

    def failed(self, reason):
        self.sending = False
        self.set_sensitive(True)
        self.set_focus(None)
        self.status(f"{reason}  ·  Click terminal to resume")

    def update(self, frame):
        self.frame = frame
        self.grid.update_frame(frame)
        self.meter.set_text(
            f"{frame['cols']} × {frame['rows']}   /   {frame['exit'] or 'LIVE'}   {frame['seq']}"
        )
def run(path, session, instance=None):
    GLib.set_prgname("gladterm")
    Gdk.set_program_class("gladterm")
    css = Gtk.CssProvider()
    css.load_from_path(str(Path(__file__).with_name("style.css")))
    Gtk.StyleContext.add_provider_for_screen(
        Gdk.Screen.get_default(), css, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
    )
    win = Window(path, session, instance)
    win.present()
    Gtk.main()


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("socket")
    parser.add_argument("session", type=int)
    parser.add_argument("--instance")
    args = parser.parse_args()
    try:
        run(args.socket, args.session, args.instance)
    except (OSError, ValueError) as error:
        parser.exit(1, f"Cannot open session {args.session}. {error}\n")
