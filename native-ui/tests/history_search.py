"""Find an old Claude prompt by CJK substring and expand scope to other agents."""

import json
import os
import sqlite3
from datetime import datetime
from pathlib import Path

import classic
from crash import serve, shell, window
from editor import clipboard, keys
from flow import RESULTS, capture, click, count, drag, paste, sleep, title, wait, x


def transcript(path, *rows):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("".join(json.dumps(row, ensure_ascii=False) + "\n" for row in rows))


def opencode(home, folder, text, time):
    """A database that OpenCode still has open, with one prompt."""
    path = home / ".local/share/opencode/opencode.db"
    path.parent.mkdir(parents=True)
    database = sqlite3.connect(path)
    database.executescript("""
        PRAGMA journal_mode = WAL;
        CREATE TABLE session_v2 (id TEXT, parent_id TEXT, directory TEXT, title TEXT,
            time_updated INTEGER);
        CREATE TABLE session_message (id TEXT, session_id TEXT, type TEXT, seq INTEGER,
            time_created INTEGER, time_updated INTEGER, data TEXT);
        CREATE TABLE session_part (message_id TEXT, ordinal INTEGER, type TEXT,
            time_updated INTEGER, data TEXT);
    """)
    time = int(datetime.fromisoformat(time).timestamp() * 1000)
    data = json.dumps({"text": text, "time": {"created": time}})
    database.execute(
        "INSERT INTO session_v2 VALUES ('ses_demo', NULL, ?, 'Demo', ?)",
        (str(folder), time),
    )
    database.execute(
        "INSERT INTO session_message VALUES ('msg', 'ses_demo', 'user', 1, ?, ?, ?)",
        (time, time, data),
    )
    database.commit()
    return database


def said(author, text, timestamp=None):
    """The text that a session page copies for one message."""
    if not timestamp:
        return f"{author}:\n{text}"
    time = datetime.fromisoformat(timestamp).astimezone()
    return f"{author} ({time:%Y-%m-%d %H:%M:%S}):\n{text}"


def copied_result(text, key="ctrl+shift+c"):
    # The worker streams matches after typing stops. Give each copy time to
    # arrive, because a late one would replace what the test pastes next.
    def matches():
        keys(key)
        return any(clipboard() == text or sleep(0.05) for _ in range(20))

    wait("copy selected AI message", matches)


def select(key, row):
    x("keydown", key)
    click(400, 305 + 60 * row)
    x("keyup", key)


def exercise():
    home = Path.home()
    # Long enough that the dates always take a row of their own on the page.
    project = home / "demo-project"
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
    times = ("2026-01-02T10:00:00Z", "2026-01-02T11:00:00Z")
    database = opencode(home, project, "azure lantern", times[0])
    antigravity = home / ".gemini/antigravity-cli/brain/demo"
    transcript(
        antigravity / ".system_generated/logs/transcript_full.jsonl",
        {
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "created_at": times[1],
            "thinking": "azure thought",
            "content": "azure harbor",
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
            copied_result(f"User:\n{prompt}")
            capture("conversation")
            # The rest of the session is on the same page.
            keys("Down")
            copied_result(f"User:\n{follow_up}")
            keys("shift+Up")
            copied_result(f"User:\n{prompt}\n\nUser:\n{follow_up}")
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
            # The mouse selects exact text, within a message, across two and above.
            x("mousemove", 100, 381, "click", "--repeat", 3, "--delay", 60, 1)
            copied_result(filler[1]["message"]["content"], "ctrl+c")
            drag(60, 381, 500, 441)
            capture("conversation-text")
            author, text = line(2).split(":\n")
            second = author.replace("(", "").replace(")", "")
            first = filler[1]["message"]["content"]
            copied_result(f"{first}\n\n{second}\n{text}", "ctrl+c")
            drag(108, 196, 700, 231)
            facts = f"{project.name}\n{project}\nClaude Code · Session ID demo-session"
            copied_result(facts, "ctrl+c")
            # A click selects a whole message again.
            click(400, 305 + 60)
            copied_result(line(1))
            keys("Escape", "alt+a")
            copied_result(answer.replace("\n", " "))
            keys("Return")
            copied_result(f"Codex:\n{answer}")
            keys("Escape", "ctrl+a")
            paste("检查进度")
            copied_result(follow_up)
            # OpenCode and Antigravity, with their names in the copies.
            keys("ctrl+a")
            paste("azure")
            copied_result("azure harbor")
            keys("Return")
            copied_result(said("Antigravity", "azure harbor", times[1]))
            keys("Escape", "Down")
            copied_result("azure lantern")
            keys("Return")
            copied_result(said("User", "azure lantern", times[0]))
            capture("conversation-opencode")
            keys("Escape")
            files = sorted(f.name for f in home.glob(".local/share/opencode/*"))
            names = ["opencode.db", "opencode.db-shm", "opencode.db-wal"]
            assert files == names, files
            database.close()
            # The index has all transcripts and is private. It finds a message
            # that the CLI adds later.
            index = home / ".local/state/gladterm/conversation-index"
            wait("index all", lambda: len(list(index.rglob("*.messages"))) == 4)
            assert index.stat().st_mode & 0o777 == 0o700
            assert all(
                f.stat().st_mode & 0o777 == 0o600 for f in index.rglob("*.messages")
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
            copied_result(f"User:\n{text}")
            wait("match on screen", lambda: count(classic.ACCENT, RESULTS) > 60)
            capture("conversation-match")
            # Tab goes to the filters. The newer Claude file comes first.
            both = (prompt.replace("\n", " "), answer.replace("\n", " "))
            keys("Escape", "ctrl+a")
            paste("窗口缩放")
            copied_result(both[0])
            # The first stop is the button of the folder menu.
            keys("Tab", "Tab", "Return", "Home", "Down", "Down", "Return")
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
            # Alt+F works only while a filter is on.
            sleep(0.7)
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
