"""Neutral blocks of made-up transcripts, and a plan of the files that use them."""

import base64
import json
import random
import uuid
from pathlib import Path

BLOCK = 256 * 1024
NEEDLE = "needle-00000000-00000000"
ENGLISH = """add align archive border branch build cache change check clean click close color
column commit config copy cursor default delay editor error event export field file filter
focus folder font format frame grid handle header icon image import index input key label
layout limit line list load margin menu merge message mode module move name notice open
option order output panel parser path pattern please process project prompt query queue
range read refactor release remove rename report request reset result retry return review
row save scale screen scroll search select server session setting shell shortcut show size
socket sort split start state status step stop style switch tab table task terminal test
text theme thread time title toolbar type update value view wait width window word write"""
WORDS = ENGLISH.split()
CHINESE = [
    "请修复窗口缩放后的光标偏移",
    "搜索结果应该按时间排序",
    "输入法的候选框位置不对",
    "把这个函数拆成两个更小的函数",
    "先运行测试再提交",
    "这个改动会不会影响旧的配置文件",
    "已经完成并且检查了边界情况",
    "日志太大时读取很慢",
    "关闭标签页以后内存没有释放",
    "请解释为什么需要这个锁",
]


class Agent:
    """How one program writes its lines."""

    def __init__(self, seed):
        self.random = random.Random(seed)
        # Long results are slices of one text, which is quick and looks alike.
        lines = [
            f"{n:6}  let {self.words(1)} = {self.words(1)}({self.words(2)}); // {self.words(5)}"
            for n in range(60_000)
        ]
        self.code = "\n".join(lines)
        self.picture = base64.b64encode(self.random.randbytes(300_000)).decode()

    def words(self, count):
        return " ".join(self.random.choices(WORDS, k=count))

    def said(self, long):
        """Mostly English, and Chinese in every third text."""
        parts = []
        for _ in range(self.random.randint(1, 14 if long else 5)):
            if self.random.random() < 1 / 3:
                parts.append(self.random.choice(CHINESE) + "。")
            else:
                parts.append(self.words(self.random.randint(5, 25)) + ".")
        return "\n".join(parts)

    def output(self):
        size = int(self.random.lognormvariate(8.6, 1.1))
        start = self.random.randrange(len(self.code) - 100_000)
        return self.code[start : start + min(size, 90_000)]

    def path(self):
        return f"src/{self.random.choice(WORDS)}/{self.random.choice(WORDS)}.rs"


class Claude(Agent):
    name = "claude"
    folder = None

    def row(self, role, *content, **fields):
        return {
            "type": role,
            "cwd": self.folder,
            "message": {"role": role, "content": list(content)},
            **fields,
        }

    def user(self, text):
        return self.row("user", {"type": "text", "text": text})

    def turn(self):
        yield self.user(self.said(long=False))
        for _ in range(self.random.randint(1, 6)):
            key = f"toolu_{self.random.getrandbits(64):x}"
            name, arguments = "Bash", {"command": self.words(6)}
            if self.random.random() < 0.3:
                name = "Edit"
                arguments = {
                    "file_path": self.path(),
                    "new_string": self.output()[:2000],
                }
            tool = {"type": "tool_use", "id": key, "name": name, "input": arguments}
            yield self.row(
                "assistant", {"type": "thinking", "thinking": self.words(60)}
            )
            yield self.row("assistant", tool)
            result = self.output()
            if self.random.random() < 0.02:
                result = [{"type": "image", "source": {"data": self.picture[:150_000]}}]
            block = {"type": "tool_result", "tool_use_id": key, "content": result}
            yield self.row(
                "user", block, toolUseResult={"stdout": self.output()[:3000]}
            )
        yield self.row("assistant", {"type": "text", "text": self.said(long=True)})

    def filler(self, text):
        return self.row("user", {"type": "tool_result", "content": text})

    def head(self):
        return []


