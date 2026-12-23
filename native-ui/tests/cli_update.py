"""gladterm update with a release server on the loopback interface."""

import json
import os
from pathlib import Path
from threading import Thread
from time import time

from cli import DENIED, FAILED, MISSING, Agent, main
from updates import STATE, Releases

SETTINGS = Path.home() / ".config/gladterm/settings.json"


def exercise(cli, releases):
    status = cli.json("update", "status")
    version = status["window"]["version"]
    assert status["installed"]["version"] == version
    assert status["service"] == status["installed"]
    assert status["differ"] is False and status["release"] is None
    assert cli.json("update", "service") == status["service"]
    cli.fails(MISSING, "update", "notes")
    cli.fails(MISSING, "update", "dismiss", "99.0.0")

    # Only the commands ask. The automatic check is not due.
    assert status["automatic"] is True and not releases.requests
    releases.tag = f"v{version}"
    assert cli.json("update", "check") == {"installed": version, "release": None}
    active = cli.active()
    releases.tag = "v99.0.0"
    release = cli.json("update", "check")["release"]
    assert release["version"] == "99.0.0" and release["dismissed"] is False
    assert release["page"].endswith("/gladterm/releases/tag/v99.0.0")
    assert len(releases.requests) == 2
    assert "99.0.0" in cli.text("update", "status")
    assert "Terminals start faster" in cli.json("update", "notes")["notes"]
    assert cli.active() == active

    releases.status = 500
    assert "500" in cli.fails(FAILED, "update", "check")
    assert cli.json("update", "status")["release"]["version"] == "99.0.0"

    settings = json.loads(SETTINGS.read_text())
    SETTINGS.write_text(json.dumps(settings | {"agent_manage": "deny"}))
    agent = Agent(cli.api)
    window = ("--window", cli.window)
    assert agent.run("update", "status", *window)[0] == 0
    assert agent.run("update", "dismiss", "99.0.0", *window)[0] == DENIED
    assert cli.json("update", "status")["release"]["dismissed"] is False

    cli.fails(MISSING, "update", "dismiss", "98.0.0")
    cli.text("update", "dismiss", "99.0.0")
    assert cli.json("update", "status")["release"]["dismissed"] is True


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    server = Releases()
    os.environ["GLADTERM_UPDATE_PORT"] = str(server.server_port)
    Thread(target=server.serve_forever, daemon=True).start()
    STATE.parent.mkdir(parents=True, exist_ok=True)
    STATE.write_text(json.dumps({"checked": int(time())}))
    main(lambda cli: exercise(cli, server))
