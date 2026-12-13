"""Private, one-way capture for settings.py. No commands back to Claude Code."""

import os
import socket
import sys
from pathlib import Path


def listen(directory):
    os.umask(0o077)
    with (
        socket.socket(socket.AF_UNIX) as server,
        (directory / "events").open("xb", buffering=0) as out,
    ):
        server.bind(str(directory / "viewer.sock"))
        server.listen()
        limit = 1024 * 1024
        while out.tell() <= limit:
            link, _ = server.accept()
            with link, link.makefile("rb") as incoming:
                link.settimeout(2)
                record = incoming.readline(limit + 1 - out.tell())
                if not record.endswith(b"\n"):
                    raise ValueError("Missing or oversized hook. Continue in Terminal.")
                out.write(record)
        raise ValueError("Capture limit reached. Continue in Terminal.")


if __name__ == "__main__":
    listen(Path(sys.argv[1]))
