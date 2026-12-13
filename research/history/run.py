#!/usr/bin/python3
"""Compare VT exports and report timing and memory medians in independent processes."""

import argparse
import collections
import itertools
import json
import os
import re
import statistics
import subprocess
import tempfile
from pathlib import Path


def validate(data, policy, operation, metrics):
    # Every fixture line occupies 1 row at 100 cols and 2 at 71.
    # An empty trailing row follows the last CRLF.
    count = (metrics["final_rows"] - 1) // (2 if operation == "resize" else 1)
    if policy == "deep":
        assert count == 12000
    assert count > 0
    records = re.findall(rb"R([0-9]{5}) ", data)
    assert list(map(int, records)) == list(range(12000 - count, 12000))
    assert data.count("中文 é 🙂 编译日志".encode()) == count
    assert data.count(b"\x1b[38;2;") == count
    assert metrics["activity_changed"] == 1
    return count


def report(rows):
    # Both actions start from the same untouched screen in different processes.
    for policy, mode in sorted({(p, m) for p, m, _ in rows}):
        samples = rows[policy, mode, "scroll"] + rows[policy, mode, "resize"]
        summary = {
            k: statistics.median(row[k] for row in samples)
            for k in ["calls", "sum_us", "sum_cpu_us", "max_us"]
        }
        summary["worst_call_us"] = max(row["max_us"] for row in samples)
        summary["saved_pss_kib"] = statistics.median(
            row["before"]["pss_kib"] - row["idle"]["pss_kib"] for row in samples
        )
        print(policy, mode, "compression", json.dumps(summary))
    for (policy, mode, action), samples in sorted(rows.items()):
        medians = {}
        for key, value in samples[0].items():
            if isinstance(value, (int, float)):
                medians[key] = statistics.median(row[key] for row in samples)
        for key in ["before", "idle", "opened"]:
            medians[key] = {
                k: statistics.median(row[key][k] for row in samples)
                for k in samples[0][key]
            }
        print(policy, mode, action, json.dumps(medians))


def run(rounds, raw):
    rows = collections.defaultdict(list)
    modes = ["none", "step", "full"]
    cases = list(itertools.product(["current", "deep"], ["scroll", "resize"]))
    with tempfile.TemporaryDirectory(dir="target") as tmp:
        path = Path(tmp) / "screen.vt"
        for i in range(rounds):
            for policy, action in cases[:: 1 if i % 2 == 0 else -1]:
                start = i % len(modes)
                order = modes[start:] + modes[:start]
                reference = None
                for mode in order:
                    output = subprocess.check_output(
                        ["target/history", policy, mode, action, path]
                    )
                    metrics = json.loads(output)
                    data = path.read_bytes()
                    metrics["records"] = validate(data, policy, action, metrics)
                    if reference is None:
                        reference = data
                    assert data == reference, (
                        policy,
                        action,
                        mode,
                        "VT export changed",
                    )
                    rows[policy, mode, action].append(metrics)
                    if raw:
                        print(
                            "sample",
                            i + 1,
                            policy,
                            mode,
                            action,
                            json.dumps(metrics),
                            flush=True,
                        )
        print(
            f"libghostty-vt {metrics['version']}, {12 * rounds} processes, "
            f"{rounds * 4} matched triples, cpu {os.sched_getaffinity(0)}"
        )
    report(rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--rounds", type=int, default=3)
    parser.add_argument("--raw", action="store_true")
    args = parser.parse_args()
    os.chdir(Path(__file__).resolve().parent)
    run(args.rounds, args.raw)
