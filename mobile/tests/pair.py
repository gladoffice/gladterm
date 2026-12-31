"""Drive one-time phone pairing through the real CLI and mobile bindings."""

import os
import subprocess as sp
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager

import gladterm_mobile as api
from connection import contains
from host import BIN, daemon, invitation, read_line, rpc, wait


def unavailable(code):
    try:
        api.connect_pair(code)
        raise AssertionError("A revoked or used invitation allowed another connection")
    except (api.MobileError.Unanswered, api.MobileError.Disconnected) as error:
        assert code not in str(error)


@contextmanager
def share(path, **options):
    with invitation(path, **options) as (process, code):
        phone = api.connect_pair(code)
        assert read_line(process) == "connected"
        unavailable(code)
        yield phone


def exercise(**host):
    with daemon() as (path, client):
        with invitation(path, control=True, **host) as (_, unused):
            pass
        unavailable(unused)

        with share(path, **host) as phone:
            catalog = phone.sessions()
            assert not catalog.writable and len(catalog.entries) == 1
            assert phone.watch(catalog.entries[0].id).text.strip().endswith(("$", "#"))
            try:
                phone.claim()
                raise AssertionError("Read-only pairing took control")
            except api.MobileError.Rejected:
                pass

        with share(path, control=True, **host) as phone:
            assert phone.sessions().writable
            assert not phone.watch(1).controlled
            frame = phone.claim()
            phone.send("echo 你好", frame.revision)
            typed = wait(lambda: contains(phone, "echo 你好"))
            assert "\n你好\n" not in typed.text
            try:
                phone.press(api.TerminalKey.ENTER, frame.revision)
                raise AssertionError("Enter used an outdated screen")
            except api.MobileError.Rejected:
                pass
            phone.press(api.TerminalKey.ENTER, typed.revision)
            wait(lambda: contains(phone, "\n你好\n"))
        wait(lambda: not client.call("list")["sessions"][0]["controlled"])
        try:
            phone.poll()
            raise AssertionError("Closing the share left the phone connected")
        except api.MobileError.Disconnected:
            pass
        # A lost phone must release control even if the desktop share panel stays open.
        with invitation(path, control=True, **host) as (process, code):
            phone = api.connect_pair(code)
            assert read_line(process) == "connected"
            phone.sessions()
            phone.watch(1)
            phone.claim()
            assert client.call("list")["sessions"][0]["controlled"]
            del phone
            wait(lambda: not client.call("list")["sessions"][0]["controlled"])
            unavailable(code)
        with share(path, control=True, **host) as phone:
            phone.sessions()
            assert "\n你好\n" in phone.watch(1).text
            phone.claim()
            phone.release()
    print(
        "Canceled, single-use, read-only, control, stale Enter, Unicode and re-pair OK"
    )


def expiry():
    """Leave the real share helper idle for its full two-minute lifetime."""
    with daemon() as (path, _), invitation(path) as (process, code):
        start = time.monotonic()
        process.wait(timeout=130)
        assert time.monotonic() - start >= 118
        unavailable(code)
    print("Expired invitation refused OK")


def refused(action, error):
    try:
        action()
    except error:
        return
    raise AssertionError("The host accepted this")


@contextmanager
def namespace():
    """A network of its own, which exists until this ends."""
    with sp.Popen(
        ["unshare", "-n", "sh", "-c", "echo ready; cat"],
        stdin=sp.PIPE,
        stdout=sp.PIPE,
        text=True,
    ) as process:
        try:
            assert read_line(process) == "ready"
            yield process.pid, ["nsenter", "-t", str(process.pid), "-n"]
        finally:
            process.stdin.close()


def ip(prefix, *args):
    sp.run([*prefix, "ip", *args], check=True)


@contextmanager
def laptop(prefix, code):
    """Join from another computer with the program that its desktop uses."""
    with sp.Popen(
        [*prefix, BIN / "gladterm", "join"], stdin=sp.PIPE, stdout=sp.PIPE
    ) as process:
        try:
            process.stdin.write(code.encode() + b"\n")
            yield process
        finally:
            process.stdin.close()
            process.wait(timeout=5)


def wrong_codes(path, host):
    """Neither a guess nor a damaged code uses up the invitation."""
    with invitation(path, **host) as (process, code):
        start, secret = code.split("#")
        guess = ("B" if secret[0] == "A" else "A") + secret[1:]
        unavailable(f"{start}#{guess}")
        unavailable(code[:-5])
        phone = api.connect_pair(code)
        assert read_line(process) == "connected"
        assert len(phone.sessions().entries) == 1


