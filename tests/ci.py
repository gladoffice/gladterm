"""Run one share of tests/ci.txt: tests/ci.py INDEX TOTAL, counting from zero."""

import shlex
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def shares(total):
    """Give each command, longest first, to the runner with the least work."""
    lines = (ROOT / "tests/ci.txt").read_text().splitlines()
    tests = [line.split(maxsplit=1) for line in lines if line and line[0] != "#"]
    result = [[] for _ in range(total)]
    load = [0] * total
    for seconds, command in sorted(tests, key=lambda test: -int(test[0])):
        index = load.index(min(load))
        load[index] += int(seconds)
        result[index].append(command)
    return result


def main():
    index, total = map(int, sys.argv[1:])
    failed = []
    # Tests share a runner's displays and temporary files, so run one at a time.
    for command in shares(total)[index]:
        print(f"::group::{command}", flush=True)
        start = time.monotonic()
        code = subprocess.run(shlex.split(command), check=False, cwd=ROOT).returncode
        print("::endgroup::")
        result = "passed" if code == 0 else f"failed with status {code}"
        print(f"{time.monotonic() - start:.0f} {command} {result}", flush=True)
        if code:
            print(f"::error::{command}", flush=True)
            failed.append(command)
    if failed:
        sys.exit("Failed:\n" + "\n".join(failed))


if __name__ == "__main__":
    main()
