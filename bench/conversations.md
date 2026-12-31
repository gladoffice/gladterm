# The index of 100 GB of conversations

[index.py](conversations/index.py) measures the search of [saved conversations](../docs/agents.md#the-local-index-of-conversations) with very many transcripts. There are no published results yet.

The transcripts are made up, so nobody's data is needed. A [small read-only file system](conversations/transcript_fs.c) shows about 30,000 files of Claude Code and Codex with 105 GiB in total. They consist of [blocks](conversations/pool.py) from two pools that take 1 GiB of disk space. Every block has its own text to search for. The file system also counts the bytes that a disk would have read.

## Run it

This needs Linux with FUSE (`/dev/fuse` and `fusermount3`), gcc and the packages of the [desktop tests](../native-ui/README.md#build-and-test-commands). Build both programs, then run from the repository root

```sh
native-ui/tests/run.sh bench/conversations/index.py
native-ui/tests/run.sh bench/conversations/index.py --gib 10 everything changing damaged  # Smaller
```

| Phase | What happens |
|---|---|
| `everything` (default) | First search in the window, a search through everything, building the index, then searches with it |
| `closing` | The search window closes while it still reads |
| `changing` | 300 real files grow, shrink, go away and get damaged during the search and the indexing |
| `damaged` | Files of the index are changed, cut and emptied |
| `two` | Two windows search and build a new index at the same time |
| `killed` | A window is killed while it builds the index, and another one goes on |

Put `everything` first, because `damaged` needs an index. Each line of the output is one JSON record with the time, the bytes read, the CPU time and the peaks of a phase, or with the median time of several searches. The driver also checks the results and that the index stays near its limit of 512 MiB.

The pools stay in `target/conversations` for the next run. Reading comes from memory, so the times leave out a slow disk. `read_gib` tells how much a disk would have to deliver.
