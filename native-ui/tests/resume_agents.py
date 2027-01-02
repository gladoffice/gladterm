"""Continue agent conversations in a restored window. The agents are harmless scripts."""

import json
import os
import signal
import subprocess as sp
import sys
from contextlib import closing, contextmanager
from pathlib import Path
from time import sleep

HOME = Path.home()
BIN = HOME / ".local/bin"
# Never reach an agent that is installed on this computer.
os.environ["PATH"] = f"{BIN}:{os.environ['PATH']}"

from accessibility import Atspi, accessibility_bus
from cli_permission import button
from crash import window
from flow import CLI, ROOT, Connection, capture, click, title, wait, x
from flow import screen as picture
from sessions import close_window

from tests.processes import program
from tests.test_daemon import visible

CALLS = HOME / "calls"
HOLD = HOME / "hold"
OTHER = HOME / "other"
LISTED = HOME / ".claude/sessions"
SAVED = HOME / ".local/state/gladterm/last-window.json"
SETTINGS = HOME / ".config/gladterm/settings.json"
FIRST, SECOND, THIRD, LOST, FOURTH = (
    f"0198c5a2-7d1e-7c40-9f3a-5b6c7d8e9f0{n}" for n in range(1, 6)
)
SESSION = "one two;$(touch wrong)"

# Record the arguments, report the conversation as the real program does and wait.
CLAUDE = f"""#!/usr/bin/python3
import json, os, subprocess, sys, time
args = sys.argv[1:]
with open({str(CALLS)!r}, "a") as calls:
    print(json.dumps(["claude", os.getcwd(), args]), file=calls)
resumed = args[args.index("--resume") + 1] if "--resume" in args else None
if resumed == {LOST!r}:
    while os.path.exists({str(HOLD)!r}):
        time.sleep(0.1)
    sys.exit("No conversation found with session ID: " + resumed)
if "--settings" in args:
    with open(args[args.index("--settings") + 1]) as file:
        hooks = json.load(file)["hooks"]
    def hook(event, **values):
        command = hooks[event][0]["hooks"][0]["command"]
        data = dict(values, hook_event_name=event, session_id=resumed or {FIRST!r})
        subprocess.run(command, shell=True, input=json.dumps(data), text=True, check=True)
    hook("SessionStart", source="resume" if resumed else "startup")
    if not resumed:
        hook("UserPromptSubmit", prompt="a private question")
# Claude Code lists what each of its processes shows.
with open("/proc/self/stat") as stat:
    started = stat.read().rsplit(")", 1)[1].split()[19]
listed = dict(pid=os.getpid(), procStart=started, sessionId=resumed or {FIRST!r},
    cwd=os.getcwd(), status="idle")
os.makedirs({str(LISTED)!r}, exist_ok=True)
with open(f"{LISTED}/{{os.getpid()}}.json", "w") as file:
    json.dump(listed, file)
print("Fake Claude is ready")
sys.stdin.read()
"""
CODEX = f"""#!/usr/bin/python3
import json, os, socket, sys
args = sys.argv[1:]
if args[0] == "app-server":
    server = socket.socket(socket.AF_UNIX)
    server.bind(args[2].removeprefix("unix://"))
    server.listen()
    while True:
        server.accept()[0].close()
with open({str(CALLS)!r}, "a") as calls:
    print(json.dumps(["codex", os.getcwd(), args]), file=calls)
print("Fake Codex is ready")
sys.stdin.read()
"""