def two_devices(path, client, host, other):
    """One code admits one of two devices. Two codes admit both."""
    with invitation(path, **host) as (process, code):
        with ThreadPoolExecutor(2) as pool:
            tries = [pool.submit(api.connect_pair, code) for _ in range(2)]
        assert sorted(t.exception() is None for t in tries) == [False, True]
        assert read_line(process) == "connected"

    host = {**host, "control": True}
    with share(path, **host) as phone, invitation(path, **host) as (process, code):
        with laptop(other, code) as computer:
            assert rpc(computer, "sessions")["result"]["writable"]
            assert read_line(process) == "connected"
            seen = rpc(computer, "watch", id=1)["result"]
            phone.watch(1)
            owned = phone.claim()
            assert "error" in rpc(computer, "claim")
            assert "error" in rpc(
                computer, "send", text="bad", revision=seen["revision"]
            )
            phone.send("echo two", owned.revision)
            wait(
                lambda: (
                    "echo two"
                    in (rpc(computer, "poll")["result"] or {}).get("text", "")
                )
            )
            phone.release()
            assert rpc(computer, "claim")["result"]["controlled"]
            refused(phone.claim, api.MobileError.Rejected)
            # Revoking one device leaves the other connected.
            process.stdin.close()
            computer.stdin.write(b'{"op":"poll"}\n')
            computer.stdin.flush()
            assert computer.stdout.readline() == b""
        wait(lambda: not client.call("list")["sessions"][0]["controlled"])
        phone.claim()


def moved(path, client, desktop, *, who, link, old, new):
    """A new address ends the connection. A new code reaches the same shell."""

    def session():
        return client.call("list")["sessions"][0]

    before = session()["pid"]
    host = {"control": True, "prefix": desktop, "address": "192.168.77.1"}
    with invitation(path, **host) as (process, code):
        phone = api.connect_pair(code)
        assert read_line(process) == "connected"
        phone.sessions()
        phone.watch(1)
        phone.claim()
        start = time.monotonic()
        ip(who, "addr", "del", old, "dev", link)
        ip(who, "addr", "add", new, "dev", link)
        refused(phone.poll, api.MobileError.Disconnected)
        assert time.monotonic() - start < 15
        # The host hears nothing of it and gives the terminal back by itself.
        wait(lambda: not session()["controlled"], timeout=35)
        unavailable(code)
    if who:
        host["address"] = new.split("/")[0]
    with share(path, **host) as phone:
        assert phone.sessions().entries[0].pid == before
        assert not phone.watch(1).controlled
        phone.claim()
    ip(who, "addr", "del", new, "dev", link)
    ip(who, "addr", "add", old, "dev", link)


def lan():
    """A host, a phone and a laptop, each in a network namespace of its own.

    Run with unshare -Urn and Python 3.12+. None has an external route.
    """
    os.unshare(os.CLONE_NEWNET)
    with namespace() as (host, desktop), namespace() as (other, computer):
        for name, peer, peer_pid, address, own, prefix in [
            ("pc", "phone", os.getpid(), "192.168.77.1/28", "192.168.77.2/28", []),
            ("pc2", "laptop", other, "192.168.78.1/28", "192.168.78.2/28", computer),
        ]:
            ip([], "link", "add", name, "netns", str(host), "type", "veth",
               "peer", "name", peer, "netns", str(peer_pid))  # fmt: skip
            for where, link, addr in [(desktop, name, address), (prefix, peer, own)]:
                ip(where, "addr", "add", addr, "dev", link)
                ip(where, "link", "set", link, "up")
        ip(computer, "route", "add", "default", "via", "192.168.78.1")
        share_on = {"prefix": desktop, "address": "192.168.77.1"}
        exercise(**share_on)
        with daemon() as (path, client):
            wrong_codes(path, share_on)
            two_devices(path, client, share_on, computer)
            for who, link, old, new in [
                ([], "phone", "192.168.77.2/28", "192.168.77.3/28"),
                (desktop, "pc", "192.168.77.1/28", "192.168.77.4/28"),
            ]:
                moved(path, client, desktop, who=who, link=link, old=old, new=new)
    print("Wrong code, two devices, revocation of one and new addresses OK")


if __name__ == "__main__":
    if "--expiry" in sys.argv:
        expiry()
    elif "--lan" in sys.argv:
        lan()
    else:
        exercise()