class Codex(Agent):
    name = "codex"
    folder = "/work/scale"

    @staticmethod
    def item(**payload):
        return {"type": "response_item", "payload": payload}

    def message(self, role, text):
        kind = "input_text" if role == "user" else "output_text"
        return self.item(
            type="message", role=role, content=[{"type": kind, "text": text}]
        )

    def user(self, text):
        return self.message("user", text)

    def turn(self):
        text = self.said(long=False)
        yield self.user(text)
        yield {
            "type": "event_msg",
            "payload": {"type": "user_message", "message": text},
        }
        for _ in range(self.random.randint(1, 6)):
            secret = self.picture[: self.random.randint(500, 4000)]
            yield self.item(type="reasoning", summary=[], encrypted_content=secret)
            if self.random.random() < 0.3:
                patch = f"*** Begin Patch\n*** Update File: {self.path()}\n{self.output()[:2000]}"
                yield self.item(
                    type="custom_tool_call", name="apply_patch", input=patch
                )
            else:
                arguments = json.dumps({"cmd": self.words(6)})
                yield self.item(
                    type="function_call", name="exec_command", arguments=arguments
                )
            yield self.item(type="function_call_output", output=self.output())
        text = self.said(long=True)
        yield self.message("assistant", text)
        yield {
            "type": "event_msg",
            "payload": {"type": "agent_message", "message": text},
        }

    def filler(self, text):
        return self.item(type="function_call_output", output=text)

    def head(self):
        payload = {"id": str(uuid.UUID(int=0)), "cwd": self.folder, "source": "cli"}
        return [{"type": "session_meta", "payload": payload}]


def encode(row):
    return json.dumps(row, ensure_ascii=False).encode() + b"\n"


def block(agent, number):
    agent.folder = (
        f"/work/scale/p{number % 20:02d}" if isinstance(agent, Claude) else agent.folder
    )
    rows = [encode(row) for row in (agent.head() if number == 0 else [])]
    # Every block but the first needs it in the same place.
    folder, agent.folder = agent.folder, "/work/scale/p00"
    rows.append(encode(agent.user(f"{NEEDLE}-{agent.name} {agent.said(long=False)}")))
    agent.folder = folder
    used = sum(map(len, rows))
    spare = len(encode(agent.filler("")))
    full = False
    while not full:
        for row in agent.turn():
            line = encode(row)
            if number % 100 == 99 and agent.random.random() < 0.05:
                line = (
                    line[: len(line) // 2].rstrip(b"\n") + b"\n"
                )  # Cut off by a crash.
            if number % 200 == 98 and agent.random.random() < 0.05:
                line = line[:40] + b"\xff\xfe" + line[42:]
            if used + len(line) > BLOCK - spare:
                full = True
                break
            rows.append(line)
            used += len(line)
    # Only ASCII, so that one character is one byte.
    rows.append(encode(agent.filler("=" * (BLOCK - spare - used))))
    data = b"".join(rows)
    assert len(data) == BLOCK
    return data


def write_pool(path, kind, blocks):
    agent = kind(seed=path.name)
    with path.open("xb") as file:
        for number in range(blocks):
            file.write(block(agent, number))


def plan(seed, count, total, huge, now, name):
    """Sizes of `count` files with `total` bytes, most of them small. `huge` has
    the sizes of single large ones. Returns rows for transcript_fs."""
    rng = random.Random(seed)
    large = [size // BLOCK for size in huge]
    weights = [rng.lognormvariate(0, 1.8) for _ in range(count - len(large))]
    scale = (total // BLOCK - sum(large) - len(weights)) / sum(weights)
    assert scale > 0, "The huge files leave no room for the others"
    sizes = [1 + int(weight * scale) for weight in weights]
    # Rounding left some blocks over.
    for i in range(total // BLOCK - sum(large) - sum(sizes)):
        sizes[i] += 1
    rng.shuffle(sizes)
    # One huge conversation is among the latest, as in long projects.
    for i, size in enumerate(large):
        sizes.insert(5 if i == 0 else rng.randrange(len(sizes)), size)
    day = 24 * 3600
    ages = sorted(3600 + 540 * day * rng.random() ** 2 for _ in sizes)
    rows = []
    for i, (size, age) in enumerate(zip(sizes, ages, strict=True)):
        # Some records are larger than what GladTerm reads.
        oversized = 48 if i % 500 == 250 and size > 60 else 0
        key = uuid.UUID(int=rng.getrandbits(128), version=4)
        rows.append((name(key), size, int(now - age), oversized))
    return sorted(rows)


def write_plan(path: Path, rows):
    path.write_text("".join(" ".join(map(str, row)) + "\n" for row in rows))