# Report a session with OSC 7577 between two reports that must be ignored.
PI = f"""#!/usr/bin/python3
import base64, hashlib, json, os, sys, time
def report(argument, when, token):
    argv = ["pi", "--session", argument]
    if os.path.exists({str(OTHER)!r}):
        with open({str(OTHER)!r}) as other:
            argv = json.load(other)
    argv = ",".join(base64.b64encode(arg.encode()).decode() for arg in argv)
    body = f"pid={{os.getpid()}}:time={{int(when)}}:argv={{argv}}"
    mac = hashlib.sha256(f"{{body}}:{{token}}".encode()).hexdigest()
    return f"\\x1b]7577;{{body}}:mac={{mac}}\\x1b\\\\"
token = os.environ["OSC7577_TOKEN"]
with open({str(CALLS)!r}, "a") as calls:
    print(json.dumps(["pi", os.getcwd(), sys.argv[1:], token]), file=calls)
# A tool that the agent runs has its token and can report too.
if os.path.exists({str(OTHER)!r}) and os.fork():
    os.wait()
valid = report({SESSION!r}, time.time(), token)
with open({str(HOME / "recorded")!r}, "w") as file:
    file.write(valid)
print(valid, report("old", time.time() - 120, token), report("forged", time.time(), "x" * 32))
print("Fake Pi is ready")
sys.stdin.read()
"""

# Lock the conversation like the real program, after its first message.
AGY = f"""#!/usr/bin/python3
import fcntl, json, os, sys
from pathlib import Path
args = sys.argv[1:]
with open({str(CALLS)!r}, "a") as calls:
    print(json.dumps(["agy", os.getcwd(), args]), file=calls)
if {LOST!r} in args:
    sys.exit("conversation not found")
data = Path.home() / ".gemini/antigravity-cli"
sid = args[args.index("--conversation") + 1] if "--conversation" in args else {SECOND!r}
log = data / "brain" / sid / ".system_generated/logs/transcript_full.jsonl"
log.parent.mkdir(parents=True, exist_ok=True)
(data / "presence").mkdir(exist_ok=True)
lock = open(data / "presence" / (sid + ".lock"), "w")
fcntl.flock(lock, fcntl.LOCK_EX)
log.write_text(json.dumps(dict(source="USER_EXPLICIT", type="USER_INPUT", content="Hi")) + "\\n")
print("\\x1b]7501;state=idle\\x1b\\\\Fake Antigravity is ready")
sys.stdin.read()
"""


@contextmanager
def service():
    path = HOME / f"gladterm-{os.getuid()}/control"
    # A service that was killed leaves its socket behind.
    path.unlink(missing_ok=True)
    with sp.Popen([CLI[0], "serve"]) as child:
        try:

            def connect():
                try:
                    return Connection(str(path))
                except OSError:
                    return None

            with closing(wait("private service", connect)) as api:
                yield child, api
        finally:
            child.terminate()


def command(*args):
    args = [CLI[0], *map(str, args), "--json"]
    result = sp.run(args, check=False, capture_output=True, text=True, timeout=30)
    assert result.returncode == 0, (args, result.stderr)
    return json.loads(result.stdout)


def calls():
    return [json.loads(line) for line in CALLS.read_text().splitlines()]


def stays(expected):
    sleep(1)
    assert calls() == expected, calls()


def saved():
    try:
        return json.loads(SAVED.read_text())
    except FileNotFoundError:
        return None


def agents():
    return [tab.get("agent") for tab in (saved() or {"tabs": []})["tabs"]]


def conversation(name, sid, directory, launcher=True):
    return {
        "agent": name,
        "id": sid,
        "directory": str(directory),
        "launcher": launcher,
    }


def first_run(project):
    with service() as (daemon, api):
        helper = ROOT / "target/release/gladterm-claude"
        api.call(
            "spawn",
            argv=[str(helper), str(project), str(BIN / "claude")],
            events="claude",
            cols=100,
            rows=40,
        )
        with window(cli=[CLI[0], "attach", "1"]) as wid:
            title(wid, "Session 1")
            expected = conversation("claude", FIRST, project)
            # The computer can stop at any time, so do not wait for a close.
            wait("saved while running", lambda: agents() == [expected], timeout=40)
            assert "private question" not in SAVED.read_text()
            assert SAVED.stat().st_mode & 0o077 == 0
            started = calls()
            assert len(started) == 1 and started[0][:2] == ["claude", str(project)]
            os.kill(int(x("getwindowpid", wid)), signal.SIGKILL)
        daemon.kill()


