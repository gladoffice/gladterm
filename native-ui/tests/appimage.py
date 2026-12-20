"""Close the AppImage, reconnect to the original PTY and start another shell."""

import os
import subprocess as sp
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from flow import keep_sessions, wait, x
from sessions import close_window


def exercise(image):
    keep_sessions()
    # Hosted runners need not have FUSE. Exercise the real runtime in either mode.
    os.chdir(Path.home())
    os.environ["SHELL"] = "/bin/bash"

    def run(*args):
        return sp.check_output([image, *args], text=True, timeout=30).strip()

    def attach(command, result):
        with sp.Popen([image, "attach", session]) as window:
            try:
                wid = sp.check_output(
                    [
                        "timeout",
                        "45",
                        "xdotool",
                        "search",
                        "--sync",
                        "--onlyvisible",
                        "--name",
                        ".",
                    ],
                    text=True,
                ).splitlines()[0]
                pid = x("getwindowpid", wid)
                cli = Path(f"/proc/{pid}/exe").resolve().with_name("gladterm")
                x("windowfocus", wid)
                x("type", "--delay", "25", command)
                x("key", "Return")

                def output():
                    return sp.run(
                        [cli, "cli", "--window", pid, "get-text"],
                        capture_output=True,
                        check=False,
                        text=True,
                        timeout=5,
                    ).stdout.splitlines()

                wait(f"Expected {result} in the terminal", lambda: result in output())
                close_window(wid)
                assert window.wait(timeout=20) == 0
            finally:
                if window.poll() is None:
                    window.kill()

    with ThreadPoolExecutor(max_workers=2) as pool:
        first, second = pool.map(run, ["--version", "--version"])
    assert first.startswith("GladTerm ") and first == second
    assert len(list((Path.home() / ".cache/gladterm/appimage").iterdir())) == 1

    session = run("open", "--detach")
    try:
        attach("n=157; echo $((n*3))", "471")
        attach("echo $((n*7))", "1099")
        other = run("open", "--detach")
        assert other != session
        run("close", other)
    finally:
        run("close", session)
        run("stop")
    print("AppImage restored the shell variable across windows and opened another PTY.")


if __name__ == "__main__":
    if "--extract" in sys.argv:
        os.environ["APPIMAGE_EXTRACT_AND_RUN"] = "1"
    exercise(Path(sys.argv[1]).resolve())
