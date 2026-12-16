"""Install in an isolated HOME and launch the actual Linux desktop entry."""

import os
import signal
import socket
import struct
import subprocess as sp
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
from pathlib import Path

from crash import window
from flow import ROOT, Connection, wait, x
from sessions import close_window

from tests.test_daemon import visible


def exercise():
    home = Path.home() / "GladTerm 试用"
    home.mkdir()
    client = home / ".local/bin/gladterm"
    desktop = home / ".local/share/applications/gladterm.desktop"
    install = ROOT / "scripts/install.sh"
    control = Path(os.environ["XDG_RUNTIME_DIR"]) / f"gladterm-{os.getuid()}/control"
    os.environ.update(HOME=str(home), SHELL="/bin/bash", PS1="ready> ")

    def run(*args, ok=True, cwd=home):
        result = sp.run(
            args, cwd=cwd, capture_output=True, timeout=10, text=True, check=False
        )
        assert (result.returncode == 0) == ok, (args, result.stderr)
        return result.stdout if ok else result.stderr

    def owner():
        with socket.socket(socket.AF_UNIX) as s:
            s.connect(str(control))
            pid, uid, _ = struct.unpack(
                "3i", s.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12)
            )
            assert uid == os.getuid()
            return pid

    def start(index):
        return int(
            run(
                client,
                "open",
                "--detach",
                "--",
                "/bin/sh",
                "-c",
                f"echo {index}; read line",
            )
        )

    client.parent.mkdir(parents=True)
    client.write_text("unrelated")
    assert "out of the way" in run(install, ok=False)
    assert client.read_text() == "unrelated"
    client.unlink()
    run(install)
    run("desktop-file-validate", desktop)
    run(client, "plugin", "list")
    run(client, "--socket", control, "open", "--detach", ok=False)
    assert not control.exists()

    # Start through GIO with a space and non-ASCII characters in Exec.
    config = home / ".config/gladterm"
    config.mkdir(parents=True, exist_ok=True)
    startup = config / "startup.lua"
    script = """
    if argv[1] == "/bin/bash" then
        argv = {"/bin/bash", "--noprofile", "--norc", "-i"}
        env.PS1 = "ready> "
    end
    """
    startup.write_text(script)
    try:
        icon = home / ".local/share/icons/hicolor/scalable/apps/gladterm.svg"
        assert (
            "Icon=gladterm" in desktop.read_text()
            and icon.read_bytes() == (ROOT / "assets/gladterm.svg").read_bytes()
        )
        sp.run(["gio", "launch", desktop], cwd=home, timeout=10, check=True)
        wid = x("search", "--sync", "--onlyvisible", "--name", "GladTerm").splitlines()[
            0
        ]
        x("windowmove", wid, 0, 0, "windowfocus", wid)
        wait(
            "new shell window",
            lambda: x("getwindowname", wid) == "GladTerm · Session 1",
        )
        daemon = owner()
        with closing(Connection(str(control))) as api:

            def frame():
                return visible(api.call("poll", id=1, after=0, wait=0))

            wait("desktop shell", lambda: "ready>" in frame())
            x("type", "n=6; echo $((n*7))")
            x("key", "Return")
            wait("calculation", lambda: "\n42\n" in frame())
            close_window(wid)
            wait("detached", lambda: "running detached" in run(client, "list"))
            assert "Sessions remain" in run(client, "stop", ok=False)
            run(install)
            assert daemon == owner()
            with window(cli=[client]) as wid:
                wait("picker", lambda: x("getwindowname", wid) == "GladTerm · Sessions")
                x("key", "Return")
                wait(
                    "reattach",
                    lambda: x("getwindowname", wid) == "GladTerm · Session 1",
                )
                x("type", "echo $((n*8))")
                x("key", "Return")
                wait("original shell state", lambda: "\n48\n" in frame())
            run(client, "close", "1")
            gtk = [client, "open", "--ui", "gtk", "--rich"]
            with window(cli=[*gtk, "--", "/bin/echo", "# Installed Lens"]):

                def copied_heading():
                    x("mousemove", 120, 110, "click", 1, "key", "ctrl+a", "ctrl+c")
                    copied = sp.run(
                        ["xclip", "-selection", "clipboard", "-o"],
                        capture_output=True,
                        timeout=4,
                        check=False,
                    )
                    return copied.stdout.strip() == b"Installed Lens"

                wait("copy the rendered heading in GTK Reader", copied_heading)
            original = api.call("list")
            (session,) = original["sessions"]
            gtk_id = str(session["id"])
            run(client, "close", gtk_id)
            project = home / "第二个项目"
            project.mkdir()
            (project / "example").write_text("only in project\n")
            sid = int(run(client, "open", "--cd", project.name, "--detach"))
            with window(sid, [client]):

                def output(tab):
                    return visible(api.call("poll", id=tab, after=0, wait=0))

                wait("project prompt", lambda: "ready>" in output(sid))
                x("type", "cat example && cd /tmp")
                x("key", "Return")
                wait("project file", lambda: "only in project" in output(sid))
                x("key", "ctrl+shift+t")
                wait("new tab", lambda: len(api.call("list")["sessions"]) == 2)
                wait("new prompt", lambda: "ready>" in output(sid + 1))
                x("type", "cat example")
                x("key", "Return")
                wait(
                    "same launch directory",
                    lambda: "only in project" in output(sid + 1),
                )
            for tab in (sid, sid + 1):
                run(client, "close", str(tab))
        run(client, "stop")
        assert not control.exists()

        # A stale socket is recoverable. A regular file is never removed.
        control.write_text("keep")
        run(client, "open", "--detach", ok=False)
        assert control.read_text() == "keep"
        control.unlink()
        with socket.socket(socket.AF_UNIX) as stale:
            stale.bind(str(control))
        with ThreadPoolExecutor(max_workers=5) as pool:
            ids = sorted(pool.map(start, range(5)))
        assert ids == [1, 2, 3, 4, 5]
        # A GTK launch delayed across the restart must leave the new session alone.
        stale = run(
            "/usr/bin/python3",
            "-EsB",
            "-m",
            "ui.app",
            control,
            gtk_id,
            "--instance",
            original["instance"],
            cwd=client.resolve().parent,
            ok=False,
        )
        assert "service changed" in stale
        assert "controlled" not in run(client, "list")
        for sid in ids:
            run(client, "close", str(sid))
        run(client, "stop")
        run(install, "--uninstall")
        assert (
            not client.is_symlink()
            and not desktop.is_symlink()
            and not icon.is_symlink()
        )
        assert startup.read_text() == script
        print(
            "Installed desktop, auto-start, same Bash on upgrade, idle stop, concurrent launch and uninstall passed."
        )
    finally:
        if control.is_socket():
            os.kill(owner(), signal.SIGTERM)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh on a private display")
    exercise()