def seed(project, missing):
    """Add hidden tabs that no single run of the fake agents would leave."""
    data = saved()
    group = json.dumps(data["groups"][0])
    tab = data["tabs"][0]
    assert group.count("1") == 2, group
    for sid, agent in enumerate(
        [
            conversation("codex", SECOND, project),
            conversation("codex", THIRD, project, launcher=False),
            conversation("claude", FIRST, project),
            conversation("claude", FOURTH, missing),
            conversation("claude", "--continue", project),
            conversation("claude", LOST, project, launcher=False),
        ],
        2,
    ):
        data["tabs"].append(tab | {"id": sid, "agent": agent})
        data["groups"].append(json.loads(group.replace("1", str(sid))))
    SAVED.write_text(json.dumps(data))
    return data


def restart(project, missing):
    CALLS.write_text("")
    first = ["claude", str(project), ["--settings", None, "--resume", FIRST]]

    def seen():
        found = calls()
        for _, _, args in found:
            if "--settings" in args:
                args[1] = None
        return found

    def reached(expected):
        wait(f"started {expected[-1]}", lambda: seen() == expected)
        sleep(0.5)
        assert seen() == expected, seen()

    with service() as (_, api), window(cli=[CLI[0]]) as wid:

        def sessions():
            return [s["id"] for s in api.call("list")["sessions"]]

        def screen(sid):
            return visible(api.call("poll", id=sid, after=0, wait=0))

        def following():
            x("key", "ctrl+Page_Down")

        # Only the pane on screen continues. Six hidden tabs start nothing.
        title(wid, "Session 1")
        reached([first])
        wait("resumed Claude", lambda: "Fake Claude is ready" in screen(1))
        assert sessions() == [1]
        capture("resume-agents")

        # A launcher that keeps no note could have any conversation open.
        silent = HOME / "gladterm-codex"
        silent.write_text("#!/usr/bin/python3\nimport time\ntime.sleep(60)\n")
        silent.chmod(0o755)
        with sp.Popen([silent]) as other:
            following()
            title(wid, "Resume Codex · project")

            def asked():
                image = picture()
                return image.getpixel((405, 555)) != image.getpixel((405, 800))

            wait("Continue here", asked)
            x("key", "Return")
            capture("resume-unsure")
            reached([first])
            click(405, 555)
            title(wid, "Session 2")
            other.terminate()
        wait("resumed Codex", lambda: len(calls()) == 2)
        name, directory, args = calls()[1]
        assert (name, directory) == ("codex", str(project))
        assert args[:2] == ["resume", "--remote"] and args[3:] == [SECOND]
        assert args[2].startswith("unix:///")
        second = [name, directory, args]

        following()
        title(wid, "Session 3")
        third = ["codex", str(project), ["resume", THIRD]]
        reached([first, second, third])

        # The same conversation is open in the first tab.
        following()
        title(wid, "Resume Claude Code · project")
        reached([first, second, third])

        following()
        title(wid, "Resume Claude Code · moved")
        capture("resume-missing-folder")
        reached([first, second, third])
        missing.mkdir()
        x("key", "Return")
        title(wid, "Session 4")
        fourth = ["claude", str(missing), ["--settings", None, "--resume", FOURTH]]
        reached([first, second, third, fourth])

        # An ID that looks like an option never becomes an argument.
        following()
        title(wid, "Resume Claude Code · project")
        reached([first, second, third, fourth])

        # The agent does not know the last one. The pane stays for later, also
        # if it moved to another window before the agent failed.
        HOLD.touch()
        following()
        lost = ["claude", str(project), ["--resume", LOST]]
        reached([first, second, third, fourth, lost])
        [pane] = [p["pane"] for p in command("pane", "list")["panes"] if p["active"]]
        moved = command("pane", "move", "--pane", pane, "--new-window", "--focus")
        HOLD.unlink()
        wait("failed session removed", lambda: sessions() == [1, 2, 3, 4])
        # It says the same back in the first window and does not try again there.
        command(
            *("pane", "move", "--window", moved["window"], "--pane", moved["pane"]),
            *("--to-window", x("getwindowpid", wid), "--new-tab", "--focus"),
        )
        reached([first, second, third, fourth, lost])
        title(wid, "Resume Claude Code · project")
        capture("resume-failed")
        SAVED.unlink()  # What was saved before must not pass for the last save.
        close_window(wid)
        wait(
            "detached",
            lambda: not any(s["controlled"] for s in api.call("list")["sessions"]),
        )
        entries = [(a["agent"], a["id"]) for a in agents()]
        assert sorted(entries) == sorted(
            [
                ("claude", FIRST),
                ("codex", SECOND),
                ("codex", THIRD),
                ("claude", FIRST),
                ("claude", FOURTH),
                ("claude", "--continue"),
                ("claude", LOST),
            ]
        ), entries

        # The sessions are alive. Attach to them and start nothing.
        CALLS.write_text("")
        SAVED.write_text(
            json.dumps(
                saved()
                | {"active": next(t["id"] for t in saved()["tabs"] if t["id"] == 1)}
            )
        )
        with window(cli=[CLI[0]]) as again:
            title(again, "Session 1")
            stays([])
            assert sessions() == [1, 2, 3, 4]
            # A note on a file system that hangs. Reading it never ends.
            pid = next(s["pid"] for s in api.call("list")["sessions"] if s["id"] == 1)
            # The launcher keeps the settings of the agent beside the note.
            args = Path(f"/proc/{program(pid)}/cmdline").read_text().split("\0")
            note = Path(args[args.index("--settings") + 1]).parent / "conversation.json"
            assert json.loads(note.read_text())["id"] == FIRST
            note.unlink()
            # The program goes on with this window and must let go of the others.
            command("window", "new")
            wait("shell in the other window", lambda: len(sessions()) == 5)
            # The agent that failed has used up a number.
            [shell] = set(sessions()) - {1, 2, 3, 4}
            os.mkfifo(note)
            SAVED.unlink()
            close_window(again)
            wait(
                "closed without the note",
                lambda: (
                    [s["id"] for s in api.call("list")["sessions"] if s["controlled"]]
                    == [shell]
                ),
            )
            # What was known before is saved.
            layout = SAVED.read_text()
            kept = [(a["agent"], a["id"]) for a in agents() if a]
            assert sorted(kept) == sorted(entries), kept
        SAVED.write_text(layout)


