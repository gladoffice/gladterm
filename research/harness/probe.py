"""Linux probe using a separate tmux server for each PTY and a clean temporary HOME."""

import json
import re
import select
import shlex
import shutil
import subprocess as sp
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path


def env(home):
    return {
        "HOME": home,
        "TERM": "xterm-256color",
        "LANG": "C.UTF-8",
        "PATH": "/usr/bin:/bin",
        "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1",
    }


@contextmanager
def pane(command, cols=100, rows=40):
    with tempfile.TemporaryDirectory() as work:
        socket = f"{work}/mux"

        def run(*args, check=True):
            return sp.run(["tmux", "-S", socket, "-f", "/dev/null", *args],
                          cwd=work, env=env(work), check=check, timeout=5,
                          stdout=sp.PIPE, text=True).stdout

        def wait_for(contains):
            end = time.monotonic() + 8
            while time.monotonic() < end:
                screen = run("capture-pane", "-p")
                if contains in screen:
                    # Include tmux's asynchronous pipe-pane copy of this render.
                    time.sleep(.15)
                    return run("capture-pane", "-p"), Path(work, "raw").read_bytes()
                time.sleep(.05)
            raise RuntimeError(f"No {contains!r} in the visible pane. Check the CLI version and locale.")

        entry = "tmux wait-for launch && exec " + shlex.join(command)
        run("new-session", "-d", "-x", str(cols), "-y", str(rows),
            "/bin/sh", "-c", entry)
        try:
            run("pipe-pane", "cat >raw")
            run("wait-for", "-S", "launch")
            yield run, wait_for
        finally:
            run("kill-server", check=False)


def claude_theme(executable):
    with pane([executable]) as (run, wait):
        grid, raw = wait("Hello, Claude!")
        print(grid.splitlines()[0], len(raw), "bytes",
              len(re.findall(rb"\033\[\d+G", raw)), "column moves")
        print("literal welcome in raw:", b"Welcome to Claude Code" in raw,
              "paste:", b"\033[?2004h" in raw,
              "alternate:", run("display-message", "-p", "#{alternate_on}").strip())
        assert "Welcome to Claude Code" in grid
        assert 'console.log("Hello, World!");' in grid
        assert "❯ ✔ Auto (match terminal)" in grid
        run("send-keys", "Down")
        dark, raw2 = wait("❯   Dark mode")
        assert "✔ Auto (match terminal)" in dark
        print("Down:", len(raw2) - len(raw), "new bytes, changed text rows:",
              [i for i, (a, b) in enumerate(zip(grid.splitlines(), dark.splitlines()), 1)
               if a != b])
        run("resize-window", "-x", "45", "-y", "18")
        small, raw3 = wait("4 more")
        assert "Welcome to Claude Code" not in small and "❯   Dark mode" in small
        print("resize:", len(raw3) - len(raw2), "new bytes, title hidden, 4 more")
        run("resize-window", "-x", "100", "-y", "40")
        restored, _ = wait("ANSI colors only")
        assert "❯   Dark mode" in restored
        print("resize back: Dark mode still focused, title restored:",
              "Welcome to Claude Code" in restored)


def claude_hooks(executable):
    with tempfile.TemporaryDirectory() as work:
        # Record only the names and triggers, no identifiers or paths.
        hook = """import json, sys
data = json.load(sys.stdin)
with open('events', 'a') as events:
    print(data['hook_event_name'], data.get('trigger') or data['source'], file=events)
"""
        Path(work, "observer.py").write_text(hook)
        settings = {"hooks": {name: [{"hooks": [{"type": "command",
                     "command": "/usr/bin/python3 observer.py"}]}]
                     for name in ["Setup", "SessionStart"]}}
        result = sp.run([executable, "--init-only", "--settings", json.dumps(settings)],
                        cwd=work, env=env(work), check=True, timeout=10,
                        stdin=sp.DEVNULL, stdout=sp.PIPE)
        events = Path(work, "events").read_text().splitlines()
        print("Claude init-only:", len(result.stdout), "bytes on stdout, hooks:", events)
        assert sorted(events) == ["SessionStart startup", "Setup init"]


def readline_draft(first):
    command = """bind 'set horizontal-scroll-mode on'
bind 'set enable-bracketed-paste on'
read -er -p 'Draft> ' value
printf 'PREFIX=<%.1s>\\n' "$value"
sleep 5"""
    with pane(["/bin/bash", "--noprofile", "--norc", "-ic", command], 36, 5) as (run, wait):
        wait("Draft>")
        text = first + "x" * 100 + "END"
        run("send-keys", "-l", text)
        grid, raw = wait("END")
        cursor = run("display-message", "-p", "#{cursor_x},#{cursor_y}").strip()
        assert b"\033[?2004h" in raw
        run("send-keys", "Enter")
        result, _ = wait(f"PREFIX=<{first}>")
        print("readline", repr(grid.strip()), cursor, result.splitlines()[1])
        return grid, cursor


def codex_login(executable):
    with pane([executable]) as (run, wait):
        grid, raw = wait("Sign in with ChatGPT")
        assert "Welcome to Codex" in grid
        print("Codex sign-in, paste:", b"\033[?2004h" in raw, "alternate:",
              run("display-message", "-p", "#{alternate_on}").strip())


def codex_stdio(executable):
    # No account read, login, thread creation, prompt, permission or tool calls.
    with tempfile.TemporaryDirectory() as work:
        command = [executable, "app-server", "--listen", "stdio://"]
        with sp.Popen(command, cwd=work, env=env(work), stdin=sp.PIPE,
                      stdout=sp.PIPE, bufsize=0) as child:
            def send(message):
                child.stdin.write(json.dumps(message).encode() + b"\n")

            def rpc(id_, method, **params):
                send({"id": id_, "method": method, "params": params})
                deadline = time.monotonic() + 8
                while (left := deadline - time.monotonic()) > 0:
                    if not select.select([child.stdout], [], [], left)[0]:
                        break
                    response = json.loads(child.stdout.readline())
                    if response.get("id") == id_:
                        return response["result"]
                raise TimeoutError(f"{method} timed out. Check codex app-server --help.")

            try:
                client = {"name": "gladterm", "title": "GladTerm", "version": "0.1.0"}
                info = rpc(1, "initialize", clientInfo=client)
                send({"method": "initialized"})
                listing = rpc(2, "thread/list", limit=5)
                print("app-server", info["platformOs"], "empty threads:", listing["data"] == [])
                assert listing["data"] == []
            finally:
                child.stdin.close()
                try:
                    child.wait(3)
                except sp.TimeoutExpired:
                    child.kill()


if __name__ == "__main__":
    print(sp.check_output(["tmux", "-V"], text=True).strip())
    first, second = readline_draft("A"), readline_draft("B")
    assert first == second, "Readline showed different drafts. Check horizontal scrolling."
    if claude := shutil.which("claude"):
        claude_theme(claude)
        claude_hooks(claude)
    else:
        print("SKIP Claude Code. Install the original CLI to run its PTY probe.")
    if codex := shutil.which("codex"):
        codex_login(codex)
        codex_stdio(codex)
    else:
        print("SKIP Codex. Install the original CLI to run its PTY and stdio probes.")
