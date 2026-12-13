"""Runs inside bwrap only. CLI inputs are sent exclusively by the terminal user."""

import json
import os
import subprocess as sp
import sys
import time
from http.client import HTTPConnection
from pathlib import Path

BIN = "/opt/codex"
URL = "ws://127.0.0.1:8888"
CONFIG = """
model = "qwen3:0.6b"
model_provider = "local"
model_context_window = 32768
model_instructions_file = "/instructions"
approval_policy = "on-request"
sandbox_mode = "read-only"
web_search = "disabled"
check_for_update_on_startup = false
cli_auth_credentials_store = "ephemeral"
shell_environment_policy.inherit = "none"
analytics.enabled = false
feedback.enabled = false
agents.enabled = false

[features]
shell_tool = false
shell_snapshot = false
apps = false
plugins = false
image_generation = false
browser_use = false
view_image = false

[model_providers.local]
name = "llama.cpp"
base_url = "http://127.0.0.1:8080/v1"
env_key = "GLADTERM_LOCAL_KEY"
wire_api = "responses"
request_max_retries = 0
stream_max_retries = 0

[projects."/example"]
trust_level = "trusted"
"""


def main():
    if not Path("/model.sock").is_socket():
        raise SystemExit("Use run.py to launch a fresh isolated session.")
    home = Path("/home/demo/.codex")
    key = os.environ.pop("GLADTERM_LOCAL_KEY")
    config = CONFIG
    instructions = "You are a concise helpful assistant. Do not use any tools."
    if "--request" in sys.argv:
        config = CONFIG.replace("[features]", "[features]\nrequest_permissions_tool = true")
        instructions = (
            "Use only the request_permissions function, once, to ask for write access to "
            "/example/example.txt. Do not perform any changes. If denied, stop."
        )
    if "--hooks" in sys.argv:
        hook = {"type": "command", "command": "/usr/bin/python3 -I -B /hook.py"}
        hooks = {"UserPromptSubmit": [{"hooks": [hook]}]}
        (home / "hooks.json").write_text(json.dumps({"hooks": hooks}))
    (home / "config.toml").write_text(config)
    Path("/instructions").write_text(instructions + "\n")
    Path("example.txt").write_text("GladTerm sample\n")
    children = []

    def start(command, **kwargs):
        child = sp.Popen(command, **kwargs)
        children.append(child)
        return child

    try:
        start(
            ["socat", "TCP4-LISTEN:8080,bind=127.0.0.1,fork", "UNIX-CONNECT:/model.sock"],
            stdin=sp.DEVNULL,
        )
        server = start(
            [BIN, "app-server", "--strict-config", "--listen", URL],
            stdin=sp.DEVNULL,
            stdout=sp.DEVNULL,
            env=os.environ | {"GLADTERM_LOCAL_KEY": key},
        )
        until = time.monotonic() + 10
        while True:
            if server.poll() is not None or time.monotonic() >= until:
                raise RuntimeError("No app-server socket. Check the installed CLI and config.")
            check = HTTPConnection("127.0.0.1", 8888, timeout=1)
            try:
                check.request("GET", "/readyz")
                if check.getresponse().status == 200:
                    break
            except ConnectionRefusedError:
                pass
            finally:
                check.close()
            time.sleep(0.02)
        observer = start(["/opt/node", "/observe.js", *sys.argv[1:]], stdin=sp.DEVNULL)
        # With a private daemon the user launches Codex directly as the
        # foreground PTY process. The host can then check its process group.
        if Path("/opt/gladtermd").exists():
            client = start(["/opt/gladtermd", "--engine", "alacritty", "/service/control"])
        else:
            client = start([BIN, "--remote", URL])
        while client.poll() is None:
            if observer.poll() is not None:
                with open("/events", "a") as out:
                    print('{"event":"observer/error"}', file=out)
                print("Observer closed. Use the original terminal and check Node.", file=sys.stderr)
                break
            time.sleep(0.1)
        return client.wait()
    finally:
        for child in reversed(children):
            if child.poll() is None:
                child.terminate()


if __name__ == "__main__":
    raise SystemExit(main())