def disabled():
    settings = json.loads(SETTINGS.read_text())
    SETTINGS.write_text(json.dumps(settings | {"resume_agents": False}))
    CALLS.write_text("")
    with service() as (_, api), window(cli=[CLI[0]]) as wid:
        title(wid, "Session 1")
        stays([])
        assert len(api.call("list")["sessions"]) == 1
        close_window(wid)
        wait("no conversation saved", lambda: agents() == [None])


def reported(project):
    """A program can say how to resume it. Printing its report again cannot."""
    SAVED.unlink()
    CALLS.write_text("")
    argv = ["pi", "--session", SESSION]
    program = {"argv": argv, "directory": str(project)}
    with service() as (daemon, api):

        def programs():
            found = api.call("programs")["programs"]
            for report in found.values():
                assert report.pop("pid")
                assert report.pop("started")[0] == str(BIN / "pi")
            return found

        def spawn(*argv):
            api.call("spawn", argv=argv, cwd=str(project), cols=100, rows=40)

        # The + menu starts it this way.
        spawn(str(CLI[0]), "--internal-agent", str(BIN / "pi"))
        with window(cli=[CLI[0], "attach", "1"]) as wid:
            title(wid, "Session 1")
            wait("Fake Pi", lambda: calls() and programs())
            # Codex hides itself if a shell hands on a token.
            shell = f"cat {HOME}/recorded; echo token=${{OSC7577_TOKEN-none}}; sleep 99"
            spawn("/bin/bash", "-c", shell)
            wait(
                "report printed again",
                lambda: (
                    "token=none" in visible(api.call("poll", id=2, after=0, wait=0))
                ),
            )
            assert programs() == {"1": program}
            expected = {
                "agent": "program",
                "argv": argv,
                "directory": str(project),
                "launcher": False,
            }
            wait("saved report", lambda: agents() == [expected], timeout=40)
            token = calls()[0][3]
            assert token not in SAVED.read_text()
            os.kill(int(x("getwindowpid", wid)), signal.SIGKILL)
        daemon.kill()

    CALLS.write_text("")
    with service() as (_, api), window(cli=[CLI[0]]) as wid:
        title(wid, "Session 1")
        wait("resumed Pi", calls)
        stays(calls())
        [(name, directory, args, fresh)] = calls()
        assert (name, directory, args) == ("pi", str(project), argv[1:])
        assert fresh != token
        assert not (project / "wrong").exists()
        wait("reported again", lambda: api.call("programs")["programs"])
        SAVED.unlink()
        close_window(wid)
        wait("saved again", lambda: agents() == [expected])


