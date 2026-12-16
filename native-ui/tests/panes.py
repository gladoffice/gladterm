"""Drive nested PTYs, restore the split layout and dock a real Yazi under X11."""

import os
import shutil
import subprocess as sp
import unittest
from contextlib import closing
from pathlib import Path
from time import sleep

from crash import shell, window
from flow import CLI, SOCKET, Connection, capture, click, count, reader, wait, x
from launch_menu import hover_plus
from selection import copied
from sessions import close_window
from workspace import send, title

from tests.test_daemon import visible


def drag(x1, y1, x2, y2):
    x(
        "mousemove",
        x1,
        y1,
        "mousedown",
        1,
        "sleep",
        0.1,
        "mousemove",
        x2,
        y2,
        "sleep",
        0.15,
        "mouseup",
        1,
        "mousemove",
        1200,
        980,
    )


class Panes(unittest.TestCase):
    def setUp(self):
        if not os.getenv("GLADTERM_NATIVE_TEST"):
            self.fail("Use native-ui/tests/run.sh")
        project = Path.home() / self._testMethodName
        (Path.home() / ".bashrc").write_text("PS1='$ '\n")
        (project / "src").mkdir(parents=True)
        (project / "src/main.rs").write_text('fn main() { println!("GladTerm"); }\n')
        (project / "README.md").write_text("# GladTerm\n")
        daemon = self.enterContext(
            sp.Popen(
                [*CLI, "serve", "--engine", os.environ["GLADTERM_ENGINE"]],
                cwd=project,
                env={**os.environ, "SHELL": "/bin/bash", "PS1": "$ "},
            )
        )
        self.addCleanup(daemon.terminate)
        wait("private daemon", Path(SOCKET).is_socket)
        self.api = self.enterContext(closing(Connection(SOCKET)))
        shell(self.api)

    def frame(self, i):
        return self.api.call("poll", id=i, after=0, wait=0)

    def size(self, i):
        f = self.frame(i)
        return f["cols"], f["rows"]

    def output(self, i):
        return visible(self.frame(i))

    def test_split_zoom_restore_and_balance(self):
        with window(1) as wid:
            title(wid, "Session 1")
            send("n=14")
            hover_plus()
            x("mousemove", 224, 123, "click", 1)  # Split right
            click(224, 73)  # Explicit sockets only offer the host shell.
            title(wid, "Session 2")
            wait("two grids", lambda: self.size(1) == self.size(2) == (47, 40))
            send("n=7")
            drag(470, 200, 555, 200)
            wait("uneven split", lambda: self.size(2) == (38, 40))
            x("key", "ctrl+shift+z")
            wait("zoomed shell", lambda: self.size(2) == (100, 40))
            self.assertEqual(self.size(1), (56, 40))
            send("echo $((n*9))")
            wait("same foreground Bash", lambda: "\n63\n" in self.output(2))
            self.assertNotIn("63", self.output(1))
            x("key", "ctrl+shift+z")
            wait("restored ratio", lambda: self.size(2) == (38, 40))
            x("mousemove", 555, 200, "click", "--repeat", 2, "--delay", 55, 1)
            wait("balanced", lambda: self.size(1) == self.size(2) == (47, 40))
            hover_plus()
            x("mousemove", 304, 123, "click", 1)  # Split below
            click(224, 73)
            title(wid, "Session 3")
            wait("nested split", lambda: self.size(2) == self.size(3) == (47, 18))
            x("key", "ctrl+shift+z")
            wait("zoomed third pane", lambda: self.size(3) == (100, 40))
            x("key", "ctrl+shift+l")
            title(wid, "Layout")
            x("key", "n")
            title(wid, "Session 1")
            wait("all panes back", lambda: self.size(3) == (47, 18))
            send("echo $((n*8))")
            wait("focus back in first Bash", lambda: "\n112\n" in self.output(1))
            click(720, 600)
            title(wid, "Session 3")
            send(r"printf '\e[48;2;240;54;74m      \e[0m\n'")
            wait(
                "previously zoomed pane draws new output",
                lambda: count((240, 54, 74), (480, 470, 920, 820)) > 200,
            )
            self.assertEqual(len(self.api.call("list")["sessions"]), 3)

    def test_nested_split(self):
        with window(1) as wid:
            title(wid, "Session 1")
            send("ls -1")
            x("key", "ctrl+shift+Right")
            title(wid, "Session 2")
            wait("two grids", lambda: self.size(1) == self.size(2) == (47, 40))
            send("n=14; echo $((n*3))")
            wait("second shell", lambda: "\n42\n" in self.output(2))
            x("key", "ctrl+shift+Down")
            title(wid, "Session 3")
            wait("nested grids", lambda: self.size(2) == self.size(3) == (47, 18))
            send("clear; cat src/main.rs")
            wait("third grid", lambda: "GladTerm" in self.output(3))
            self.assertNotIn("GladTerm", self.output(1))
            self.assertNotIn("42", self.output(3))
            sleep(0.25)
            x("mousemove", 721, 484, "click", "--repeat", 2, "--delay", 55, 1)
            copied("GladTerm")
            click(80, 130)
            title(wid, "Session 1")
            wait(
                "left shell has the focus outline",
                lambda: count((56, 189, 248), (465, 135, 468, 700)) > 500,
            )
            drag(470, 211, 555, 211)
            wait(
                "split divider",
                lambda: self.size(1) == (56, 40) and self.size(3) == (38, 18),
            )
            x("key", "ctrl+shift+space")
            title(wid, "Session 2")
            send("echo $((n*4))")
            wait("targeted input", lambda: "\n56\n" in self.output(2))
            capture("panes")
            x("key", "F6")
            wait(
                "narrow reader",
                lambda: reader() and count((56, 189, 248), (560, 210, 939, 369)) > 350,
            )
            x("type", "local ")
            x("key", "ctrl+shift+space")
            title(wid, "Session 3")
            x("key", "ctrl+shift+space")
            title(wid, "Session 1")
            x("key", "ctrl+shift+space")
            title(wid, "Session 2")
            x("type", "draft")
            x("key", "ctrl+a", "ctrl+c")
            wait(
                "local draft",
                lambda: (
                    sp.check_output(["xclip", "-selection", "clipboard", "-o"])
                    == b"local draft"
                ),
            )
            self.assertNotIn("local draft", self.output(2))
            x("key", "BackSpace", "F6")
            wait("back to PTY", lambda: not reader())
            x("key", "ctrl+shift+t")
            title(wid, "Session 4")
            wait("new tab", lambda: self.size(4) == (100, 40))
            x("key", "ctrl+Page_Up")
            title(wid, "Session 2")
            close_window(wid)
            wait(
                "detached",
                lambda: (
                    not any(s["controlled"] for s in self.api.call("list")["sessions"])
                ),
            )
        with window() as wid:
            title(wid, "Sessions")
            x("key", "r")
            title(wid, "Session 2")
            x("key", "ctrl+shift+space")
            title(wid, "Session 3")
            x("key", "ctrl+shift+w")
            title(wid, "Session 1")
            wait("collapse nested split", lambda: self.size(2) == (38, 40))
            x("key", "ctrl+shift+w")
            title(wid, "Session 2")
            wait("one grid", lambda: self.size(2) == (100, 40))

    @unittest.skipUnless(shutil.which("yazi"), "install the unmodified yazi executable")
    def test_restore_missing_active_tab_keeps_yazi_hidden(self):
        with window(1) as wid:
            title(wid, "Session 1")
            x("key", "ctrl+shift+l")
            title(wid, "Layout")
            x("key", "y")
            title(wid, "Session 2")
            wait("Yazi", lambda: "alt" in self.frame(2)["modes"])
            x("key", "ctrl+shift+b")
            title(wid, "Session 1")
            x("key", "ctrl+shift+t")
            title(wid, "Session 3")
            x("key", "ctrl+Page_Up")
            title(wid, "Session 1")
            close_window(wid)
            wait(
                "detached",
                lambda: (
                    not any(s["controlled"] for s in self.api.call("list")["sessions"])
                ),
            )
        self.api.call("close", id=1)
        with window() as wid:
            title(wid, "Sessions")
            x("key", "r")
            title(wid, "Session 3")
            wait("full-width shell", lambda: self.size(3) == (100, 40))
            send("echo $((7*13))")
            wait("input reached the surviving tab", lambda: "\n91\n" in self.output(3))
            x("key", "ctrl+shift+b")
            wait("restored dock", lambda: self.size(3)[0] < 70)
            x("key", "ctrl+shift+space")
            title(wid, "Session 2")

    @unittest.skipUnless(shutil.which("yazi"), "install the unmodified yazi executable")
    def test_yazi(self):
        with window(1) as wid:
            title(wid, "Session 1")
            x("key", "ctrl+shift+l")
            title(wid, "Layout")
            x("key", "y")
            title(wid, "Session 2")
            wait(
                "Yazi",
                lambda: "alt" in self.frame(2)["modes"] and "src" in self.output(2),
            )
            before = self.size(2)
            # Drag the grip on the initial 360px Yazi dock, independent of theme.
            drag(363, 459, 395, 459)
            wait("wider Yazi", lambda: self.size(2)[0] > before[0])
            x("key", "l")
            wait("enter src", lambda: "main.rs" in self.output(2))
            x("mousemove", 398, 459, "click", "--repeat", 2, "--delay", 55, 1)
            wait(
                "reset width with Yazi still in src",
                lambda: self.size(2) == before and "main.rs" in self.output(2),
            )
            click(580, 170)
            title(wid, "Session 1")
            send("ls -R")
            wait("project", lambda: "main.rs" in self.output(1))
            x("key", "ctrl+shift+t")
            title(wid, "Session 3")
            wait("Yazi across tabs", lambda: self.size(3) == self.size(1))
            x("key", "ctrl+shift+space")
            title(wid, "Session 2")
            x("key", "ctrl+shift+b")
            title(wid, "Session 3")
            wait("hidden", lambda: self.size(3) == (100, 40))
            x("key", "ctrl+Page_Up")
            title(wid, "Session 1")
            x("key", "ctrl+shift+b")
            wait(
                "same dock",
                lambda: self.size(1)[0] < 70 and "main.rs" in self.output(2),
            )
            capture("yazi-dock")
            click(295, 68)
            wait("bottom", lambda: self.size(2)[0] == 100 and self.size(1)[1] < 30)
            x("key", "ctrl+shift+j")
            wait("bottom hidden", lambda: self.size(1) == (100, 40))
            x("key", "ctrl+shift+j")
            wait(
                "bottom restored",
                lambda: self.size(2)[0] == 100 and self.size(1)[1] < 30,
            )
            self.assertEqual(len(self.api.call("list")["sessions"]), 3)
            close_window(wid)
            wait(
                "detached",
                lambda: (
                    not any(s["controlled"] for s in self.api.call("list")["sessions"])
                ),
            )
        with window() as wid:
            title(wid, "Sessions")
            x("key", "r")
            title(wid, "Session 1")
            x("key", "ctrl+shift+space")
            title(wid, "Session 2")
            x("key", "h")
            wait(
                "reopened at bottom",
                lambda: "README.md" in self.output(2) and self.size(2)[1] < 12,
            )
            x("key", "q")
            wait("quit Yazi", lambda: self.frame(2)["exit"])
            x("type", "afterquit")
            self.assertNotIn("afterquit", self.output(1))
            x("key", "ctrl+shift+l")
            title(wid, "Layout")
            x("key", "y")
            title(wid, "Session 4")
            wait(
                "new Yazi",
                lambda: "alt" in self.frame(4)["modes"] and self.size(4)[1] < 12,
            )
            self.assertEqual(
                {s["id"] for s in self.api.call("list")["sessions"]}, {1, 3, 4}
            )


if __name__ == "__main__":
    unittest.main(verbosity=2)
