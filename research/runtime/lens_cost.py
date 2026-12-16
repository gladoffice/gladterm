"""Measure the shipped plugin, through its actual GLib process host, before GTK layout."""

import json
from pathlib import Path
from time import perf_counter_ns

from gi.repository import GLib

from plugins.lens import handle
from ui.worker import Worker, _encode

URL = "https://example.test"
PATH = Path(__file__).resolve().parents[2] / "plugins/lens.py"


def measure(worker, errors, count):
    lines = []
    for row in range(40):
        links = 4 if count == 160 else int(count == 5 and row % 8 == 0)
        line = f"编译🙂 {row:03} " + (URL + " ") * links
        lines.append(line.ljust(100))
    event = {"kind": "screen", "lines": lines}
    replies = []
    ctx = GLib.MainContext.default()
    direct = []
    encoded = []
    samples = []
    for i in range(384):
        start = perf_counter_ns()
        local = handle(event)
        local_ns = perf_counter_ns() - start
        start = perf_counter_ns()
        via_json = json.loads(_encode([None, handle(json.loads(_encode(event)))]))[1]
        encoded_ns = perf_counter_ns() - start
        start = perf_counter_ns()
        worker.request(event, replies.append)
        while not replies and not errors:
            ctx.iteration(True)
        elapsed = perf_counter_ns() - start
        assert not errors, errors
        result = replies.pop()
        assert local == via_json == result
        blocks = result["blocks"]
        assert [b["text"] for b in blocks] == lines
        assert [b["text"][lo:hi] for b in blocks for lo, hi in b["links"]] == [
            URL
        ] * count
        if i >= 128:
            direct.append(local_ns / 1000)
            encoded.append(encoded_ns / 1000)
            samples.append(elapsed / 1000)
    direct.sort()
    encoded.sort()
    samples.sort()
    size = len(_encode([None, result]))
    print(
        f"{count:4} {len(_encode(event)):4} {size:4} {direct[127]:8.2f} {encoded[127]:8.2f} {samples[127]:8.2f} {samples[243]:8.2f}"
    )


def run():
    errors = []
    worker = Worker(str(PATH), errors.append)
    print("URLs in_B out_B direct_us JSON_us rpc_p50_us rpc_p95_us")
    try:
        for count in (0, 5, 160):
            measure(worker, errors, count)
    finally:
        worker.close()


if __name__ == "__main__":
    run()
