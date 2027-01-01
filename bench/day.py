"""A day of use in an hour: 40 sessions, busy TUIs, tabs, docks, Chat, layouts.

Run it inside native-ui/tests/run.sh. See day.md. Each line of the output is one
JSON record. Between the rounds everything rests, so the records compare the
same state. The last record has the growth per hour after the first quarter.
"""

import argparse
import os
import random
import stat
import subprocess as sp
import sys
from collections import Counter
from pathlib import Path
from time import monotonic as now
from time import sleep

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "native-ui/tests"))
sys.path.insert(0, str(ROOT / "bench"))

import cli_agent
import private
from cli import BASH, HOME, main
from daemon import memory, report
from flow import focused, screen, wait, x

SESSIONS = 40
WORK = HOME / "work"
PAUSE = HOME / "pause"

# A full-screen program with colors, wide characters, a title and a status line.
PAINTER = r"""
import os, sys, time
from pathlib import Path
pause = Path.home() / "pause"
n = int(sys.argv[1])
sys.stdout.write("\x1b[?1049h\x1b[?25l")
frame = 0
while True:
    if pause.exists():
        time.sleep(0.2)
        continue
    frame += 1
    size = os.get_terminal_size()
    rows = [
        f"\x1b[{r};1H\x1b[38;2;{(r * 9 + frame) % 256};{n * 20};180m"
        + f"任务 {n}/{r}/{frame} ".ljust(size.columns - 8, "=-+*"[(frame + r) % 4])[: size.columns - 8]
        + "\x1b[0m\x1b[K"
        for r in range(1, size.lines)
    ]
    title = f"\x1b]2;job {n} step {frame // 50}\x07" if frame % 50 == 0 else ""
    sys.stdout.write("\x1b[?2026h" + "".join(rows) + title + "\x1b[?2026l")
    sys.stdout.flush()
    time.sleep(1 / 30)
"""
# A build that prints without end, with links and a small picture now and then.
LOGGER = r"""
import base64, os, sys, time, zlib
from pathlib import Path
pause = Path.home() / "pause"
n = int(sys.argv[1])
line = 0
while True:
    if pause.exists():
        time.sleep(0.2)
        continue
    for _ in range(40):
        line += 1
        print(f"\x1b[32m{line:08d}\x1b[0m compiling https://example.org/{n}/{line} 正在编译 src/{line % 97}.rs")
    if line % 4000 == 0:
        pixels = base64.b64encode(zlib.compress(os.urandom(64) * 192)).decode()
        print(f"\x1b_Ga=T,f=24,o=z,s=64,v=64,q=2;{pixels}\x1b\\")
    sys.stdout.flush()
    time.sleep(0.05)
"""


def handles(pid):
    """Open files of a process by their kind, and its sockets."""
    kinds = Counter()
    for entry in Path(f"/proc/{pid}/fd").iterdir():
        try:
            name = os.readlink(entry)
        except FileNotFoundError:
            continue
        kinds[name.split(":")[0] if ":" in name else "file"] += 1
    return kinds


def cpu(pid):
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def tree(folder):
    count = size = 0
    for path in folder.rglob("*"):
        try:
            info = path.lstat()
        except FileNotFoundError:
            continue
        if stat.S_ISREG(info.st_mode):
            count += 1
            size += info.st_size
    return count, size


