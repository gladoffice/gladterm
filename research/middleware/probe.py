"""Measure how a pre-VT annotation changes Bash's actual cursor report."""

import os
import pty
import subprocess
import sys
import tempfile
import time
from contextlib import closing
from pathlib import Path

HERE = Path(__file__).resolve()
URL = b"https://x"
SCRIPT = r"""
IFS= read -erp 'Word> ' word
stty -echo -icanon
printf '\a\e[H\e[2Jhttps://x |\e[6n'
IFS= read -rsd R report
printf '\e[2;1H%s saw %s' "$word" "${report:2}"
IFS= read -rsn1 key
printf '\e[1;11H!\e[3;1Hdone'
"""


def relay(mode):
    # Coalesce only our known test record, then vary the plugin call boundary.
    def read(fd):
        buf = os.read(fd, 1)
        if buf != b"\a":
            return buf
        while not buf.endswith(b"\x1b[6n"):
            buf += os.read(fd, 1)
        if mode == "projection":
            return buf
        chunks = [buf]
        if mode == "split":
            i = buf.find(URL) + 4
            chunks = [buf[:i], buf[i:]]
        return b"".join(chunk.replace(URL, URL + b"[Copy]") for chunk in chunks)

    pty.spawn(["bash", "--noprofile", "--norc", "-ic", SCRIPT], master_read=read)


def run(conn, mode):
    from plugins.lens import handle

    sid = conn.call(
        op="spawn", cols=60, rows=8, argv=[sys.executable, str(HERE), mode]
    )["id"]
    prompt = conn.see(sid, "Word>")
    assert "bracketed" in prompt["modes"]
    draft = handle({"kind": "draft", "text": "/upper alpha"})["text"]
    assert draft == "ALPHA"
    paste = b"\x1b[200~" + draft.encode() + b"\x1b[201~"
    conn.call(op="input", id=sid, data=list(paste))
    conn.see(sid, "Word> ALPHA")
    conn.send(sid, "")  # Separate Return after observing the text in Readline.
    before = conn.see(sid, "ALPHA saw 1;")
    first, report = ["".join(r[1] for r in row) for row in before["lines"][:2]]
    if mode == "projection":
        block = handle({"kind": "screen", "lines": [first]})["blocks"][0]
        assert block["links"] == [[0, 9]]
        assert conn.poll(sid)["lines"] == before["lines"]
    conn.call(op="input", id=sid, data=[32])
    after = "".join(r[1] for r in conn.see(sid, "done")["lines"][0])
    print(mode, repr(first), report, repr(after))
    assert report == ("ALPHA saw 1;18" if mode == "rewrite" else "ALPHA saw 1;12")
    assert after == ("https://x[!opy] |" if mode == "rewrite" else "https://x !")
    conn.call(op="close", id=sid)


def main(home):
    from bench.daemon import Client

    sock = Path(home) / "gladterm.sock"
    env = {"HOME": home, "LANG": "C.UTF-8", "PATH": "/usr/bin:/bin"}
    with subprocess.Popen(["target/release/gladtermd", sock], env=env) as daemon:
        try:
            deadline = time.monotonic() + 5
            while not sock.is_socket():
                if daemon.poll() is not None or time.monotonic() >= deadline:
                    raise RuntimeError("gladtermd startup failed")
                time.sleep(0.01)
            with closing(Client(sock)) as conn:
                for mode in ("projection", "rewrite", "split"):
                    run(conn, mode)
        finally:
            daemon.terminate()


if __name__ == "__main__":
    if len(sys.argv) > 1:
        relay(sys.argv[1])
    else:
        with tempfile.TemporaryDirectory() as home:
            main(home)