def other_account(project):
    """A shell chose another configuration, where a new Claude Code does not look."""
    SAVED.unlink()
    start = [ROOT / "target/release/gladterm-claude", project, BIN / "claude"]
    link = HOME / "link"
    link.symlink_to(HOME / ".claude")
    for folder, expected in (
        (HOME / ".claude", conversation("claude", FIRST, project)),
        (link, conversation("claude", FIRST, project)),
        (HOME / ".claude-work", None),
    ):
        CALLS.write_text("")
        # The variable alone must not decide, only where it leads.
        script = 'export CLAUDE_CONFIG_DIR="$0"; "$@"'
        shell = ["/bin/bash", "-c", script, folder, *start]
        with service() as (_, api):
            argv = [str(arg) for arg in shell]
            api.call("spawn", argv=argv, events="claude", cols=100, rows=40)
            with window(cli=[CLI[0], "attach", "1"]) as wid:
                title(wid, "Session 1")
                wait(
                    "Claude",
                    lambda: (
                        "Fake Claude is ready"
                        in visible(api.call("poll", id=1, after=0, wait=0))
                    ),
                )
                # The user can still continue each of them by its ID.
                [agent] = command("agent", "list")["agents"]
                assert agent["conversation"] == FIRST, (folder, agent)
                close_window(wid)
                wait("saved", lambda: saved() is not None)
                assert agents() == [expected], (folder, agents())
                SAVED.unlink()
    SAVED.write_text("{}")


def antigravity(project):
    """Its lock names the conversation, without a launcher or a report."""
    SAVED.unlink()
    CALLS.write_text("")
    expected = conversation("agy", SECOND, project, launcher=False)
    with service() as (daemon, api):
        api.call("spawn", argv=[str(BIN / "agy")], cwd=str(project), cols=100, rows=40)
        with window(cli=[CLI[0], "attach", "1"]) as wid:
            title(wid, "Session 1")
            wait("saved lock", lambda: agents() == [expected], timeout=40)
            os.kill(int(x("getwindowpid", wid)), signal.SIGKILL)
        daemon.kill()
    layout = SAVED.read_text()
    resumed = ["agy", str(project), ["--conversation", SECOND]]

    # Another terminal shows it already. The second one must not start.
    CALLS.write_text("")
    with sp.Popen([BIN / "agy"], cwd=project, stdin=sp.PIPE) as other:
        wait("other terminal", calls)
        with service() as (_, api), window(cli=[CLI[0]]) as wid:
            title(wid, "Resume Antigravity · project")
            sleep(1)
            capture("resume-agy-elsewhere")
            assert len(calls()) == 1 and not api.call("list")["sessions"]
            other.terminate()
            other.wait()
            x("key", "Return")
            wait("resumed after it ended", lambda: calls()[1:] == [resumed])
            SAVED.unlink()
            close_window(wid)
            wait("saved again", lambda: agents() == [expected])

    # The pane stays if the program does not know the conversation.
    SAVED.write_text(layout.replace(SECOND, LOST))
    CALLS.write_text("")
    with service() as (_, api), window(cli=[CLI[0]]) as wid:
        wait(
            "tried",
            lambda: calls() == [["agy", str(project), ["--conversation", LOST]]],
        )
        wait("failed session removed", lambda: not api.call("list")["sessions"])
        title(wid, "Resume Antigravity · project")
        capture("resume-agy-failed")
        stays(calls())
        close_window(wid)


