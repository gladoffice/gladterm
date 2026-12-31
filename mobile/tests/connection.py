"""Drive the same Rust client used by iOS/Android against an isolated OpenSSH host."""

import gladterm_mobile as api
from host import daemon, ssh_host, wait


def contains(link, text, at_end=False):
    frame = link.poll()
    if frame and (frame.text.endswith(text) if at_end else text in frame.text):
        return frame


def exercise():
    host = "127.0.0.1"
    home = "/home/gladterm/.local/bin/gladterm"
    identity = api.generate_identity()
    with daemon() as (path, client):
        # Lines of earlier apps name one path. They keep working where it exists.
        old = f'restrict,command="~/.local/bin/gladterm mobile" {identity.public_key}'
        snap = "/snap/bin/gladterm"
        with ssh_host(path, old, snap) as (port, fingerprint, _):
            link = api.Mobile(host, port, "gladterm", fingerprint, identity.secret)
            try:
                link.sessions()
                raise AssertionError("A missing program answered")
            except api.MobileError.Disconnected as e:
                assert "program in the authorization line" in str(e), e
            del link
        for writable, auth, program in (
            (False, old, home),
            (False, api.authorization(identity.public_key, False), snap),
            (True, api.authorization(identity.public_key, True), home),
        ):
            with ssh_host(path, auth, program) as (port, fingerprint, children):
                assert api.host_fingerprint(host, port) == fingerprint
                try:
                    api.Mobile(host, port, "gladterm", "SHA256:wrong", identity.secret)
                    raise AssertionError("Mismatched host key accepted")
                except api.MobileError.Disconnected as e:
                    assert "fingerprint mismatch" in str(e), e

                def connect():
                    return api.Mobile(
                        host, port, "gladterm", fingerprint, identity.secret
                    )

                link = connect()
                catalog = link.sessions()
                assert catalog.writable is writable and len(catalog.entries) == 1
                assert catalog.entries[0].program == "bash"
                assert catalog.entries[0].state == "running"
                frame = link.watch(1)
                assert not frame.controlled and "$" in frame.text
                assert link.poll() is None
                if not writable:
                    try:
                        link.claim()
                        raise AssertionError("Read-only key could take control")
                    except api.MobileError.Rejected:
                        pass
                    del link
                    continue
                claimed = link.claim()
                assert claimed.controlled
                link.send("echo 远程验证", claimed.revision)

                typed = wait(lambda link=link: contains(link, "echo 远程验证"))
                link.press(api.TerminalKey.ENTER, typed.revision)
                done = wait(lambda link=link: contains(link, "\n远程验证\n$"))
                link.press(api.TerminalKey.UP, done.revision)
                history = wait(lambda link=link: contains(link, "\n$ echo 远程验证"))
                assert history.text.count("echo 远程验证") == 2
                assert history.text.count("\n远程验证\n") == 1
                link.press(api.TerminalKey.DOWN, history.revision)
                wait(lambda link=link: contains(link, "\n远程验证\n$", at_end=True))
                children[-1].terminate()
                children[-1].wait(timeout=5)
                try:
                    link.poll()
                    raise AssertionError("A disconnected host was treated as live")
                except api.MobileError.Disconnected:
                    pass
                wait(lambda: not client.call("list")["sessions"][0]["controlled"])
                with_again = connect()
                assert with_again.sessions().entries[0].pid == catalog.entries[0].pid
                screen = with_again.watch(1)
                assert not screen.controlled and screen.text.count("echo 远程验证") == 1
                del with_again
        print(
            "SSH host pins, permissions, UniFFI, Unicode history, reconnect and same Bash PID OK"
        )


if __name__ == "__main__":
    exercise()
