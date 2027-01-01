"""Drive nested PTYs and restore the split layout under X11."""

import json
import os
import signal
import subprocess as sp
import unittest
from contextlib import chdir, closing
from pathlib import Path
from time import sleep

import classic
from builtin_views import open_files, open_row, src_folder, text_at
from closing import review_ready
from crash import serve, shell, window
from editor import check_draft, check_kept_draft, keys
from flow import (
    CLI,
    ROOT,
    SOCKET,
    Connection,
    at_rest,
    capture,
    child_window,
    click,
    count,
    dividers,
    drag,
    drag_to_new_window,
    pick,
    screen,
    visible_windows,
    wait,
    widen_sessions,
    x,
)
from hosts import local_service
from launch_menu import hover_panes, hover_plus
from selection import copied
from sessions import close_window
from workspace import palette, send, title, welcome

from tests.processes import wait_for_service
from tests.test_daemon import visible


def new_terminal_window(wid, name):
    hover_plus()
    click(344, 122)
    click(244, 73)
    return child_window(wid, name)


def choose_editor(row):
    """Choose where Files opens its files. The menu covers the line at its right."""
    at_rest((116, 56, 262, 440))  # Another menu can still be closing.
    lines = dividers()
    click(167, 103)
    wait("menu of editors", lambda: dividers() != lines)
    click(186, row)
    wait("menu closed", lambda: dividers() == lines)


