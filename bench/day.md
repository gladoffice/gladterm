# A day of use in an hour

[day.py](day.py) looks for anything that grows while GladTerm is used for a long time. There are no published results yet.

One window holds 40 sessions, among them eight full-screen programs that redraw 30 times a second, three endless logs and two agents from a local fixture. In a random but repeatable order, the driver changes tabs, splits and closes panes, opens docks, edits and saves files, reads diffs, uses Chat, searches and resizes the window. Every third round also saves and restores a layout, opens Settings, changes the theme, shows a notification and replaces an agent.

After each block of rounds the programs pause. The driver waits 15 seconds and records memory (RSS, PSS and anonymous PSS), open files, sockets, threads, child processes and CPU use of the window and the service, and the size of temporary, state and settings files. The last record has the growth of each number per hour, without the first quarter of the samples.

## Run it

Build both programs and install the packages of the [desktop tests](../native-ui/README.md#build-and-test-commands). From the repository root run

```sh
native-ui/tests/run.sh bench/day.py
native-ui/tests/run.sh bench/day.py --minutes 12 --every 2  # A short trial
```

The default is 75 minutes with a sample about every four. The test uses a temporary home and a private X display. Each line of the output is one JSON record. A step that fails is reported as `problem` with a picture in `native-ui/target/`, and the run goes on. It stops at 20 problems, and it fails at the end if a session is gone or left over.

Software rendering makes the CPU numbers of the window higher than with a graphics card. Compare only samples of the same run or the same computer.
