# How many Python calls does a frame of text need?

Use one round trip to Python per frame for trusted plugins that only style paragraphs and can reload together. With eight decorators scanning the same frame in sequence, batching cut warm p95 latency from **5.00 ms to 0.73 ms** and total plugin process PSS from **51.6 MiB to 6.5 MiB**. Consider a separate process if a plugin needs to retain its own state across reloads, shut down independently, or run under its own time limit.

## How the experiment worked

This experiment is retired. The [last commit that can run it](https://github.com/gladoffice/gladterm/tree/fae4d21b89de1928aa0c81ed18498dd6f64c340d/research/chain) holds the probe and its instructions. It called the original worker directly, exchanging JSON over a socket pair through the default GLib main loop. Both configurations run the [same plugin code](https://github.com/gladoffice/gladterm/blob/fae4d21b89de1928aa0c81ed18498dd6f64c340d/research/chain/decorate.py) and scan each frame the same number of times.

- **Split** runs one decorator per process. The host passes the full list of paragraphs returned by each stage to the next.
- **Batch** runs all decorators in the same order in one process, with one request and one response per frame.

The paragraph input is specific to this experiment. Reader's public API still [passes visible text to a single script](../../docs/worker.md).

Each frame contains 40 paragraphs of 100 Unicode code points each, including Chinese characters, combining characters, emoji, and padding spaces. The 20th paragraph contains all eight tags from `TAG-00` through `TAG-07`. The others contain none. Each decorator styles paragraphs containing its own tag. Numbering starts at zero. Even numbers apply `added`, odd numbers apply `removed`, and the last match wins.

After each timed run the probe checks every paragraph and style. A separate check puts each tag in its own paragraph to verify that every enabled decorator applies its style and that paragraphs for disabled decorators stay unchanged.

## Measurements

The test ran on Ubuntu 26.04.1 with an i7-12700H, system Python 3.14.4, and GLib 2.88. Other tasks imposed a light load and the processes had no CPU affinity restrictions. For each configuration the probe timed the first frame in fresh processes, warmed up for 32 frames, then sampled 128 frames. It alternated which configuration ran first in each pair and used nearest-rank percentiles for warm timings. All times are in milliseconds.

| Decorators | Mode | First frame | Warm p50 | Warm p95 | Child PSS (KiB) | Children reaped | Shutdown to reap |
|---:|---|---:|---:|---:|---:|---:|---:|
| 1 | Split | 35.50 | 0.427 | 0.644 | 7,166 | 1 | 1.46 |
| 1 | Batch | 41.82 | 0.389 | 0.672 | 7,163 | 1 | 1.35 |
| 4 | Split | 124.12 | 1.089 | 2.210 | 27,192 | 4 | 2.52 |
| 4 | Batch | 30.37 | 0.287 | 0.554 | 6,818 | 1 | 1.37 |
| 8 | Split | 244.70 | 2.408 | 4.996 | 52,820 | 8 | 2.65 |
| 8 | Batch | 28.37 | 0.320 | 0.728 | 6,621 | 1 | 1.28 |

- **Latency** runs from the first request to the last complete result. It includes host forwarding, JSON encoding and decoding at both ends, scheduling, and scanning. The first frame also includes starting each interpreter in turn. With one decorator both modes make identical calls, so the difference reflects measurement noise. Each configuration has one first-frame sample and one shutdown sample.
- **Memory and shutdown.** Both configurations stayed resident while the probe summed child PSS from `/proc/PID/smaps_rollup` for each group after the warm runs. The number of resident processes affects how PSS apportions shared pages. These figures exclude the host. The probe timed shutdown from the first `close()` until all target PIDs disappeared from `/proc`, polling every 1 ms. It reaped 16 processes across the six configurations.
- **Crash behavior.** In a separate four-stage run, stage two called `os._exit(5)`. Each mode reported `plugin process exited. Fix the plugin and reload.` exactly once and returned no partial changes. Split started only the first two processes and batch started one. The probe reaped all three. A batch crash loses the state of every other plugin in that interpreter. In split mode the probe closed the entire chain on error. It did not test continuing with the remaining plugins.

This experiment compares full-frame round trips under a fixed, light workload. It leaves incremental updates, parallel calls, complex scripts, window rendering, and input latency unmeasured. The results cannot establish a direct speed comparison with [host rules in Rust](../rules/). Separate Python processes still inherit the user's permissions.
