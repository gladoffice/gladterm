"""Drive one-time phone pairing through the real CLI and mobile bindings."""

import os
import subprocess as sp
import sys
import time
from contextlib import contextmanager
from select import select

import gladterm_mobile as api
from connection import contains
from host import BIN, daemon, wait


def read_line(process):
    if not select([process.stdout], [], [], 10)[0]:
        raise TimeoutError("The host did not report its pairing state")
    return process.stdout.readline().strip()


@contextmanager
def invitation(path, *, control=False, desktop=None):
    args = [BIN / "gladterm", "--socket", path, "share", "--pipe", "--lan"]
    if desktop:
        args = [*desktop, *args, "192.168.77.1"]
    else:
        args.append("127.0.0.1")
    if control:
        args.append("--control")
    with sp.Popen(args, stdin=sp.PIPE, stdout=sp.PIPE, text=True) as process:
        try:
            code = read_line(process)
            assert code.startswith("gladterm://pair/")
            yield process, code
        finally:
            process.stdin.close()
            try:
                process.wait(timeout=5)
            except sp.TimeoutExpired:
                process.kill()
                raise


def unavailable(code):
    try:
        api.connect_pair(code)
        raise AssertionError("A revoked or used invitation allowed another connection")
    except api.MobileError.Disconnected as error:
        assert code not in str(error)


@contextmanager
def share(path, *, control=False, desktop=None):
    with invitation(path, control=control, desktop=desktop) as (process, code):
        phone = api.connect_pair(code)
        assert read_line(process) == "connected"
        unavailable(code)
        yield phone


def exercise(desktop=None):
    with daemon() as (path, client):
        with invitation(path, control=True, desktop=desktop) as (_, unused):
            pass
        unavailable(unused)

        with share(path, desktop=desktop) as phone:
            catalog = phone.sessions()
            assert not catalog.writable and len(catalog.entries) == 1
            assert phone.watch(catalog.entries[0].id).text.strip().endswith(("$", "#"))
            try:
                phone.claim()
                raise AssertionError("Read-only pairing took control")
            except api.MobileError.Rejected:
                pass

        with share(path, control=True, desktop=desktop) as phone:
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
        with invitation(path, control=True, desktop=desktop) as (process, code):
            phone = api.connect_pair(code)
            assert read_line(process) == "connected"
            phone.sessions()
            phone.watch(1)
            phone.claim()
            assert client.call("list")["sessions"][0]["controlled"]
            del phone
            wait(lambda: not client.call("list")["sessions"][0]["controlled"])
            unavailable(code)
        with share(path, control=True, desktop=desktop) as phone:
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


def lan():
    # Run with unshare -Urn and Python 3.12+. Neither namespace has an external route.
    os.unshare(os.CLONE_NEWNET)
    with sp.Popen(
        ["unshare", "-n", "sh", "-c", "echo ready; cat"],
        stdin=sp.PIPE,
        stdout=sp.PIPE,
        text=True,
    ) as host:
        try:
            assert read_line(host) == "ready"
            desktop = ["nsenter", "-t", str(host.pid), "-n"]
            sp.run(
                [
                    "ip",
                    "link",
                    "add",
                    "phone",
                    "type",
                    "veth",
                    "peer",
                    "name",
                    "pc",
                    "netns",
                    str(host.pid),
                ],
                check=True,
            )
            for prefix, interface, address in [
                (desktop, "pc", "192.168.77.1/30"),
                ([], "phone", "192.168.77.2/30"),
            ]:
                sp.run(
                    [*prefix, "ip", "addr", "add", address, "dev", interface],
                    check=True,
                )
                sp.run([*prefix, "ip", "link", "set", interface, "up"], check=True)
            exercise(desktop)
        finally:
            host.stdin.close()


if __name__ == "__main__":
    if "--expiry" in sys.argv:
        expiry()
    elif "--lan" in sys.argv:
        lan()
    else:
        exercise()
