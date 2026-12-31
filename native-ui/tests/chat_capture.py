"""Record prompt strips and event order with a private HOME and a loopback model."""

import json
import os
import re
import subprocess as sp
import sys
from pathlib import Path
from time import sleep

from flow import chat_active, keep_sessions, terminal_active, wait, x
from managed_shell import APP, HOME, local_agent, send, window

MARKER = "Ask Codex to do anything"


def strip(frame, name, phase):
    # Keep one prompt/option and its neighboring lines. Exclude machine and model
    # banners, transcript, file paths and status lines. No original row offsets.
    arrow = "❯" if name == "claude" else "›"
    choices = [
        i
        for i, row in enumerate(frame["lines"])
        if "".join(c[1] for c in row).lstrip().startswith(arrow)
    ]
    if not choices:
        return None
    y = choices[-1]
    cursor = frame["cursor"]
    lines = frame["lines"][y - 1 : y + 2]
    if len(lines) != 3 or cursor and cursor[1] != y:
        return None
    text = "".join(c[1] for c in lines[1]).replace("\xa0", " ").strip()
    if phase == "approval":
        if "1. Yes" not in text:
            return None
    elif phase in ("draft", "home"):
        if text != arrow + " " + MARKER:
            return None
        if name == "codex" and (
            not cursor or cursor[0] != (2 if phase == "home" else 26)
        ):
            return None
        if name == "claude" and (
            len(lines[1]) < 3 or lines[1][2][1] != ("A" if phase == "home" else MARKER)
        ):
            return None
    elif text != (arrow if name == "claude" else arrow + " " + MARKER):
        return None
    for row in lines:
        for cell in row:
            # Approval labels can contain paths in later CLI versions.
            if "/" in cell[1] or "@" in cell[1]:
                raise ValueError("Unexpected identifying text in a prompt strip")
    # Only uniform horizontal rules are compressed. Preserve the exact prompt
    # run boundaries, especially the separation of dim and typed text.
    for i in [0, 2]:
        row = lines[i]
        if len(row) == frame["cols"] and all(
            run == [col, "─", *row[0][2:5], 1] for col, run in enumerate(row)
        ):
            lines[i] = [[0, "─" * len(row), *row[0][2:5], len(row)]]
    return {
        "cols": frame["cols"],
        "modes": frame["modes"],
        "cursor": [cursor[0], 1] if cursor else None,
        "wraps": [i - y + 1 for i in frame["wraps"] if y - 1 <= i <= y + 1],
        "lines": lines,
    }


def journal(log):
    ids = {}
    events = []
    # The last event may still be arriving, even inside a UTF-8 character.
    for line in log.read_bytes().split(b"\n")[:-1]:
        event = {}
        for key, value in json.loads(line).items():
            if key in ("threadId", "turnId", "itemId", "requestId", "session_id", "id"):
                n = ids.setdefault((key, value), len(ids) + 1)
                event[key] = n if isinstance(value, int) else f"id-{n}"
            elif key == "line":
                # A command or a path is private even in a shortened summary.
                continue
            elif key == "failed" and isinstance(value, bool):
                event[key] = value
            elif key in ("event", "name", "phase", "status", "item"):
                assert re.fullmatch(r"[a-zA-Z/]+", value)
                event[key] = value
            else:
                raise ValueError(
                    "Unexpected event field. Review the projected schema first."
                )
        events.append(event)
    return events


def capture(name, binary):
    with (
        local_agent(name, binary, approval=True) as (api, _, project, fixture),
        window(cli=[APP, "open", "--cd", project]),
    ):
        # Codex creates its folder in HOME even for this.
        version = re.search(
            r"\d+\.\d+\.\d+", sp.check_output([binary, "--version"], text=True)
        )[0]
        wait("shell", terminal_active)
        send(name)

        def poll():
            return api.call("poll", id=1, after=0, wait=0)

        def surface():
            f = poll()
            return f.get("inline") and "bracketed" in f["modes"] and terminal_active()

        wait("agent", surface, timeout=45)
        log = next(HOME.glob("gladterm-*/events-*/events.jsonl"))
        result = {"version": version}

        def snapshot(phase):
            result[phase] = wait(phase, lambda: strip(poll(), name, phase))

        snapshot("empty")
        x("type", MARKER)
        snapshot("draft")
        x("key", "Home")
        snapshot("home")
        x("key", "End", "ctrl+u")
        wait("draft cleared", lambda: strip(poll(), name, "empty") == result["empty"])
        x("key", "F6")
        wait("chat", lambda: chat_active() and fixture.ready())
        x("type", "Request fixture write")

        def settled():
            seq = poll()["seq"]
            return (
                api.call("poll", id=1, after=seq, wait=700)["seq"] == seq
                and fixture.ready()
            )

        wait("stable input", settled)
        x("key", "Return")

        def state():
            return api.call("overview")["sessions"][0].get("state")

        wait("approval", lambda: state() == "approval", timeout=20)
        snapshot("approval")
        assert chat_active()
        x("key", "Return")
        sleep(0.35)
        assert chat_active() and state() == "approval"
        x("key", "F6")
        wait("full terminal", terminal_active)
        x("key", "Escape")
        end = "interrupt" if name == "claude" else "turn/completed"
        wait("rejected", lambda: any(row["event"] == end for row in journal(log)))
        assert not (project / "approval-fixture.txt").exists()
        result["events"] = journal(log)
        output = Path(__file__).with_name("chat_samples")
        output.mkdir(exist_ok=True)
        path = output / f"{name}-{version}.json"
        path.write_text(
            "{\n"
            + ",\n".join(
                f'  "{key}": ' + json.dumps(value, ensure_ascii=False)
                for key, value in result.items()
            )
            + "\n}\n"
        )
        print("Saved", path.name)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    keep_sessions()
    capture(*sys.argv[1:])
