# A day of use in an hour

[day.py](day.py) looks for anything that grows while GladTerm is used for a long time.

One window holds 40 sessions, among them eight full-screen programs that redraw 30 times a second, three endless logs and two agents from a local fixture. In a random but repeatable order, the driver changes tabs, splits and closes panes, opens docks, edits and saves files, reads diffs, uses Chat, searches and resizes the window. Every third round also saves and restores a layout, opens Settings, changes the theme, shows a notification and replaces an agent.

After each block of rounds the programs pause. The driver waits 15 seconds and records the sessions that still run, memory (RSS, PSS and anonymous PSS), open files, sockets, threads, child processes and CPU use of the window and the service, and the size of temporary, state and settings files. The last record has the growth of each number per hour, without the first quarter of the samples. It needs two samples after that.

## Result of December 31, 2026

One run of 75 minutes with 288 rounds and 17 samples on Linux x86_64, with other heavy work on the computer. No step failed, and the service listed 40 sessions in every sample. The driver of that day did not check that they still ran or were the same ones. The current one does, for all 38 lasting sessions and the two agents.

| Number | After 4.5 minutes | After 75.9 minutes |
|---|---:|---:|
| Open files of the window | 118 | 120 |
| Threads of the window | 48 | 49 |
| Sockets of the window and of the service | 86 each | 86 each |
| Open files of the service | 175 | 175 |
| Temporary files | 0 | 0 |
| State files and folders | 17 | 106 |

The driver does not tell which files these are. The search index of agent conversations is kept in the same folder. It has one file per conversation, the run starts new ones all the time, and the index as a whole has a limit of 512 MB.

PSS fell from 261 to 166 MiB in the window and from 86 to 67 MiB in the service. The swap space of the computer was full, and PSS does not count swapped memory. This run therefore does not prove that memory stays level. That needs a run on an idle computer.

## Second run on January 1, 2027

The same driver ran for 75.6 minutes with a release build of `f2aefd29`, 375 rounds and 17 samples. No step failed, and the service listed 40 sessions in every sample. As in the first run, this does not show that they were the same ones.

| Number | After 4.5 minutes | After 75.6 minutes |
|---|---:|---:|
| PSS of the window | 309 MiB | 190 MiB |
| Anonymous PSS of the window | 102 MiB | 112 MiB |
| PSS of the service | 85 MiB | 79 MiB |
| Anonymous PSS of the service | 78 MiB | 76 MiB |
| Open files of the window | 120 | 120 |
| Open files of the service | 175 | 175 |
| Threads of the window | 49 | 49 |
| Temporary files | 0 | 0 |
| State files and folders | 19 | 135 |

After the first quarter, anonymous PSS of the window grew by 0.2 MiB per hour. The swap space was full and the load was up to 100, so the limit of the first run applies here too. Falling PSS can be swapped memory, and this does not prove that memory stays level.

## Run it

Build both programs and install the packages of the [desktop tests](../native-ui/README.md#build-and-test-commands). From the repository root run

```sh
native-ui/tests/run.sh bench/day.py
native-ui/tests/run.sh bench/day.py --minutes 12 --every 2  # A short trial
```

The default is 75 minutes with a sample about every four. The test uses a temporary home and a private X display. Each line of the output is one JSON record. A step that fails is reported as `problem` with a picture in `native-ui/target/`, and the run goes on. It stops at 20 problems. It fails at the end if a step failed or if a session was gone, replaced or left over in a sample.

Software rendering makes the CPU numbers of the window higher than with a graphics card. Compare only samples of the same run or the same computer.
