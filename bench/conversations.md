# The index of 100 GB of conversations

[index.py](conversations/index.py) measures the search of [saved conversations](../docs/agents.md#the-local-index-of-conversations) with very many transcripts. There are no published results yet.

The transcripts are made up, so nobody's data is needed. A [small read-only file system](conversations/transcript_fs.c) shows about 30,000 files of Claude Code and Codex with 105 GiB in total. They consist of [blocks](conversations/pool.py) from two pools that take 1 GiB of disk space. Every block has its own text to search for. The file system also counts the bytes that the kernel asked for.

## Run it

This needs Linux with FUSE (`/dev/fuse` and `fusermount3`), gcc and the packages of the [desktop tests](../native-ui/README.md#build-and-test-commands). Build both programs, then run from the repository root

```sh
native-ui/tests/run.sh bench/conversations/index.py closing everything changing damaged two killed
native-ui/tests/run.sh bench/conversations/index.py --gib 10 everything changing damaged  # Smaller
```

The pools and the index are in the temporary home and need up to 2 GiB of space there. In Ubuntu, AppArmor allows `fusermount3` only below `/tmp`, your home and a few other folders, so `TMPDIR` must be one of them.

| Phase | What happens |
|---|---|
| `everything` (default) | First search in the window, a search through everything, building the index, then searches with it |
| `closing` | The search window closes while it still reads, without an index. Reading has to end before half of everything is read |
| `changing` | 300 real files grow, shrink, go away and get damaged during the search and the indexing |
| `damaged` | Up to about 200 files of the index are changed, cut, emptied and replaced, among them those of ten transcripts that are searched next. Each must become the same as before |
| `two` | Two windows search and build a new index at the same time |
| `killed` | A window is killed while it builds the index, and another one goes on |

Put `everything` before `damaged`, which needs an index. `closing`, `two` and `killed` start with an empty one. Each line of the output is one JSON record. The driver checks the results of every search, and that the files of the index never have more than 563 MiB in total, 10 percent above the limit of 512 MiB.

- `window_read_gib` is what the window read from files, including what the kernel still had in memory. `uncached_gib` is what the kernel asked the file system for, with its readahead. A disk would have to deliver this. Neither counts the other processes.
- `process_cpu_s` is the CPU time of the whole window. `index_cpu_s` is the part of the indexing thread. It is read five times a second, so the end of a thread is missing.
- `peak_rss_mib` is the peak that the kernel recorded in the phase. The size of the index and `slowest_answer_ms` come from samples every two seconds. An answer is the time of `gladterm window get`, which the thread that draws the window has to answer.
- A `latency` record has the median of three searches from the command line after one that does not count. A search that takes more than 20 seconds runs only once and is listed in `once`. Only `everything` runs all eight searches.
