"""One real tmux PTY, a disposable workspace and two prompts sent exactly once."""

import argparse
import json
import shutil
import subprocess as sp
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
EMPTY = "› Ask Codex to do anything"
DELTA = "item/agentMessage/delta"


def wait(read, matches, description, timeout=20):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        sample = read()
        if matches(sample):
            return sample
        time.sleep(0.05)
    raise RuntimeError(
        f"没有观察到{description}。检查 CLI 版本、本机模型、端口与原屏。没有重发按键。"
    )


def probe(work, port):
    events = work / "events.jsonl"
    env = {"HOME": str(work), "PATH": "/usr/bin:/bin", "LANG": "C.UTF-8", "TERM": "xterm-256color"}

    def tmux(*args, check=True):
        return sp.run(
            ["tmux", "-S", work / "mux", "-f", "/dev/null", *args],
            env=env,
            cwd=work,
            check=check,
            timeout=8,
            stdout=sp.PIPE,
            text=True,
        ).stdout

    def screen():
        return tmux("capture-pane", "-p")

    def see(text):
        return wait(screen, lambda grid: text in grid, text)

    def history():
        # A writer may have started the next line.
        lines = events.read_bytes().split(b"\n")[:-1]
        records = [json.loads(line) for line in lines]
        if any(row["event"] in ("error", "observer/error") for row in records):
            raise RuntimeError("本机模型或观察程序报错。请检查服务日志、端口与 Node 版本。")
        return records

    def paste(text):
        tmux("set-buffer", text)
        tmux("paste-buffer", "-p", "-d")

    def submit(text):
        see(EMPTY)
        paste(text)
        see("› " + text + "\n")
        time.sleep(0.8)  # Keep a separate Enter out of Codex paste-burst detection.
        start = time.monotonic()
        tmux("send-keys", "Enter")
        return start

    codex = shutil.which("codex")
    node = shutil.which("node")
    key = HERE.parents[1] / "target/inference/api-key"
    if not codex or not node or not key.is_file():
        raise SystemExit("请安装独立版 Codex CLI 和 Node 24，先运行 research/inference/serve.sh。")

    # fmt: off
    tmux(
        "new-session", "-d", "-x", "110", "-y", "35",
        "/usr/bin/python3", "-I", "-B", HERE / "run.py",
        "--codex", codex, "--node", node, "--port", str(port),
        "--key-file", key, "--events", events, "--include-text",
    )
    # fmt: on
    try:
        see("qwen3:0.6b default · /example")
        see(EMPTY)
        paste("草稿 A中😀\nline two")
        see("› 草稿 A中😀\n  line two\n")
        tmux("resize-window", "-x", "55", "-y", "20")
        wait(
            screen, lambda grid: len(grid.splitlines()) == 20 and "line two" in grid, "缩窄后的草稿"
        )
        tmux("send-keys", "BSpace")
        see("› 草稿 A中😀\n  line tw\n")
        tmux("resize-window", "-x", "110", "-y", "35")
        wait(
            screen, lambda grid: len(grid.splitlines()) == 35 and "line tw" in grid, "放大后的草稿"
        )
        tmux("send-keys", "C-c")
        assert "草稿" not in see(EMPTY)
        assert not history(), "草稿尚未提交，不应有模型事件"
        print(
            "草稿 · 两行中文与 emoji，110×35 → 55×20 → 110×35，删除一字后清空，0 事件", flush=True
        )

        started = submit("Name three colors in one short sentence. /no_think")
        wait(history, lambda rows: any(r["event"] == DELTA for r in rows), "第一批助手文本", 240)
        first = time.monotonic()
        rows = wait(
            history, lambda rows: any(r["event"] == "turn/completed" for r in rows), "首轮结束", 120
        )
        finish = time.monotonic()
        assert [r["status"] for r in rows if r["event"] == "turn/completed"] == ["completed"]
        (final,) = [
            r for r in rows if r["event"] == "item/completed" and r["item"] == "agentMessage"
        ]
        deltas = [r["text"] for r in rows if r["event"] == DELTA]
        assert len(deltas) > 1 and "".join(deltas) == final["text"]
        see("• " + final["text"])
        print(
            f"问答 · {len(deltas)} 批，{final['bytes']} B，首批 {first - started:.2f} s，"
            f"结束 {finish - started:.2f} s，原屏与增量及完整消息相同",
            flush=True,
        )

        offset = len(rows)
        submit("Count from one to two hundred in English, one per line. /no_think")
        wait(
            history,
            lambda h: sum(r["event"] == DELTA for r in h[offset:]) >= 8,
            "第二轮流式输出",
            240,
        )
        see("esc to interrupt")
        cancel = time.monotonic()
        tmux("send-keys", "Escape")
        see("Conversation interrupted")
        rows = wait(
            history, lambda h: any(r["event"] == "turn/completed" for r in h[offset:]), "中断通知"
        )[offset:]
        assert [r["status"] for r in rows if r["event"] == "turn/started"] == ["inProgress"]
        assert [r["status"] for r in rows if r["event"] == "turn/completed"] == ["interrupted"]
        print(
            f"中断 · {sum(r['event'] == DELTA for r in rows)} 批，"
            f"Esc 至原屏和事件均中断 {(time.monotonic() - cancel) * 1000:.0f} ms"
        )
        tmux("send-keys", "C-d")
    finally:
        tmux("kill-server", check=False)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("port", type=int)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as directory:
        probe(Path(directory), args.port)
