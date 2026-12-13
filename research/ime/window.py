"""Focus transfer and paste while composing in the actual GladTerm window."""

from research.ime.check import Gdk, Gtk, activate, command, isolated_daemon, key, pump
from ui.app import Window, text_of


def click(window, target):
    x, y = target.translate_coordinates(window, 0, 0)
    x += target.get_allocated_width() // 2
    y += target.get_allocated_height() // 2
    command("xdotool", "mousemove", str(x), str(y), "click", "1")
    pump(0.35)


def check_window(client, socket):
    sid = client.call(
        op="spawn",
        cols=100,
        rows=40,
        argv=[
            "/usr/bin/python3",
            "-c",
            r"""
import os
import tty
tty.setraw(0)
os.write(1, b'\x1b[?2004hready\r\n')
while data := os.read(0, 256):
    os.write(1, data.hex().encode() + b'\r\n')
""",
        ],
    )["id"]
    client.see(sid, "ready")
    win = Window(str(socket), sid, "plugins/lens.py", False)
    pump(0.3)
    command(
        "xdotool",
        "windowfocus",
        command("xdotool", "search", "--name", f"^GladTerm · Session {sid}$"),
    )

    def received():
        frame = client.poll(sid)
        rows = ["".join(run[1] for run in row) for row in frame["lines"]]
        return bytes.fromhex("".join(rows[1:]))

    def enter_reader():
        key("F6")
        for _ in range(30):
            if win.editor.get_mapped():
                break
            pump(0.05)
        assert win.editor.get_mapped(), win.notice.get_text()
        assert not win.grid.has_focus()

    activate(win.grid)
    key(*"nihao")
    assert win.grid.preedit
    Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD).set_text("example paste", -1)
    key("ctrl+shift+v")
    print("Grid paste", win.notice.get_text())
    assert "Escape" in win.notice.get_text() and win.grid.preedit and not received()
    enter_reader()
    assert not win.grid.preedit and not received()
    click(win, win.editor)
    activate(win.editor)
    key(*"nihao")
    assert win.preedit
    key("space")
    assert text_of(win.editor) == "你好" and not win.preedit and not received()
    key(*"nihao")
    assert win.preedit
    for target in (win.paste, win.apply):
        click(win, target)
        print(target.get_label(), win.notice.get_text())
        assert win.editor.has_focus() and win.preedit and text_of(win.editor) == "你好"
        assert not received()
    key("F6")
    assert win.grid.has_focus() and not received()
    enter_reader()
    draft = text_of(win.editor)
    print("Draft after F6 round trip", repr(draft))
    assert draft.startswith("你好") and not received()
    click(win, win.paste)
    assert win.cancel.has_focus() and draft in win.preview.get_text()
    assert not received()
    key("Return")
    assert win.grid.has_focus() and not received()
    enter_reader()
    click(win, win.paste)
    assert win.confirm.get_mapped() and not received()
    click(win, win.confirm)
    data = received()
    print("PTY after confirmation", repr(data))
    assert data == b"\x1b[200~" + draft.encode() + b"\x1b[201~"
    client.call(op="close", id=sid)
    win.view.close()
    win.reset()


if __name__ == "__main__":
    with isolated_daemon() as (client, socket):
        check_window(client, socket)
