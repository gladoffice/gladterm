"""Drive one-time phone pairing through the real CLI and mobile bindings."""

import subprocess as sp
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
def invitation(path, *, control=False):
    args = [BIN / "gladterm", "--socket", path, "share", "--pipe", "--lan", "127.0.0.1"]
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
def share(path, *, control=False):
    with invitation(path, control=control) as (process, code):
        phone = api.connect_pair(code)
        assert read_line(process) == "connected"
        unavailable(code)
        yield phone


def exercise():
    with daemon() as (path, client):
        with invitation(path, control=True) as (_, unused):
            pass
        unavailable(unused)

        with share(path) as phone:
            catalog = phone.sessions()
            assert not catalog.writable and len(catalog.entries) == 1
            assert "$" in phone.watch(catalog.entries[0].id).text
            try:
                phone.claim()
                raise AssertionError("Read-only pairing took control")
            except api.MobileError.Rejected:
                pass

        with share(path, control=True) as phone:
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
            wait(lambda: contains(phone, "\n你好\n$"))
        wait(lambda: not client.call("list")["sessions"][0]["controlled"])
        try:
            phone.poll()
            raise AssertionError("Closing the share left the phone connected")
        except api.MobileError.Disconnected:
            pass
    print("Canceled, single-use, read-only, control, stale Enter and Unicode OK")


if __name__ == "__main__":
    exercise()
