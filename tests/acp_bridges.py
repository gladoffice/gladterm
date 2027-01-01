"""Run native-ui/tests/run.sh tests/acp_bridges.py claude (or codex).

Install the relevant ACP bridge on PATH first. Only the model is a loopback
fixture. The launcher, managed helper, ACP bridge, SDK and GUI are real.
"""

import os
import shutil
import subprocess as sp
import sys
import threading
from http.server import ThreadingHTTPServer
from pathlib import Path

from tests.processes import wait_for_service

sys.path.insert(0, str(Path.cwd() / "native-ui/tests"))
import claude_chat
import codex_chat
from crash import window
from flow import CLI, chat_in_rows, wait, x

from tests.opencode_acp import copy_last_code, ready


def configure(name, project, port):
    url = f"http://127.0.0.1:{port}"
    if name == "claude":
        os.environ.update(
            ANTHROPIC_API_KEY="local-test-only",
            ANTHROPIC_BASE_URL=url,
            CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1",
            DISABLE_AUTOUPDATER="1",
        )
        code = claude_chat.RESPONSE.split("```rust\n")[1].split("\n```")[0]
        return claude_chat.inputs, code
    home = Path.home()
    (home / ".codex").mkdir()
    (home / "instructions").write_text("Answer briefly.")
    (home / ".codex/config.toml").write_text(
        codex_chat.CONFIG.replace("http://127.0.0.1:8080", url)
        .replace("agents.enabled = false", "")
        .replace("/instructions", str(home / "instructions"))
        .replace("/example", str(project))
    )
    os.environ.update(GLADTERM_LOCAL_KEY="loopback-only", MODEL_PROVIDER="local")
    return codex_chat.inputs, "A separate conversation"


def main(name):
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh tests/acp_bridges.py NAME")
    bridge, handler = {
        "claude": ("claude-agent-acp", claude_chat.Provider),
        "codex": ("codex-acp", codex_chat.Responses),
    }[name]
    if not shutil.which(bridge):
        raise RuntimeError(f"Install @agentclientprotocol/{bridge} on PATH first.")
    home = Path.home()
    project = home / "example"
    project.mkdir()
    folder = home / f"gladterm-{os.getuid()}"
    prompt = "Check my ACP bridge"
    with ThreadingHTTPServer(("127.0.0.1", 0), handler) as model:
        inputs, expected = configure(name, project, model.server_port)
        if name == "codex":
            chat_in_rows()  # copy_last looks for the buttons at a fixed place.
        threading.Thread(target=model.serve_forever, daemon=True).start()
        with sp.Popen([CLI[0], "serve"], cwd=home) as daemon:
            try:
                wait_for_service(daemon, folder / "control")
                with window(cli=[CLI[0], "run", name, "--acp", "--cd", project]):
                    wait("Chat ready", ready)
                    log = next(folder.glob("events-*/events.jsonl"))
                    x("type", prompt)
                    x("key", "Return")
                    wait(
                        "Prompt received", lambda: any(prompt in req for req in inputs)
                    )
                    wait("Chat ready after reply", ready)
                    if name == "claude":
                        copy_last_code(expected)
                    else:
                        wait(
                            "reply copied",
                            lambda: expected in (codex_chat.copy_last() or ""),
                        )
                    assert prompt not in log.read_text()
            finally:
                daemon.terminate()
                model.shutdown()
    print(f"{name} ACP submitted a prompt and copied the rendered reply.")


if __name__ == "__main__":
    main(sys.argv[1])
