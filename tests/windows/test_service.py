"""The service and its commands with real consoles and shells of Windows.

Build target/release first. The programs run from a copy in a folder with a
space and Chinese characters, with folders of their own for all data.
"""

import ctypes
import faulthandler
import json
import os
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import unittest
import winreg
from pathlib import Path

import rights
from screen_program import patient

ROOT = Path(__file__).resolve().parents[2]
PYTHON = sys.executable
NO_WINDOW = subprocess.CREATE_NO_WINDOW


def alive(pid):
    kernel = ctypes.WinDLL("kernel32")
    kernel.OpenProcess.restype = ctypes.c_void_p
    process = ctypes.c_void_p(kernel.OpenProcess(0x100000, False, pid))
    if not process:
        return False
    running = kernel.WaitForSingleObject(process, 0) == 0x102
    kernel.CloseHandle(process)
    return running


def until(condition, what, seconds=20):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if result := condition():
            return result
        time.sleep(0.1)
    raise AssertionError(f"Timeout: {what}")


def run(argv, **options):
    """Run a command. A service that keeps its output open cannot block this."""
    timeout = options.pop("timeout", 90)
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        with subprocess.Popen(argv, stdout=out, stderr=err, **options) as process:
            try:
                process.wait(timeout)
            except subprocess.TimeoutExpired:
                process.kill()
                raise
        texts = []
        for file in (out, err):
            file.seek(0)
            texts.append(file.read().decode(errors="replace").replace("\r\n", "\n"))
    return subprocess.CompletedProcess(argv, process.returncode, *texts)


class Result(unittest.TextTestResult):
    """Show an error at once, and end a test that hangs with its stack."""

    def startTest(self, test):
        super().startTest(test)
        faulthandler.dump_traceback_later(300, exit=True)

    def stopTest(self, test):
        faulthandler.cancel_dump_traceback_later()
        super().stopTest(test)

    def addFailure(self, test, err):
        super().addFailure(test, err)
        self.stream.writeln(self.failures[-1][1])

    def addError(self, test, err):
        super().addError(test, err)
        self.stream.writeln(self.errors[-1][1])


AGENT = """
import json, os, pathlib, subprocess, sys, time
for result in ({"protocolVersion": 1, "agentCapabilities": {}}, {"sessionId": "one"}):
    request = json.loads(input())
    print(json.dumps({"jsonrpc": "2.0", "id": request["id"], "result": result}), flush=True)
here = pathlib.Path(__file__)
here.with_name("pid").write_text(f"{os.getpid()} {sys.argv[1:]}")
plan = here.with_name("plan")
if plan.exists():
    # Open programs like a tool of an agent, and never end by itself.
    pids = {"agent": os.getpid(), "wrapper": os.getppid()}
    for step in json.loads(plan.read_text("utf-8")):
        flags = subprocess.CREATE_NO_WINDOW if step["hidden"] else 0
        null = subprocess.DEVNULL
        program = subprocess.Popen(
            step["argv"], env=step["env"], creationflags=flags, stdin=null, stdout=null, stderr=null
        )
        if step["name"]:
            pids[step["name"]] = program.pid
        else:
            program.wait()
    here.with_name("part").write_text(json.dumps(pids))
    here.with_name("part").replace(here.with_name("opened"))
    time.sleep(600)
for line in sys.stdin:
    pass
"""

# An editor: a visible window without a console.
WINDOW = """
import ctypes, ctypes.wintypes
user = ctypes.WinDLL("user32")
if not user.CreateWindowExW(0, "STATIC", "draft", 0x10CF0000, 0, 0, 200, 100, *[None] * 4):
    raise ctypes.WinError()
message = ctypes.wintypes.MSG()
while user.GetMessageW(ctypes.byref(message), None, 0, 0) > 0:
    user.DispatchMessageW(ctypes.byref(message))
"""


class Client:
    """One connection that watches and controls terminals."""

    def __init__(self, test):
        self.process = subprocess.Popen(
            [test.program, "mobile", "--control"],
            env=test.env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            creationflags=NO_WINDOW,
        )
        self.lines = queue.Queue()
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        for line in self.process.stdout:
            self.lines.put(line)

    def call(self, op, **fields):
        self.process.stdin.write(json.dumps(dict(op=op, **fields)).encode() + b"\n")
        self.process.stdin.flush()
        return json.loads(self.lines.get(timeout=15))

    def press(self, key):
        """The service refuses a key for a screen that has changed since."""

        def once():
            self.call("poll")
            screen = self.call("live").get("result")
            return screen and "error" not in self.call(
                "press", key=key, revision=screen["revision"]
            )

        until(once, f"{key} on the latest screen")

    def close(self):
        self.process.stdin.close()
        self.process.wait(10)
        self.process.stdout.close()


