"""Compare serial Worker calls with one batched Worker call per frame."""

from math import ceil
from pathlib import Path
from time import perf_counter_ns, sleep

from gi.repository import GLib

from ui.worker import Worker

PLUGIN = str(Path(__file__).with_name("decorate.py"))
CONTEXT = GLib.MainContext.default()
TAGS = [f"TAG-{i:02}" for i in range(8)]
WARM = 32
RUNS = 128


def frame(markers):
    return [
        {
            "text": f"编译 👩‍💻 é {row:02} {markers.get(row, '')}".ljust(100),
            "style": "body",
        }
        for row in range(40)
    ]


FRAME = frame({19: " ".join(TAGS)})


def pss(pid):
    with open(f"/proc/{pid}/smaps_rollup") as stream:
        return next(int(s.split()[1]) for s in stream if s.startswith("Pss:"))


class Chain:
    def __init__(self, count, split):
        self.errors = []
        groups = [[i] for i in range(count)] if split else [list(range(count))]
        self.steps = [(Worker(PLUGIN, self.errors.append), ids) for ids in groups]

    def render(self, blocks, crash=None):
        replies = []
        for worker, stages in self.steps:
            event = {"blocks": blocks, "stages": stages, "crash": crash}
            worker.request(event, replies.append)
            while not replies and not self.errors:
                CONTEXT.iteration(True)
            if self.errors:
                raise RuntimeError(self.errors[0])
            blocks = replies.pop()["blocks"]
        return blocks

    def close(self):
        pids = [w._proc.pid for w, _ in self.steps if w._proc]
        start = perf_counter_ns()
        for worker, _ in self.steps:
            worker.close()
        while any(Path(f"/proc/{pid}").exists() for pid in pids):
            assert perf_counter_ns() - start < 3_000_000_000, "worker not reaped"
            sleep(0.001)
        return len(pids), (perf_counter_ns() - start) / 1e6


def compare(count):
    plans = [Chain(count, True), Chain(count, False)]
    expected = [block.copy() for block in FRAME]
    expected[19]["style"] = "removed" if count % 2 == 0 else "added"
    samples = [[], []]
    try:
        for i in range(1 + WARM + RUNS):
            for j in (i % 2, 1 - i % 2):
                start = perf_counter_ns()
                result = plans[j].render(FRAME)
                elapsed = (perf_counter_ns() - start) / 1e6
                assert result == expected
                if i == 0 or i > WARM:
                    samples[j].append(elapsed)
        memory = [sum(pss(w._proc.pid) for w, _ in plan.steps) for plan in plans]

        # A separate paragraph per tag exposes a skipped or misrouted stage.
        separate = frame(dict(enumerate(TAGS)))
        individual = [block.copy() for block in separate]
        for i in range(count):
            individual[i]["style"] = "removed" if i % 2 else "added"
        for plan in plans:
            result = plan.render(separate)
            assert result == individual
    finally:
        closed = [plan.close() for plan in plans]
    for j, mode in enumerate(("split", "batch")):
        cold, *hot = samples[j]
        hot.sort()
        p50, p95 = (hot[ceil(q * RUNS) - 1] for q in (0.50, 0.95))
        reaped, close_ms = closed[j]
        assert reaped == len(plans[j].steps)
        print(
            f"{count} {mode} {cold:.2f} {p50:.3f} {p95:.3f} "
            f"{memory[j]} {reaped} {close_ms:.2f}"
        )


def check_crash(split):
    plan = Chain(4, split)
    try:
        plan.render(FRAME, crash=1)
    except RuntimeError as error:
        assert "process exited" in str(error) and "reload" in str(error)
        assert len(plan.errors) == 1
    else:
        raise AssertionError("partial result returned after plugin exit")
    finally:
        reaped, _ = plan.close()
    assert reaped == (2 if split else 1)
    print("crash", "split" if split else "batch", plan.errors[0], "reaped", reaped)


if __name__ == "__main__":
    print("N mode cold_ms p50_ms p95_ms PSS_KiB reaped close_ms")
    for n in (1, 4, 8):
        compare(n)
    check_crash(True)
    check_crash(False)
