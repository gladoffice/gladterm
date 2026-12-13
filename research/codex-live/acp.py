"""One isolated ACP v1 turn via a user-supplied codex-acp and the local test model."""

import argparse
import json
import os
import subprocess as sp
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from inside import CONFIG
from run import ENV, bridge

PROMPT = "Name three colors in one short sentence. /no_think"


def turn(agent, out):
    def call(i, method, **params):
        request = {"jsonrpc": "2.0", "id": i, "method": method, "params": params}
        print(json.dumps(request), file=agent.stdin, flush=True)
        for raw in agent.stdout:
            row = json.loads(raw)
            if "method" in row:
                if "id" in row:
                    raise RuntimeError(
                        "The test client cannot grant permissions or run tools."
                    )
                if row["method"] == "session/update" and i == 3:
                    update = row["params"]["update"]
                    if (
                        update["sessionUpdate"] == "agent_message_chunk"
                        and update["content"]["type"] == "text"
                    ):
                        out.write(raw)
                        out.flush()
                continue
            if row["id"] != i or "error" in row:
                raise RuntimeError(f"Check local agent configuration at {method}.")
            return row["result"]
        raise RuntimeError("The ACP agent stopped.")

    init = call(1, "initialize", protocolVersion=1, clientCapabilities={})
    if init["protocolVersion"] != 1:
        raise RuntimeError("This probe needs ACP v1.")
    sid = call(2, "session/new", cwd="/example", mcpServers=[])["sessionId"]
    print("ACP session opened. Sending one local test prompt.", flush=True)
    result = call(
        3, "session/prompt", sessionId=sid, prompt=[{"type": "text", "text": PROMPT}]
    )
    print("Stop reason", result["stopReason"], flush=True)
    if result["stopReason"] != "end_turn" or not out.tell():
        raise RuntimeError("No complete text response from the local model.")


def run(args):
    os.umask(0o077)
    with tempfile.TemporaryDirectory() as tmp, bridge(Path(tmp), args.port) as sock:
        p = Path(tmp)
        # This version models [agents] as named roles.
        (p / "config.toml").write_text(CONFIG.replace("agents.enabled = false", ""))
        (p / "instructions").write_text(
            "You are a concise helpful assistant. Do not use any tools.\n"
        )
        # fmt: off
        cmd=[
            "bwrap","--unshare-all","--die-with-parent","--new-session",
            "--ro-bind","/usr","/usr","--symlink","usr/bin","/bin",
            "--symlink","usr/lib","/lib","--symlink","usr/lib64","/lib64",
            "--proc","/proc","--dev","/dev","--tmpfs","/tmp",
            "--ro-bind",args.agent,"/opt/agent","--ro-bind",sock,"/model.sock",
            "--dir",ENV["CODEX_HOME"],"--ro-bind",p/"config.toml","/home/demo/.codex/config.toml",
            "--ro-bind",p/"instructions","/instructions","--dir","/example","--chdir","/example",
            "sh","-ec","socat TCP4-LISTEN:8080,bind=127.0.0.1,fork UNIX-CONNECT:/model.sock </dev/null >/dev/null & exec /opt/agent"
        ]
        # fmt: on
        env = ENV | {"GLADTERM_LOCAL_KEY": args.key_file.read_text().strip()}
        with (
            args.events.open("x") as out,
            sp.Popen(cmd, env=env, stdin=sp.PIPE, stdout=sp.PIPE, text=True) as agent,
        ):
            try:
                turn(agent, out)
            finally:
                agent.terminate()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--port", type=int, required=True)
    for name in ["--key-file", "--agent", "--events"]:
        parser.add_argument(name, type=Path, required=True)
    run(parser.parse_args())
