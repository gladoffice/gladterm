"""Linux package rollback on the private X display of linux-update.sh."""

import json
import os
import shutil
import subprocess as sp
import sys
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path

# Before a package named tests of the system.
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from tests.processes import listens


def copy_profile(source, destination):
    for folder in ("config", "state"):
        shutil.copytree(source / folder, destination / folder, symlinks=True)


def identities(board):
    return board["instance"], {s["id"]: s["pid"] for s in board["sessions"]}


def wait_for(process, description, ready):
    end = time.monotonic() + 30
    while process.poll() is None and time.monotonic() < end:
        if ready():
            return
        time.sleep(0.1)
    raise RuntimeError(f"Could not {description} (process status {process.poll()})")


def exercise(home, old, new):
    config = home / "config/gladterm"
    config.mkdir(parents=True)
    settings = config / "settings.json"
    layout = home / "state/gladterm/last-window.json"
    saved = [{"agent": "sample", "level": "read"}]
    settings.write_text(
        json.dumps(
            {
                "font_size": 16,
                "check_updates": False,
                "agent_input": "deny",
                "agent_permissions": saved,
                "close_window": "keep",
            }
        )
    )
    env = {
        "HOME": str(home),
        "XDG_RUNTIME_DIR": str(home),
        "XDG_CONFIG_HOME": str(home / "config"),
        "XDG_STATE_HOME": str(home / "state"),
        "XDG_SESSION_TYPE": "x11",
        "DISPLAY": os.environ["DISPLAY"],
        "PATH": "/usr/bin:/bin",
        "SHELL": "/bin/bash",
        "LANG": "C.UTF-8",
        "LP_NUM_THREADS": "2",
        "GLADTERM_UPDATE_PORT": "0",
        "PIPEWIRE_REMOTE": "none",
        "PULSE_SERVER": "unix:/dev/null",
        "ALSA_CONFIG_PATH": "/dev/null",
    }
    if "XAUTHORITY" in os.environ:
        env["XAUTHORITY"] = os.environ["XAUTHORITY"]
    cli = home / ".local/bin/gladterm"
    socket = home / f"gladterm-{os.getuid()}/control"

    def run(*args):
        return sp.check_output(args, cwd=home, env=env, text=True, timeout=30).strip()

    def install(package):
        expected = run(package / "target/release/gladterm", "--version")
        run(package / "scripts/install.sh")
        assert run(cli, "--version") == expected
        print(f"Installed {expected}", flush=True)
        return expected.removeprefix("GladTerm ")

    def board():
        return json.loads(run(cli, "list", "--json"))

    @contextmanager
    def running(*args):
        with sp.Popen([cli, *args], env=env, cwd=home) as process:
            try:
                yield process
                assert process.wait(timeout=15) == 0
            finally:
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=5)
                    except sp.TimeoutExpired:
                        process.kill()

    events = home / "example.jsonl"
    events.write_text(
        '{"event":"input"}\n{"event":"length","n":1,"size":7,"extra":true}\n'
        '{"event":"ready"}\n'
    )

    transcript = home / ".claude/projects/demo/sample.jsonl"
    transcript.parent.mkdir(parents=True)
    message = '{"type":"user","sessionId":"sample","message":{"content":"violet"}}\n'
    transcript.write_text(message)
    index = layout.parent / "conversation-index"

    def indexes():
        return set(index.rglob("*.messages"))

    def window(count, size, change, earlier=frozenset()):
        replay = json.loads(run(cli, "plugin", "replay", "length", events))
        assert replay["idle"] and "**7**" in replay["blocks"][1]["text"]
        with running() as desktop:

            def attached():
                sessions = board()["sessions"]
                return len(sessions) == count and all(s["controlled"] for s in sessions)

            wait_for(desktop, "restore the original tabs", attached)
            hits = json.loads(run(cli, "search", "conversations", "violet", "--json"))
            assert [hit["conversation"] for hit in hits["matches"]] == ["sample"]
            assert transcript.read_text() == message
            wait_for(
                desktop, "index the conversation", lambda: indexes() - earlier
            )
            if count == 1:
                run(cli, "tab", "new", "--", "/bin/bash", "--norc", "-i")
            else:
                colors = json.loads(run(cli, "theme", "show", "--json"))
                assert colors["dark"]["interface"]["toolbar"] == f"#1122{size}"
            run(
                cli,
                "theme",
                "set",
                "--for",
                "interface",
                "--mode",
                "dark",
                f"toolbar=#1122{change}",
            )
            for key, value in (("font_size", size), ("agent_input", "deny")):
                entry = json.loads(run(cli, "settings", "get", key, "--json"))
                assert entry["value"] == value
            run(cli, "settings", "set", f"font_size={change}")
            run(cli, "window", "close", "--keep")
        data = json.loads(settings.read_text())
        assert data["font_size"] == change and data["agent_permissions"] == saved
        assert len(json.loads(layout.read_text())["tabs"]) == 2

    def shells(original, step):
        # The command line never contains its expected output. Both shells must
        # remember a different variable through two changes of the installation.
        assert identities(board()) == original
        for sid in original[1]:
            at = ("--session", str(sid))
            init = f"n={100 + sid}; " if step == 0 else ""
            run(
                cli,
                "terminal",
                "send",
                init + f"echo kept-$((n+{step}))",
                "--enter",
                *at,
            )
            run(
                cli,
                "terminal",
                "wait",
                "--regex",
                f"^kept-{100 + sid + step}$",
                "--timeout",
                "10",
                *at,
            )

    previous = install(old)
    with running("serve") as daemon:
        wait_for(daemon, "start the old service", lambda: listens(socket))
        adapter = Path(__file__).resolve().parents[1] / "plugins/length.chat.lua"
        run(cli, "plugin", "install", adapter)
        window(1, 16, 17)
        original = identities(board())
        assert len(original[1]) == 2
        shells(original, 0)
        backup = home / "backup"
        copy_profile(home, backup)

        current = install(new)
        assert current != previous, "Supply packages from different builds"
        assert run(cli, "update", "service") == previous
        earlier = indexes()
        # Builds of the same version share an index.
        same = current.split()[0] == previous.split()[0]
        window(2, 17, 18, set() if same else earlier)
        both = indexes()
        assert earlier <= both
        shells(original, 1)

        # Keep a future value through a real save in the older desktop.
        data = json.loads(settings.read_text())
        data["future"] = {"choice": [1, 2]}
        settings.write_text(json.dumps(data))
        tabs = json.loads(layout.read_text())
        tabs["tabs"][0]["future"] = True
        layout.write_text(json.dumps(tabs))
        palette = json.loads((config / "themes/custom-interface.json").read_text())
        palette.update(name="Future", extra=True)
        unknown = config / "themes/Future.gladtheme.json"
        unknown.write_text(json.dumps(palette))
        install(old)
        window(2, 18, 19)
        assert both <= indexes()
        assert json.loads(unknown.read_text()) == palette
        after = json.loads(settings.read_text())
        for key in ("future", "notification_request", "enabled_plugins"):
            assert after[key] == data[key], key
        shells(original, 2)

        for folder in ("config", "state"):
            (home / folder).rename(home / f"{folder}-later")
        copy_profile(backup, home)
        window(2, 17, 20)
        shells(original, 3)
        for sid in original[1]:
            run(cli, "close", str(sid))
        run(cli, "stop")

    # Reverse the two peers as well. A new service may reuse session numbers.
    install(new)
    with running("serve") as daemon:
        wait_for(daemon, "start the new service", lambda: listens(socket))
        run(cli, "open", "--detach", "--", "/bin/bash", "--norc", "-i")
        second = identities(board())
        assert second[0] != original[0] and len(second[1]) == 1
        shells(second, 0)
        install(old)
        assert run(cli, "update", "service") == current
        shells(second, 1)
        run(cli, "close", str(next(iter(second[1]))))
        run(cli, "stop")
    print("Both client versions kept the running shells and restored the profile.")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="gt-") as directory:
        exercise(Path(directory), *[Path(arg).resolve() for arg in sys.argv[1:]])
