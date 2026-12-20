"""Exercise a private AppImage copy, including replacement and removal."""

import argparse
import os
import shutil
import subprocess as sp
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from flow import keep_sessions, wait, x
from sessions import close_window


def exercise(current, previous):
    keep_sessions()
    # Hosted runners need not have FUSE. Exercise the real runtime in either mode.
    os.chdir(Path.home())
    os.environ["SHELL"] = "/bin/bash"
    sandbox = Path.home() / "appimage-test"
    sandbox.mkdir()
    os.environ["XDG_CACHE_HOME"] = str(sandbox / "cache")
    image = sandbox / "GladTerm.AppImage"
    cache = sandbox / "cache/gladterm/appimage"
    settings = Path.home() / ".config/gladterm/settings.json"
    saved = settings.read_bytes()

    def run(*args):
        return sp.check_output([image, *args], text=True, timeout=30).strip()

    def install(source):
        # A FUSE mount can still have the old inode open after its window exits.
        download = sandbox / source.name
        shutil.copyfile(source, download)
        download.chmod(0o755)
        download.replace(image)
        before = set(cache.glob("*"))
        if source == current:
            with ThreadPoolExecutor(max_workers=2) as pool:
                first, second = pool.map(run, ["--version", "--version"])
            assert first == second
        else:
            first = run("--version")
        assert first.startswith("GladTerm ")
        assert len(set(cache.iterdir()) - before) == 1
        return first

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

                def output():
                    return sp.run(
                        [cli, "cli", "--window", pid, "get-text"],
                        capture_output=True,
                        check=False,
                        text=True,
                        timeout=10,
                    ).stdout.splitlines()

                wait(
                    "attached Bash prompt",
                    lambda: any(s.strip() for s in output()),
                    timeout=30,
                )
                x("type", "--delay", "25", command)
                x("key", "Return")
                wait(f"Expected {result} in the terminal", lambda: result in output())
                close_window(wid)
                assert window.wait(timeout=20) == 0
            finally:
                if window.poll() is None:
                    window.kill()

    first = install(previous or current)
    session = run("open", "--detach")
    try:
        attach("n=157; echo $((n*3))", "471")
        if previous:
            assert install(current) != first
        attach("echo $((n*7))", "1099")
        other = run("open", "--detach")
        assert other != session
        run("close", other)
    finally:
        run("close", session)
        run("stop")
    image.unlink()
    shutil.rmtree(cache)
    assert settings.read_bytes() == saved
    print(
        "AppImage restored the shell variable, opened another PTY and kept settings after removal."
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path)
    parser.add_argument("--previous", type=Path)
    parser.add_argument("--extract", action="store_true")
    args = parser.parse_args()
    if args.extract:
        os.environ["APPIMAGE_EXTRACT_AND_RUN"] = "1"
    exercise(args.image.resolve(), args.previous.resolve() if args.previous else None)
