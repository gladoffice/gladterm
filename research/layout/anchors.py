"""Measure GTK 3 text-child anchors in a private Xvfb server, one fresh process per case."""

import gc
import os
import subprocess
import sys
import time
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk


def pss_kib():
    for line in Path("/proc/self/smaps_rollup").read_text().splitlines():
        if line.startswith("Pss:"):
            return int(line.split()[1])
    raise RuntimeError("Linux smaps_rollup required")


def settle():
    # Allow GTK to allocate children, update the visible layout, and render to X.
    deadline = time.monotonic() + 0.1
    while True:
        while Gtk.events_pending():
            Gtk.main_iteration()
        if time.monotonic() >= deadline:
            return
        time.sleep(0.005)


def sample(count, mode):
    buttons = {
        "plain": 0,
        "buttons": count,
        "top30": 30,
        "stage30": 30,
        "stage": count,
    }[mode]
    staged = mode in ("stage", "stage30")
    win = Gtk.Window()
    win.set_default_size(720, 480)
    scroll = Gtk.ScrolledWindow()
    text = Gtk.TextView(editable=False, wrap_mode=Gtk.WrapMode.WORD_CHAR)
    scroll.add(text)
    win.add(scroll)
    buf = text.get_buffer()
    win.show_all()
    settle()
    before = pss_kib()
    started = time.process_time_ns()

    def attach(anchor):
        button = Gtk.Button(label="Copy")
        text.add_child_at_anchor(button, anchor)
        button.show()

    first = None
    deferred = []
    if staged:
        buf = Gtk.TextBuffer()
    for i in range(count):
        buf.insert(
            buf.get_end_iter(), f"{i:04d} \ufffc中文 https://example.org/{i:04d}"
        )
        if i < buttons:
            anchor = buf.create_child_anchor(buf.get_end_iter())
            if staged:
                deferred.append(anchor)
            else:
                attach(anchor)
            if i == 0:
                first = anchor
        buf.insert(buf.get_end_iter(), " tail\n")
    if deferred:
        text.set_buffer(buf)
        for anchor in deferred:
            attach(anchor)
        deferred.clear()
    settle()
    cpu_ms = (time.process_time_ns() - started) / 1e6
    loaded = pss_kib()
    if buttons:
        assert len(text.get_children()) == buttons
        literal = buf.get_iter_at_offset(5)
        assert literal.get_char() == "\ufffc" and literal.get_child_anchor() is None
        pos = buf.get_iter_at_child_anchor(first)
        assert pos.get_char() == "\ufffc" and pos.get_child_anchor() == first
        trailing = pos.copy()
        trailing.forward_char()
        left = text.get_iter_location(pos)
        right = text.get_iter_location(trailing)
        assert right.x - left.x == first.get_widgets()[0].get_allocated_width()
    buf.select_range(*buf.get_bounds())
    copied = buf.get_text(*buf.get_selection_bounds(), False)
    assert copied.startswith("0000 \ufffc中文 https://example.org/0000 tail\n")
    assert copied.count("\ufffc") == count
    del copied
    buf.set_text("")
    gc.collect()
    settle()
    if buttons:
        assert first.get_deleted() and not text.get_children()
    print(
        f"{count:>5} {mode:7} {cpu_ms:8.1f} "
        f"{loaded - before:>9} {pss_kib() - before:>9}",
        flush=True,
    )
    win.destroy()


if __name__ == "__main__":
    if len(sys.argv) > 1:
        sample(int(sys.argv[1]), sys.argv[2])
    else:
        print(" rows variant   CPU ms  ΔPSS KiB post-clear KiB", flush=True)
        for size in (30, 300, 1500):
            modes = ("plain", "buttons", "stage")
            if size > 30:
                modes += ("top30", "stage30")
            for mode in modes:
                subprocess.run(
                    [sys.executable, __file__, str(size), mode],
                    check=True,
                    env=dict(os.environ, GTK_THEME="Adwaita", GDK_BACKEND="x11"),
                )
