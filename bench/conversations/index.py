"""The index of AI conversations with many large transcripts. See ../conversations.md.

Run it inside native-ui/tests/run.sh. The transcripts are made up.
"""

import argparse
import json
import os
import signal
import subprocess as sp
import sys
import threading
from contextlib import closing, contextmanager
from pathlib import Path
from time import monotonic as now
from time import sleep, time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
for folder in (ROOT / "native-ui/tests", ROOT / "bench", HERE):
    sys.path.insert(0, str(folder))

import pool
from cli import APP, BASH, HOME, main
from crash import window
from daemon import memory, report
from flow import focused, screen, wait, x

GIB = 1 << 30
POOLS = ROOT / "target/conversations"
INDEX = HOME / ".local/state/gladterm/conversation-index"
CLAUDE = HOME / ".claude/projects"
CODEX = HOME / ".codex/archived_sessions"
LIMIT = 512 << 20
MIB = 1 << 20


def threads(pid):
    """CPU milliseconds of each thread, by its number and name."""
    found = {}
    for task in Path(f"/proc/{pid}/task").iterdir():
        try:
            name = (task / "comm").read_text().strip()
            spent = int((task / "schedstat").read_text().split()[0]) / 1e6
        except (FileNotFoundError, ProcessLookupError):
            continue
        found[int(task.name), name] = spent
    return found


def process_cpu(pid):
    """CPU seconds, also of threads that have ended."""
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def indexing(pid):
    return any(name == "history-index" for _, name in threads(pid))


def index_size():
    """Number of files, bytes in them and bytes that they take on the disk."""
    count = size = blocks = 0
    for path in INDEX.rglob("*"):
        try:
            info = path.lstat()
        except FileNotFoundError:
            continue
        if path.suffix in (".messages", ".building"):
            count += 1
            size += info.st_size
            blocks += info.st_blocks * 512
    return count, size, blocks


class Watch(threading.Thread):
    """Follow one window until `stop`. Keep the peaks and the slowest answer."""

    def __init__(self, bench, pid):
        super().__init__(daemon=True)
        self.bench, self.pid = bench, pid
        self.done = threading.Event()
        self.rss = self.size = self.blocks = 0
        self.answers = []

    def run(self):
        while not self.done.wait(2):
            try:
                self.rss = max(self.rss, memory(self.pid)["Rss"])
            except (FileNotFoundError, ProcessLookupError):
                return
            _, size, blocks = index_size()
            self.size, self.blocks = max(self.size, size), max(self.blocks, blocks)
            # This runs on the thread that draws the window.
            start = now()
            self.bench.ask("window", "get", pid=self.pid)
            self.answers.append(round((now() - start) * 1000))

    def stop(self):
        self.done.set()
        self.join()
        return {
            "peak_rss_mib": self.rss // 1024,
            "index_mib": round(self.size / MIB, 1),
            "index_on_disk_mib": round(self.blocks / MIB, 1),
            "slowest_answer_ms": max(self.answers, default=0),
        }