@unittest.skipUnless(rights.DISPOSABLE, "changes settings of the computer")
class Rights(unittest.TestCase):
    def check(self, refused):
        folder = ROOT / "target/release"
        for program, args, code in (
            ("gladterm.exe", ["--version"], 0),
            ("gladterm.exe", ["--help"], 77 if refused else 0),
            ("gladterm.exe", ["serve", "--engine", "none"], 77 if refused else 6),
            # Without arguments the service only says how to start it.
            ("gladtermd.exe", [], 1),
        ):
            done = run([folder / program, *args], creationflags=NO_WINDOW)
            with self.subTest(program=program, args=args, refused=refused):
                self.assertEqual(done.returncode, code, done.stderr)
                self.assertEqual(
                    "does not run as administrator" in done.stderr,
                    refused and args != ["--version"],
                    done.stderr,
                )

    def test_administrators_are_refused_only_if_other_programs_have_fewer_rights(self):
        self.check(False)
        with rights.separate():
            self.check(True)
        self.check(False)


class Service(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        home = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        cls.addClassCleanup(home.cleanup)
        cls.home = Path(home.name).resolve()
        cls.bin = cls.home / "Glad Term 终端"
        cls.bin.mkdir()
        for file in (ROOT / "target/release").glob("glad*.exe"):
            shutil.copy(file, cls.bin)
        # A window that closes at once.
        shutil.copy(r"C:\Windows\System32\where.exe", cls.bin / "gladterm-ui.exe")
        cls.program = cls.bin / "gladterm.exe"
        cls.work = cls.home / "工作 folder"
        cls.work.mkdir()
        cls.env = {
            name: value
            for name, value in os.environ.items()
            if not name.startswith(("GLADTERM", "CLAUDE", "CODEX"))
        } | {
            "XDG_RUNTIME_DIR": str(cls.home / "run"),
            "XDG_CONFIG_HOME": str(cls.home / "config"),
        }
        # A stand-in for an ACP agent, with a launcher that needs cmd.
        tools = cls.home / "tools"
        tools.mkdir()
        (tools / "agent.py").write_text(AGENT)
        (tools / "opencode.cmd").write_text(f'@"{PYTHON}" "%~dp0agent.py" %*\n')
        cls.env["PATH"] = f"{tools};{os.environ['PATH']}"
        # The launcher starts the service, opens the window and ends.
        done = run([cls.program], env=cls.env, cwd=cls.work)
        if done.returncode:
            raise RuntimeError(done.stderr)
        cls.addClassCleanup(cls.stop)

    @classmethod
    def stop(cls):
        for session in cls.cli("terminal", "list")["terminals"]:
            sid = session["session"]
            cls.cli("terminal", "close", "--force", "--shared", "--session", sid)
        done = cls.run_cli("stop")
        assert done.returncode == 0, done.stderr

    @classmethod
    def run_cli(cls, *args, timeout=90):
        return run(
            [cls.program, *map(str, args)],
            env=cls.env,
            cwd=cls.work,
            timeout=timeout,
            creationflags=NO_WINDOW,
        )

    @classmethod
    def cli(cls, *args):
        args = list(args)
        place = args.index("--") if "--" in args else len(args)
        args.insert(place, "--json")
        done = cls.run_cli(*args)
        if done.returncode:
            raise AssertionError(f"{args}: {done.returncode} {done.stdout}{done.stderr}")
        return json.loads(done.stdout) if done.stdout.strip() else None

    def new(self, *argv, options=()):
        command = ["--", *argv] if argv else []
        made = self.cli("terminal", "new", *options, *command)
        sid = made["session"]
        self.addCleanup(self.run_cli, "terminal", "close", "--force", "--session", sid)
        return sid, made["pid"]

    def text(self, sid):
        return self.cli("terminal", "read", "--history", "--session", sid)["text"]

    def get(self, sid):
        return self.cli("terminal", "get", "--session", sid)

    def wait_text(self, sid, text, seconds=30):
        try:
            return until(lambda: text in self.text(sid), text, seconds)
        except AssertionError as error:
            raise AssertionError(f"{error}\n{self.text(sid)}") from None

    def type(self, sid, text):
        self.cli("terminal", "send", text, "--enter", "--session", sid)

    def test_the_folder_of_the_socket_belongs_to_the_user(self):
        run = self.home / "run/gladterm/run"
        self.assertTrue((run / "control").exists())
        for path in (run, run / "control"):
            rules = subprocess.run(
                ["icacls", path], check=False, capture_output=True, text=True, errors="replace"
            ).stdout
            names = [line for line in rules.splitlines() if ":(" in line]
            self.assertEqual(len(names), 2, rules)
            self.assertIn(os.environ["USERNAME"].lower(), rules.lower())
            self.assertIn("SYSTEM", rules)

    def test_exit_code_output_folder_and_arguments(self):
        source = "import os,sys; print(os.getcwd()); print(sys.argv[1:]); sys.exit(7)"
        words = ["a b", 'say "hi"', "back\\", "", "声音", "%PATH%", "a&b"]
        made = self.cli(
            "terminal", "new", "--cols", 200, "--wait", "--close",
            "--", PYTHON, "-X", "utf8", "-c", source, *words,
        )
        finished = made["finished"]
        self.assertEqual(finished["exit_code"], 7)
        text = finished["output"]["text"]
        self.assertIn("工作 folder", text)
        self.assertIn(repr(words), text)

    def test_all_output_arrives_before_the_end(self):
        source = "print('\\n'.join(f'line {i}' for i in range(3000))); print('last one')"
        made = self.cli(
            "terminal", "new", "--wait", "--close", "--lines", 1000,
            "--", PYTHON, "-c", source,
        )
        text = made["finished"]["output"]["text"]
        self.assertIn("line 2999", text)
        self.assertIn("last one", text)

    def test_a_missing_program_has_an_error(self):
        done = self.run_cli("terminal", "new", "--", "gladterm-no-such-program")
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("Cannot start", done.stderr)

    def check_powershell(self, name, program):
        # The desktop asks for a shell like this.
        sid, _ = self.new(self.program, "--internal-shell", *name)
        try:
            until(lambda: self.get(sid).get("shell") == "prompt", "first prompt", 60)
        except AssertionError:
            self.fail(self.text(sid) + str(self.get(sid)))
        self.assertEqual(self.get(sid)["program"], program)
        done = self.cli("terminal", "run", "cmd /c exit 5", "--session", sid)
        self.assertEqual((done["exit_code"], done["source"]), (5, "shell"))
        done = self.cli("terminal", "run", "echo one; echo 声音", "--session", sid)
        self.assertEqual(done["exit_code"], 0)
        self.assertEqual(done["output"]["text"].split(), ["one", "声音"])
        # A log or another computer can print marks of its own.
        foreign = r'[Console]::Write("$([char]27)]133;D;0$([char]27)\$([char]27)]133;A$([char]27)\")'
        command = f"{foreign}; Start-Sleep 2; cmd /c exit 6"
        done = self.cli("terminal", "run", command, "--session", sid)
        self.assertEqual((done["exit_code"], done["source"]), (6, "shell"))
        self.cli("terminal", "run", "cd $env:SystemRoot", "--session", sid)
        place = self.get(sid)["current_directory"]
        self.assertEqual(place.lower(), os.environ["SystemRoot"].lower())
        # A theme that starts later has a prompt without marks. No command may
        # seem to run forever.
        self.type(sid, "function prompt { 'mine> ' }")
        for text in ("two", "three"):
            until(
                lambda: self.get(sid).get("shell") not in ("prompt", "running"),
                "a shell without marks",
                20,
            )
            self.type(sid, f"echo {text}")
            self.wait_text(sid, f"\n{text}")

    def test_the_default_shell_is_the_new_powershell(self):
        self.check_powershell([], "pwsh")

    def test_windows_powershell(self):
        self.check_powershell(["Windows PowerShell"], "powershell")

    def test_a_setting_turns_off_the_marks_of_powershell(self):
        settings = self.home / "config/gladterm/settings.json"
        settings.parent.mkdir(parents=True, exist_ok=True)
        settings.write_text('{"shell_marks": false}')
        self.addCleanup(settings.write_text, "{}")
        for name in ([], ["Windows PowerShell"]):
            sid, _ = self.new(self.program, "--internal-shell", *name)
            self.wait_text(sid, "PS ", 60)
            self.type(sid, "cd $env:SystemRoot; 'mo' + 'ved'")
            self.wait_text(sid, "\nmoved", 60)
            # The prompt still tells the folder.
            until(
                lambda sid=sid: (self.get(sid)["current_directory"] or "").lower()
                == os.environ["SystemRoot"].lower(),
                "the new folder",
            )
            self.assertNotIn(self.get(sid).get("shell"), ("prompt", "running"))

    def test_powershell_without_psreadline_has_no_marks(self):
        script = ROOT / "shell/gladterm.ps1"
        sid, _ = self.new(
            "powershell", "-NoProfile", "-NoExit", "-Command",
            "Remove-Module PSReadLine -Force -ErrorAction Ignore; "
            f". ([scriptblock]::Create((Get-Content -Raw '{script}'))); "
            "'hook ' + [bool]$function:PSConsoleHostReadLine",
        )
        self.wait_text(sid, "hook False", 60)
        self.wait_text(sid, "PS ")
        self.assertNotIn(self.get(sid).get("shell"), ("prompt", "running"))
        # The first command can take seconds. Without marks, a pause of about
        # two seconds counts as its end.
        self.type(sid, "echo warm")
        self.wait_text(sid, "\nwarm", 60)
        done = self.cli("terminal", "run", "echo one", "--timeout", 30, "--session", sid)
        self.assertNotEqual(done["source"], "shell")
        self.assertIn("one", done["output"]["text"])
        # The shell itself runs this and writes nothing for a moment.
        done = self.cli(
            "terminal", "run", "Start-Sleep -Milliseconds 700; 'la' + 'te'",
            "--timeout", 30, "--session", sid,
        )
        self.assertIn("late", done["output"]["text"])

    def test_a_command_inside_powershell_is_not_idle(self):
        sid, _ = self.new(self.program, "--internal-shell")

        def shell(state):
            until(lambda: self.get(sid).get("shell") == state, state, 60)

        shell("prompt")
        self.type(sid, "Start-Sleep 99")
        shell("running")
        for command in (["close"], ["signal", "terminate"]):
            refused = self.run_cli("terminal", *command, "--session", sid)
            self.assertNotEqual(refused.returncode, 0, command)
        self.cli("terminal", "signal", "interrupt", "--session", sid)
        shell("prompt")
        self.cli("terminal", "close", "--session", sid)

    def test_chinese_text_and_emoji_reach_programs_and_the_screen(self):
        sid, _ = self.new("cmd.exe")
        self.wait_text(sid, "folder>")
        self.type(sid, "echo 你好，世界 é ü")
        until(lambda: self.text(sid).count("你好，世界 é ü") == 2, "Chinese in cmd")
        source = "x=input('ask '); print('got', x, len(x))"
        sid, _ = self.new(PYTHON, "-X", "utf8", "-c", source)
        self.wait_text(sid, "ask")
        self.type(sid, "中文输入，é")
        self.wait_text(sid, "got 中文输入，é 6")

    def test_the_service_stops_and_starts_after_an_upgrade(self):
        home = self.home / "second"
        bin = home / "bin"
        shutil.copytree(self.bin, bin)
        env = self.env | {
            "XDG_RUNTIME_DIR": str(home / "run"),
            "XDG_CONFIG_HOME": str(home / "config"),
            # Git Bash gives this to the programs that it starts.
            "SHELL": r"C:\Program Files\Git\usr\bin\bash.exe",
            "MSYSTEM": "MINGW64",
        }

        def second(*args, cwd=home):
            return run([bin / "gladterm.exe", *map(str, args)], env=env, cwd=cwd)

        self.addCleanup(second, "stop")
        place = home / "place"
        place.mkdir()
        self.assertEqual(second(cwd=place).returncode, 0)

        def removed():
            try:
                place.rmdir()
                return True
            except PermissionError:
                return False

        until(removed, "a folder that the service does not use", 10)
        made = second("terminal", "new", "--json")
        sid = json.loads(made.stdout)["session"]

        def program():
            shown = second("terminal", "get", "--json", "--session", sid)
            return json.loads(shown.stdout)["program"]

        until(lambda: program() == "pwsh", "the default shell")
        self.assertEqual(second("terminal", "close", "--force", "--session", sid).returncode, 0)
        made = second("terminal", "new", "--json", "--", "cmd.exe")
        sid = json.loads(made.stdout)["session"]
        # A service with sessions does not stop.
        self.assertNotEqual(second("stop").returncode, 0)
        self.assertIn(f"{sid} pid", second("list").stdout)
        # Without a window a restart needs the value of the list.
        self.assertEqual(second("terminal", "new", "--", "cmd.exe").returncode, 0)
        asked = second("restart", "service")
        self.assertEqual(asked.returncode, 6, asked.stderr)
        value = asked.stderr.split("--yes ")[1].split()[0]
        self.assertEqual(value.count("."), 1, value)
        # As a person who copies the command into PowerShell.
        shell = f"& '{bin / 'gladterm.exe'}' restart service --yes {value}; exit $LASTEXITCODE"
        restart = subprocess.Popen(
            ["powershell", "-NoProfile", "-Command", shell],
            env=env, cwd=home, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        )
        output = []
        reader = threading.Thread(target=lambda: output.append(restart.stdout.read()), daemon=True)
        reader.start()
        self.assertEqual(restart.wait(90), 0)
        # The output ends with the command, although the new service lives on.
        reader.join(10)
        self.assertFalse(reader.is_alive(), "The new service holds the output of the command.")
        self.assertIn(b"estarted", output[0])
        restart.stdout.close()
        self.assertEqual(second("list").stdout.strip(), "")
        stopped = second("stop")
        self.assertEqual(stopped.returncode, 0, stopped.stderr)

        def replaced():
            try:
                for file in self.bin.glob("*.exe"):
                    shutil.copy(file, bin)
                return True
            except PermissionError:
                return False

        until(replaced, "programs that nobody uses", 10)
        # What a service leaves behind when Windows ends it at a sign-out.
        old = home / "run/gladterm/run/events-0123456789abcdef"
        old.mkdir()
        (old / "events.jsonl").write_text("{}\n")
        (old / "gladterm-service").touch()
        again = second()
        self.assertEqual(again.returncode, 0, again.stderr)
        self.assertEqual(second("list").stdout.strip(), "")
        self.assertFalse(old.exists())
        self.assertEqual(second("stop").returncode, 0)

    def test_cmd_and_git_bash(self):
        sid, _ = self.new("cmd.exe")
        self.wait_text(sid, "folder>")
        self.type(sid, "cd /d %SystemRoot%")
        self.wait_text(sid, "Windows>")
        place = self.get(sid)["current_directory"]
        self.assertEqual(place.lower(), os.environ["SystemRoot"].lower())
        self.assertEqual(self.get(sid)["program"], "cmd")
        self.type(sid, "exit 3")
        until(lambda: self.get(sid).get("ended"), "end of cmd")
        self.assertIn("3", self.get(sid)["ended"])

        bash = Path(r"C:\Program Files\Git\bin\bash.exe")
        sid, _ = self.new(bash, "--login", "-i")
        self.wait_text(sid, "$", 60)
        self.type(sid, "echo $((40 + 2)) && uname -o")
        self.wait_text(sid, "Msys", 60)
        self.assertIn("42", self.text(sid))
        # Its prompt runs git for a moment.
        until(lambda: self.get(sid)["program"] == "bash", "Bash at its prompt")
        self.type(sid, "echo 你好 && cd /c/Windows && pwd")
        until(lambda: self.text(sid).count("你好") == 2, "Chinese in Bash")
        self.wait_text(sid, "\n/c/Windows")
        until(
            lambda: (self.get(sid)["current_directory"] or "").lower() == "c:\\windows",
            "folder of Bash",
        )

    def test_resize_reaches_the_program(self):
        source = (
            "import os,time\nlast=None\n"
            "while True:\n size=tuple(os.get_terminal_size())\n"
            " if size!=last: print('size',*size,flush=True); last=size\n"
            " time.sleep(.05)"
        )
        sid, _ = self.new(PYTHON, "-c", source, options=["--cols", 90, "--rows", 20])
        self.wait_text(sid, "size 90 20")
        self.cli("terminal", "resize", 120, 33, "--session", sid)
        self.wait_text(sid, "size 120 33")

    def check_sizes(self, engine, start, sizes, *, long=False, full_screen=False, fill=False):
        """The terminal must show what the console host has on its own screen,
        and keep every row that has left it."""
        folder = Path(tempfile.mkdtemp(dir=self.home))
        settings = self.home / "config/gladterm/settings.json"
        settings.parent.mkdir(parents=True, exist_ok=True)
        settings.write_text(json.dumps({"terminal_engine": engine}))
        self.addCleanup(settings.write_text, "{}")
        program = ROOT / "tests/windows/screen_program.py"
        sid, _ = self.new(
            PYTHON, "-X", "utf8", program, folder, options=["--cols", 80, "--rows", 24]
        )
        self.assertEqual(self.get(sid)["engine"], engine)
        steps = iter(range(1000))

        def order(text):
            step = next(steps)
            part = folder / "next"
            patient(part.write_text, json.dumps(text), "utf-8")
            patient(part.replace, folder / f"order-{step}")
            answer = folder / f"answer-{step}"
            try:
                until(answer.exists, f"answer {step}")
            except AssertionError as error:
                # The program can have failed. The terminal shows its error.
                self.fail(f"{error}, {self.get(sid)}\n{self.text(sid)}")
            return json.loads(patient(answer.read_text, "utf-8"))

        def shown():
            text = self.cli("terminal", "read", "--wrapped", "--session", sid)["text"]
            return [row.rstrip() for row in text.rstrip().split("\n")]

        def compare(wanted, what):
            rows = "\n".join(wanted["rows"]).rstrip().split("\n")
            try:
                until(lambda: shown() == rows, what, 5)
            except AssertionError:
                sides = ("console", rows), ("terminal", shown())
                text = "".join(f"\n{side}:\n" + "\n".join(rows) for side, rows in sides)
                self.fail(f"{engine}, {what}{text}\nhistory:\n{self.text(sid)}")

        rows = [
            f"row {i}" + " and more" * 12 * (long and i % 5 == 0)
            for i in range(1, start + 1)
        ]
        rest = "$ "
        if fill:
            # The line starts six rows above the screen. The console has only the rest.
            rows.append("".join(f"{i:05}" for i in range(470)))
            rest = rows[-1][6 * 80 :]
        compare(order("\n".join(rows) + ("" if fill else "\n$ ")), "first screen")
        for number, (cols, height) in enumerate(sizes):
            if full_screen:
                order("\x1b[?1049h\x1b[Hfull screen")
            self.cli("terminal", "resize", cols, height, "--session", sid)
            until(
                lambda size=(cols, height): (
                    (now := order("")) and (now["cols"], len(now["rows"])) == size
                ),
                "new size of the console",
            )
            time.sleep(0.5)  # The console host can draw everything again.
            rows.append(f"{rest}next {number}")
            rest = "$ "
            leave = "\x1b[?1049l" if full_screen else ""
            wanted = order(f"{leave}next {number}\n$ ")
            compare(wanted, f"{cols} by {height}, step {number} of {sizes}")
        history = [row.rstrip() for row in self.text(sid).split("\n")]
        self.assertEqual([row for row in history if row not in ("", "$")], rows, engine)

    def test_a_new_height_keeps_the_rows_of_the_console(self):
        # ConPTY has no history. It never brings rows back.
        for engine in ("libghostty", "alacritty"):
            for start in (5, 60):
                for sizes in (
                    [(80, 34)],
                    [(80, 14)],
                    [(80, 34), (80, 14), (80, 40), (80, 24)],
                ):
                    with self.subTest(engine=engine, start=start, sizes=sizes):
                        self.check_sizes(engine, start, sizes)

    def test_a_new_width_keeps_the_rows_of_the_console(self):
        for engine in ("libghostty", "alacritty"):
            for start in (5, 60):
                for sizes in (
                    [(120, 24)],
                    [(60, 24)],
                    [(120, 40), (60, 20), (100, 30)],
                ):
                    with self.subTest(engine=engine, start=start, sizes=sizes):
                        self.check_sizes(engine, start, sizes)

    def test_long_rows_and_full_screen_programs_survive_a_new_size(self):
        for engine in ("libghostty", "alacritty"):
            for start in (5, 60):
                for sizes in ([(80, 40)], [(120, 40), (60, 20)], [(60, 24)]):
                    for kind in ("long", "full_screen"):
                        with self.subTest(engine=engine, start=start, sizes=sizes, kind=kind):
                            self.check_sizes(engine, start, sizes, **{kind: True})

    def test_a_wider_screen_keeps_what_is_above_a_line_that_fills_it(self):
        for engine in ("libghostty", "alacritty"):
            with self.subTest(engine=engine):
                self.check_sizes(engine, 5, [(120, 24)], fill=True)

    @unittest.skipUnless(rights.DISPOSABLE, "changes the variables of the account")
    def test_new_sessions_get_the_variables_that_changed_since_the_start(self):
        def user(name, value):
            subprocess.run(
                [
                    "reg",
                    "add",
                    r"HKCU\Environment",
                    "/v",
                    name,
                    "/t",
                    "REG_EXPAND_SZ",
                    "/d",
                    value,
                    "/f",
                ],
                check=True,
                capture_output=True,
            )

        access = winreg.KEY_READ | winreg.KEY_SET_VALUE
        key = self.enterContext(
            winreg.OpenKey(winreg.HKEY_CURRENT_USER, "Environment", 0, access)
        )

        def keep(name):
            """Restore the value with its type, or that there was none."""
            try:
                value, kind = winreg.QueryValueEx(key, name)
            except FileNotFoundError:
                self.addCleanup(winreg.DeleteValue, key, name)
                return ""
            self.addCleanup(winreg.SetValueEx, key, name, 0, kind, value)
            return value

        tools = self.home / "installed 工具"
        tools.mkdir()
        (tools / "fresh-tool.cmd").write_text("@echo fresh %GLADTERM_TEST_NEW% %USERNAME%\n")
        refused = self.run_cli("terminal", "new", "--", "fresh-tool")
        self.assertNotEqual(refused.returncode, 0)
        path = keep("Path")
        user("Path", f"{path};{tools}" if path else str(tools))
        keep("GLADTERM_TEST_NEW")
        # The registry of this account can name another user than its programs
        # see. Only variables that changed replace those of the service.
        user("GLADTERM_TEST_NEW", "%USERPROFILE%")
        for command in (["fresh-tool"], ["cmd.exe", "/c", "fresh-tool"]):
            made = self.cli("terminal", "new", "--wait", "--close", "--", *command)
            self.assertIn(
                "fresh {USERPROFILE} {USERNAME}".format(**os.environ),
                made["finished"]["output"]["text"],
            )
        # The service was started with a PATH of its own, which stays.
        made = self.cli(
            "terminal",
            "new",
            "--cols",
            400,
            "--wait",
            "--close",
            "--",
            "cmd.exe",
            "/c",
            "path",
        )
        text = made["finished"]["output"]["text"].replace("\n", "")
        self.assertIn(str(self.home / "tools"), text)

    def test_ctrl_c_reaches_the_program_and_not_the_shell(self):
        sid, _ = self.new("cmd.exe")
        self.wait_text(sid, "folder>")
        source = "import time; print('rea'+'dy', flush=True); time.sleep(99)"
        self.type(sid, f'"{PYTHON}" -c "{source}"')
        self.wait_text(sid, "ready")
        self.assertIn("python", self.get(sid)["program"])
        self.cli("terminal", "key", "ctrl-c", "--session", sid)
        self.wait_text(sid, "KeyboardInterrupt")
        self.type(sid, "echo still %OS%")
        self.wait_text(sid, "still Windows_NT")
        self.type(sid, f'"{PYTHON}" -c "{source}"')
        until(lambda: self.get(sid)["program"].startswith("python"), "second program")
        self.cli("terminal", "signal", "terminate", "--session", sid)
        until(lambda: self.get(sid)["program"] == "cmd", "shell after terminate")

    def tree(self):
        """A shell with a program that has a child without this console."""
        source = (
            "import subprocess,sys,time;"
            "p=subprocess.Popen([sys.executable,'-c','import time;time.sleep(300)'],"
            "creationflags=subprocess.CREATE_NO_WINDOW);"
            "print('child',p.pid,'.',flush=True);time.sleep(300)"
        )
        sid, pid = self.new("cmd.exe", "/d", "/k", PYTHON, "-c", source)
        self.wait_text(sid, " .")
        words = self.text(sid).split()
        child = int(words[words.index("child") + 1])
        self.assertTrue(alive(pid) and alive(child))
        return sid, pid, child

    def test_close_ends_the_whole_tree(self):
        sid, pid, child = self.tree()
        refused = self.run_cli("terminal", "close", "--session", sid)
        self.assertNotEqual(refused.returncode, 0)
        self.assertTrue(alive(child))
        self.cli("terminal", "close", "--force", "--session", sid)
        until(lambda: not alive(pid) and not alive(child), "end of the tree")

    def test_a_client_controls_leaves_and_comes_back(self):
        sid, _ = self.new("cmd.exe")
        self.wait_text(sid, "folder>")
        first = Client(self)
        ids = [entry["id"] for entry in first.call("sessions")["result"]["entries"]]
        self.assertIn(sid, ids)
        self.assertIn("folder>", first.call("watch", id=sid)["result"]["text"])
        screen = first.call("claim")["result"]
        self.assertTrue(screen["controlled"])

        second = Client(self)
        second.call("watch", id=sid)
        self.assertIn("error", second.call("claim"))

        first.call("send", text="echo from %OS%", revision=screen["revision"])
        self.wait_text(sid, "echo from %OS%")
        first.press("enter")
        self.wait_text(sid, "from Windows_NT")
        # The connection ends without a goodbye.
        first.process.kill()
        first.process.wait(10)
        first.process.stdin.close()
        first.process.stdout.close()

        def claim():
            second.call("watch", id=sid)
            return second.call("claim").get("result")

        self.assertIn("from Windows_NT", until(claim, "second control")["text"])
        second.close()
        until(lambda: self.get(sid)["controlled"] is False, "released control")

    def test_sessions_belong_to_a_service_without_a_window(self):
        sid, _ = self.new("cmd.exe")
        listed = self.cli("terminal", "list")["terminals"]
        self.assertIn(sid, [session["session"] for session in listed])
        # Another start finds the same service.
        done = run([self.program], env=self.env)
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertEqual(self.get(sid)["program"], "cmd")

    def test_a_launcher_of_npm_gets_its_arguments_literally(self):
        folder = self.home / "npm"
        folder.mkdir(exist_ok=True)
        script = folder / "tool.py"
        script.write_text("import sys; print(sys.argv[1:])")
        shim = folder / "tool.cmd"
        shim.write_text(f'@"{PYTHON}" "%~dp0tool.py" %*\n')
        made = self.cli(
            "terminal", "new", "--cols", 200, "--wait", "--close",
            "--", shim, "a b", "c&echo bad", "^x",
        )
        self.assertIn(repr(["a b", "c&echo bad", "^x"]), made["finished"]["output"]["text"])
        for bad in ("%PATH%", 'a" & calc'):
            done = self.run_cli("terminal", "new", "--", shim, bad)
            self.assertNotEqual(done.returncode, 0, bad)

    def test_an_acp_agent_runs_in_the_shell_and_ends_with_its_helper(self):
        sid, _ = self.new("cmd.exe")
        self.wait_text(sid, "folder>")
        note = self.home / "tools/pid"
        self.type(sid, '"%GLADTERM_CLI%" inline opencode --acp')
        try:
            until(note.exists, "ACP session", 30)
        except AssertionError:
            self.fail(self.text(sid))
        pid, arguments = until(note.read_text, "note").split(" ", 1)
        self.assertEqual(arguments, "['acp']")
        until(lambda: self.get(sid)["agent"] == "opencode", "agent in the terminal")
        self.assertTrue(alive(int(pid)))
        # Chat sends its messages to the program in front.
        self.assertEqual(self.get(sid)["program"], "gladterm-acp")
        # Commands leave a Chat alone. A person at the terminal can end it.
        person = Client(self)
        person.call("watch", id=sid)
        person.call("claim")
        person.press("interrupt")
        person.close()
        until(lambda: self.get(sid)["program"] == "cmd", "shell after the agent")
        until(lambda: not alive(int(pid)), "end of the agent")
        until(lambda: self.get(sid)["agent"] is None, "terminal without an agent")
        self.type(sid, "echo back in %OS%")
        self.wait_text(sid, "back in Windows_NT")

    def check_what_an_agent_opened(self, end):
        """`end` ends the agent. The agent and its hidden programs must follow
        at the latest when the terminal closes. The rest stays."""
        name = end.__name__
        home = self.home / f"opened {name}"
        env = self.env | {
            "XDG_RUNTIME_DIR": str(home / "run"),
            "XDG_CONFIG_HOME": str(home / "config"),
        }
        pythonw = str(Path(sys.base_prefix) / "pythonw.exe")
        steps = [
            {"name": "window", "argv": [pythonw, "-c", WINDOW], "env": None, "hidden": False},
            {
                "name": "hidden",
                "argv": [PYTHON, "-c", "import time; time.sleep(600)"],
                "env": None,
                "hidden": True,
            },
            # The first command of this profile, so it starts the service.
            {
                "name": "",
                "argv": [str(self.program), "open", "--detach"],
                "env": env,
                "hidden": True,
            },
        ]
        tools = self.home / "tools"
        opened = tools / "opened"
        (tools / "plan").write_text(json.dumps(steps), "utf-8")
        self.addCleanup((tools / "plan").unlink, missing_ok=True)
        self.addCleanup(opened.unlink, missing_ok=True)
        self.addCleanup((tools / "pid").unlink, missing_ok=True)

        def service(*args):
            return subprocess.run(
                [self.program, *args], check=False, env=env, capture_output=True,
                encoding="utf-8", timeout=30, creationflags=NO_WINDOW,
            )

        def stop():
            for line in service("list").stdout.splitlines():
                service("close", line.split()[0])
            service("stop")

        self.addCleanup(stop)
        sid, _ = self.new("cmd.exe")
        self.wait_text(sid, "folder>")
        self.type(sid, '"%GLADTERM_CLI%" inline opencode --acp')
        until(opened.exists, "programs of the agent", 60)
        pids = json.loads(opened.read_text())
        self.addCleanup(lambda: subprocess.run(
            ["taskkill", "/f", "/pid", str(pids["window"])], check=False, capture_output=True
        ))
        self.assertTrue(all(map(alive, pids.values())), pids)
        self.assertEqual(service("list").returncode, 0)
        time.sleep(1)  # The window needs a moment to appear.
        end(sid, pids)
        until(lambda: not alive(pids["agent"]) and not alive(pids["hidden"]), "end of the agent")
        time.sleep(2)
        self.assertTrue(alive(pids["window"]), "The window with unsaved work ended.")
        self.assertEqual(service("list").returncode, 0, "The service ended.")

    def test_leaving_an_agent_spares_windows_and_the_service(self):
        def leave(sid, _):
            person = Client(self)
            person.call("watch", id=sid)
            person.call("claim")
            person.press("interrupt")
            person.close()
            until(lambda: self.get(sid)["program"] == "cmd", "shell after the agent")

        self.check_what_an_agent_opened(leave)

    def test_closing_an_agent_spares_windows_and_the_service(self):
        def close(sid, _):
            self.cli("terminal", "close", "--force", "--session", sid)

        self.check_what_an_agent_opened(close)

    @unittest.skipUnless(rights.DISPOSABLE, "ends all programs with the name of the helper")
    def test_killing_the_helper_of_an_agent_spares_windows_and_the_service(self):
        def kill(sid, pids):
            subprocess.run(
                ["taskkill", "/f", "/im", "gladterm-acp.exe"], check=True, capture_output=True
            )
            # What the helper itself started ends with it, the rest with the terminal.
            until(lambda: not alive(pids["wrapper"]), "end of the wrapper")
            self.cli("terminal", "close", "--force", "--session", sid)

        self.check_what_an_agent_opened(kill)

    def test_only_an_unused_cmd_closes_without_a_question(self):
        sid, _ = self.new("cmd.exe")
        self.wait_text(sid, "folder>")
        self.cli("terminal", "close", "--session", sid)

        sid, pid = self.new("cmd.exe")
        self.wait_text(sid, "folder>")
        # A command of the shell itself has no process of its own.
        self.type(sid, "for /l %i in (1,1,2000000000) do @rem")
        self.wait_text(sid, "do @rem")
        refused = self.run_cli("terminal", "close", "--session", sid)
        self.assertNotEqual(refused.returncode, 0)
        self.assertTrue(alive(pid))

    def test_many_terminals_at_once(self):
        source = "import time; print('up', flush=True); time.sleep(300)"
        sids = [self.new(PYTHON, "-c", source)[0] for _ in range(12)]
        for sid in sids:
            self.wait_text(sid, "up", 60)


if __name__ == "__main__":
    unittest.main(testRunner=unittest.TextTestRunner(resultclass=Result, verbosity=2))
