"""Status of agents without events, with harmless programs named like agents."""

import json
import os
import re
import shutil
import socket
import subprocess as sp
import sys
import tempfile
import time
import unittest
from pathlib import Path

from tests.processes import PATH, wait_for_service
from ui.wire import Connection

ROOT = Path(__file__).resolve().parents[1]
WORKING = "\\033]0;◐ demo\\007thinking"
QUESTION = "Apply this change? 1. Yes, allow once"
READY = "> Type your message or @path/to/file"

# Draws what each line of input asks for. The terminal does not echo.
QWEN = f"""#!{sys.executable}
import sys, termios
mode = termios.tcgetattr(0)
mode[3] &= ~termios.ECHO
termios.tcsetattr(0, termios.TCSANOW, mode)
print("drawing", flush=True)
for line in sys.stdin:
    if line.strip() == "exit":
        break
    text = line.strip().encode().decode("unicode_escape").encode("latin-1").decode()
    print("\\033]0;\\007\\033[H\\033[2J" + text, flush=True)
"""


# Sends each line of input to the service and stores the last reply in a file.
CALLER = f"""#!{sys.executable}
import os, socket, sys
from pathlib import Path
for line in sys.stdin:
    client = socket.socket(socket.AF_UNIX)
    client.connect(os.environ["GLADTERM_SOCKET"])
    client.sendall(line.encode())
    replies = client.makefile()
    replies.readline()
    Path("reply.new").write_text(replies.readline())
    os.rename("reply.new", "reply")
"""

# Only a program with the name of the window can answer a question.
WINDOW = """
import json, socket, sys
client = socket.socket(socket.AF_UNIX)
client.connect(sys.argv[1])
client.sendall(sys.argv[2].encode() + b"\\n")
print(client.makefile().readline())
"""


