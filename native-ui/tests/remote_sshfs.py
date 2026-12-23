"""Optional real loopback SSHFS case. Prepare sshd as in tests/ssh_tunnel.py.
Install sshfs and fusermount3 or add their directories to PATH, then run

    native-ui/tests/run.sh native-ui/tests/remote_sshfs.py

The test creates and removes a single private user mount.
"""

import os
import subprocess as sp
import unittest
from contextlib import contextmanager
from pathlib import Path
from time import monotonic

from builtin_views import ProjectDesktop
from editor import clipboard, keys
from flow import click, paste, return_to_main, title, wait, x
from remote_files import exercise

from tests.ssh_tunnel import isolated_server


@contextmanager
def sshfs():
    # The keyboard test chooses the last volume. Never navigate an unrelated one.
    if any(
        row.split(" - ")[-1].split()[0] in ("fuse.sshfs", "fuse3.sshfs", "sshfs")
        for row in Path("/proc/self/mountinfo").read_text(errors="replace").splitlines()
    ):
        raise unittest.SkipTest("Run in a desktop without existing SSHFS mounts")
    destination = Path.home() / "mount with space"
    destination.mkdir()
    with isolated_server(None) as (config, accept):
        cmd = [
            "sshfs",
            "-f",
            "-F",
            config,
            "-o",
            "StrictHostKeyChecking=yes,BatchMode=yes",
            "workstation:/project",
            destination,
        ]
        with sp.Popen(cmd, stdin=sp.DEVNULL) as job:
            try:
                with accept():
                    wait("private SSHFS mount", destination.is_mount, timeout=5)
                    try:
                        yield destination, config.parent / "project"
                    finally:
                        sp.run(["fusermount3", "-u", destination], check=True)
            finally:
                job.terminate()


class MountedSearch(ProjectDesktop):
    def test_edit_and_search_over_sshfs(self):
        with sshfs() as (folder, backing):
            # One match in the final line forces the search to read 16 MiB.
            # Populate the project before SSHFS caches the directory listing.
            # The hidden folder is skipped during the first search.
            name = "large.txt"
            line = b"x" * 4095 + b"\n"
            (backing / ".measure").mkdir()
            with (backing / ".measure" / name).open("wb") as file:
                file.write(line * 4095)
                file.write(b"remote_tail_probe".ljust(4095, b"x") + b"\n")
            exercise(self, folder, backing)
            folder /= ".measure"
            with self.project_window() as wid:
                keys("ctrl+alt+f")
                title(wid, "File")
                keys("ctrl+l")
                paste(str(folder))
                keys("Tab")
                start = monotonic()
                paste("remote_tail_probe")

                def result():
                    x("key", "ctrl+shift+c")
                    return clipboard() == str(folder / name)

                wait("match on last line", result)
                print(
                    f"16 MiB SSHFS paste to selected path: {monotonic() - start:.3f}s"
                )
                keys("Escape")
                return_to_main(wid)
                click(380, 380)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    unittest.main(verbosity=2)
