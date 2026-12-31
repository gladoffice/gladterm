"""Show reported ACP status before and after a turn, then replay on reattach."""

import os
import subprocess as sp
from pathlib import Path

import classic
from crash import window
from editor import clipboard
from flow import (
    CLI,
    ROOT,
    click,
    count,
    return_to_main,
    screen,
    settings_window,
    wait,
    x,
)
from workspace import send

from tests.opencode_acp import ready
from tests.processes import wait_for_service
from tests.test_acp import STATUS_AGENT


def exercise(project):
    bar = (0, 810, 940, 836)
    panel = (14, 108, 900, 395)

    def usage():
        # A 1200/8192 context window fills about 8 px of the 52 px meter.
        return count(classic.ACCENT, (776, 814, 940, 834)) >= 15

    def details():
        return count(classic.PANEL, panel) > 160000

    with window(
        cli=[
            CLI[0],
            "run",
            "python3",
            "--acp",
            "--cd",
            project,
            "--",
            "-c",
            STATUS_AGENT,
        ]
    ):
        wait("Chat open", ready)
        for command in ("/model", "!pwd"):
            send(command)
            x("key", "ctrl+a", "ctrl+c")
            wait(
                "unsupported command kept in draft",
                lambda text=command: clipboard() == text,
            )
            x("key", "BackSpace")
        before = screen().crop(bar)
        assert not usage()
        send("status please")
        wait("context meter", usage)
        wait("Chat ready", ready)
        assert screen().crop(bar) != before
        screen().save(ROOT / "native-ui/target/acp-status.png")
        click(720, 823)
        wait("inspect session details", details)
        screen().save(ROOT / "native-ui/target/acp-details.png")
        click(844, 120)
        wait("copy diagnostics", lambda: "stdio JSON-RPC" in clipboard())
        text = clipboard()
        assert str(project) not in text and "status please" not in text
        click(720, 823)
        wait("dismiss details", lambda: not details())
        x("windowsize", x("getwindowfocus"), 520, 460)
        wait(
            "compact percentage",
            lambda: count(classic.PANEL, (1, 407, 519, 429)) > 7000,
        )
        screen().crop((0, 0, 520, 460)).save(ROOT / "native-ui/target/acp-compact.png")

    with window(sid=1, cli=[CLI[0]]) as wid:
        wait("reattached Chat", ready)
        wait("restored meter", usage)
        # Chat's ACP statusline and the common PTY bar have separate font roles.
        pty = (8, 838, 126, 862)

        def enlarge(role):
            x("key", "ctrl+comma")
            settings_window(wid)
            x("key", "ctrl+2", role, *(["Tab"] * 6), *(["Right"] * 5), "ctrl+s")
            return_to_main(wid)
            wait("Chat visible", usage)

        initial = screen()
        enlarge("alt+8")
        wait("ACP statusline enlarged", lambda: screen().crop(bar) != initial.crop(bar))
        larger = screen()
        assert larger.crop(pty) == initial.crop(pty)
        enlarge("alt+7")
        wait("PTY bar enlarged", lambda: screen().crop(pty) != initial.crop(pty))
        # The taller PTY bar moves the statusline up without changing it.
        text = larger.crop((0, 812, 940, 834))
        assert any(
            screen().crop((0, 812 - up, 940, 834 - up)) == text for up in range(1, 12)
        )
        events = next(
            project.parent.glob("gladterm-*/events-*/events.jsonl")
        ).read_text()
        assert events.count('"submitted"') == 1
        assert str(project) not in events


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    home = Path.home()
    project = home / "example"
    project.mkdir()
    with sp.Popen([CLI[0], "serve"], cwd=home) as daemon:
        try:
            wait_for_service(daemon, home / f"gladterm-{os.getuid()}/control")
            exercise(project)
        except Exception:
            screen().save(ROOT / "native-ui/target/failed-acp-status.png")
            raise
        finally:
            daemon.terminate()
    print("ACP status, context meter, details, compact layout and replay passed.")
