"""Find an old Claude prompt by CJK substring and expand scope to an archived Codex reply."""

import json
import os
from pathlib import Path

from crash import serve, shell, window
from editor import clipboard, keys
from flow import capture, paste, title, wait, x


def transcript(path, *rows):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(json.dumps(row, ensure_ascii=False) + "\n" for row in rows))


def copied_result(text):
    # The worker streams matches after typing stops.
    def matches():
        keys("ctrl+shift+c")
        return clipboard() == text

    wait("copy selected AI message", matches)


def exercise():
    home = Path.home()
    project = home / "demo"
    project.mkdir()
    prompt = "Earlier question\n请修复窗口缩放后的光标偏移"
    follow_up = "继续检查进度"
    answer = "A separate project\n窗口缩放 regression resolved"
    claude = home / ".claude/projects/demo/session.jsonl"
    filler = [
        {
            "type": "user",
            "cwd": str(project),
            "sessionId": "demo-session",
            "timestamp": f"2026-01-03T11:{n // 60:02}:{n % 60:02}Z",
            "message": {"role": "user", "content": f"Filler message {n}"},
        }
        for n in range(300)
    ]
    first, last = (row["message"]["content"] for row in (filler[0], filler[-1]))
    transcript(
        claude,
        *filler[:150],
        {
            "type": "user",
            "cwd": str(project),
            "sessionId": "demo-session",
            "message": {"role": "user", "content": prompt},
        },
        {
            "type": "attachment",
            "cwd": str(project),
            "sessionId": "demo-session",
            "attachment": {
                "type": "queued_command",
                "commandMode": "prompt",
                "humanTurn": True,
                "origin": {"kind": "human"},
                "prompt": follow_up,
            },
        },
        {
            "type": "assistant",
            "cwd": str(project),
            "message": {"content": [{"type": "thinking", "thinking": "窗口缩放"}]},
        },
        *filler[150:],
    )
    os.utime(claude, (1, 1))
    transcript(
        home / ".codex/archived_sessions/rollout-old.jsonl",
        {"type": "session_meta", "payload": {"id": "archived", "cwd": str(home)}},
        {
            "type": "response_item",
            "payload": {
                "type": "message",
                "role": "assistant",
                "content": [{"type": "output_text", "text": answer}],
            },
        },
    )

    with serve() as (_, api):
        shell(api)
        with window(1) as wid:
            title(wid, "Session 1")
            keys("ctrl+alt+a")
            title(wid, "AI conversations")
            keys("ctrl+l")
            x("type", str(project))
            keys("Return")
            paste("窗口缩放")
            copied_result(prompt.replace("\n", " "))
            keys("Return")
            copied_result(prompt)
            capture("conversation")
            # The rest of the session is on the same page.
            keys("Down")
            copied_result(follow_up)
            keys("End", "Down")
            copied_result(last)
            keys("Home", "Up")
            copied_result(first)
            keys("Escape", "alt+a")
            copied_result(answer.replace("\n", " "))
            keys("Return")
            copied_result(answer)
            keys("Escape", "ctrl+a")
            paste("检查进度")
            copied_result(follow_up)
            keys("Escape", "Escape")
            title(wid, "Session 1")
            assert len(api.call("list")["sessions"]) == 1


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    exercise()
