"""The index of AI conversations with many large transcripts. See ../conversations.md.

Run it inside native-ui/tests/run.sh. The transcripts are made up.
"""

import argparse
import json
import os
import shutil
import signal
import statistics
import struct
import subprocess as sp
import sys
import threading
from collections import Counter, namedtuple
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
from pathlib import Path
from time import monotonic as now
from time import sleep, time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
for folder in (ROOT / "native-ui/tests", ROOT / "bench", HERE):
    sys.path.insert(0, str(folder))

import pool
import private
from cli import APP, BASH, HOME, main
from crash import window
from daemon import memory, report
from flow import focused, screen, wait, x

GIB = 1 << 30
MISSING = "there is no such text"
INDEX = HOME / ".local/state/gladterm/conversation-index"
CLAUDE = HOME / ".claude/projects"
CODEX = HOME / ".codex/archived_sessions"
LIMIT = 512 << 20
# A file of the index. Without room it covers nothing, from `end` to `end`.
Entry = namedtuple("Entry", "path length start end")
MIB = 1 << 20


def indexers(pid):
    """CPU seconds of each thread that builds the index, by its number."""
    found = {}
    for task in Path(f"/proc/{pid}/task").iterdir():
        try:
            if (task / "comm").read_text() == "history-index\n":
                found[task.name] = (
                    int((task / "schedstat").read_text().split()[0]) / 1e9
                )
        except (FileNotFoundError, ProcessLookupError):
            continue
    return found


def process_cpu(pid):
    """CPU seconds, also of threads that have ended."""
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")


def window_read(pid):
    """Bytes that a process read from files, also those that were in memory."""
    return int(Path(f"/proc/{pid}/io").read_text().split()[1])


def peak_rss(pid):
    """KiB since the last reset."""
    status = Path(f"/proc/{pid}/status").read_text()
    return int(status.split("VmHWM:")[1].split()[0])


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


def entries():
    """What each complete file of the index covers, by its transcript.

    See native-ui/src/history/index.rs. Only the header is read, not the hash.
    """
    found = {}
    for path in INDEX.rglob("*.messages"):
        with path.open("rb") as file:
            magic, data = file.readline(100), file.read(64 * 1024)
        if magic.startswith(b"GladTerm messages ") and len(data) > 16:
            size = int.from_bytes(data[12:16], "little")
            numbers = data[16 + size :][:56]
            if len(numbers) == 56:
                length, _, _, start, end, _, _ = struct.unpack("<7Q", numbers)
                name = Path(os.fsdecode(data[16 : 16 + size]))
                found[name] = Entry(path, length, start, end)
    return found


class Watch:
    """Follow one window until `stop`. Keep the peaks and the slowest answer."""

    def __init__(self, bench, pid):
        self.bench, self.pid = bench, pid
        self.done = threading.Event()
        self.size = self.blocks = 0
        self.answers = []
        self.earlier = indexers(pid)  # CPU time of a thread that runs already.
        self.cpu = dict(self.earlier)
        Path(f"/proc/{pid}/clear_refs").write_text("5")  # Reset the peak of RSS.
        self.sample()
        self.pool = ThreadPoolExecutor(1)

    def sample(self):
        _, size, blocks = index_size()
        self.size, self.blocks = max(self.size, size), max(self.blocks, blocks)
        # This runs on the thread that draws the window.
        start = now()
        self.bench.ask("window", "get", pid=self.pid)
        self.answers.append(round((now() - start) * 1000))

    def run(self):
        due = now() + 2
        while not self.done.wait(0.2):
            self.cpu |= indexers(self.pid)
            if now() > due:
                self.sample()
                due = now() + 2

    def result(self, job):
        job.result()
        self.sample()
        assert self.size < LIMIT * 1.1, f"The index has {self.size} bytes"
        return {
            "index_cpu_s": round(
                sum(self.cpu.values()) - sum(self.earlier.values()), 1
            ),
            "peak_rss_mib": peak_rss(self.pid) // 1024,
            "peak_index_mib": round(self.size / MIB, 1),
            "peak_index_on_disk_mib": round(self.blocks / MIB, 1),
            "slowest_answer_ms": max(self.answers),
        }


