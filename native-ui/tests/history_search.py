"""Find an old Claude prompt by CJK substring and expand scope to an archived Codex reply."""

import json
import os
from datetime import datetime
from pathlib import Path

import classic
from crash import serve, shell, window
from editor import clipboard, keys
from flow import RESULTS, capture, click, count, paste, sleep, title, wait, x


def transcript(path, *rows):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(json.dumps(row, ensure_ascii=False) + "\n" for row in rows))


def said(author, text, timestamp=None):
    """The text that a session page copies for one message."""
    if not timestamp:
        return f"{author}: {text}"
    time = datetime.fromisoformat(timestamp).astimezone()
    return f"{author} ({time:%Y-%m-%d %H:%M:%S}): {text}"


def copied_result(text, key="ctrl+shift+c"):
    # The worker streams matches after typing stops.
    def matches():
        keys(key)
        return clipboard() == text

    wait("copy selected AI message", matches)


def select(key, row):
    x("keydown", key)
    click(400, 305 + 60 * row)
    x("keyup", key)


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

    def line(n):
        row = filler[n]
        return said("User", row["message"]["content"], row["timestamp"])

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
            copied_result(f"User: {prompt}")
            capture("conversation")
            # The rest of the session is on the same page.
            keys("Down")
            copied_result(f"User: {follow_up}")
            keys("shift+Up")
            copied_result(f"User: {prompt}\n\nUser: {follow_up}")
            keys("End", "Down")
            copied_result(line(-1))
            keys("Home", "Up")
            copied_result(line(0))
            select("ctrl", 2)
            copied_result(f"{line(0)}\n\n{line(2)}")
            select("shift", 5)
            capture("conversation-selection")
            copied_result("\n\n".join(line(n) for n in (2, 3, 4, 5)), "ctrl+c")
            select("ctrl", 3)
            copied_result("\n\n".join(line(n) for n in (2, 4, 5)))
            click(400, 305 + 60)
            copied_result(line(1))
            keys("Escape", "alt+a")
            copied_result(answer.replace("\n", " "))
            keys("Return")
            copied_result(f"Codex: {answer}")
            keys("Escape", "ctrl+a")
            paste("检查进度")
            copied_result(follow_up)
            # The index has both transcripts and is private. It finds a message
            # that the CLI adds later.
            index = home / ".local/state/gladterm/conversation-index"
            wait("index both", lambda: len(list(index.glob("*.messages"))) == 2)
            assert index.stat().st_mode & 0o777 == 0o700
            assert all(
                f.stat().st_mode & 0o777 == 0o600 for f in index.glob("*.messages")
            )
            with claude.open("a") as file:
                row = {"type": "user", "message": {"content": "再检查一次"}}
                file.write(json.dumps(row, ensure_ascii=False) + "\n")
            keys("ctrl+a")
            paste("再检查")
            copied_result("再检查一次")
            # A match far down in a long message is on screen at once.
            with claude.open("a") as file:
                text = "\n".join(["filler"] * 200 + ["needle"])
                row = {"type": "user", "message": {"content": text}}
                file.write(json.dumps(row) + "\n")
            keys("ctrl+a")
            paste("needle")
            copied_result("…iller" + " filler" * 6 + " needle")
            keys("Return")
            copied_result(f"User: {text}")
            wait("match on screen", lambda: count(classic.ACCENT, RESULTS) > 60)
            capture("conversation-match")
            # Tab goes to the filters. The newer Claude file comes first.
            both = (prompt.replace("\n", " "), answer.replace("\n", " "))
            keys("Escape", "ctrl+a")
            paste("窗口缩放")
            copied_result(both[0])
            keys("Tab", "Return", "Home", "Down", "Down", "Return")
            copied_result(both[1])
            capture("conversation-filters")
            keys("Return", "Home", "Return")
            copied_result(both[0])
            keys("Tab", "space", "Home", "Down", "Down", "Return")
            copied_result(both[1])
            keys("space", "Home", "Return")
            copied_result(both[0])
            # The beginning of a session ID is enough, also without a query.
            keys("Tab", "Tab")
            paste("ffff")
            wait("no matches", lambda: count(classic.ACCENT, RESULTS) == 0)
            sleep(0.5)
            capture("conversation-no-matches")
            keys("alt+f")
            copied_result(both[0])
            keys("shift+Tab")
            paste("ARCH")
            copied_result(both[1])
            keys("Tab", "ctrl+a", "BackSpace")
            copied_result(answer.split("\n")[1])
            keys("shift+Tab", "ctrl+a", "BackSpace")
            keys("Escape", "Escape")
            title(wid, "Session 1")
            assert len(api.call("list")["sessions"]) == 1


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise SystemExit("Run via native-ui/tests/run.sh on a private display")
    exercise()
