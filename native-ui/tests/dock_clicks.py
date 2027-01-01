"""Clicks on the last drawn frame of a dock while the window stalls."""

import os
import signal
import unittest
from contextlib import contextmanager

from builtin_views import ProjectDesktop, file_row, src_folder, text_at
from editor import keys
from flow import at_rest, click, dividers, screen, wait, x

FILES = (20, 68)
GIT = (52, 68)


def press(button, place):
    return ("mousemove", *place, "click", button, "sleep", 0.05)


def git_shown():
    return not src_folder() and text_at((12, 92, 62, 110))


class DockClicks(ProjectDesktop):
    def stalled(self, *actions):
        """The window gets all of these clicks before it can draw again."""
        pid = int(x("getwindowpid", x("getwindowfocus")))
        os.kill(pid, signal.SIGSTOP)
        try:
            for action in actions:
                x(*action)
        finally:
            os.kill(pid, signal.SIGCONT)
        x("mousemove", 450, 470, "sleep", 0.5)
        at_rest()

    @contextmanager
    def stacked(self):
        """Files and Git in one stack of the left dock, Git in front."""
        with self.project_window() as wid:
            keys("ctrl+shift+g")
            wait("Git below", lambda: text_at((12, 648, 62, 668)))
            x("mousemove", 200, 622, "click", 3, "sleep", 0.4, "key", "Home", "Return")
            wait("Git beside Files", git_shown)
            at_rest()
            yield wid
            click(450, 380)

    def files_in_front(self):
        click(*FILES)
        wait("Files in front", src_folder)
        at_rest()

    def test_two_closes_close_one_view(self):
        with self.stacked():
            self.stalled(press(2, GIT), press(2, GIT))
            wait("Files stays", src_folder)

    def test_a_hidden_view_does_not_take_the_keyboard(self):
        with self.stacked():
            self.files_in_front()
            self.stalled(press(1, GIT), press(1, (142, file_row(3))))
            wait("Git in front", git_shown)
            field = (52, 152, 214, 184)
            before = screen().crop(field).tobytes()
            keys("ctrl+l")
            x("type", "zzz")
            wait("Git typed", lambda: screen().crop(field).tobytes() != before)
            x("key", "Escape")

    def test_a_closed_view_in_a_tab_is_not_selected(self):
        with self.stacked():
            click(211, 68)  # Unpin both views.
            at_rest()
            self.stalled(press(2, FILES), press(1, FILES))
            wait("Git stays", git_shown)

    def test_the_menu_of_an_old_header_shows_its_view(self):
        with self.stacked():
            self.files_in_front()
            self.stalled(press(1, GIT), press(3, (150, 68)))
            x("key", "Escape")
            wait("Files in front again", src_folder)
            click(142, file_row(1))
            wait("Editor beside Files", lambda: len(dividers()) == 2)
            click(702, 68)  # Close Editor.
            wait("Editor closed", lambda: len(dividers()) == 1)


if __name__ == "__main__":
    unittest.main()