class Bench:
    def __init__(self, cli, plans, mounts):
        self.cli, self.plans, self.mounts = cli, plans, mounts
        self.pid = cli.window
        self.folders = CLAUDE / "-work-scale", CODEX
        # Each record that is too large for a search counts as skipped.
        self.oversized = sum(row[3] > 0 for rows in plans for row in rows)

    def served(self):
        """Bytes of transcripts that were not in the memory of the kernel."""
        return sum(
            int.from_bytes(mount.read_bytes()[:8], sys.byteorder)
            for mount in self.mounts
        )

    def ask(self, *args, pid=None, timeout=7200):
        command = [APP, *map(str, args), "--json", "--window", str(pid or self.pid)]
        done = sp.run(
            command, check=False, capture_output=True, text=True, timeout=timeout
        )
        assert done.returncode == 0, (args, done.returncode, done.stderr)
        return json.loads(done.stdout)

    def find(self, *args, **options):
        return self.ask("search", "conversations", *args, **options)

    def exact(self, needles, *args, **options):
        """Search everything and expect one message with each of these texts."""
        result = self.find(*args, **options)
        found = [(hit["text"].split()[0], hit["agent"]) for hit in result["matches"]]
        assert sorted(found) == sorted((n, n.rsplit("-", 1)[1]) for n in needles), found
        assert not result["warning"] and not result["truncated"], result
        if "--directory" not in args:
            assert result["skipped"] == self.oversized, result["skipped"]

    def transcript(self, number, kind=0):
        """A transcript by its age, 0 is the newest, or the largest one."""
        rows = self.plans[kind]
        if number == "largest":
            return max(range(len(rows)), key=lambda i: rows[i][1])
        return sorted(range(len(rows)), key=lambda i: -rows[i][2])[number]

    def needle(self, number, kind=0):
        """A text that only the first block of this transcript has."""
        agent = ("claude", "codex")[kind]
        return f"needle-{self.transcript(number, kind):08d}-00000000-{agent}"

    def path(self, number, kind=0):
        return self.folders[kind] / self.plans[kind][self.transcript(number, kind)][0]

    @contextmanager
    def measured(self, phase, pid=None):
        """Report the time, the work and the peaks of a phase."""
        pid = pid or self.pid
        watch = Watch(self, pid)
        cpu, read, served, start = (
            process_cpu(pid),
            window_read(pid),
            self.served(),
            now(),
        )
        job = watch.pool.submit(watch.run)
        fields = {}
        try:
            yield fields
        finally:
            watch.done.set()
        seconds = now() - start
        cpu, read = process_cpu(pid) - cpu, window_read(pid) - read
        report(
            phase,
            seconds=round(seconds, 1),
            window_read_gib=round(read / GIB, 2),
            uncached_gib=round((self.served() - served) / GIB, 2),
            process_cpu_s=round(cpu, 1),
            load=round(os.getloadavg()[0]),
            **fields,
            **watch.result(job),
        )

    def indexed(self, pid=None):
        """Wait for the thread. It ends when nothing is left to do."""
        pid = pid or self.pid
        sleep(1)  # The thread starts a moment after the result of the search.
        wait("complete index", lambda: not indexers(pid), timeout=7200)

    def usable(self):
        """Count the transcripts by their index, and fail if it is not as it should be."""
        known, counts = entries(), Counter()
        for kind, rows in enumerate(self.plans):
            newest = {self.path(number, kind) for number in range(10)}
            for name, blocks, *_ in rows:
                path = self.folders[kind] / name
                entry, length = known.get(path), blocks * pool.BLOCK
                if entry is None:
                    state = "evicted"
                else:
                    assert entry.length == entry.end == length, (path, entry)
                    state = "indexed" if entry.start < entry.end else "without_room"
                counts[state] += 1
                assert state == "indexed" or path not in newest, (path, state)
        full = index_size()[1] > LIMIT * 0.9
        assert full or set(counts) == {"indexed"}, counts
        return dict(counts)

    def quiet(self):
        """Wait until the window reads nothing for three seconds."""

        def still():
            read = window_read(self.pid)
            sleep(3)
            return window_read(self.pid) - read < MIB

        wait("end of reading", still, timeout=7200)

    def latency(self, label, *names):
        """The median time of three searches from the command line, after a warm-up.

        A search that takes more than 20 seconds runs only once.
        """
        newest = self.needle(0)
        everything = {
            "newest": newest,
            "largest": self.needle("largest"),
            "oldest": self.needle(-1),
            "missing": MISSING,
        }
        # The needles are in this folder and in no other.
        folders = {"folder": "/work/scale/p00", "elsewhere": "/work/scale/p07"}
        words = {"chinese": "输入法的候选框", "common": "terminal"}

        def search(name):
            if name in everything:
                text = everything[name]
                self.exact([] if text == MISSING else [text], text)
            elif name in folders:
                needles = [newest] if name == "folder" else []
                self.exact(needles, newest, "--directory", folders[name])
            else:
                hits = self.find(words[name])["matches"]
                assert len(hits) == 50, (name, len(hits))
                assert all(words[name] in hit["text"].lower() for hit in hits), hits

        times, once = {}, []
        for name in names or (*everything, *words, *folders):
            took = []
            while len(took) < 4:
                start = now()
                search(name)
                took.append(round((now() - start) * 1000))
                if took[0] > 20_000:
                    once.append(name)
                    break
            times[name] = statistics.median(took[1:] or took)
        report(f"latency-{label}", ms=times, once=once, load=round(os.getloadavg()[0]))

    def open(self, text):
        """Search in a window like a person. Returns the time to the first row."""
        start = now()
        self.ask(
            "search", "window", text, "--section", "conversations", "--all", "--focus"
        )
        # Nothing but the first result is in this part, below the filters.
        area = (60, 305, 800, 350)
        wait(
            "first result",
            lambda: len(screen().crop(area).getcolors(10000)) > 8,
            timeout=600,
        )
        return round((now() - start) * 1000)

    def close(self):
        x("key", "Escape")
        wait("closed search", lambda: focused() == self.cli.wid)


