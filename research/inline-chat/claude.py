"""Run with GLADTERM_CLAUDE=$(command -v claude) native-ui/tests/run.sh research/inline-chat/claude.py.

This exercises startup and exit in the same shell without attaching a Chat UI.
"""

import json
import os
import shlex
import subprocess as sp
import sys
import threading
import time
from pathlib import Path

sys.path.insert(0, "native-ui/tests")
from claude_chat import Provider, ThreadingHTTPServer, environment
from flow import CLI, ROOT, SOCKET, Connection, wait

from tests.test_daemon import visible

if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
    raise SystemExit("Use native-ui/tests/run.sh with a private home directory.")

with ThreadingHTTPServer(("127.0.0.1", 0), Provider) as provider:
    threading.Thread(target=provider.serve_forever, daemon=True).start()
    home = Path.home()
    env, project = environment(
        home, provider.server_port, os.environ["GLADTERM_CLAUDE"]
    )
    folder = home / "one"
    folder.mkdir(mode=0o700)
    log = folder / "events.jsonl"
    log.touch(mode=0o600)
    with sp.Popen([*CLI, "serve"], env=env, cwd=project) as daemon:
        try:
            wait("daemon", Path(SOCKET).is_socket)
            api = Connection(SOCKET)
            ses = api.call(
                "spawn",
                argv=["/bin/bash", "--noprofile", "--norc", "-i"],
                cols=100,
                rows=40,
            )
            sid = ses["id"]

            def send(msg):
                api.call("input", id=sid, data=list(msg.encode()))

            def frame():
                return visible(api.call("poll", id=sid, after=0, wait=0))

            wait("shell", lambda: "bash-" in frame())
            send(
                "original=$$; GLADTERM_EVENT_DIR="
                + shlex.quote(str(folder))
                + " "
                + shlex.quote(str(ROOT / "target/release/gladterm-claude"))
                + " .\r"
            )

            def seen(what):
                return any(
                    json.loads(row)["event"] == what
                    for row in log.read_text().splitlines()
                )

            wait("SessionStart", lambda: seen("ready"), timeout=55)
            time.sleep(2)
            send("hello")
            time.sleep(0.4)
            send("\r")
            wait("response hook", lambda: seen("message"), timeout=60)
            wait("stop", lambda: seen("hook"), timeout=30)
            time.sleep(1)
            send("/exit")
            time.sleep(0.4)
            send("\r")
            wait(
                "shell back",
                lambda: (
                    "bash-" in frame().rstrip().splitlines()[-1]
                    if frame().strip()
                    else False
                ),
                timeout=18,
            )
            send('test "$original" = "$$" && echo $((913*21))\r')
            wait("same shell", lambda: "19173" in frame())
            rows = api.call("list")["sessions"]
            assert len(rows) == 1 and rows[0]["pid"] == ses["pid"]
            print(
                "Shell -> stock Claude with real hooks and local provider -> same Bash PID, one PTY"
            )
        finally:
            daemon.terminate()
