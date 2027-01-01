"""Pair the app in the simulator with a real service on this Mac.

Run COMMAND, which starts testPairedTerminal. The test reads invitations from the
pipes INVITATION, INVITATION.2 and INVITATION.3. xcodebuild takes the name from
TEST_RUNNER_INVITATION.
"""

import errno
import os
import subprocess as sp
import sys
import time

from host import daemon, invitation, text, unconfirmed

PROGRAM = r"""
import os, time, tty
tty.setraw(0)
def show(line):
    os.write(1, line.encode() + b"\r\n")
show("Ready")
os.read(0, 1)
show("First?")
time.sleep(20)
show("Second?")
show("received " + os.read(0, 1).hex())
show("text " + os.read(0, 99).decode())
seen = b""
while True:
    show("lines %d" % seen.count(b"kept line"))
    seen += os.read(0, 4096)
"""


def requested(pipe, test):
    """Wait until the test reads PIPE. xcodebuild can need minutes to start it."""
    while test.poll() is None:
        try:
            return os.open(pipe, os.O_WRONLY | os.O_NONBLOCK)
        except OSError as error:
            if error.errno != errno.ENXIO:
                raise
        time.sleep(0.5)
    sys.exit("The test ended before it asked for an invitation")


def exercise(command):
    with daemon([sys.executable, "-I", "-c", PROGRAM]) as (path, client):
        pipe = path.parent / "invitation"
        second = path.parent / "invitation.2"
        third = path.parent / "invitation.3"
        for name in (pipe, second, third):
            os.mkfifo(name)
        env = {**os.environ, "TEST_RUNNER_INVITATION": str(pipe)}
        with sp.Popen(command, env=env) as test:
            reader = requested(pipe, test)
            with invitation(path, control=True) as (_, code):
                os.write(reader, code.encode())
                os.close(reader)
                while test.poll() is None and (
                    "text 你好" not in text(client)
                    or client.call("list")["sessions"][0]["controlled"]
                ):
                    time.sleep(1)
                revoked = test.poll() is None
            reader = requested(second, test)
            with invitation(path, control=True) as (_, code), unconfirmed(code) as code:
                os.write(reader, code.encode())
                os.close(reader)
                reader = requested(third, test)
            with invitation(path, control=True) as (_, code):
                os.write(reader, code.encode())
                os.close(reader)
                test.wait()
        assert test.returncode == 0 and revoked
        # The program counts what arrived, whatever the phone shows.
        assert text(client).split()[-2:] == ["lines", "1"], text(client)
    print(
        "Simulator pairing, held Enter, Chinese text, rotation, kept draft, revocation "
        "and a line without an answer OK"
    )


if __name__ == "__main__":
    exercise(sys.argv[1:])
