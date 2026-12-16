"""Hide a focused Yazi dock on X11 with manual input-method confirmation."""

import os
import shutil
import subprocess as sp
import unittest
from contextlib import closing
from pathlib import Path

from crash import shell, window
from flow import CLI, SOCKET, Connection, click, wait, x
from workspace import send, title

from tests.test_daemon import visible


class YaziFocus(unittest.TestCase):
    @unittest.skipUnless(shutil.which("yazi"), "install the unmodified yazi executable")
    def test_hide_waits_for_ime_confirmation_before_returning_to_the_shell(self):
        if os.getenv("GLADTERM_NATIVE_TEST") != "1":
            self.fail("Use native-ui/tests/run.sh")
        daemon = self.enterContext(sp.Popen([*CLI, "serve"], cwd=Path.home()))
        self.addCleanup(daemon.terminate)
        wait("private daemon", Path(SOCKET).is_socket)
        api = self.enterContext(closing(Connection(SOCKET)))
        shell(api)

        def frame(sid):
            return api.call("poll", id=sid, after=0, wait=0)

        with window(1, cli=["env", "XMODIFIERS=@im=ibus", *CLI]) as wid:
            title(wid, "Session 1")
            x("key", "ctrl+shift+l", "Escape")
            title(wid, "Layout")
            x("key", "y")
            title(wid, "Session 2")
            wait("Yazi ready", lambda: "alt" in frame(2)["modes"])
            wait("docked shell", lambda: frame(1)["cols"] < 70)

            click(320, 69)  # Hide the left dock.
            send("echo pending")
            title(wid, "Session 2")
            x("key", "Escape")
            title(wid, "Session 1")
            wait("dock hidden", lambda: frame(1)["cols"] == 100)
            send("echo $((7*9))")
            wait("shell receives new input", lambda: "\n63\n" in visible(frame(1)))
            self.assertNotIn("pending", visible(frame(1)))


if __name__ == "__main__":
    unittest.main()