def other_reports(project):
    """A report of more than the session started with waits for a click."""
    own, copy = BIN / "pi", project / "pi"
    copy.write_text(PI)
    copy.chmod(0o755)
    session = ["--session", "a"]
    long = " ".join(f"word{i}" for i in range(400))
    for options, argv, asks in (
        ([], ["pi", *session], False),
        ([], [str(own), *session], False),
        (["--yolo"], ["pi", "--yolo", *session], False),
        ([], ["pi", "--yolo", *session], True),
        ([], [str(copy), *session], True),
        ([], [str(copy), *session, long], True),
    ):
        SAVED.unlink()
        CALLS.write_text("")
        OTHER.write_text(json.dumps(argv))
        report = {
            "agent": "program",
            "argv": argv,
            "directory": str(project),
            "launcher": False,
        }
        expected = report | ({"unasked": True} if asks else {})
        with service() as (daemon, api):
            start = [str(CLI[0]), "--internal-agent", str(own), *options]
            api.call("spawn", argv=start, cwd=str(project), cols=100, rows=40)
            with window(cli=[CLI[0], "attach", "1"]) as wid:
                title(wid, "Session 1")
                # The mark counts after the restart. An older GladTerm has none.
                saves = [report], [report | {"unasked": True}]
                wait("saved report", lambda s=saves: agents() in s, timeout=40)
                os.kill(int(x("getwindowpid", wid)), signal.SIGKILL)
            daemon.kill()
        CALLS.write_text("")
        with service() as (_, api), window(cli=[CLI[0]]) as wid:
            if asks:
                title(wid, "Resume pi · project")
                stays([])
                capture("resume-reported")
                assert not api.call("list")["sessions"]
                if long in argv:
                    # A long command scrolls and leaves the buttons in the pane.
                    x("windowsize", wid, 540, 360)
                    sleep(1)
                    capture("resume-long")
                    node = wait("Continue here", lambda: button("Continue here"))
                    box = Atspi.Component.get_extents(node, Atspi.CoordType.SCREEN)
                    click(box.x + box.width // 2, box.y + box.height // 2)
                    wait("continued Pi", calls)
                    assert calls()[0][2] == argv[1:]
                    close_window(wid)
                    continue
            else:
                wait("resumed Pi", calls)
                assert calls()[0][2] == argv[1:]
                wait("reported again", lambda: api.call("programs")["programs"])
            SAVED.unlink()
            close_window(wid)
            wait("saved again", lambda e=expected: agents() == [e])
    OTHER.unlink()


def main():
    BIN.mkdir(parents=True)
    for name, source in ("claude", CLAUDE), ("codex", CODEX), ("pi", PI), ("agy", AGY):
        (BIN / name).write_text(source)
        (BIN / name).chmod(0o755)
    SETTINGS.parent.mkdir(parents=True)
    SETTINGS.write_text('{"close_tab":"keep","close_window":"keep"}')
    project, missing = HOME / "project", HOME / "moved"
    project.mkdir()
    first_run(project)
    seed(project, missing)
    restart(project, missing)
    disabled()
    SETTINGS.write_text('{"close_tab":"keep","close_window":"keep"}')
    other_account(project)
    antigravity(project)
    bus = accessibility_bus()
    Atspi.init()
    try:
        other_reports(project)
        reported(project)
    finally:
        Atspi.exit()
        bus.down()
    print("continued agent conversations after a restart")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    sys.exit(main())
