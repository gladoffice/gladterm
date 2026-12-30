"""Test shell routing and offline marks with local ACP fixtures, not vendor services."""

import os
import shutil
import signal
import sys
from pathlib import Path

import classic
from acp_fixture import chat, desktop, typing
from editor import clipboard
from flow import click, colored_mark, count, wait, x
from workspace import send, title

from tests.opencode_acp import ready
from tests.test_daemon import visible

# `gladterm inline` names the agent and only then becomes its helper.
SLOW = """import os, sys, time
sys.path.insert(0, sys.argv[1])
from flow import Connection
api = Connection(os.environ["GLADTERM_SOCKET"])
token, home = os.environ["GLADTERM_SESSION"], os.environ["HOME"]
place = api.call("inline", token=token, reader="acp:kimi", cwd=home)["dir"]
print("Starting...", flush=True)
time.sleep(0.4)
os.environ |= {
    "GLADTERM_EVENT_DIR": place,
    "GLADTERM_EVENT_READER": "acp:kimi",
    "GLADTERM_INLINE": "1",
}
helper = sys.argv[2]
os.execv(helper, [helper, home, f"{home}/kimi", "acp"])
"""


def slow_helper(api):
    """Chat waits for the helper instead of refusing to send until a reload."""
    slow = Path.home() / "slow"
    slow.mkdir()
    shutil.copy(sys.executable, slow / "gladterm")
    (slow / "inline.py").write_text(SLOW)
    helper = Path("target/release/gladterm-acp").resolve()
    send(f"~/slow/gladterm ~/slow/inline.py {Path(__file__).parent} {helper}")
    wait("ACP Chat of a slow helper", ready)
    click(850, 74)  # Exit ACP
    wait("shell after the slow helper", lambda: typing(api))


def exercise(api, wid):
    def shell():
        return typing(api)

    wait("interactive shell", shell)
    for program in ("kimi", "qwen"):
        send(
            '"$GLADTERM_TEST_CLI" inline '
            + program
            + (
                " --acp -- acp"
                if program == "kimi"
                else " --acp -- --acp --experimental-skills"
            )
        )
        wait(f"{program} ACP fixture ready", ready)
        (session,) = api.call("list", agents=True)["sessions"]
        assert session["agent"] == program
        for rect in [(56, 14, 96, 42), (10, 59, 49, 92)]:
            wait("agent icon", lambda r=rect: count((245, 247, 250), r) > 24)
            wait("brand color in tab and Chat", lambda r=rect: colored_mark(r))
        send("status please")
        wait(
            "reported usage", lambda: count(classic.ACCENT, (776, 814, 940, 834)) >= 15
        )
        wait("turn finished", ready)
        click(850, 74)  # Exit ACP
        wait("return to same shell", shell)
    send("echo $((23*17))")
    wait(
        "shell output",
        lambda: "\n391\n" in visible(api.call("poll", id=1, after=0, wait=0)),
    )
    slow_helper(api)
    # The agent dies while someone is typing. The rest of the line, Return
    # included, must not run in Bash. A click resumes typing.
    leaked = Path.home() / "leaked"
    send('"$GLADTERM_TEST_CLI" inline kimi --acp -- acp')
    wait("ACP Chat before a crash", ready)
    target = api.call("foreground", id=1)["target"]
    x("type", "keep this draft")
    os.killpg(target["group"], signal.SIGKILL)
    wait(
        "agent gone",
        lambda: "inline" not in api.call("poll", id=1, after=0, wait=0),
    )
    x("type", f"; touch {leaked}")
    x("key", "Return")
    x("sleep", 0.5)
    assert not leaked.exists()
    assert "leaked" not in visible(api.call("poll", id=1, after=0, wait=0))
    wait("window left Chat", lambda: not chat())
    click(400, 500)
    wait("click resumed the shell", shell)
    send("stty sane; echo $((19*21))")
    wait(
        "shell works after the crash",
        lambda: "\n399\n" in visible(api.call("poll", id=1, after=0, wait=0)),
    )
    # An unavailable shortcut explains itself. It never reaches the program as
    # Ctrl+Z, Tab or Shift+Tab.
    send("cat -v")
    x("key", "ctrl+shift+z", "ctrl+Tab", "ctrl+shift+Tab")
    send("still-here")
    wait(
        "foreground program kept running",
        lambda: (
            "\nstill-here\nstill-here\n"
            in visible(api.call("poll", id=1, after=0, wait=0))
        ),
    )
    x("key", "ctrl+c")
    wait("shell after cat", shell)
    # A delayed launch must not redirect keystrokes from Sessions to Chat.
    send(
        'until test -f "$HOME/start"; do sleep 0.05; done; "$GLADTERM_TEST_CLI" inline kimi --acp -- acp'
    )
    x("key", "ctrl+shift+o")
    title(wid, "Sessions")
    x("key", "ctrl+f")
    x("type", "before")
    (Path.home() / "start").touch()
    wait("inline Chat behind Sessions", ready)
    x("type", "after")
    x("key", "ctrl+a", "ctrl+c")
    wait("Sessions search retained focus", lambda: clipboard() == "beforeafter")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with desktop("acp-shortcuts") as (_, api, wid):
        exercise(api, wid)
    print("Two local ACP fixtures launched from bare names and returned to Bash.")
