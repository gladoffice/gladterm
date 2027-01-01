"""Refuse to run anywhere but in the disposable desktop of native-ui/tests/run.sh."""

import os
import pwd
import re
import sys
from pathlib import Path


def own_display():
    """Whether DISPLAY is the server that xvfb-run started with its own key file."""
    key = os.environ.get("XAUTHORITY", "")
    display = re.fullmatch(r":(\d+)", os.environ.get("DISPLAY", ""))
    try:
        pid = int(Path(f"/tmp/.X{display[1]}-lock").read_text())
        command = Path(f"/proc/{pid}/cmdline").read_text().split("\0")
    except (TypeError, OSError, ValueError):
        return False
    return Path(command[0]).name == "Xvfb" and key != "" and key in command


def require_home():
    """Enough for a program that a driver starts in one of its terminals."""
    home = Path.home()
    info = home.stat()
    if not (
        os.environ.get("GLADTERM_NATIVE_TEST") == "1"
        and home.resolve() != Path(pwd.getpwuid(os.getuid()).pw_dir).resolve()
        and info.st_uid == os.getuid()
        and not info.st_mode & 0o077
    ):
        sys.exit("Run via native-ui/tests/run.sh, which makes a private home.")


def require():
    """Call this before a driver writes a file, opens a window or presses a key."""
    require_home()
    home = Path.home()
    if not (
        os.environ.get("XDG_RUNTIME_DIR") == str(home)
        # It was just made, so nothing in it can be lost. Xvfb leaves a cache.
        and {path.name for path in home.iterdir()} <= {".cache"}
        and "WAYLAND_DISPLAY" not in os.environ
        and own_display()
    ):
        sys.exit("Run via native-ui/tests/run.sh, which makes a private display.")
