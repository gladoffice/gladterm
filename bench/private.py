"""Refuse to run anywhere but in the disposable desktop of native-ui/tests/run.sh."""

import os
import pwd
import sys
from pathlib import Path


def require():
    """Call this before a driver writes a file, opens a window or presses a key."""
    home = Path.home()
    info = home.stat()
    if not (
        os.environ.get("GLADTERM_NATIVE_TEST") == "1"
        and os.environ.get("XDG_RUNTIME_DIR") == str(home)
        and home.resolve() != Path(pwd.getpwuid(os.getuid()).pw_dir).resolve()
        and info.st_uid == os.getuid()
        and not info.st_mode & 0o077
        # It was just made, so nothing in it can be lost. Xvfb leaves a cache.
        and {path.name for path in home.iterdir()} <= {".cache"}
        # xvfb-run names its own display and key file.
        and Path(os.environ.get("XAUTHORITY", "")).parent.name.startswith("xvfb-run.")
        and "WAYLAND_DISPLAY" not in os.environ
    ):
        sys.exit(
            "Run via native-ui/tests/run.sh, which makes a private home and display."
        )
