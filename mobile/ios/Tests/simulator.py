"""Pair the app in the simulator with a real service on this Mac.

Run COMMAND, which starts testPairedTerminal, with an invitation. xcodebuild gives
the variable TEST_RUNNER_INVITATION to the test as INVITATION.
"""

import os
import subprocess as sp
import sys
import time

from host import daemon, invitation, text

PROGRAM = r"""
import os, time, tty
tty.setraw(0)
def show(line):
    os.write(1, line.encode() + b"\r\n")
show("Ready")
os.read(0, 1)
show("First?")
time.sleep(8)
show("Second?")
show("received " + os.read(0, 1).hex())
show("text " + os.read(0, 99).decode())
time.sleep(600)
"""


def exercise(command):
    with (
        daemon([sys.executable, "-I", "-c", PROGRAM]) as (path, client),
        invitation(path, control=True) as (process, code),
        sp.Popen(command, env={**os.environ, "TEST_RUNNER_INVITATION": code}) as test,
    ):
        revoked = False
        while test.poll() is None:
            if not revoked and "text 你好" in text(client):
                process.stdin.close()
                revoked = True
            time.sleep(1)
    assert test.returncode == 0 and revoked
    print("Simulator pairing, held Enter, Chinese text, rotation and revocation OK")


if __name__ == "__main__":
    exercise(sys.argv[1:])
