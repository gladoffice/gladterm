"""One private OpenSSH connection forwarding a test gladtermd socket on Linux.

From the repo root, install openssh-client and bubblewrap, then extract sshd:
mkdir -p target/ssh-test
(cd target/ssh-test && apt download openssh-server && dpkg-deb -x openssh-server_*.deb .)
"""

import os
import socket
import subprocess as sp
from contextlib import contextmanager, suppress
from pathlib import Path
from tempfile import TemporaryDirectory
from time import monotonic, sleep

SSHD = Path(__file__).resolve().parents[1] / "target/ssh-test/usr"

CONFIG = """HostKey /home/gladterm/host
AuthorizedKeysFile /home/gladterm/client.pub
AuthenticationMethods publickey
PasswordAuthentication no
KbdInteractiveAuthentication no
{access}
LogLevel ERROR
"""


def server_config(access):
    # Newer servers run these programs. Older ones refuse the options.
    for option, program in (
        ("SshdAuthPath", "sshd-auth"),
        ("SshdSessionPath", "sshd-session"),
    ):
        if (SSHD / "lib/openssh" / program).exists():
            access += f"\n{option} /sshd/lib/openssh/{program}"
    return CONFIG.format(access=access)


@contextmanager
def isolated_server(server_socket):
    """Forward one socket, or pass None for an SFTP-only disposable project."""
    if not (SSHD / "sbin/sshd").exists():
        raise FileNotFoundError(
            "Extract openssh-server as described in tests/ssh_tunnel.py"
        )
    with TemporaryDirectory() as tmp, socket.socket() as listener:
        root = Path(tmp)
        home = root / "server"
        home.mkdir(mode=0o700)
        env = {"HOME": tmp, "PATH": "/usr/bin:/bin"}
        generate = ["ssh-keygen", "-q", "-t", "ed25519", "-C", "fixture", "-N", ""]
        for path in (home / "host", root / "client"):
            sp.run([*generate, "-f", path], env=env, check=True)
        (root / "client.pub").rename(home / "client.pub")
        (home / "passwd").write_text(
            f"gladterm:x:{os.getuid()}:{os.getgid()}::/home/gladterm:/bin/sh\n"
        )
        (home / "group").write_text(f"gladterm:x:{os.getgid()}:\n")
        if server_socket is None:
            project = root / "project"
            project.mkdir()
            mount = ["--bind", project, "/project"]
            access = (
                "MaxSessions 1\nDisableForwarding yes\n"
                "Subsystem sftp internal-sftp\nForceCommand internal-sftp"
            )
        else:
            remote = Path(server_socket).absolute()
            mount = ["--ro-bind", remote, remote]
            access = (
                "AllowStreamLocalForwarding local\nMaxSessions 0\nPermitListen none"
            )
        (home / "config").write_text(server_config(access))
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(5)
        port = listener.getsockname()[1]
        (root / "known").write_text(
            f"[127.0.0.1]:{port} " + (home / "host.pub").read_text()
        )
        config = root / "ssh_config"
        config.write_text(
            "Host workstation\n"
            "  HostName 127.0.0.1\n"
            "  User gladterm\n"
            f"  Port {port}\n"
            "  IdentitiesOnly yes\n"
            f"  IdentityFile {root}/client\n"
            "  GlobalKnownHostsFile none\n"
            f"  UserKnownHostsFile {root}/known\n"
        )
        if server_socket is not None:
            # Forwards of the user that fail. Our listener has the first port and
            # the server refuses the second. They must not end the connection.
            # The first option would also drop the forward of GladTerm.
            with config.open("a") as file:
                file.write(
                    "  ClearAllForwardings yes\n"
                    f"  LocalForward 127.0.0.1:{port} 127.0.0.1:1\n"
                    f"  RemoteForward 127.0.0.1:{port} 127.0.0.1:1\n"
                )
        # fmt: off
        # sshd -i handles only the already accepted connection. Other host
        # sockets, user homes, user accounts and network routes stay outside.
        server = [
            "bwrap", "--unshare-all", "--die-with-parent",
            "--ro-bind", "/usr", "/usr",
            "--symlink", "usr/lib", "/lib", "--symlink", "usr/lib64", "/lib64",
            "--symlink", "usr/bin", "/bin", "--dev", "/dev", "--proc", "/proc",
            "--ro-bind", home / "passwd", "/etc/passwd",
            "--ro-bind", home / "group", "/etc/group",
            "--ro-bind", home, "/home/gladterm", "--ro-bind", SSHD, "/sshd",
            *mount,
            "/sshd/sbin/sshd", "-i", "-e", "-f", "/home/gladterm/config",
        ]
        # fmt: on

        @contextmanager
        def accept():
            with listener.accept()[0] as accepted:
                sshd = sp.Popen(server, env=env, stdin=accepted, stdout=accepted)
            try:
                yield sshd
            finally:
                if sshd.poll() is None:
                    sshd.terminate()
                    sshd.wait(timeout=3)

        yield config, accept


@contextmanager
def tunnel(server_socket, local_socket):
    """Yield the ssh process. The caller owns gladtermd and both private directories."""
    remote = Path(server_socket).absolute()
    local = Path(local_socket).absolute()
    if not remote.is_socket() or local.exists() or local.is_symlink():
        raise ValueError(
            "Provide a listening gladtermd socket and an unused local path"
        )
    if local.parent.stat().st_mode & 0o077:
        raise ValueError("Use a private directory (mode 0700) for the local socket")
    with isolated_server(remote) as (config, accept):
        # fmt: off
        client = [
            "ssh", "-NT", "-F", config, "-oStrictHostKeyChecking=yes",
            "-oBatchMode=yes", "-oExitOnForwardFailure=no", "-oConnectTimeout=5",
            "-oClearAllForwardings=no",
            "-L", f"{local}:{remote}", "workstation",
        ]
        # fmt: on
        env = {"HOME": str(config.parent), "PATH": "/usr/bin:/bin"}
        with sp.Popen(client, env=env, stdin=sp.DEVNULL) as ssh:
            try:
                with accept():
                    deadline = monotonic() + 5
                    while not local.is_socket():
                        if ssh.poll() is not None or monotonic() >= deadline:
                            raise RuntimeError(
                                "OpenSSH failed to start local forwarding"
                            )
                        sleep(0.01)
                    original = local.lstat()
                    try:
                        yield ssh
                    finally:
                        with suppress(FileNotFoundError):
                            if os.path.samestat(local.lstat(), original):
                                local.unlink()
            finally:
                ssh.terminate()
