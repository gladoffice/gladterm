"""Race two independent OpenSSH clients, then take control from the surviving desktop."""

import os
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing
from pathlib import Path
from threading import Barrier

from crash import serve, shell, title, window
from flow import CLI, SOCKET, Connection, take_control, wait
from workspace import send

from tests.ssh_tunnel import tunnel
from tests.test_daemon import visible


def exercise(host):
    earlier = shell(host)
    target = shell(host)
    sid = target["id"]
    other = shell(host)
    instance = host.call("list")["instance"]
    gate = Barrier(3, timeout=8)

    def claim(peer):
        gate.wait()
        try:
            peer.call("claim", id=sid, instance=instance)
        except ValueError as error:
            assert "already controlled" in str(error), error
            return False
        return True

    def output(peer, session=sid):
        return visible(
            peer.call("poll", id=session, instance=instance, after=0, wait=0)
        )

    def released():
        row = next(s for s in host.call("list")["sessions"] if s["id"] == sid)
        assert row["pid"] == target["pid"]
        return not row["controlled"]

    with ExitStack() as stack:
        paths = [Path.home() / name for name in ("left", "right")]
        links = [stack.enter_context(tunnel(SOCKET, path)) for path in paths]
        peers = [stack.enter_context(closing(Connection(str(path)))) for path in paths]
        pool = stack.enter_context(ThreadPoolExecutor(max_workers=2))
        transient = earlier["id"]
        for turn in range(1, 9):
            for peer in peers:
                peer.call("watch", id=sid)
            attempts = [pool.submit(claim, peer) for peer in peers]
            gate.wait()
            # Change the number and order of rows while the two requests are in flight.
            host.call("close", id=transient)
            transient = host.call("spawn", argv=["/bin/true"], cols=80, rows=24)["id"]
            results = [attempt.result() for attempt in attempts]
            assert results.count(True) == 1, results
            winner = results.index(True)
            owner, viewer = peers[winner], peers[1 - winner]
            owner.call("input", id=sid, data=list(b"echo turn-$((++n))\r"))
            wait(
                "other client sees the same turn",
                lambda turn=turn, viewer=viewer: f"\nturn-{turn}\n" in output(viewer),
            )

        cli = [
            CLI[0],
            "--socket",
            str(paths[1 - winner]),
            "attach",
            "--watch",
            str(sid),
        ]
        with window(cli=cli) as wid:
            title(wid, f"Watching {sid}")
            links[winner].kill()
            wait("released after losing the winning tunnel", released)
            send("echo watcher-must-not-write")
            take_control()
            title(wid, f"Session {sid}")
            send("echo next-$((++n))")
            wait("original shell continued", lambda: "\nnext-9\n" in output(viewer))
            assert "watcher-must-not-write" not in output(host)
            assert "next-" not in output(host, other["id"])
        wait("released on desktop detach", released)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with serve() as (_, api):
        exercise(api)
    print(
        "Eight SSH races had one controller each. The surviving desktop resumed the same shell."
    )
