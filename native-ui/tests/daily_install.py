"""Use the daily and development builds side by side under a private HOME."""

import json
import os
import shlex
import subprocess as sp
from contextlib import ExitStack, chdir
from pathlib import Path

from crash import window
from flow import ROOT, keep_sessions, wait, x
from sessions import close_window
from workspace import send, title

from tests.processes import wait_for_service


def exercise():
    home = Path.home()
    dev = ROOT / "gladterm"
    daily = home / ".local/bin/gladterm-daily"
    install = ROOT / "scripts/install.sh"
    desktop = home / ".local/share/applications/gladterm-daily.desktop"
    config = home / "settings"
    state = home / "state"
    os.environ.update(
        XDG_CONFIG_HOME=str(config), XDG_STATE_HOME=str(state), SHELL="/bin/bash"
    )

    def run(*args):
        return sp.check_output(args, cwd=home, timeout=15, text=True)

    def overview(client):
        return json.loads(run(client, "list", "--json"))

    def processes(client):
        return {s["id"]: s["pid"] for s in overview(client)["sessions"]}

    def start(stack, client, name):
        profile = config / client.name
        keep_sessions(profile)
        (profile / "window.lua").write_text(f'gladterm.set_tab_title("{name}")\n')
        (profile / "startup.lua").write_text(
            'if argv[1] == "/bin/bash" then\n'
            '    argv = {"/bin/bash", "--noprofile", "--norc", "-i"}\n'
            f'    env.PS1 = "{name}> "\n'
            "end\n"
        )
        daemon = stack.enter_context(sp.Popen([client, "serve"], cwd=home))
        stack.callback(daemon.terminate)
        socket = home / f"{client.name}-{os.getuid()}/control"
        wait_for_service(daemon, socket)
        wid = stack.enter_context(window(cli=[client]))
        title(wid, f"Session 1 · {name}")
        wait("profile prompt", lambda: f"{name}>" in run(client, "cli", "get-text"))
        return wid

    run(install)
    run(install, "--daily")
    # Keep both real launchers on PATH. The test program checks which daemon
    # gave it the managed settings, without opening a personal account.
    program = daily.parent / "claude"
    program.write_text(
        '#!/bin/sh\n[ "$1" = --settings ] && [ -f "$2" ] || exit 1\n'
        'echo "Managed $GLADTERM_PROFILE session"\nread -r line\n'
    )
    program.chmod(0o700)
    os.environ["PATH"] = f"{daily.parent}:{os.environ['PATH']}"
    run("desktop-file-validate", desktop)
    assert (
        "Name=GladTerm Daily" in desktop.read_text()
        and f'Exec="{daily}" %F\n' in desktop.read_text()
    )
    with chdir(home), ExitStack() as stack:
        other = start(stack, dev, "Build")
        primary = start(stack, daily, "Daily")
        for client, wid in [(dev, other), (daily, primary)]:
            (entry,) = json.loads(run(client, "cli", "list-windows", "--json"))
            assert entry["window"] == int(x("getwindowpid", wid))
        assert not (config / "gladterm/plugins/length.chat.lua").exists()
        run(daily, "plugin", "install", ROOT / "plugins/length.chat.lua")
        assert "length.chat.lua" in run(daily, "plugin", "list")
        assert "length.chat.lua" not in run(dev, "plugin", "list")
        # A regular shell sees the user's XDG environment. Running the
        # checkout's CLI from this shell must still target the development daemon.
        send('printf "%s|%s|%s\\n" "$HOME" "$XDG_CONFIG_HOME" "$XDG_STATE_HOME"')
        wait(
            "original shell environment",
            lambda: f"{home}|{config}|{state}" in run(daily, "cli", "get-text"),
        )
        for wid, target in [(primary, dev), (other, daily)]:
            x("windowfocus", wid)
            send(f"{shlex.quote(str(target))} open --detach -- /bin/echo nested")
            wait(
                "nested session",
                lambda target=target: len(overview(target)["sessions"]) == 2,
            )
        before = processes(daily)
        run(install, "--daily")
        assert processes(daily) == before
        for client, wid in [(daily, primary), (dev, other)]:
            x("windowfocus", wid)
            original = processes(client)
            send('source ~/.local/lib/"$GLADTERM_PROFILE"/gladterm-chat.sh && claude')
            wait(
                "Chat in the originating profile",
                lambda client=client: (
                    f"Managed {client.name} session" in run(client, "cli", "get-text")
                ),
            )
            assert processes(client) == original
            x("key", "ctrl+shift+t")
            title(wid, "Session 3")
            close_window(wid)
            layout = state / client.name / "last-window.json"
            wait("saved window", layout.is_file)
            saved = json.loads(layout.read_text())
            assert saved["instance"] == overview(client)["instance"]
            assert [tab["id"] for tab in saved["tabs"]] == [1, 3]
    run(install, "--daily", "--uninstall")
    assert not daily.is_symlink() and not desktop.is_symlink()
    assert not (home / ".local/lib/gladterm-daily").exists()
    assert (home / ".local/lib/gladterm/gladterm-chat.sh").is_file()
    assert (home / ".local/bin/gladterm").is_file()
    assert (config / "gladterm-daily/plugins/length.chat.lua").is_file()
    print(
        "Two PTY 1s, launch scripts, CLI windows, plugins, layouts, daily update and removal stayed independent."
    )


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh on a private X display")
    exercise()