def everything(bench):
    """The first search of a new user of this feature, and what follows."""
    with bench.measured("first-window-search") as fields:
        fields["first_row_ms"] = bench.open("terminal")
    bench.close()
    with bench.measured("after-closing"):
        bench.quiet()
    with bench.measured("first-search-of-everything"):
        bench.exact([bench.needle(-1)], bench.needle(-1))
    with bench.measured("indexing"):
        bench.indexed()
    count, size, blocks = index_size()
    sizes = {"mib": round(size / MIB, 1), "disk_mib": round(blocks / MIB, 1)}
    report("index", files=count, **sizes, **bench.usable())
    bench.latency("indexed")
    report("rest", pss_kib=memory(bench.pid)["Pss"], **rest(bench.pid))


def rest(pid):
    before = process_cpu(pid)
    sleep(10)
    return {"cpu_pct_at_rest": round((process_cpu(pid) - before) * 10, 2)}


def closing_early(bench):
    """Close the search window while it still reads everything."""
    fresh_index()
    size = sum(row[1] for rows in bench.plans for row in rows) * pool.BLOCK
    start = window_read(bench.pid)
    with bench.measured("closed-in-the-middle") as fields:
        bench.ask(
            "search",
            "window",
            MISSING,
            "--section",
            "conversations",
            "--all",
            "--focus",
        )
        wait("reading", lambda: window_read(bench.pid) - start > size // 50)
        bench.close()
        fields["closed_after_gib"] = round((window_read(bench.pid) - start) / GIB, 2)
        bench.quiet()
        fields["indexed"] = index_size()[0]
    # Searching and indexing everything would read three times the size.
    assert window_read(bench.pid) - start < size / 2, "The search went on"


class Changes:
    """Real transcripts that grow, shrink, go away and get damaged meanwhile."""

    def __init__(self, count=300):
        self.done = threading.Event()
        self.agent = pool.Claude(seed=7)
        self.agent.folder = "/work/changes"
        self.folder = CLAUDE / "changes"
        self.folder.mkdir(parents=True, exist_ok=True)
        self.expected, self.steps = {}, 0
        for n in range(count):
            self.write(n, 0)

    def write(self, n, version):
        rows = [self.agent.user(f"marker-{n}-{version}-end"), *self.agent.turn()]
        path = self.folder / f"s{n}.jsonl"
        path.write_bytes(b"".join(map(pool.encode, rows)))
        self.expected[n] = {version}

    def run(self):
        count = len(self.expected)
        while not self.done.wait(0.05):
            step = self.steps + 1
            n = step * 7 % count
            path = self.folder / f"s{n}.jsonl"
            # Another change in each pass through the files.
            match (step + self.steps // count) % 5:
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
                    path.unlink()
                    self.expected[n] = set()
                case 4:  # Damaged lines hide nothing else.
                    with path.open("ab") as file:
                        file.write(b'{"type":"user","message":\n\xff\xfe\n')
            self.steps = step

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
    with ThreadPoolExecutor(1) as worker:
        job = worker.submit(changes.run)
        try:
            with bench.measured("searching-while-files-change") as fields:
                fields["searches"] = 0
                # Every file changes at least twice.
                while changes.steps < 600 and not job.done():
                    # A file can go away in the middle, which may be a warning.
                    result = bench.find(MISSING)
                    assert not result["matches"], result
                    bench.indexed()
                    fields["searches"] += 1
                fields["changes"] = changes.steps
        finally:
            changes.done.set()
        job.result()
    for state in ("before", "after"):
        report(f"changed-{state}-indexing", messages=changes.check(bench))
        bench.indexed()


def damaged(bench):
    # Transcripts of `changing` that grew a little would get a newer index instead.
    planned = set(bench.folders)
    known = {name: entry for name, entry in entries().items() if name.parent in planned}
    assert len(known) > 50
    places = [(number, kind) for kind in (0, 1) for number in range(5)]
    if bench.transcript("largest") not in map(bench.transcript, range(5)):
        places.append(("largest", 0))
    searched = [known[bench.path(*place)].path for place in places]
    names = {entry.path: name for name, entry in known.items()}
    others = sorted(names.keys() - set(searched))
    before = {}
    for n, path in enumerate([*searched, *others[:: max(1, len(others) // 200)]]):
        good = path.read_bytes()
        data = bytearray(good)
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
        before[path] = good
    left = searched[0].with_name("left.building")
    left.write_bytes(b"x" * 1000)
    os.utime(left, (0, 0))
    with bench.measured("search-with-damaged-index") as fields:
        # One search for all of them, as each can read everything.
        needles = {bench.needle(*place) for place in places}
        bench.exact(needles, "|".join(needles), "--regex")
        bench.indexed()
        fields["damaged"] = len(before)
    # At the limit an older transcript can be left without room or lose its file.
    counts, now_known = Counter(), entries()
    full = index_size()[1] > LIMIT * 0.9
    for path, good in before.items():
        name = names[path]
        entry = now_known.get(name)
        if path.exists() and path.read_bytes() == good:
            counts["restored"] += 1
            continue
        assert full and path not in searched, f"Not repaired: {path.name}"
        if path.exists():
            # Without room it covers nothing, up to the end of the transcript.
            empty = entry and entry.start == entry.end == known[name].length
            assert empty, f"Still damaged: {path.name}"
        counts["without_room" if path.exists() else "evicted"] += 1
    report("repaired", files=len(before), **counts)
    bench.usable()
    assert not left.exists()
    bench.latency("repaired", "newest", "oldest", "common")


def fresh_index():
    """The home is a disposable one, see private.py."""
    if INDEX.exists():
        shutil.rmtree(INDEX)


def two_windows(bench):
    fresh_index()
    session = bench.cli.api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)
    with window(session["id"], cli=(APP,)) as wid:
        second = int(x("getwindowpid", wid))
        assert second != bench.pid
        with bench.measured("first-of-two"), bench.measured("second-of-two", second):
            windows = {bench.pid: bench.needle(-1), second: bench.needle(-2)}
            with ThreadPoolExecutor(2) as searches:
                jobs = [
                    searches.submit(bench.exact, [text], text, pid=pid)
                    for pid, text in windows.items()
                ]

                def both():
                    # Raises what went wrong in a search.
                    _ = [job.result() for job in jobs if job.done()]
                    return all(indexers(pid) for pid in windows)

                wait("indexing in both windows at once", both, timeout=7200)
                _ = [job.result() for job in jobs]
            bench.indexed()
            bench.indexed(second)
        report("index-of-two", **bench.usable())
        assert not list(INDEX.rglob("*.building"))
        bench.latency("after-two-windows", "newest", "oldest", "common")


def killed(bench):
    """A window that ends in the middle leaves an index that others can use."""
    fresh_index()
    session = bench.cli.api.call("spawn", argv=BASH, cwd=str(HOME), cols=80, rows=24)
    with window(session["id"], cli=(APP,)) as wid:
        pid = int(x("getwindowpid", wid))
        bench.exact([], MISSING, pid=pid)
        wait("some of the index", lambda: index_size()[0] > 30, timeout=600)
        assert indexers(pid)
        os.kill(pid, signal.SIGKILL)
    report(
        "killed", files=index_size()[0], unfinished=len(list(INDEX.rglob("*.building")))
    )
    with bench.measured("after-kill"):
        bench.exact([], MISSING)
        bench.indexed()
    report("index-after-kill", **bench.usable())
    bench.latency("after-kill", "newest", "oldest", "common")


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
    with sp.Popen([program, folder, HOME / f"{name}.pool", plan, counter]) as server:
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

    program = HOME / "transcript_fs"
    sp.run(["gcc", "-O2", "-Wall", "-o", program, HERE / "transcript_fs.c"], check=True)
    pool.write_pool(HOME / "claude.pool", pool.Claude, args.blocks)
    pool.write_pool(HOME / "codex.pool", pool.Codex, args.blocks)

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
        main(
            lambda cli: [
                PHASES[name](Bench(cli, plans, counters)) for name in args.phases
            ]
        )


if __name__ == "__main__":
    private.require()
    run()