class Bench:
    def __init__(self, cli, plans, mounts):
        self.cli, self.plans, self.mounts = cli, plans, mounts
        self.pid = cli.window

    def served(self):
        """Bytes that the kernel read from the file systems, as from a disk."""
        return sum(
            int.from_bytes(mount.read_bytes()[:8], sys.byteorder) for mount in self.mounts
        )

    def ask(self, *args, pid=None, timeout=7200):
        command = [APP, *map(str, args), "--json", "--window", str(pid or self.pid)]
        done = sp.run(command, check=False, capture_output=True, text=True, timeout=timeout)
        assert done.returncode == 0, (args, done.returncode, done.stderr)
        return json.loads(done.stdout)

    def find(self, *args, **options):
        return self.ask("search", "conversations", *args, **options)

    def needle(self, number, kind=0, at=0):
        """The text of one block, by the age of its transcript. 0 is the newest."""
        rows = self.plans[kind]
        by_age = sorted(range(len(rows)), key=lambda i: -rows[i][2])
        return f"needle-{by_age[number]:08d}-{at:08d}"

    @contextmanager
    def measured(self, phase, pid=None):
        """Report the time, the work and the peaks of a phase."""
        pid = pid or self.pid
        watch = Watch(self, pid)
        before, read, start = process_cpu(pid), self.served(), now()
        watch.start()
        fields = {}
        try:
            yield fields
        finally:
            seconds = now() - start
            peaks = watch.stop()
            report(
                phase,
                seconds=round(seconds, 1),
                read_gib=round((self.served() - read) / GIB, 2),
                process_cpu_s=round(process_cpu(pid) - before, 1),
                **fields,
                **peaks,
            )

    def indexed(self, pid=None, limit=7200):
        """Wait for the thread. It ends when nothing is left to do."""
        pid = pid or self.pid
        busy, start = 0, now()
        while True:
            spent = [ms for (_, name), ms in threads(pid).items() if name == "history-index"]
            if not spent:
                return {"index_cpu_s": round(busy / 1000, 1)}
            busy = max(busy, *spent)
            assert now() - start < limit, "The index is never ready"
            sleep(0.5)

    def latency(self, label):
        """The time of several searches from the command line, after a warm-up."""
        searches = {
            "newest": (self.needle(0),),
            "huge": (self.needle(5),),
            "oldest": (self.needle(-1),),
            "missing": ("there is no such text",),
            "chinese": ("输入法的候选框",),
            "common": ("terminal",),
            "folder": ("there is no such text", "--directory", "/work/scale/p07"),
        }
        times, counts = {}, {}
        for name, args in searches.items():
            took = []
            for _ in range(3):
                start = now()
                result = self.find(*args)
                took.append(round((now() - start) * 1000))
                if took[-1] > 20_000:
                    break
            times[name], counts[name] = sorted(took)[len(took) // 2], len(result["matches"])
        assert counts["newest"] == counts["huge"] == counts["oldest"] == 1, counts
        assert counts["missing"] == counts["folder"] == 0, counts
        assert counts["chinese"] == counts["common"] == 50, counts
        report(f"latency-{label}", ms=times)

    def open(self, text):
        """Search in a window like a person. Returns the time to the first row."""
        start = now()
        self.ask("search", "window", text, "--section", "conversations", "--all", "--focus")
        # Nothing but the first result is in this part.
        area = (60, 285, 800, 325)
        wait("first result", lambda: len(screen().crop(area).getcolors(10000)) > 8, timeout=600)
        return round((now() - start) * 1000)

    def close(self):
        x("key", "Escape")
        wait("closed search", lambda: focused() == self.cli.wid)


def everything(bench):
    """The first search of a new user of this feature, and what follows."""
    with bench.measured("first-window-search") as fields:
        fields["first_row_ms"] = bench.open("terminal")
    bench.close()
    with bench.measured("after-closing") as fields:
        fields |= bench.indexed()
    with bench.measured("first-search-of-everything") as fields:
        fields["matches"] = len(bench.find(bench.needle(-1))["matches"])
        assert fields["matches"] == 1
    with bench.measured("indexing") as fields:
        fields |= bench.indexed()
    count, size, blocks = index_size()
    report("index", files=count, mib=round(size / MIB, 1), disk_mib=round(blocks / MIB, 1))
    assert size < LIMIT * 1.1, size
    bench.latency("indexed")
    report("rest", pss_kib=memory(bench.pid)["Pss"], **rest(bench.pid))


def rest(pid):
    before = process_cpu(pid)
    sleep(10)
    return {"cpu_pct_at_rest": round((process_cpu(pid) - before) * 10, 2)}


def closing_early(bench):
    """Close the search window while it still reads everything."""
    bench.ask("search", "window", bench.needle(-1), "--section", "conversations", "--all", "--focus")
    with bench.measured("search-before-closing"):
        sleep(8)
    bench.close()
    with bench.measured("closed-in-the-middle") as fields:
        fields |= bench.indexed()


class Changes(threading.Thread):
    """Real transcripts that grow, shrink, go away and get damaged meanwhile."""

    def __init__(self, count=300):
        super().__init__(daemon=True)
        self.done = threading.Event()
        self.agent = pool.Claude(seed=7)
        self.agent.folder = "/work/changes"
        self.folder = CLAUDE / "changes"
        self.folder.mkdir(parents=True, exist_ok=True)
        self.expected = {}
        for n in range(count):
            self.write(n, 0)

    def write(self, n, version):
        rows = [self.agent.user(f"marker-{n}-{version}-end"), *self.agent.turn()]
        path = self.folder / f"s{n}.jsonl"
        path.write_bytes(b"".join(map(pool.encode, rows)))
        self.expected[n] = {version}

    def run(self):
        step = 0
        count = len(self.expected)
        while not self.done.wait(0.05):
            step += 1
            n = step * 7 % count
            path = self.folder / f"s{n}.jsonl"
            match step % 5:
                case 0 | 1:  # Grow, and once with the start of a line first.
                    line = pool.encode(self.agent.user(f"marker-{n}-{step}-end"))
                    with path.open("ab", buffering=0) as file:
                        file.write(line[:30])
                        sleep(0.005)
                        file.write(line[30:])
                    if self.expected[n] and not path.stat().st_size > 64 * MIB:
                        self.expected[n].add(step)
                    else:
                        self.expected[n] = {step}
                case 2:
                    self.write(n, step)
                case 3:
                    path.unlink(missing_ok=True)
                    self.expected[n] = set()
                case 4:  # Damaged lines hide nothing else.
                    with path.open("ab") as file:
                        file.write(b'{"type":"user","message":\n\xff\xfe\n')

    def stop(self):
        self.done.set()
        self.join()

    def check(self, bench):
        found = {}
        result = bench.find("marker-", "--directory", "/work/changes", "--limit", 10000)
        for hit in result["matches"]:
            _, n, version, _ = hit["text"].split()[0].split("-")
            found.setdefault(int(n), set()).add(int(version))
        expected = {n: versions for n, versions in self.expected.items() if versions}
        assert found == expected, {
            n: (found.get(n), expected.get(n))
            for n in found.keys() | expected.keys()
            if found.get(n) != expected.get(n)
        }
        return sum(map(len, found.values()))


def changing(bench):
    changes = Changes()
    changes.start()
    with bench.measured("search-while-files-change"):
        bench.find("there is no such text")
    with bench.measured("indexing-while-files-change") as fields:
        fields |= bench.indexed()
    changes.stop()
    for state in ("before", "after"):
        report(f"changed-{state}-indexing", messages=changes.check(bench))
        bench.indexed()


def damaged(bench):
    files = sorted(INDEX.rglob("*.messages"))
    assert len(files) > 50
    for n, path in enumerate(files[:: max(1, len(files) // 200)]):
        data = bytearray(path.read_bytes())
        match n % 4:
            case 0:
                data[len(data) // 2] ^= 1
            case 1:
                del data[len(data) // 3 :]
            case 2:
                data[:] = b""
            case 3:
                data[:] = os.urandom(5000)
        path.write_bytes(data)
    (files[0].parent / "left.building").write_bytes(b"x" * 1000)
    with bench.measured("search-with-damaged-index") as fields:
        matches = [len(bench.find(bench.needle(n))["matches"]) for n in (0, 5, -1)]
        assert matches == [1, 1, 1], matches
        fields |= bench.indexed()
    bench.latency("repaired")


def fresh_index(name):
    """Move the index away. This never deletes anything."""
    if INDEX.exists():
        INDEX.rename(INDEX.with_name(f"{INDEX.name}-{name}"))


def two_windows(bench):
    fresh_index("before-two")
    session = bench.cli.api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)
    with window(session["id"], cli=(APP,)) as wid:
        second = int(x("getwindowpid", wid))
        assert second != bench.pid
        with bench.measured("two-windows") as fields:
            found = {}

            def search(pid, number):
                found[pid] = len(bench.find(bench.needle(number), pid=pid)["matches"])

            both = [
                threading.Thread(target=search, args=args)
                for args in ((bench.pid, -1), (second, -2))
            ]
            for thread in both:
                thread.start()
            for thread in both:
                thread.join()
            assert found == {bench.pid: 1, second: 1}, found
            fields["first_index_cpu_s"] = bench.indexed()["index_cpu_s"]
            fields["second_index_cpu_s"] = bench.indexed(second)["index_cpu_s"]
        assert not list(INDEX.rglob("*.building"))
        assert index_size()[1] < LIMIT * 1.1
        bench.latency("after-two-windows")


def killed(bench):
    """A window that ends in the middle leaves an index that others can use."""
    fresh_index("before-kill")
    session = bench.cli.api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)
    with window(session["id"], cli=(APP,)) as wid:
        pid = int(x("getwindowpid", wid))
        bench.find("there is no such text", pid=pid)
        wait("some of the index", lambda: index_size()[0] > 30, timeout=600)
        assert indexing(pid)
        os.kill(pid, signal.SIGKILL)
    report("killed", files=index_size()[0], unfinished=len(list(INDEX.rglob("*.building"))))
    bench.find("there is no such text")
    bench.indexed()
    bench.latency("after-kill")


PHASES = {
    "everything": everything,
    "closing": closing_early,
    "changing": changing,
    "damaged": damaged,
    "two": two_windows,
    "killed": killed,
}


@contextmanager
def mounted(program, folder, name, rows, counters):
    folder.mkdir(parents=True)
    plan, counter = HOME / f"{name}.plan", HOME / f"{name}.read"
    pool.write_plan(plan, rows)
    counter.write_bytes(bytes(8))
    counters.append(counter)
    with sp.Popen([program, folder, POOLS / f"{name}.pool", plan, counter]) as server:
        try:
            wait(f"mounted {name}", folder.is_mount)
            yield
        finally:
            # Also if a window that is about to end still has a file open.
            sp.run(["fusermount3", "-u", "-z", folder], check=False)
            try:
                server.wait(timeout=20)
            except sp.TimeoutExpired:
                server.kill()


def run():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--gib", type=int, default=105, help="size of all transcripts")
    parser.add_argument("--blocks", type=int, default=2048, help="blocks in each pool")
    parser.add_argument("phases", nargs="*", default=["everything"], metavar="PHASE")
    args = parser.parse_args()
    assert set(args.phases) <= PHASES.keys(), f"Phases: {', '.join(PHASES)}"

    POOLS.mkdir(parents=True, exist_ok=True)
    program = POOLS / "transcript_fs"
    sp.run(["gcc", "-O2", "-Wall", "-o", program, HERE / "transcript_fs.c"], check=True)
    pool.write_pool(POOLS / "claude.pool", pool.Claude, args.blocks)
    pool.write_pool(POOLS / "codex.pool", pool.Codex, args.blocks)

    part = args.gib * GIB
    start = int(time())
    claude = pool.plan(
        1,
        args.gib * 230,
        part * 7 // 10,
        [part // 13, *[part // 52] * 3, *[part // 210] * 10],
        start,
        lambda key: f"{key}.jsonl",
    )
    codex = pool.plan(
        2,
        args.gib * 60,
        part * 3 // 10,
        [part // 100] * 4,
        start,
        lambda key: f"rollout-2026-01-02T03-04-05-{key}.jsonl",
    )
    plans, counters = (claude, codex), []
    report(
        "transcripts",
        files=len(claude) + len(codex),
        gib=round(sum(row[1] for rows in plans for row in rows) * pool.BLOCK / GIB, 1),
        largest_gib=round(max(row[1] for row in claude) * pool.BLOCK / GIB, 1),
    )

    with (
        mounted(program, CLAUDE / "-work-scale", "claude", claude, counters),
        mounted(program, CODEX, "codex", codex, counters),
    ):
        main(lambda cli: [PHASES[name](Bench(cli, plans, counters)) for name in args.phases])


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        sys.exit("Run via native-ui/tests/run.sh on a private display.")
    run()