class Panes(unittest.TestCase):
    def setUp(self):
        if not os.getenv("GLADTERM_NATIVE_TEST"):
            self.fail("Use native-ui/tests/run.sh")
        # These drag coordinates and split ratios use 10 × 20 px terminal cells.
        config = Path.home() / ".config/gladterm/settings.json"
        config.parent.mkdir(parents=True, exist_ok=True)
        config.write_text(
            '{"font_size":16,"bar_size":16,"close_window":"keep","close_tab":"keep"}'
        )
        self.addCleanup(config.unlink, missing_ok=True)
        project = Path.home() / self._testMethodName
        state = Path.home() / "state" / self._testMethodName
        os.environ["XDG_STATE_HOME"] = str(state)
        self.saved = state / "gladterm/last-window.json"
        (Path.home() / ".bashrc").write_text("PS1='$ '\n")
        (project / "src").mkdir(parents=True)
        (project / "src/main.rs").write_text('fn main() { println!("GladTerm"); }\n')
        (project / "README.md").write_text("# GladTerm\n")
        self.enterContext(chdir(project))
        daemon = self.enterContext(
            sp.Popen(
                [*CLI, "serve", "--engine", os.environ["GLADTERM_ENGINE"]],
                env={**os.environ, "SHELL": "/bin/bash", "PS1": "$ "},
            )
        )
        self.daemon = daemon
        self.addCleanup(daemon.terminate)
        wait_for_service(daemon, SOCKET)
        self.api = self.enterContext(closing(Connection(SOCKET)))
        shell(self.api)

    def frame(self, i):
        return self.api.call("poll", id=i, after=0, wait=0)

    def size(self, i):
        f = self.frame(i)
        return f["cols"], f["rows"]

    def output(self, i):
        return visible(self.frame(i))

    def two_windows(self, wid, child=None):
        child = child or new_terminal_window(wid, "Session 2")
        x(
            "windowsize",
            wid,
            740,
            700,
            "windowsize",
            child,
            740,
            700,
            "windowmove",
            child,
            810,
            0,
        )
        wait(
            "two separate workspaces", lambda: self.size(1)[0] == self.size(2)[0] == 70
        )
        return child

    def test_drag_between_existing_windows_keeps_both_shells(self):
        with window(1) as wid:
            title(wid, "Session 1")
            child = self.two_windows(wid)
            send("n=14")
            keys("ctrl+shift+t")  # Keep the window open when its first tab leaves.
            title(child, "Session 3")
            x(
                "mousemove",
                913,
                26,
                "mousedown",
                1,
                "mousemove",
                900,
                40,
                "sleep",
                0.15,
                "mousemove",
                779,
                360,
                "sleep",
                0.1,
                "mousemove",
                650,
                360,
                "sleep",
                0.2,
            )
            capture("incoming")
            x("key", "Escape", "mouseup", 1)
            self.assertEqual(self.size(1)[0], 70)
            self.assertEqual(self.size(2)[0], 70)
            drag(913, 26, 665, 320)
            wait(
                "two original shells side by side",
                lambda: self.size(1)[0] == self.size(2)[0] < 36,
            )
            self.assertEqual(x("getwindowname", child), "GladTerm · Session 3")
            x("windowfocus", wid)
            send("echo $((n*9))")
            wait("same PTY after the move", lambda: "\n126\n" in self.output(2))
            drag(413, 68, 1085, 350)
            wait(
                "pane moved back to the other window",
                lambda: self.size(1)[0] == self.size(2)[0] == 70,
            )
            x("windowfocus", child)
            title(child, "Session 2")
            x("windowfocus", wid)
            palette(wid, "pane.split_right", "Session 4")
            # The title changes before the split is painted.
            wait(
                "painted split", lambda: count(classic.PANEL, (200, 56, 340, 82)) > 3000
            )
            drag(106, 26, 1080, 26)
            wait(
                "group moved to other tab strip and its empty window closed",
                lambda: visible_windows(child) == [child],
            )
            x("windowfocus", child)
            title(child, "Session 4")
            keys("ctrl+shift+space")
            title(child, "Session 1")
            keys("ctrl+alt+1")
            title(child, "Session 2")
            self.assertEqual(len(self.api.call("list")["sessions"]), 4)

    def test_last_tab_after_a_drop_before_the_active_tab(self):
        with window(1) as wid:
            title(wid, "Session 1")
            child = self.two_windows(wid)
            for sid in (3, 4):
                keys("ctrl+shift+t")
                title(child, f"Session {sid}")
            keys("ctrl+alt+2")
            title(child, "Session 3")
            drag(106, 26, 875, 26)
            wait("empty window closed", lambda: visible_windows(child) == [child])
            x("windowfocus", child)
            title(child, "Session 1")
            palette(child, "tab.last", "Session 3")

    def test_click_a_terminal_covered_by_a_drop_before_the_next_repaint(self):
        with window(1) as wid:
            title(wid, "Session 1")
            self.two_windows(wid)
            x("mousemove", 913, 26, "mousedown", 1, "sleep", 0.1)
            x("mousemove", 370, 340, "sleep", 0.3)
            # Queue the drop and the click so no frame is painted between them.
            app = int(x("getwindowpid", wid))
            os.kill(app, signal.SIGSTOP)
            try:
                x("mouseup", 1, "mousemove", 300, 400, "click", 1, "click", 4)
            finally:
                os.kill(app, signal.SIGCONT)
            x("windowfocus", wid)
            title(wid, "Session 2")
            send("echo $((6*7))")
            wait("usable terminal", lambda: "\n42\n" in self.output(2))

    def test_stack_shells_from_two_windows_and_return_one(self):
        with window(1) as wid:
            title(wid, "Session 1")
            child = self.two_windows(wid)
            send("n=14")
            # A second tab keeps this window open without the first one.
            keys("ctrl+shift+t")
            title(child, "Session 3")
            drag(913, 26, 370, 340)
            x("windowfocus", wid)
            title(wid, "Session 2")
            # The title changes before the tabs above the stack are painted.
            wait(
                "painted stack", lambda: count(classic.PANEL, (400, 56, 600, 82)) > 5000
            )
            click(60, 68)
            title(wid, "Session 1")
            drag(205, 68, 1090, 340)
            x("windowfocus", child)
            title(child, "Session 2")
            send("echo $((n*9))")
            wait("restored shell variables", lambda: "\n126\n" in self.output(2))
            self.assertEqual(len(self.api.call("list")["sessions"]), 3)

    def test_drag_dirty_editor_into_another_windows_dock(self):
        with window(1) as wid:
            title(wid, "Session 1")
            open_files()
            open_row(58, 1)
            check_draft("# GladTerm\n")
            x("type", "draft")
            check_draft("draft")
            child = new_terminal_window(wid, "Session 2")
            keys("ctrl+shift+o")
            title(child, "Sessions")
            # The destination last used the keyboard. Do not hover it first.
            x("windowmove", child, 810, 0, "windowraise", wid, "windowfocus", wid)
            drag(602, 68, 1050, 350)
            x("windowraise", child, "windowfocus", child)
            wait("editor left the original dock", lambda: self.size(1)[0] == 64)
            x("key", "End", "type", " moved")
            check_draft("draft moved")
            self.assertEqual(Path("README.md").read_text(), "# GladTerm\n")
            keys("ctrl+s")
            wait(
                "saved from destination",
                lambda: Path("README.md").read_text() == "draft moved",
            )

    def test_drop_split_on_new_tab_keeps_both_shells_in_one_window(self):
        with window(1) as wid:
            title(wid, "Session 1")
            palette(wid, "pane.split_right", "Session 2")
            send("n=19")
            wait("two splits", lambda: self.size(1) == self.size(2) == (42, 36))
            drag(535, 68, 242, 26)
            wait("second shell in its own tab", lambda: self.size(2) == (90, 38))
            send("echo $((n*9))")
            wait("same running shell", lambda: "\n171\n" in self.output(2))
            keys("ctrl+alt+1")
            title(wid, "Session 1")
            wait("first shell fills the tab", lambda: self.size(1) == (90, 38))
            self.assertEqual(visible_windows(wid), [wid])
            self.assertEqual(len(self.api.call("list")["sessions"]), 2)

    def test_drop_whole_tab_on_new_tab_moves_its_splits_to_the_end(self):
        with window(1) as wid:
            title(wid, "Session 1")
            palette(wid, "pane.split_right", "Session 2")
            keys("ctrl+shift+t")
            title(wid, "Session 3")
            drag(106, 26, 395, 26)
            keys("ctrl+alt+2")
            title(wid, "Session 2")
            wait(
                "split group stayed together",
                lambda: self.size(1) == self.size(2) == (42, 36),
            )
            keys("ctrl+alt+1")
            title(wid, "Session 3")
            self.assertEqual(visible_windows(wid), [wid])
            self.assertEqual(len(self.api.call("list")["sessions"]), 3)

    def test_a_pane_added_during_a_drag_moves_with_its_tab(self):
        def run(*args):
            command = [ROOT / "gladterm", *map(str, args), "--json"]
            return json.loads(sp.check_output(command, timeout=30))

        def panes(number):
            rows = run("pane", "list", "--window", number)["panes"]
            return {row["session"]: row for row in rows}

        # Commands reach only windows of the normal local service.
        service = self.enterContext(local_service())
        shell(service)
        self.api = service
        with window(1, [CLI[0]]) as wid:
            title(wid, "Session 1")
            run("window", "new", "--focus")
            child = self.two_windows(wid, child_window(wid, "Session 2"))
            keys("ctrl+shift+t")  # Keep the window open when its first tab leaves.
            title(child, "Session 3")
            numbers = [row["window"] for row in run("window", "list")["windows"]]
            [first] = [n for n in numbers if 1 in panes(n)]
            [second] = [n for n in numbers if 2 in panes(n)]
            # Drag the tab of session 2 to the center of the other window.
            x("mousemove", 913, 26, "mousedown", 1, "mousemove", 900, 40, "sleep", 0.15)
            x("mousemove", 779, 360, "sleep", 0.1, "mousemove", 370, 380, "sleep", 0.2)
            pane = panes(second)[2]["pane"]
            run("pane", "split", "right", "--window", second, "--pane", pane)
            self.assertEqual(set(panes(second)), {2, 3, 4})
            x("mouseup", 1)
            wait("whole tab moved", lambda: set(panes(second)) == {3})
            moved = panes(first)
            self.assertEqual(set(moved), {1, 2, 4})
            self.assertEqual(moved[2]["tab"], moved[4]["tab"])
            self.assertNotEqual(moved[1]["tab"], moved[2]["tab"])

    def test_move_group_then_pane_to_real_windows(self):
        with window(1) as wid:
            title(wid, "Session 1")
            send("n=14")
            palette(wid, "pane.split_right", "Session 2")
            send("n=17")
            wait("both panes", lambda: self.size(1) == self.size(2) == (42, 36))
            drag_to_new_window(106, 26)
            child = child_window(wid, "Session 2")
            wait("empty window closed", lambda: visible_windows(child) == [child])
            keys("ctrl+shift+space")
            title(child, "Session 1")
            send("echo $((n*9))")
            wait("same first shell", lambda: "\n126\n" in self.output(1))
            drag_to_new_window(538, 68)
            other = child_window(child, "Session 2")
            wait("two full windows", lambda: self.size(1) == self.size(2) == (90, 38))
            send("echo $((n*9))")
            wait("same second shell", lambda: "\n153\n" in self.output(2))
            self.assertEqual(len(self.api.call("list")["sessions"]), 2)
            keys("ctrl+shift+t")
            title(other, "Session 3")
            self.assertEqual(x("getwindowname", child), "GladTerm · Session 1")
            keys("ctrl+shift+w")
            title(other, "Session 2")
            keys("ctrl+shift+w")
            wait("second window closed", lambda: visible_windows(child) == [child])
            x("windowfocus", child)
            keys("ctrl+shift+w")
            welcome(child)  # Only the last window shows the start page.
            keys("ctrl+shift+t")
            title(child, "Session 4")
            self.assertFalse(self.saved.exists())
            close_window(child)
            wait("the last window saved its layout", self.saved.is_file)

    def test_move_background_tab_and_restore_only_the_main_workspace(self):
        def controlled():
            return {
                r["id"] for r in self.api.call("list")["sessions"] if r["controlled"]
            }

        with window() as wid:
            title(wid, "Session 2")
            send("n=14")
            keys("ctrl+shift+t")
            title(wid, "Session 3")
            send("n=17")
            drag_to_new_window(106, 26, tabs=2)
            child = child_window(wid, "Session 2")
            self.assertEqual(x("getwindowname", wid), "GladTerm · Session 3")
            send("echo $((n*9))")
            wait("previously hidden shell", lambda: "\n126\n" in self.output(2))
            close_window(wid)
            wait(
                "main saved and child in control",
                lambda: self.saved.is_file() and controlled() == {2},
            )
            x("windowfocus", child)
            keys("ctrl+shift+t")
            title(child, "Session 4")
            close_window(child)
            wait("all controllers released", lambda: not controlled())
        with window() as wid:
            title(wid, "Session 3")
            send("echo $((n*8))")
            wait("main shell restored", lambda: "\n136\n" in self.output(3))
            self.assertEqual(controlled(), {3})

    def test_restore_windows_reopens_the_split_and_original_shells(self):
        (Path.home() / ".config/gladterm/settings.json").write_text(
            '{"font_size":16,"bar_size":16,"close_window":"keep","restore_windows":true}'
        )

        def controlled():
            return {
                r["id"] for r in self.api.call("list")["sessions"] if r["controlled"]
            }

        with window() as wid:
            title(wid, "Session 2")
            child = new_terminal_window(wid, "Session 3")
            palette(child, "pane.split_right", "Session 4")
            send("n=14")
            wait("child panes split", lambda: self.size(3)[0] == self.size(4)[0] == 42)
            close_window(wid)
            wait(
                "main closed first",
                lambda: self.saved.exists() and controlled() == {3, 4},
            )
            close_window(child)
            wait("sessions released", lambda: not controlled())
        with window() as wid:
            wait("two restored windows", lambda: len(visible_windows(wid)) == 2)
            child = wait(
                "restored split",
                lambda: next(
                    (
                        v
                        for v in visible_windows(wid)
                        if x("getwindowname", v) == "GladTerm · Session 4"
                    ),
                    None,
                ),
            )
            x("windowraise", child, "windowfocus", child)
            send("echo $((n*9))")
            wait("same running shell", lambda: "\n126\n" in self.output(4))
            self.assertEqual(controlled(), {2, 3, 4})
            self.assertEqual(self.size(3)[0], 42)
            self.assertEqual(self.size(4)[0], 42)
            keys("ctrl+shift+space")
            title(child, "Session 3")

    def test_end_window_excludes_moved_pane(self):
        (Path.home() / ".config/gladterm/settings.json").write_text(
            '{"font_size":16,"bar_size":16,"close_window":"ask"}'
        )
        with window(1) as wid:
            title(wid, "Session 1")
            palette(wid, "pane.split_right", "Session 2")
            send("n=19")
            drag_to_new_window(530, 68)
            child = child_window(wid, "Session 2")
            x("windowraise", wid, "windowfocus", wid)
            close_window(wid)
            title(wid, "Close window")
            wait("close choices", review_ready)
            keys("Left", "Return")  # End sessions in the original window.
            wait("only child open", lambda: visible_windows(child) == [child])
            x("windowfocus", child)
            send("echo $((n*9))")
            wait("moved shell still responds", lambda: "\n171\n" in self.output(2))
            self.assertEqual([r["id"] for r in self.api.call("list")["sessions"]], [2])

    def test_new_after_focusing_a_tool_then_splitting(self):
        with window(1) as wid:
            title(wid, "Session 1")
            send("cd src; echo cwd=${PWD##*/}")
            wait("current directory", lambda: "\ncwd=src\n" in self.output(1))
            hover_panes()
            click(340, 164)  # New tab
            click(260, 73)  # Files now has focus on a separate tab.
            title(wid, "Files")
            keys("ctrl+shift+t")
            title(wid, "Session 2")
            send("echo cwd=${PWD##*/}")
            wait(
                "last terminal still supplies cwd",
                lambda: "\ncwd=src\n" in self.output(2),
            )
            send("mkdir nested; cd nested; echo cwd=${PWD##*/}")
            wait("latest cd", lambda: "\ncwd=nested\n" in self.output(2))
            palette(wid, "pane.split_right", "Session 3")
            send("echo cwd=${PWD##*/}")
            wait("split inherits cwd", lambda: "\ncwd=nested\n" in self.output(3))

    def test_new_window_from_both_launchers(self):
        # A shell attached outside the daemon's working directory should pass
        # its project to another window just as it would to another tab.
        self.api.call(
            "spawn",
            argv=["/bin/bash", "--noprofile", "--norc", "-i"],
            cwd=str(Path.cwd() / "src"),
            workspace="sample",
            cols=100,
            rows=40,
        )
        with window(2) as wid:
            title(wid, "Session 2")
            send("mkdir sub; cd sub; echo cwd=${PWD##*/}")
            wait("shell changed directory", lambda: "\ncwd=sub\n" in self.output(2))
            child = new_terminal_window(wid, "Session 3")
            send("echo cwd=${PWD##*/}")
            wait("shell in current directory", lambda: "\ncwd=sub\n" in self.output(3))
            sessions = self.api.call("list", agents=True)["sessions"]
            self.assertEqual(
                next(s for s in sessions if s["id"] == 3)["workspace"], "sample"
            )
            close_window(child)
            wait("launcher window closed", lambda: visible_windows(wid) == [wid])
            x("windowfocus", wid)
            hover_panes()
            click(380, 164)
            click(220, 73)
            child = child_window(wid, "Sessions")
            self.assertEqual(len(self.api.call("list")["sessions"]), 3)
            keys("ctrl+shift+t")
            title(child, "Session 4")

    def test_settings_survives_closing_its_workspace(self):
        with window(1) as wid:
            title(wid, "Session 1")
            child = new_terminal_window(wid, "Session 2")
            keys("ctrl+comma")
            settings = title(child, "Settings")
            close_window(child)
            wait("workspace closed", lambda: child not in visible_windows(wid))
            x("windowfocus", settings, "key", "ctrl+9")
            self.assertEqual(title(wid, "Keyboard shortcuts"), settings)
            keys("Escape")
            wait("back to main", lambda: visible_windows(wid) == [wid])
            x("windowfocus", wid)
            send("echo $((7*9))")
            wait("main shell still responds", lambda: "\n63\n" in self.output(1))

    def test_move_pinned_editor_to_window_keeps_dirty_buffer(self):
        with window(1) as wid:
            title(wid, "Session 1")
            open_files()
            path = Path("README.md")
            open_row(58, 1)
            check_draft(path.read_text())
            x("type", "draft")
            check_draft("draft")
            drag_to_new_window(602, 68)
            child = child_window(wid, "Editor")
            close_window(wid)
            wait("only editor remains", lambda: visible_windows(child) == [child])
            x("windowfocus", child, "key", "End", "type", " in child")
            close_window(child)
            title(child, "Unsaved changes")
            keys("Escape")
            title(child, "Editor")
            check_draft("draft in child")
            self.assertEqual(path.read_text(), "# GladTerm\n")
            keys("ctrl+s")
            wait("save in new window", lambda: path.read_text() == "draft in child")

    def test_split_dock_in_both_directions_and_restore(self):
        with window(1) as wid:
            title(wid, "Session 1")
            click(260, 26)
            wait("Files active in first position", src_folder)
            widen_sessions()
            drag(89, 68, 358, 360)
            title(wid, "Sessions")
            wait("side by side", lambda: src_folder() and self.size(1)[0] < 40)
            click(731, 432)
            keys("ctrl+shift+t")
            title(wid, "Session 2")
            wait(
                "fixed split on second tab",
                lambda: src_folder() and self.size(2)[0] < 40,
            )
            drag(304, 68, 120, 770)
            title(wid, "Sessions")
            wait(
                "top and bottom",
                lambda: (
                    src_folder() and count(classic.CONTROL, (0, 460, 550, 580)) > 1000
                ),
            )
            close_window(wid)
            wait("saved", self.saved.is_file)
        with window() as wid:
            title(wid, "Session 2")
            wait(
                "restored stacked split",
                lambda: (
                    src_folder() and count(classic.CONTROL, (0, 460, 550, 580)) > 1000
                ),
            )
            click(545, 476)
            wait(
                "remaining Files expands",
                lambda: (
                    src_folder() and count(classic.CONTROL, (0, 460, 550, 580)) < 500
                ),
            )

    def test_title_bar_close_reopens_size_split_tabs_and_pinned_files(self):
        with window() as wid:
            title(wid, "Session 2")
            x("windowsize", wid, 1190, 805)
            wait("larger window", lambda: "1190x805" in x("getwindowgeometry", wid))
            click(260, 26)
            wait("pinned Files", src_folder)
            click(610, 415)
            palette(wid, "pane.split_right", "Session 3")
            wait(
                "split beside Files",
                lambda: self.size(2) == self.size(3) and self.size(2)[0] < 46,
            )
            cells = self.size(2)
            keys("ctrl+shift+t")
            title(wid, "Session 4")
            click(1170, 26)
            wait(
                "window saved",
                lambda: (
                    self.saved.is_file()
                    and not any(
                        s["controlled"] for s in self.api.call("list")["sessions"]
                    )
                ),
            )
        with window() as wid:
            title(wid, "Session 4")
            self.assertIn("1190x805", x("getwindowgeometry", wid))
            wait("restored pinned Files", src_folder)
            keys("ctrl+Page_Up")
            title(wid, "Session 3")
            wait("same split size", lambda: self.size(2) == self.size(3) == cells)
            self.assertEqual(len(self.api.call("list")["sessions"]), 4)
            send("echo $((7*8))")
            wait("same focused shell", lambda: "\n56\n" in self.output(3))

    def test_drag_one_tool_out_of_a_pinned_stack_and_back(self):
        with window(1) as wid:
            title(wid, "Session 1")
            click(260, 26)
            wait("Files selected before Sessions", src_folder)
            click(89, 68)
            title(wid, "Sessions")
            drag(25, 68, 670, 420)  # Inactive Files into the terminal stack.
            wait("Files in the local stack", lambda: src_folder(386))
            drag(548, 68, 180, 400)  # Drop on the body of Sessions.
            wait(
                "Files back in the dock", lambda: src_folder() and self.size(1)[1] == 38
            )
            click(480, 430)
            keys("ctrl+shift+t")
            title(wid, "Session 2")
            wait("Files shared across tabs", src_folder)
            before = self.size(2)
            drag(265, 26, 160, 370)  # A terminal cannot become a pinned tool.
            click(55, 68)
            title(wid, "Sessions")
            click(89, 68)  # Files returned after Git and Sessions.
            wait("Files still beside Sessions", src_folder)
            self.assertEqual(self.size(2), before)
            click(490, 400)
            send("echo $((19*7))")
            wait(
                "same second PTY after rejected drop",
                lambda: "\n133\n" in self.output(2),
            )

    def end_all_with_an_edit(self, wid, *answer):
        title(wid, "Session 1")
        open_files()
        path = Path("README.md")
        open_row(58, 1)
        check_draft(path.read_text())
        x("type", "changed")
        check_draft("changed")
        click(407, 323)
        keys("ctrl+shift+o")
        title(wid, "Sessions")
        keys("alt+Delete")
        title(wid, "End all")
        keys("y")
        title(wid, "Unsaved changes")
        self.assertEqual(len(self.api.call("list")["sessions"]), 1)
        self.assertEqual(path.read_text(), "# GladTerm\n")
        keys(*answer)
        wait("all sessions ended", lambda: not self.api.call("list")["sessions"])
        return path

    def test_end_all_waits_for_the_file_save(self):
        with window(1) as wid:
            path = self.end_all_with_an_edit(wid, "Return")
            self.assertEqual(path.read_text(), "changed")

    def test_end_all_without_saving_keeps_the_edit_open(self):
        with window(1) as wid:
            path = self.end_all_with_an_edit(wid, "Left", "Return")
            self.assertEqual(path.read_text(), "# GladTerm\n")
            title(wid, "Sessions")
            click(700, 160)
            check_draft("changed")
            keys("ctrl+s")
            wait("edit saved later", lambda: path.read_text() == "changed")

    def test_drag_editor_across_docks_and_into_a_split_keeps_draft(self):
        with window(1) as wid:
            title(wid, "Session 1")
            open_files()
            path = Path("README.md")
            open_row(58, 1)
            check_draft(path.read_text())
            x("type", "changed")
            check_draft("changed")
            drag(602, 68, 120, 68)  # Editor from the right dock to the left header.
            wait("one dock left", lambda: self.size(1)[0] == 64 and not src_folder())
            click(30, 68)
            wait("Files remains in the left dock", src_folder)
            drag(55, 68, 920, 420)
            title(wid, "Editor")
            wait(
                "Files still pinned beside the new split",
                lambda: src_folder() and self.size(1)[0] < 40,
            )
            self.assertEqual(path.read_text(), "# GladTerm\n")
            keys("ctrl+s")
            wait(
                "draft saved from the moved editor",
                lambda: path.read_text() == "changed",
            )

    def test_drag_single_tool_tab_to_dock_and_out_to_empty_workspace(self):
        with window(1) as wid:
            title(wid, "Session 1")
            click(260, 26)
            wait("Files active", src_folder)
            widen_sessions()
            drag(25, 68, 510, 27)
            title(wid, "Files")
            wait("Files on a top-level tab", lambda: src_folder(386))
            drag(270, 27, 250, 68)
            wait("Files docked from the title bar", src_folder)
            click(470, 450)
            keys("ctrl+shift+w")
            wait(
                "empty workspace keeps Files selected",
                lambda: x("getwindowname", wid) == "GladTerm" and src_folder(),
            )
            drag(89, 68, 665, 420)
            title(wid, "Files")
            wait("Files in the empty workspace", lambda: src_folder(386))
            self.assertEqual(len(self.api.call("list")["sessions"]), 1)

    def test_pin_and_unpin_preserve_stack_and_terminal_height(self):
        with window(1) as wid:
            title(wid, "Session 1")
            click(260, 26)
            wait("Files in pinned stack", src_folder)
            widen_sessions()
            click(340, 68)  # Unpin the tool stack.
            title(wid, "Files")
            wait("no redundant terminal strip", lambda: self.size(1)[1] == 38)
            x("key", "ctrl+shift+t")
            title(wid, "Session 2")
            wait(
                "full second tab",
                lambda: self.size(2) == (90, 38) and not src_folder(),
            )
            x("key", "ctrl+alt+1")
            wait("Files selected in local stack", src_folder)
            click(340, 68)  # Pin the stack again.
            title(wid, "Session 1")
            x("key", "ctrl+alt+2")
            title(wid, "Session 2")
            wait("Files across tabs", lambda: self.size(2)[0] < 70 and src_folder())
            click(89, 68)
            title(wid, "Sessions")
            wait("Sessions still beside Files", lambda: not src_folder())

    def test_pin_manually_stacked_files_and_sessions_on_the_right(self):
        with window(1) as wid:
            title(wid, "Session 1")
            x("key", "ctrl+shift+b")
            wait("Files in left dock", src_folder)
            hover_panes()
            click(220, 164)  # Split right
            click(220, 73)  # Sessions
            title(wid, "Sessions")
            drag(30, 68, 765, 455)
            wait("Files stacked beside Sessions", lambda: src_folder(473))
            click(494, 68)
            title(wid, "Sessions")
            wait("Files hidden behind Sessions", lambda: not src_folder(473))
            click(528, 68)
            wait("Files active again", lambda: src_folder(473))
            click(900, 68)
            title(wid, "Session 1")
            wait("stack pinned to the right", lambda: src_folder(580))
            click(601, 68)
            title(wid, "Sessions")
            wait("Sessions in the same dock", lambda: not src_folder(580))

    def test_launcher_adds_files_on_multiple_window_edges(self):
        with window(1) as wid:
            title(wid, "Session 1")
            hover_panes()
            capture("new-pane")
            click(220, 122)
            click(260, 73)
            wait("right dock", lambda: src_folder(580))
            hover_panes()
            click(260, 122)
            click(260, 73)
            wait(
                "bottom added alongside right",
                lambda: src_folder(580) and self.size(1)[1] < 30,
            )
            hover_panes()
            click(260, 73)
            wait(
                "left added without removing right or bottom",
                lambda: src_folder() and src_folder(580) and self.size(1)[1] < 30,
            )
            close_window(wid)
            wait("saved", self.saved.is_file)
        with window() as wid:
            title(wid, "Session 1")
            wait(
                "all three trees restored",
                lambda: src_folder() and src_folder(580) and self.size(1)[1] < 30,
            )

    def test_focus_existing_tools_from_a_fixed_editor(self):
        with window(1) as wid:
            title(wid, "Session 1")
            open_files()
            open_row(58, 1)
            check_draft("# GladTerm\n")
            keys("ctrl+shift+o")
            title(wid, "Sessions")
            keys("ctrl+shift+b")
            wait("original tree active", src_folder)
            keys("ctrl+shift+k")
            check_kept_draft("# GladTerm\n")
            self.assertEqual(len(self.api.call("list")["sessions"]), 1)

    def test_files_remember_the_chosen_editor_after_reopening(self):
        Path("second.txt").write_text("second file")
        with window(1) as wid:
            title(wid, "Session 1")
            open_files()
            open_row(58, 1)
            check_draft("# GladTerm\n")
            hover_panes()
            click(260, 122)
            click(300, 73)
            wait("second editor below", lambda: self.size(1)[1] < 30)
            choose_editor(152)  # Keep opening files on the right.
            close_window(wid)
            wait("saved", self.saved.is_file)
        with window() as wid:
            title(wid, "Session 1")
            wait("both docks restored", lambda: src_folder() and self.size(1)[1] < 30)
            open_row(58, 2)
            click(648, 148)
            check_draft("second file")

    def test_files_route_to_a_specific_editor_across_windows(self):
        Path("second.txt").write_text("second file")
        with window(1) as wid:
            title(wid, "Session 1")
            open_files()
            open_row(58, 1)
            check_draft("# GladTerm\n")
            hover_panes()
            click(380, 164)
            click(300, 73)
            child = child_window(wid, "Editor")
            x("windowraise", wid, "windowfocus", wid)
            choose_editor(152)  # Editor 1, despite the newer Editor 2.
            open_row(58, 2)
            check_draft("second file")
            choose_editor(185)  # Editor 2 in the other window.
            open_row(58, 1)
            x("windowraise", child, "windowfocus", child)
            check_draft("# GladTerm\n")
            close_window(child)
            wait("target closed", lambda: visible_windows(wid) == [wid])
            x("windowraise", wid, "windowfocus", wid)
            open_row(58, 1)
            check_kept_draft("# GladTerm\n")
            open_row(58, 2)
            check_draft("second file")

    def test_terminal_footer_grip_stacks_the_same_shell_in_files(self):
        with window(1) as wid:
            title(wid, "Session 1")
            send("n=14; echo $((n*3))")
            wait("shell ready", lambda: "\n42\n" in self.output(1))
            hover_panes()
            click(180, 164)  # Split left
            click(260, 73)  # Files
            wait(
                "Files beside full-height shell",
                lambda: src_folder() and self.size(1) == (42, 38),
            )
            capture("terminal-grip")
            drag(488, 851, 230, 440)
            title(wid, "Session 1")
            wait(
                "terminal fills the stack",
                lambda: self.size(1) == (90, 36) and not src_folder(),
            )
            send("echo $((n*4))")
            wait("same running shell", lambda: "\n56\n" in self.output(1))
            click(18, 68)
            wait("Files still in the first tab", src_folder)
            click(120, 68)
            wait("shell in the second tab", lambda: not src_folder())
            self.assertEqual(len(self.api.call("list")["sessions"]), 1)

    def test_terminal_size_disappears_after_resize(self):
        def footer_text(left, right):
            return screen().crop((left, 842, right, 862)).getextrema()[1][1] > 110

        with window(1) as wid:
            title(wid, "Session 1")
            wait(
                "PTY number with no mode or Live caption",
                lambda: footer_text(14, 67) and not footer_text(85, 924),
            )
            x("windowsize", wid, 790, 866)
            wait(
                "resized PTY and size hint",
                lambda: self.size(1)[0] < 90 and footer_text(694, 781),
            )
            wait("size hint cleared", lambda: not footer_text(85, 781))
            self.assertTrue(footer_text(14, 67))

    def test_sidebar_adds_only_missing_tools(self):
        with window(1) as wid:
            title(wid, "Session 1")
            wait("shell", lambda: self.size(1)[0] == 90)
            click(260, 26)
            wait("left dock", lambda: self.size(1)[0] < 70)
            wait("Files in the dock", src_folder)
            click(55, 68)
            wait(
                "Git history in the second tab",
                lambda: count(classic.SELECTED, (8, 92, 70, 116)) > 500,
            )
            click(260, 26)
            self.assertGreater(count(classic.SELECTED, (8, 92, 70, 116)), 500)
            click(24, 68)
            wait("back to Files", src_folder)
            x("mousemove", 55, 68, "click", 2)
            # Git returns at the end, as the other tools keep their places.
            third = (78, 57, 103, 80)
            wait("Git removed", lambda: screen().crop(third).getcolors(1))
            click(260, 26)
            wait(
                "Git restored behind Files",
                lambda: src_folder() and screen().crop(third).getextrema()[1][1] > 120,
            )
            x("mousemove", 55, 68, "click", 2)  # Close Sessions
            wait("Files still open", src_folder)
            click(260, 26)
            title(wid, "Sessions")
            wait("Sessions reopened", lambda: not src_folder())
            x("key", "Escape")
            wait("same Files tab", src_folder)

    def test_tool_tabs_show_an_icon_a_number_and_a_tooltip(self):
        def tip():
            color = classic.mix(classic.TOOLBAR, classic.ACCENT, 10)
            return count(color, (0, 56, 460, 180)) > 3000

        with window(1) as wid:
            title(wid, "Session 1")
            click(260, 26)
            wait("Files in the dock", src_folder)
            widen_sessions()
            # Each tab is a square of 34 pixels with its icon in the middle.
            for left in (4, 38, 72):
                self.assertTrue(text_at((left + 7, 59, left + 27, 78)))
            # Names would reach further to the right.
            self.assertTrue(screen().crop((108, 57, 315, 80)).getcolors(1))
            number = (33, 59, 44, 78)
            self.assertFalse(text_at(number))
            hover_panes()
            click(220, 122)  # Right dock
            click(260, 73)  # Files
            wait("number of the first Files", lambda: text_at(number))
            capture("tool-tabs")

            x("mousemove", 21, 68)
            wait("tooltip with the name", tip)
            x("click", 1)
            wait("a click closes the tooltip", lambda: not tip())
            x("mousemove", 700, 500, "sleep", 0.2)
            # The tooltip is still on its way when the menu opens.
            x("mousemove", 21, 68, "sleep", 0.1, "click", 3, "sleep", 1.2)
            self.assertFalse(tip())
            keys("Escape")
            x("mousemove", 700, 500)

    def test_old_layout_with_notification_panes(self):
        with window(1) as wid:
            title(wid, "Session 1")
            wait("shell", lambda: self.size(1)[0] == 90)
            click(260, 26)
            wait("Files in the left dock", src_folder)
            before = self.size(1)
            close_window(wid)
            wait("saved", self.saved.is_file)
        # Notifications were a tool named Inbox until 1.0.0-alpha.0.dev.8. Put it
        # after Files in the left dock and alone into the right one.
        layout = json.loads(self.saved.read_text())
        left, right, _ = layout["docks"]["slots"]
        left["items"].append("Inbox")
        tabs = list(range(len(left["items"])))
        left["tree"] = {"Stack": {"tabs": tabs, "selected": 0}}
        right |= {"items": ["Inbox"], "selected": "Inbox", "tree": {"Pane": 0}}
        self.saved.write_text(json.dumps(layout))
        with window() as wid:
            title(wid, "Session 1")
            wait("Files beside the shell", src_folder)
            wait("no right dock", lambda: self.size(1) == before)
            self.assertEqual(visible_windows(wid), [wid])
            wait(
                "three tools",
                lambda: screen().crop((108, 57, 140, 80)).getcolors(1),
            )

    def test_split_zoom_restore_and_balance(self):
        with window(1) as wid:
            title(wid, "Session 1")
            send("n=14; echo $((n*3))")
            wait("first shell ready", lambda: "\n42\n" in self.output(1))
            x("key", "ctrl+shift+Right", "ctrl+shift+Down")
            self.assertEqual(len(self.api.call("list")["sessions"]), 1)
            x("key", "ctrl+u")  # Clear any input from keys now sent to Bash.
            hover_plus()
            x("mousemove", 224, 122, "click", 1)  # Split right
            click(244, 73)  # Explicit sockets only offer the host shell.
            title(wid, "Session 2")
            wait("two grids", lambda: self.size(1) == self.size(2) == (42, 36))
            send("n=7")
            drag(470, 200, 555, 200)
            wait("uneven split", lambda: self.size(2) == (34, 36))
            x("key", "ctrl+shift+z")
            wait("zoomed shell", lambda: self.size(2) == (90, 38))
            self.assertEqual(self.size(1), (51, 36))
            send("echo $((n*9))")
            wait("same foreground Bash", lambda: "\n63\n" in self.output(2))
            self.assertNotIn("63", self.output(1))
            x("key", "ctrl+shift+z")
            wait("restored ratio", lambda: self.size(2) == (34, 36))
            x("mousemove", 555, 200, "click", "--repeat", 2, "--delay", 55, 1)
            wait("balanced", lambda: self.size(1) == self.size(2) == (42, 36))
            hover_plus()
            x("mousemove", 264, 122, "click", 1)  # Split below
            click(244, 73)
            title(wid, "Session 3")
            wait("nested split", lambda: self.size(2) == self.size(3) == (42, 15))
            x("key", "ctrl+shift+z")
            wait("zoomed third pane", lambda: self.size(3) == (90, 38))
            palette(wid, "focus next pane", "Session 1")
            wait("all panes back", lambda: self.size(3) == (42, 15))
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

    def test_editor_below_files_keeps_unsaved_changes_during_zoom(self):
        with window(1) as wid:
            title(wid, "Session 1")
            hover_panes()
            click(220, 164)
            click(260, 73)
            title(wid, "Files")
            wait("tree beside shell", lambda: src_folder(473))
            hover_panes()
            click(260, 164)
            click(300, 73)
            title(wid, "Editor")
            path = Path("README.md")
            open_row(525, 1)
            title(wid, "Editor")
            check_draft(path.read_text())
            x("type", "changed")
            check_draft("changed")
            click(90, 68)
            title(wid, "Session 1")
            keys("ctrl+shift+z")
            wait("only the shell visible", lambda: self.size(1) == (90, 38))
            keys("ctrl+shift+z")
            wait("tools restored", lambda: src_folder(473))
            click(924, 480)
            title(wid, "Unsaved changes")
            keys("Escape")
            title(wid, "Editor")
            self.assertEqual(path.read_text(), "# GladTerm\n")
            keys("ctrl+s")
            wait("saved from the editor", lambda: path.read_text() == "changed")
            self.assertNotIn("changed", self.output(1))

    def test_open_from_files_refuses_a_replacement_service(self):
        with window(1) as wid:
            title(wid, "Session 1")
            hover_panes()
            click(220, 164)  # Split right
            click(260, 73)
            title(wid, "Files")
            self.daemon.terminate()
            self.daemon.wait(timeout=5)
            Path(SOCKET).unlink(missing_ok=True)
            with serve() as (_, replacement):
                self.assertEqual(shell(replacement)["id"], 1)
                child = new_terminal_window(wid, "Could not start")
                close_window(child)
                wait("failed launch closed", lambda: visible_windows(wid) == [wid])
                x("windowfocus", wid)
                x("key", "ctrl+shift+t")
                title(wid, "Could not start")
                sessions = replacement.call("list")["sessions"]
                self.assertEqual(len(sessions), 1)
                self.assertFalse(sessions[0]["controlled"])

    def test_tool_only_window_can_restore_split_and_pin_files(self):
        with window(1) as wid:
            title(wid, "Session 1")
            hover_panes()
            click(340, 164)  # New tab
            click(260, 73)
            title(wid, "Files")
            x("mousemove", 100, 26, "click", 2)
            wait(
                "only Files remains",
                lambda: not self.api.call("list")["sessions"][0]["controlled"],
            )
            close_window(wid)
            wait("layout saved", self.saved.is_file)

        with window() as wid:
            title(wid, "Files")
            self.assertEqual(len(self.api.call("list")["sessions"]), 1)
            x("key", "ctrl+alt+p")
            title(wid, "Find")
            x("type", "files")
            pick(wid, "Files")
            palette(wid, "pane.split_right", "Session 2")
            wait("Files left of Bash", lambda: src_folder() and self.size(2)[0] == 42)
            x("key", "ctrl+shift+space")
            title(wid, "Files")
            x("mousemove", 100, 26, "click", 3)
            x("key", "Home", *(["Down"] * 4), "Return")
            title(wid, "Session 2")
            wait(
                "Files pinned on the left",
                lambda: src_folder() and self.size(2)[0] > 42,
            )
            x("key", "ctrl+shift+t")
            title(wid, "Session 3")
            wait("Files stays pinned in the new tab", src_folder)
            send("echo $((14*6))")
            wait("new shell takes focus", lambda: "\n84\n" in self.output(3))

    def test_end_tab_with_files_in_front_of_a_shell(self):
        def sessions():
            return [s["id"] for s in self.api.call("list")["sessions"]]

        with window(1) as wid:
            title(wid, "Session 1")
            send("n=14")
            x("key", "ctrl+shift+t")
            title(wid, "Session 2")
            x("key", "ctrl+shift+b")
            wait("tree beside second shell", src_folder)
            drag(21, 68, 595, 400)
            title(wid, "Files")
            x("mousemove", 260, 28, "click", 3)
            x("key", "Home", *(["Down"] * 8), "Return")
            title(wid, "End session")
            self.assertEqual(sessions(), [1, 2])
            x("key", "y")
            title(wid, "Session 1")
            wait("only the hidden shell ended", lambda: sessions() == [1])
            send("echo $((n*8))")
            wait("other tab kept its shell", lambda: "\n112\n" in self.output(1))

    def test_move_files_between_dock_tab_and_split(self):
        with window(1) as wid:
            title(wid, "Session 1")
            send("n=14; echo $((n*3))")
            wait("first shell ready", lambda: "\n42\n" in self.output(1))
            x("key", "ctrl+shift+b")
            wait("Files in the left dock", src_folder)
            drag(30, 68, 510, 27)  # Drop in the blank part of the tab strip.
            title(wid, "Files")
            x("key", "ctrl+shift+r")
            title(wid, "Rename tab")
            send("Project")
            title(wid, "Project")
            x("key", "ctrl+alt+1")
            title(wid, "Session 1")
            wait("no dock left behind", lambda: self.size(1) == (90, 38))
            x("key", "ctrl+alt+p")
            title(wid, "Find")
            x("type", "Files")
            pick(wid, "Project")
            x("key", "ctrl+shift+w")
            title(wid, "Session 1")

            hover_panes()
            click(340, 164)  # New tab
            click(260, 73)
            title(wid, "Files")
            x("key", "ctrl+alt+1")
            title(wid, "Session 1")
            drag(270, 27, 900, 450)
            wait(
                "Files pulled into the Bash tab",
                lambda: self.size(1)[0] == 42 and src_folder(473),
            )
            x("key", "ctrl+shift+w")
            title(wid, "Session 1")
            wait("one full terminal", lambda: self.size(1) == (90, 38))
            send("echo $((n*6))")
            wait("original shell kept its variable", lambda: "\n84\n" in self.output(1))
            self.assertEqual(len(self.api.call("list")["sessions"]), 1)

    def test_files_and_bash_share_a_pane_after_restore(self):
        with window(1) as wid:
            title(wid, "Session 1")
            send("n=14; echo $((n*3))")
            wait("first shell ready", lambda: "\n42\n" in self.output(1))
            hover_panes()
            click(220, 164)  # Split right
            click(260, 73)  # Files
            wait(
                "Files to the right of Bash",
                lambda: self.size(1)[0] == 42 and src_folder(473),
            )
            drag(493, 68, 232, 450)  # Drop Files in the middle of Bash.
            wait("Files covers Bash", lambda: src_folder() and not src_folder(473))
            click(60, 68)
            wait(
                "Bash fills the pane",
                lambda: self.size(1)[0] == 90 and not src_folder(),
            )
            send("echo $((n*4))")
            wait("Bash after stacking", lambda: "\n56\n" in self.output(1))
            close_window(wid)
            wait(
                "Bash detached",
                lambda: not self.api.call("list")["sessions"][0]["controlled"],
            )

        with window() as wid:
            title(wid, "Session 1")
            click(166, 68)
            wait("Files restored beside Bash in the strip", src_folder)
            drag(166, 68, 900, 450)  # Drop Files near the right edge to split again.
            wait(
                "Files split out of the stack",
                lambda: self.size(1)[0] == 42 and src_folder(473),
            )
            click(924, 68)  # Close Files.
            wait("one full terminal", lambda: self.size(1) == (90, 38))
            send("echo $((n*5))")
            wait("same Bash after closing Files", lambda: "\n70\n" in self.output(1))
            self.assertEqual(len(self.api.call("list")["sessions"]), 1)

    def test_nested_split(self):
        with window(1) as wid:
            title(wid, "Session 1")
            send("ls -1")
            palette(wid, "pane.split_right", "Session 2")
            wait("two grids", lambda: self.size(1) == self.size(2) == (42, 36))
            send("n=14; echo $((n*3))")
            wait("second shell", lambda: "\n42\n" in self.output(2))
            palette(wid, "pane.split_down", "Session 3")
            wait("nested grids", lambda: self.size(2) == self.size(3) == (42, 15))
            send("clear; cat src/main.rs")
            wait("third grid", lambda: "GladTerm" in self.output(3))
            self.assertNotIn("GladTerm", self.output(1))
            self.assertNotIn("42", self.output(3))
            sleep(0.25)
            x("mousemove", 721, 518, "click", "--repeat", 2, "--delay", 55, 1)
            copied("GladTerm")
            click(80, 130)
            title(wid, "Session 1")
            wait(
                "left shell has the focus outline",
                lambda: count(classic.ACCENT, (465, 135, 468, 700)) > 500,
            )
            drag(470, 211, 555, 211)
            wait(
                "split divider",
                lambda: self.size(1) == (51, 36) and self.size(3) == (34, 15),
            )
            x("key", "ctrl+shift+space")
            title(wid, "Session 2")
            send("echo $((n*4))")
            wait("targeted input", lambda: "\n56\n" in self.output(2))
            capture("panes")
            x("key", "ctrl+shift+space")
            title(wid, "Session 3")
            x("key", "ctrl+shift+space")
            title(wid, "Session 1")
            x("key", "ctrl+shift+space")
            title(wid, "Session 2")
            x("key", "ctrl+shift+t")
            title(wid, "Session 4")
            wait("new tab", lambda: self.size(4) == (90, 38))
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
            title(wid, "Session 2")
            x("key", "ctrl+shift+space")
            title(wid, "Session 3")
            x("key", "ctrl+shift+w")
            title(wid, "Session 1")
            wait("collapse nested split", lambda: self.size(2) == (34, 36))
            x("key", "ctrl+shift+w")
            title(wid, "Session 2")
            wait("one grid", lambda: self.size(2) == (90, 38))


if __name__ == "__main__":
    unittest.main(verbosity=2)
