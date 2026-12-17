"""Churn the integrated Reader on a private Xvfb display, including CLIPBOARD."""

import gc
import os
import time
import weakref

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk

from plugins.lens import handle
from research.layout.anchors import pss_kib, settle
from ui.document import Document


def main():
    window = Gtk.Window()
    window.set_default_size(720, 480)
    view = Document(window.set_title)
    window.add(view)
    window.show_all()
    settle()
    clipboard = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
    first = None
    start = time.process_time_ns()
    for i in range(1, 1001):
        links = [f"https://example.org/{i}/{n}" for n in range(3)]
        lines = [f"中e\u0301👩‍💻 \ufffc {url} tail" for url in links]
        view.render(handle({"kind": "screen", "lines": lines})["blocks"])
        while Gtk.events_pending():
            Gtk.main_iteration()
        assert len(view.get_children()) == len(lines)
        if i == 1:
            first = weakref.ref(view.get_children()[0])
        if i in (1, 100, 500, 1000):
            buf = view.get_buffer()
            buf.select_range(*buf.get_bounds())
            assert view.selection() == "\n".join(lines)
            view.get_children()[0].clicked()
            assert clipboard.wait_for_text() in links
            del buf
            gc.collect()
            if i > 1:
                assert first() is None
            print(f"{i:4d} frames: {pss_kib():6d} KiB PSS", flush=True)
    view.render([])
    gc.collect()
    settle()
    assert not view.get_children()
    print(
        f"after clear: {pss_kib():6d} KiB PSS, {(time.process_time_ns() - start) / 1e9:.2f} CPU s"
    )
    window.destroy()


if __name__ == "__main__":
    if os.getenv("GRID_X11_TEST") != "1":
        raise SystemExit("Set GRID_X11_TEST=1 under a dedicated Xvfb only")
    main()