class Day:
    def __init__(self, cli):
        self.cli = cli
        self.random = random.Random(4)
        self.window = cli.window
        children = Path("/proc/thread-self/children").read_text().split()
        (self.service,) = {int(pid) for pid in children} - {self.window}
        self.start = now()
        self.rounds = 0
        self.samples = []
        self.problems = []
        self.agents = []

    def prepare(self):
        WORK.mkdir()
        for name in ("src", "docs"):
            (WORK / name).mkdir()
        for n in range(300):
            text = "".join(f"let value_{n}_{i} = {i}; // 注释\n" for i in range(200))
            (WORK / f"src/part{n}.rs").write_text(text)
        (WORK / "docs/plan.md").write_text("# Plan\n\n" + "- [ ] a **step** with `code`\n" * 400)
        git = ["git", "-C", str(WORK), "-c", "user.name=Test", "-c", "user.email=test@example.org"]
        sp.run([*git, "init", "-q"], check=True)
        sp.run([*git, "add", "."], check=True)
        sp.run([*git, "commit", "-qm", "Start"], check=True)
        for name, text in (("painter.py", PAINTER), ("logger.py", LOGGER)):
            (HOME / name).write_text(text)
        cli_agent.save_old(WORK)
        programs = [["/usr/bin/python3", HOME / "painter.py", n] for n in range(8)]
        programs += [["/usr/bin/python3", HOME / "logger.py", n] for n in range(3)]
        for argv in programs + [BASH] * (SESSIONS - 3 - len(programs)):
            self.cli.json("tab", "new", "--directory", WORK, "--", *argv)
        # All but the agents, which the rounds replace.
        self.lasting = self.live()
        assert len(self.lasting) == SESSIONS - 2, self.lasting
        self.agents = [self.agent() for _ in range(2)]

    def live(self):
        rows = self.cli.api.call("list")["sessions"]
        return {row["id"]: row["pid"] for row in rows if row["exit"] is None}

    def agent(self):
        agent = cli_agent.start(self.cli, "start", "claude", "--cwd", WORK, "--message", "hello")
        self.cli.text(*agent.on("wait", "--timeout", 30))
        self.cli.text(*agent.on("view", "chat", "--focus"))
        return agent

    # What a person does. Each part leaves everything as it was.

    def look_around(self):
        tabs = self.cli.json("tab", "list")["tabs"]
        for tab in self.random.sample(tabs, 8):
            self.cli.text("tab", "focus", "--tab", tab["tab"])
            sleep(0.25)
        self.cli.text("tab", "focus", "--tab", 1)

    def open_and_close(self):
        tab = self.cli.json("tab", "new", "--", *BASH)
        pane = self.cli.json("pane", "split", "right", "--tab", tab["tab"], "--", *BASH)["pane"]
        self.cli.json("pane", "split", "down", "--pane", pane, "--", "/bin/sh", "-c", "seq 5000; exec cat")
        self.cli.text("pane", "zoom", "--focus", "--pane", pane)
        self.cli.text("tab", "close", "--end", "--pane", pane)

    def reopen(self):
        pane = self.cli.json("tab", "new", "--", *BASH)["pane"]
        self.cli.text("tab", "close", "--end", "--pane", pane)
        pane = self.cli.json("tab", "reopen")["pane"]
        self.cli.text("tab", "close", "--end", "--pane", pane)

    def docks(self):
        for view in ("files", "git", "sessions"):
            self.cli.text("dock", "show", view)
            sleep(0.3)
        self.cli.text("dock", "resize", "left", "--size", self.random.randint(200, 400))
        self.cli.text("dock", "hide", "left")

    def edit(self):
        path = WORK / f"src/part{self.random.randrange(300)}.rs"
        self.cli.text("file", "open", path)
        self.cli.text("editor", "insert", "// changed\n", "--line", 1, "--column", 1, "--file", path)
        self.cli.text("editor", "save", path)
        self.cli.text("git", "diff", path, "--directory", WORK)
        self.cli.text("editor", "close", path)
        self.cli.text("file", "open", WORK / "docs/plan.md")
        self.cli.text("editor", "set", WORK / "docs/plan.md", "--preview", "on")
        sleep(0.3)
        self.cli.text("editor", "close", WORK / "docs/plan.md")

    def chat(self):
        for agent in self.agents:
            text = "long answer " + "word **bold** `code` " * self.random.randint(5, 200)
            self.cli.text(*agent.on("message", text, "--wait", "--timeout", 30))
            self.cli.text(*agent.on("view", "terminal", "--focus"))
            self.cli.text(*agent.on("view", "chat", "--focus"))

    def new_agent(self):
        agent = self.agents.pop(0)
        self.cli.text("pane", "close", "--end", "--force", "--discard", "--pane", agent.pane)
        self.agents.append(self.agent())

    def layouts(self):
        window = self.cli.json("window", "new", "--", *BASH)["window"]
        own = ("--window", window)
        self.cli.text("pane", "split", "right", *own, "--", *BASH)
        self.cli.text("dock", "show", "files", *own)
        self.cli.text("layout", "save", "day", "--replace", *own)
        self.cli.text("window", "close", "--end", *own)
        wait("closed window", lambda: len(self.windows()) == 1)
        self.cli.json("layout", "restore", "day")
        (window,) = wait("restored", lambda: self.windows() - {self.main})
        self.cli.text("window", "close", "--end", "--window", window)
        wait("closed layout", lambda: len(self.windows()) == 1)

    def windows(self):
        return {w["window"] for w in self.cli.json("window", "list")["windows"]}

    def search(self):
        self.cli.json("search", "files", "value_7_", "--directory", WORK, "--limit", 20)
        self.cli.json("search", "terminals", "compiling", "--all", "--limit", 20)
        self.cli.json("search", "conversations", "word", "--limit", 20)
        for section, text in (("terminals", "compiling"), ("files", "value_9"), ("conversations", "answer")):
            place = () if section == "terminals" else ("--directory", WORK)
            self.cli.text("search", "window", text, "--section", section, *place, "--focus")
            sleep(0.5)
        self.cli.text("search", "close")
        wait("closed search", lambda: focused() == self.cli.wid)

    def settings(self):
        for page in ("appearance", "fonts", "terminal"):
            self.cli.text("settings", "open", page)
            sleep(0.3)
        x("key", "Escape")
        size = self.random.choice((12, 15, 18))
        self.cli.text("settings", "set", f"font_size={size}")
        for mode in ("light", "dark"):
            self.cli.text("theme", "mode", mode)
            sleep(0.3)
        self.cli.text("settings", "reset", "font_size")

    def resize(self):
        for width, height in ((700, 500), (1300, 900), (940, 866)):
            x("windowsize", self.cli.wid, width, height)
            sleep(0.3)

    def notices(self):
        self.cli.text("notification", "show", "Build", "Done")
        self.cli.text("notification", "open")
        sleep(0.2)
        x("key", "Escape")
        self.cli.text("notification", "clear")

    def type(self):
        self.cli.text("tab", "focus", "--tab", 1)
        self.cli.text("window", "focus")
        x("type", f"seq {self.random.randint(100, 9000)} | tail -n 3")
        x("key", "Return", "ctrl+shift+p")
        sleep(0.3)
        x("key", "Escape")

    def round(self):
        self.rounds += 1
        parts = [
            self.look_around, self.open_and_close, self.reopen, self.docks, self.edit,
            self.chat, self.search, self.type, self.resize,
        ]
        if self.rounds % 3 == 0:
            parts += [self.layouts, self.settings, self.notices, self.new_agent]
        self.random.shuffle(parts)
        for part in parts:
            try:
                part()
            except (AssertionError, TimeoutError, KeyError, ValueError, sp.SubprocessError) as error:
                self.problems.append(part.__name__)
                report("problem", part=part.__name__, error=str(error)[:600])
                screen().save(f"native-ui/target/day-{len(self.problems)}.png")
                assert len(self.problems) < 20, "Too many problems"
                x("key", "Escape")

    def sample(self):
        """Measure while nothing happens."""
        PAUSE.touch()
        # Idle workers end, and the service returns free memory after a minute.
        sleep(15)
        before, start = (cpu(self.window), cpu(self.service)), now()
        sleep(5)
        after, seconds = (cpu(self.window), cpu(self.service)), now() - start
        record = {"minutes": round((now() - self.start) / 60, 1), "rounds": self.rounds}
        for name, pid, a, b in zip(("window", "service"), (self.window, self.service), before, after):
            used, open_files = memory(pid), handles(pid)
            record |= {
                f"{name}_rss_kib": used["Rss"],
                f"{name}_pss_kib": used["Pss"],
                f"{name}_anon_kib": used["Pss_Anon"],
                f"{name}_fds": sum(open_files.values()),
                f"{name}_sockets": open_files["socket"],
                f"{name}_threads": len(os.listdir(f"/proc/{pid}/task")),
                f"{name}_children": sum(
                    len(p.read_text().split()) for p in Path(f"/proc/{pid}/task").glob("*/children")
                ),
                f"{name}_cpu_pct": round((b - a) / seconds * 100, 2),
            }
        live = self.live()
        record["sessions"] = len(live)
        agents = {agent.session: live.get(agent.session) for agent in self.agents}
        record["wrong_sessions"] = len((self.lasting | agents).items() ^ live.items())
        record["tabs"] = len(self.cli.json("tab", "list")["tabs"])
        record["temp_files"], record["temp_bytes"] = tree(Path(os.environ["TMPDIR"]))
        record["state_files"], record["state_bytes"] = tree(HOME / ".local/state")
        record["run_files"], record["run_bytes"] = tree(HOME / f"gladterm-{os.getuid()}")
        record["config_bytes"] = tree(HOME / ".config")[1]
        PAUSE.unlink()
        self.samples.append(record)
        report("sample", **record)

    def growth(self):
        """The slope of each number by least squares, without the first quarter."""
        last = self.samples[len(self.samples) // 4 :]
        if len(last) < 2:
            return {}
        times = [s["minutes"] / 60 for s in last]
        middle = sum(times) / len(times)
        spread = sum((t - middle) ** 2 for t in times)
        return {
            key: round(sum((t - middle) * s[key] for t, s in zip(times, last)) / spread, 1)
            for key in last[0]
            if key not in ("minutes", "rounds")
        }


def exercise(cli, args):
    day = Day(cli)
    (day.main,) = day.windows()
    day.prepare()
    while now() < day.start + args.minutes * 60:
        until = now() + args.every * 60
        while now() < until:
            day.round()
        day.sample()
    report("growth_per_hour", problems=Counter(day.problems), **day.growth())
    alive = {(s["sessions"], s["wrong_sessions"]) for s in day.samples}
    assert alive == {(SESSIONS, 0)}, "A session is gone, replaced or left over"
    assert not day.problems, "Steps failed, see the problem records"


if __name__ == "__main__":
    private.require()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--minutes", type=float, default=75)
    parser.add_argument("--every", type=float, default=4, help="minutes between samples")
    options = parser.parse_args()
    temporary = HOME / "tmp"
    temporary.mkdir()
    os.environ["TMPDIR"] = str(temporary)
    # Never reach an agent that is installed on this computer.
    os.environ["PATH"] = f"{cli_agent.BIN}:{os.environ['PATH']}"
    cli_agent.install()
    main(lambda cli: exercise(cli, options))
