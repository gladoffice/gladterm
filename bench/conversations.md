# The index of 100 GB of conversations

[index.py](conversations/index.py) measures the search of [saved conversations](../docs/agents.md#the-local-index-of-conversations) with very many transcripts.

The transcripts are made up, so nobody's data is needed. A [small read-only file system](conversations/transcript_fs.c) shows about 30,000 files of Claude Code and Codex with 105 GiB in total. They consist of [blocks](conversations/pool.py) from two pools that take 1 GiB of disk space. The first block of every file, and almost every other one, has its own text to search for. A few records are longer than GladTerm reads. The file system also counts the bytes that the kernel asked for.

## Result of January 1, 2027

One run with 30,450 transcripts and 105 GiB on Linux x86_64, with a release build of `f2aefd29`. Every phase passed. Other heavy work ran on the computer, so **the times only show the order of magnitude**. The one-minute load average at the end of each phase is beside them.

**With this many conversations, the index helps little.** It reached its limit of 512 MiB, and GladTerm reads transcripts without room in the index directly. Most searches from the command line, which go through everything, still took more than six minutes. In an earlier trial with 10 GiB, all transcripts fit into 170 MiB and the same searches took 0.9 to 1.5 seconds (load 85).

| Step | Time | Read by the window | Peak RSS of the window | Load |
|---|---:|---:|---:|---:|
| First result in the search window | 0.8 s | 0.01 GiB | 296 MiB | 90 |
| First search of everything | 575 s | 103 GiB | 290 MiB | 63 |
| Building the index afterwards | 953 s | 194 GiB | 290 MiB | 93 |
| Search with 211 damaged files of the index, and their repair | 569 s | 93 GiB | 198 MiB | 87 |
| Search and index in two windows at once, each | 1,867 s | 301 GiB | 229 and 189 MiB | 68 |
| Search and index after another window was killed | 1,540 s | 309 GiB | 174 MiB | 60 |

| Search from the command line with the finished index | Time at load 107 |
|---|---:|
| A common word, 50 newest messages | 0.3 s |
| A Chinese phrase, 50 newest messages | 35 s |
| A text that occurs once | 401 to 444 s |
| A text that does not occur | 376 s |
| A text in one folder | 257 and 268 s |

- **Size of the index.** 517 MiB in 30,450 files, which take 614 MiB on the disk. With two windows, samples showed up to 535 MiB. A file also exists for a transcript without room.
- **Window.** It answered within 0.2 seconds in all samples of these steps. At rest it used no measurable CPU time.
- **Repair.** All 211 damaged files became exactly as before.
- **Closing the search window does not stop the work at once.** The window was closed after 2.1 GiB. It then read 10 GiB more and indexed nine transcripts, within about a minute. One answer in this phase took 1.3 seconds.
- **Two windows** do not share the work. Each used about 530 seconds of CPU time for indexing.

Not proven:

- How the times are on an idle computer or a real disk. The made-up file system repeats blocks that are mostly in memory, and every long search ran only once.
- How many transcripts had room in the index. The driver of that run only counted files.
- That every match came from the right conversation. It compared the number of matches, and the texts only in the phases `changing` and `damaged`.
- Much about changes during a search. Only one search ran meanwhile, each of the 300 files always got the same kind of change, and nothing checked that this search found nothing. Afterwards, searches found exactly the 2,816 expected messages, before and after indexing.
- That the first search starts without any index. Nine transcripts were indexed in the phase before.

The current driver checks the matches, the files of the index and the changes. It ran only with 2 GiB, where the index stays far below its limit.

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
| `changing` | 300 real files grow, shrink, go away and get damaged lines while searches and the indexing run, each file at least twice. Afterwards a search must find exactly the messages that are left |
| `damaged` | Up to about 200 files of the index are changed, cut, emptied and replaced, among them those of ten transcripts that are searched next. Each of those ten must become the same as before. Near the limit of the index, an older one may instead lose its place |
| `two` | Two windows search and build a new index. Both must be indexing at the same moment |
| `killed` | A window is killed while it builds the index, and another one goes on |

Put `everything` before `damaged`, which needs an index. `closing`, `two` and `killed` start with an empty one. Each line of the output is one JSON record. Searches for a single text must find it once, from the right agent. Searches for a common word must give 50 messages with it. The time of the first row in the window comes from pixels below the filters, and nothing reads that row. After indexing, the header of every index file is read: each transcript must be covered to its end, and only near the limit may older ones be missing or without room. The driver fails if a sample shows more than 563 MiB in the index, 10 percent above the limit of 512 MiB.

- `window_read_gib` is what the window read from files, including what the kernel still had in memory. `uncached_gib` is what the kernel asked the file system for, with its readahead and for all processes together. In `two`, both records have about the same number, because it belongs to both windows. Files of the index and the files of `changing` are not in it.
- `process_cpu_s` is the CPU time of the whole window. `index_cpu_s` is the part of the indexing thread. It is read five times a second, so the end of a thread is missing.
- `peak_rss_mib` is the peak that the kernel recorded in the phase. The size of the index and `slowest_answer_ms` come from samples every two seconds. An answer is the time of `gladterm window get`, which the thread that draws the window has to answer.
- A `latency` record has the median of three searches from the command line after one that does not count. A search that takes more than 20 seconds runs only once and is listed in `once`. Only `everything` runs all eight searches.