class AgentStatusTests(unittest.TestCase):
    def setUp(self):
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.env = {
            "HOME": str(self.home),
            "LANG": "C.UTF-8",
            "XDG_RUNTIME_DIR": str(self.home),
            "PATH": PATH,
        }
        engine = os.getenv("GLADTERM_ENGINE", "libghostty")
        daemon = sp.Popen(
            [ROOT / "gladterm", "serve", "--engine", engine],
            cwd=self.home,
            env=self.env,
        )
        self.addCleanup(daemon.wait, timeout=15)
        self.addCleanup(daemon.terminate)
        path = self.home / f"gladterm-{os.getuid()}/control"
        wait_for_service(daemon, path)
        self.control = Connection(str(path))
        self.addCleanup(self.control.close)
        self.qwen = self.home / "qwen"
        self.qwen.write_text(QWEN)
        self.qwen.chmod(0o700)

    def wait_until(self, what, ready, seconds=15):
        deadline = time.monotonic() + seconds
        while not (result := ready()):
            self.assertLess(time.monotonic(), deadline, f"No sign of {what}")
            time.sleep(0.05)
        return result

    def cli(self, *args, code=0, timeout=12):
        result = sp.run(
            [ROOT / "gladterm", *map(str, args)],
            env=self.env,
            cwd=self.home,
            timeout=timeout,
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(result.returncode, code, result.stdout + result.stderr)
        return result.stdout

    def start_cli(self, *args):
        process = sp.Popen(
            [ROOT / "gladterm", *map(str, args)],
            env=self.env,
            stdout=sp.PIPE,
            stderr=sp.PIPE,
            text=True,
        )
        self.addCleanup(process.communicate)
        self.addCleanup(process.kill)
        return process

    def spawn(self, *argv, **fields):
        reply = self.control.call(
            "spawn", argv=[str(arg) for arg in argv], cols=80, rows=12, **fields
        )
        return reply["id"]

    def spawn_qwen(self):
        sid = self.spawn(self.qwen)
        self.wait_until("the fake agent", lambda: "drawing" in self.text(sid))
        return sid

    def text(self, sid):
        frame = self.control.call("poll", id=sid, after=0, wait=0)
        return "\n".join("".join(run[1] for run in row) for row in frame["lines"])

    def show(self, sid, text):
        # Send other characters as escapes, so the terminal line stays ASCII.
        data = "".join(
            c if c.isascii() else "".join(f"\\x{b:02x}" for b in c.encode())
            for c in text
        )
        self.control.call("input", id=sid, data=list(data.encode() + b"\n"))

    def session(self, sid):
        rows = self.control.call("overview")["sessions"]
        return next(row for row in rows if row["id"] == sid)

    def reaches(self, sid, state):
        self.wait_until(state, lambda: self.session(sid)["state"] == state)
        return self.session(sid)

    def test_a_wrapped_agent_is_followed_and_explained(self):
        sid = self.spawn_qwen()
        row = self.session(sid)
        self.assertEqual(
            (row["agent"], row["state"], row["notice"]), ("qwen", "unknown", None)
        )
        self.assertTrue(row["program"].lower().startswith("python"), row)

        self.show(sid, WORKING)
        self.assertIsNone(self.reaches(sid, "working")["notice"])
        self.show(sid, QUESTION)
        self.assertEqual(self.reaches(sid, "blocked")["notice"][1], "blocked")
        self.show(sid, WORKING)
        self.assertIsNone(self.reaches(sid, "working")["notice"])
        self.show(sid, READY)
        self.assertEqual(self.reaches(sid, "ready")["notice"][1], "ready")

        reply = json.loads(self.cli("explain", sid))
        self.assertEqual((reply["agent"], reply["source"]), ("qwen", "screen"))
        self.assertEqual(reply["rule"]["id"], "composer_idle")
        self.assertEqual(reply["rule"]["file"], "vendor/herdr/qwen.toml")
        self.assertIsNone(reply["warning"])
        self.assertNotIn("screen", reply)
        self.assertNotIn("Type your message", json.dumps(reply))
        reply = json.loads(self.cli("explain", sid, "--screen"))
        self.assertIn("Type your message", reply["screen"]["text"])

        self.show(sid, "nothing known")
        self.reaches(sid, "unknown")
        self.assertIsNone(json.loads(self.cli("explain", sid))["rule"])

    def test_a_native_program_is_read_from_the_live_screen(self):
        # A shell under another name. The terminal echoes what it reads.
        droid = self.home / "droid"
        shutil.copy("/bin/dash", droid)
        sid = self.spawn(droid, "-c", "while read -r line; do :; done")
        self.control.call("input", id=sid, data=list("⠋ press esc to stop\n".encode()))
        self.assertEqual(self.reaches(sid, "working")["agent"], "droid")
        # Rows that left the screen no longer count. Scrolling back to them
        # changes the view, not the state.
        for i in range(12):
            self.show(sid, f"line {i}")
        self.reaches(sid, "unknown")
        self.control.call("scroll", id=sid, delta=100)
        self.assertIn("press esc to stop", self.text(sid))
        reply = json.loads(self.cli("explain", sid, "--screen"))
        self.assertEqual(reply["state"], "unknown")
        self.assertNotIn("esc to stop", reply["screen"]["text"])

    @unittest.skipUnless(sys.platform == "linux", "Only Linux hides the file")
    def test_an_agent_that_hides_its_file_stays_known(self):
        # Cursor does this, with PR_SET_DUMPABLE.
        hide = "import ctypes; ctypes.CDLL(None).prctl(4, 0); print('hidden'); input()"
        start = 'exec -a "$1" "$2" -c "$3"'
        name = self.home / "cursor-agent"
        sid = self.spawn("/bin/bash", "-c", start, "-", name, sys.executable, hide)
        self.wait_until("the program", lambda: "hidden" in self.text(sid))
        self.assertEqual(self.session(sid)["agent"], "cursor-agent")

    def test_an_agent_without_rules_has_a_name_and_no_guessed_status(self):
        junie = self.home / "junie"
        shutil.copy("/bin/dash", junie)
        report = "printf '\\033]7501;state=working\\007'"
        sid = self.spawn(
            junie,
            "-c",
            f"echo 'esc to interrupt'; read -r line; {report}; read -r line",
        )
        self.wait_until("the screen", lambda: "esc to" in self.text(sid))
        row = self.session(sid)
        self.assertEqual((row["agent"], row["state"]), ("junie", "unknown"))
        reply = json.loads(self.cli("explain", sid, "--screen"))
        self.assertEqual(reply["source"], "none")
        self.assertEqual(reply["note"], "There are no screen rules for junie.")
        # Neither rules nor the screen were read.
        self.assertFalse({"rule", "versions", "screen"} & reply.keys())
        self.control.call("input", id=sid, data=[10])
        self.reaches(sid, "working")
        self.assertEqual(json.loads(self.cli("explain", sid))["source"], "program")

        # Another program can have the name of an agent.
        goose = self.home / "goose"
        shutil.copy("/bin/dash", goose)
        sid = self.spawn(goose, "-c", "read -r line")
        self.wait_until("goose", lambda: self.session(sid)["program"] == "goose")
        self.assertIsNone(self.session(sid)["agent"])

    def test_events_and_reports_come_before_the_screen(self):
        # A log of our own decides, even while it has nothing to say.
        sid = self.spawn(self.qwen, events="acp:qwen")
        events = next(self.home.glob("gladterm-*/events-*/events.jsonl"))
        self.show(sid, QUESTION)
        self.wait_until("the question", lambda: "Apply" in self.text(sid))
        self.assertEqual(self.session(sid)["state"], "unknown")
        events.write_text('{"event":"ready"}\n')
        self.assertEqual(self.session(sid)["state"], "ready")
        self.assertEqual(json.loads(self.cli("explain", sid))["source"], "events")

        # A program's own report wins over the rules until it is cleared.
        sid = self.spawn_qwen()
        self.show(sid, "\\033]7501;state=working\\007" + QUESTION)
        self.reaches(sid, "working")
        reply = json.loads(self.cli("explain", sid))
        self.assertEqual((reply["state"], reply["source"]), ("working", "program"))
        self.show(sid, "\\033]7501;state=clear\\007" + QUESTION)
        self.reaches(sid, "blocked")

        # A shell only knows that some command runs.
        self.show(sid, "\\033]133;C\\007" + READY)
        self.reaches(sid, "ready")

    def test_a_report_does_not_hide_a_question_from_the_input_guard(self):
        sid = self.spawn_qwen()
        # The connection of the test controls the terminal, so only --shared
        # leads to the guard.
        send = "terminal", "send", "--session", sid, "y", "--enter", "--shared"
        report = "\\033]7501;state={}\\007"
        for state in ("working", "idle"):
            self.show(sid, report.format(state) + QUESTION)
            self.wait_until("the question", lambda: "Apply" in self.text(sid))
            self.cli(*send, code=5)
            self.assertIn("Apply", self.text(sid))
            # Nothing waits, so the input arrives.
            self.show(sid, report.format(state) + READY)
            self.wait_until("the composer", lambda: "Type your" in self.text(sid))
            self.cli(*send)
            self.wait_until("the input", lambda: self.text(sid).strip() == "y")

    def test_a_follower_can_leave_out_the_status_of_agents(self):
        def follow(**fields):
            client = socket.socket(socket.AF_UNIX)
            self.addCleanup(client.close)
            client.connect(str(self.home / f"gladterm-{os.getuid()}/control"))
            client.settimeout(15)
            lines = client.makefile()
            self.addCleanup(lines.close)
            client.sendall(json.dumps({"op": "changes", **fields}).encode() + b"\n")
            self.assertIn("instance", json.loads(lines.readline()))
            return lines

        def until_finished(lines):
            kinds = []
            while "command.finished" not in kinds:
                kinds.append(json.loads(lines.readline())["name"])
            return kinds

        sid = self.spawn_qwen()
        every, few = follow(), follow(statuses=False)
        self.show(sid, WORKING)
        while json.loads(every.readline())["name"] != "agent.status":
            pass
        # The other one would hear of it within a second as well.
        time.sleep(1.1)
        self.show(sid, "\\033]133;C\\007\\033]133;D;3\\007" + READY)
        until_finished(every)
        self.assertNotIn("agent.status", until_finished(few))

    def test_user_rules_replace_add_and_reload(self):
        sid = self.spawn_qwen()
        self.show(sid, READY)
        self.reaches(sid, "ready")
        rules = Path(json.loads(self.cli("explain", sid))["user_file"])
        self.assertTrue(rules.is_relative_to(self.home / ".config"))
        rules.parent.mkdir(parents=True)
        rules.write_text(
            'id = "qwen"\n[[rules]]\nid = "composer_idle"\nstate = "working"\n'
            'contains = ["type your message"]\n'
            '[[rules]]\nid = "mine"\nstate = "blocked"\npriority = 5000\ncontains = ["pick one"]\n'
        )
        reply = json.loads(self.cli("explain", sid))
        self.assertEqual(
            (reply["state"], reply["rule"]["file"]), ("working", str(rules))
        )
        self.show(sid, "pick one")
        self.reaches(sid, "blocked")
        rules.write_text('id = "qwen"\n[[rules]]\nid = "mine"\nregex = ["["]\n')
        self.show(sid, READY)
        self.reaches(sid, "ready")
        reply = json.loads(self.cli("explain", sid))
        self.assertIn(str(rules), reply["warning"])
        self.assertIn("mine", reply["warning"])
        self.assertEqual(reply["rule"]["file"], "vendor/herdr/qwen.toml")

    def test_wait_returns_the_status_or_a_reason(self):
        sid = self.spawn_qwen()
        self.show(sid, READY)
        start = time.monotonic()
        self.assertEqual(self.cli("wait", sid, "--until", "ready"), "ready\n")
        self.assertLess(time.monotonic() - start, 2)
        self.cli("wait", sid, "--until", "working,exited", "--timeout", 1, code=2)

        waiting = self.start_cli("wait", sid, "--until", "approval,exited")
        self.show(sid, WORKING)
        self.reaches(sid, "working")
        self.assertIsNone(waiting.poll())
        self.show(sid, QUESTION)
        self.assertEqual(waiting.communicate(timeout=15)[0], "blocked\n")
        self.assertEqual(waiting.returncode, 0)
        self.assertIn("Apply this change", self.text(sid))

        exits = self.start_cli("wait", sid, "--until", "exited")
        misses = self.start_cli("wait", sid, "--until", "working")
        self.show(sid, "exit")
        self.assertEqual(exits.communicate(timeout=15)[0], "exited\n")
        misses.communicate(timeout=15)
        self.assertEqual((exits.returncode, misses.returncode), (0, 3))

        sid = self.spawn_qwen()
        self.show(sid, READY)
        self.reaches(sid, "ready")
        closing = self.start_cli("wait", sid, "--until", "working")
        time.sleep(0.7)
        self.assertIsNone(closing.poll())
        self.control.call("close", id=sid)
        self.assertEqual(closing.communicate(timeout=15)[0], "")
        self.assertEqual(closing.returncode, 3)
        self.cli("wait", sid, "--until", "ready", code=3)

        # The prompt of a shell is not that of the agent that ran in it.
        line = f"{self.qwen}; printf '\\033]133;A\\007$ \\033]133;B\\007'; exec cat"
        sid = self.spawn("/bin/bash", "--norc", "-ic", line)
        self.wait_until("the fake agent", lambda s=sid: "drawing" in self.text(s))
        self.show(sid, WORKING)
        self.reaches(sid, "working")
        waits = []
        for state in ("ready", "failed"):
            waits.append(self.start_cli("wait", sid, "--until", state))
            new = ("agent", "wait", "--session", sid, "--until", state)
            waits.append(self.start_cli(*new))
        time.sleep(0.7)
        self.assertEqual([process.poll() for process in waits], [None] * 4)
        self.show(sid, "exit")
        self.reaches(sid, "ready")
        for process in waits:
            output, error = process.communicate(timeout=20)
            self.assertEqual((process.returncode, output), (3, ""), error)

        plain = self.spawn("/bin/cat")
        self.cli("wait", plain, "--until", "ready", code=4)
        self.cli("wait", plain, "--until", "done", code=1)

    def command(self, agent, name, target, **args):
        """Let the agent run a command of the catalog."""
        reply = self.home / "reply"
        reply.unlink(missing_ok=True)
        call = {
            "op": "command",
            "command": name,
            "args": args,
            "target": {"session": target},
        }
        data = json.dumps(call).encode() + b"\n"
        self.control.call("input", id=agent, data=list(data))
        self.wait_until("a reply", reply.exists)
        return json.loads(reply.read_text())

    def spawn_caller(self):
        self.qwen.write_text(CALLER)
        agent = self.spawn(self.qwen, cwd=str(self.home))
        self.wait_until("the agent", lambda: self.session(agent)["agent"] == "qwen")
        return agent

    def window(self, **request):
        window = self.home / "gladterm-ui"
        if not window.exists():
            # The Python of a macOS framework starts this program in its place.
            app = "Resources/Python.app/Contents/MacOS/Python"
            python = Path(sys.base_prefix, app)
            if not python.exists():
                python = Path(sys.executable).resolve()
            shutil.copy(python, window)
        path = next(self.home.glob("gladterm-*/control"))
        result = sp.run(
            [window, "-c", WINDOW, path, json.dumps(request)],
            env={**self.env, "PYTHONHOME": sys.base_prefix},
            capture_output=True,
            text=True,
            timeout=15,
            check=False,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def allow_once(self, reply):
        answer = self.window(op="answer", question=reply["question"], reply="once")
        self.assertIn("ok", answer)

    def test_an_allowed_close_works_after_the_program_ended(self):
        agent = self.spawn_caller()
        ended = self.spawn("/bin/sh", "-c", "exit 0")
        self.wait_until("the end", lambda: self.session(ended)["state"] == "exited")
        self.allow_once(self.command(agent, "terminal close", ended))
        self.assertIn("ok", self.command(agent, "terminal close", ended))

    def test_an_answer_counts_only_for_the_program_that_the_user_saw(self):
        agent = self.spawn_caller()
        shell = self.spawn("/bin/bash", "--norc", "-i")
        self.control.call("input", id=shell, data=list(b"cat\r"))
        self.wait_until("cat", lambda: self.session(shell)["program"] == "cat")
        send = ("terminal send", shell)
        asked = self.command(agent, *send, text="first", shared=True)
        self.allow_once(asked)
        self.assertIn("ok", self.command(agent, *send, text="first", shared=True))
        self.wait_until("the text", lambda: "first" in self.text(shell))

        asked = self.command(agent, *send, text="second", shared=True)
        self.control.call("input", id=shell, data=[13, 4])
        self.wait_until("Bash", lambda: self.session(shell)["program"] == "bash")
        self.allow_once(asked)
        refused = self.command(agent, *send, text="second", shared=True)
        self.assertIn("when the user was asked", refused["error"])
        self.assertNotIn("second", self.text(shell))

        # A close that was meant for the waiting shell ends no program.
        asked = self.command(agent, "terminal close", shell, force=True, shared=True)
        self.control.call("input", id=shell, data=list(b"cat\r"))
        self.wait_until("cat", lambda: self.session(shell)["program"] == "cat")
        self.allow_once(asked)
        refused = self.command(agent, "terminal close", shell, force=True, shared=True)
        self.assertIn("when the user was asked", refused["error"])
        self.assertEqual(self.session(shell)["program"], "cat")

    def test_a_window_gets_no_permission_for_another_program(self):
        agent = self.spawn_caller()
        rows = self.control.call("list")["sessions"]
        shell = self.spawn("/bin/bash", "--norc", "-i")
        instance = self.control.call("overview")["instance"]
        query = {
            "op": "authorize",
            "pid": next(row["pid"] for row in rows if row["id"] == agent),
            "call": {"command": "cli send-text", "args": {"text": "x"}},
            "level": "input",
            "object": f"{instance}:{shell}",
        }
        # Windows of earlier versions say `approved` and do not name the question.
        for earlier in (False, True):

            def allowed(asked, earlier=earlier):
                self.assertEqual(asked["decision"], "ask")
                if not earlier:
                    self.allow_once(asked)
                return self.window(**query, approved=earlier)

            self.wait_until("Bash", lambda: self.session(shell)["program"] == "bash")
            verdict = allowed(self.window(**query))
            self.assertEqual(verdict["decision"], "allow")
            self.assertEqual(verdict["receiver"][1], "bash")
            self.control.call("input", id=shell, data=list(b"cat\r"))
            self.wait_until("cat", lambda: self.session(shell)["program"] == "cat")
            asked = self.window(**query)
            self.control.call("input", id=shell, data=[13, 4])
            self.wait_until("Bash", lambda: self.session(shell)["program"] == "bash")
            verdict = allowed(asked)
            self.assertIn("when the user was asked", verdict["decision"]["deny"])

    def test_refused_input_leaves_the_terminal_to_the_user(self):
        settings = self.home / ".config/gladterm/settings.json"
        settings.parent.mkdir(parents=True, exist_ok=True)
        settings.write_text('{"agent_input":"allow","agent_read":"deny"}')
        agent = self.spawn_caller()
        other = self.spawn("/bin/cat")
        # Commands in this terminal have the limits of an agent once it types.
        user = self.spawn("/bin/sh")

        def reads(step):
            program = ROOT / "gladterm"
            line = f"{program} terminal read --session {other}; echo {step}=$?"
            self.control.call("input", id=user, data=list(line.encode() + b"\r"))
            ended = re.compile(rf"{step}=(\d)")
            return self.wait_until("the end", lambda: ended.search(self.text(user)))[1]

        send = ("terminal send", user)
        refused = self.command(agent, *send, text="x", program="vim", shared=True)
        self.assertIn("in the foreground, not vim", refused["error"])
        # A window that refuses a draft or a message writes nothing either.
        instance = self.control.call("overview")["instance"]
        rows = self.control.call("list")["sessions"]
        for command in ("agent draft", "agent message"):
            verdict = self.window(
                op="authorize",
                pid=next(row["pid"] for row in rows if row["id"] == agent),
                call={"command": command, "args": {"text": "x"}},
                level="input",
                object=f"{instance}:{user}",
            )
            self.assertEqual(verdict["decision"], "allow")
        self.assertEqual(reads("before"), "0")
        self.assertIn("ok", self.command(agent, *send, text=" ", shared=True))
        self.assertEqual(reads("after"), "5")

    def test_only_a_program_that_the_agent_started_counts_as_the_agent(self):
        settings = self.home / ".config/gladterm/settings.json"
        settings.parent.mkdir(parents=True, exist_ok=True)
        settings.write_text('{"agent_input":"allow","agent_read":"deny"}')
        agent = self.spawn_caller()
        other = self.spawn("/bin/cat")

        def reads(user):
            line = f"{ROOT / 'gladterm'} terminal read --session {other}; echo end=$?"
            self.control.call("input", id=user, data=list(line.encode() + b"\r"))
            ended = re.compile(r"end=(\d)")
            return self.wait_until("the end", lambda: ended.search(self.text(user)))[1]

        # The next shell belongs to the user, because the first never started.
        new = {"argv": ["/bin/sh"], "wait": True}
        refused = self.command(agent, "terminal new", None, **new, timeout=-1)
        self.assertIn("time limit", refused["error"])
        self.assertEqual(reads(self.spawn("/bin/sh")), "0")
        started = self.command(agent, "terminal new", None, argv=["/bin/sh"])
        self.assertEqual(reads(started["ok"]["session"]), "5")


if __name__ == "__main__":
    unittest.main()
