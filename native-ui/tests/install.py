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
from flow import ROOT, Connection, keep_sessions, terminal_active, wait, x
from gi.repository import Gio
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
    for license_file in (ROOT / "assets/fonts").glob("*-OFL.txt"):
        installed = home / ".local/lib/gladterm" / license_file.name
        assert installed.read_bytes() == license_file.read_bytes()
    run("desktop-file-validate", desktop)
    run(client, "plugin", "list")
    run(client, "--socket", control, "open", "--detach", ok=False)
    assert not control.exists()

    # Start through GIO with a space and non-ASCII characters in Exec.
    config = home / ".config/gladterm"
    keep_sessions(config)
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
        entry = desktop.read_text()
        assert f'Exec="{client}" %F\n' in entry and "\nMimeType=text/plain;\n" in entry
        assert (
            "Icon=gladterm" in entry
            and icon.read_bytes()
            == (ROOT / "packaging/linux/gladterm.svg").read_bytes()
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
                wait(
                    "reattach",
                    lambda: x("getwindowname", wid) == "GladTerm · Session 1",
                )
                x("type", "echo $((n*8))")
                x("key", "Return")
                wait("original shell state", lambda: "\n48\n" in frame())
            wait("released shell", lambda: "running detached" in run(client, "list"))
            # A desktop may still have the icon's bare "open" command cached.
            cached = home / "gladterm.desktop"
            cached.write_text(
                f'[Desktop Entry]\nType=Application\nName=GladTerm\nExec="{client}" open\n'
            )
            sp.run(["gio", "launch", cached], cwd=home, timeout=10, check=True)
            wid = x(
                "search", "--sync", "--onlyvisible", "--name", "GladTerm"
            ).splitlines()[0]
            x("windowfocus", wid)
            wait(
                "icon resumes the saved shell",
                lambda: x("getwindowname", wid) == "GladTerm · Session 1",
            )
            x("type", "echo $((n*9))")
            x("key", "Return")
            wait("same Bash through the icon", lambda: "\n54\n" in frame())
            x("key", "ctrl+shift+t")
            wait("two tabs", lambda: x("getwindowname", wid) == "GladTerm · Session 2")
            close_window(wid)

            def controllers():
                return [
                    s["id"] for s in api.call("list")["sessions"] if s["controlled"]
                ]

            wait("two detached shells", lambda: not controllers())
            sp.run(["gio", "launch", cached], cwd=home, timeout=10, check=True)
            wait("both saved tabs reattached", lambda: sorted(controllers()) == [1, 2])
            wid = x(
                "search", "--sync", "--onlyvisible", "--name", "GladTerm"
            ).splitlines()[0]
            wait(
                "second tab selected",
                lambda: x("getwindowname", wid) == "GladTerm · Session 2",
            )
            close_window(wid)
            wait("tabs released", lambda: not controllers())
            Gio.DesktopAppInfo.new_from_filename(str(desktop)).launch_action(
                "New", None
            )
            wait(
                "explicit new window starts another shell", lambda: controllers() == [3]
            )
            wid = x(
                "search", "--sync", "--onlyvisible", "--name", "GladTerm"
            ).splitlines()[0]
            wait(
                "new terminal",
                lambda: x("getwindowname", wid) == "GladTerm · Session 3",
            )
            close_window(wid)
            wait("new shell released", lambda: not controllers())
            for tab in (2, 3):
                run(client, "close", str(tab))
            run(client, "close", "1")
            gtk = [client, "open", "--ui", "gtk"]
            with window(cli=[*gtk, "--", "/bin/echo", "Installed GTK"]):
                wait(
                    "GTK session",
                    lambda: api.call("list")["sessions"][0]["exit"] is not None,
                )
            original = api.call("list")
            (session,) = original["sessions"]
            gtk_id = str(session["id"])
            run(client, "close", gtk_id)
            project = home / "第二个项目"
            project.mkdir()
            (project / "example").write_text("only in project\n")
            sid = int(run(client, "open", "--cd", project.name, "--detach"))
            with window(sid, [client]) as wid:

                def output(tab):
                    return visible(api.call("poll", id=tab, after=0, wait=0))

                wait("project prompt", lambda: "ready>" in output(sid))
                x("type", "cat example && cd /tmp && echo $((9*9))")
                x("key", "Return")
                wait("project file", lambda: "only in project" in output(sid))
                wait("moved to /tmp", lambda: "\n81\n" in output(sid))
                x("key", "ctrl+shift+t")
                wait("new tab", lambda: len(api.call("list")["sessions"]) == 2)
                wait("new prompt", lambda: "ready>" in output(sid + 1))
                wait(
                    "new tab focused",
                    lambda: (
                        x("getwindowname", wid) == f"GladTerm · Session {sid + 1}"
                        and terminal_active()
                    ),
                )
                x("type", "pwd")
                x("key", "Return")
                wait(
                    "current directory of the first tab",
                    lambda: "\n/tmp\n" in output(sid + 1),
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
