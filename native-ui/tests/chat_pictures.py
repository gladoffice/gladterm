"""Chat shows files that Claude Code sends and pictures that the user adds."""

import base64
import io
import json
import os
import re
import shutil
from pathlib import Path

from automation import APP, BASH
from chat_recovery import ordinary_service
from crash import window
from editor import clipboard, set_clipboard
from flow import (
    CHAT_X,
    at_rest,
    capture,
    chat_active,
    click,
    count,
    screen,
    terminal_selected,
    wait,
    x,
)
from long_chat import PTY
from PIL import Image

CHAT = (20, 110, 922, 690)
# The Editor opens on the left of Chat.
EDITOR, BESIDE = (10, 140, 455, 820), (470, 110, 930, 700)
# The small previews are scaled, so look for plain colors.
BLUE, ORANGE, GREEN = (30, 90, 220), (230, 120, 30), (20, 160, 90)
PINK, PURPLE = (220, 40, 160), (130, 60, 200)
CAPTION = "内容管理：文章列表、写文章"
SESSION = "c00"


def picture(color, size=(1280, 800)):
    file = io.BytesIO()
    Image.new("RGB", size, color).save(file, "PNG")
    return file.getvalue()


def shown(color, bounds=CHAT):
    return count(color, bounds)


def middle(color, bounds):
    left, top, right, bottom = bounds
    image = screen()
    found = [
        (i, j)
        for j in range(top, bottom, 4)
        for i in range(left, right, 4)
        if image.getpixel((i, j)) == color
    ]
    return found[len(found) // 2]


def select(start, end):
    set_clipboard("before")
    x("mousemove", *start, "sleep", 0.3, "mousedown", 1, "sleep", 0.2)
    x("mousemove", *end, "sleep", 0.3, "mouseup", 1, "sleep", 0.3, "key", "ctrl+c")
    return wait("copied text", lambda: clipboard() != "before" and clipboard())


def conversation(work):
    """Rows as Claude Code 2.1.358 writes them."""

    def text(words):
        return {"type": "text", "text": words}

    def pasted(data):
        source = {
            "type": "base64",
            "media_type": "image/png",
            "data": base64.b64encode(data).decode(),
        }
        return {"type": "image", "source": source}

    def user(content, **more):
        return {"type": "user", "message": {"role": "user", "content": content}, **more}

    def claude(*content):
        return {
            "type": "assistant",
            "cwd": str(work),
            "message": {"role": "assistant", "content": list(content)},
        }

    broken = picture(PINK)[:60]
    return [
        user(
            [
                text("看看[Image #4]和[Image #5]\n能做吗？"),
                pasted(picture(PINK, (400, 900))),
                pasted(broken),
            ],
            imagePasteIds=[4, 5],
        ),
        claude(
            {
                "type": "tool_use",
                "id": "send",
                "name": "SendUserFile",
                "input": {
                    "caption": CAPTION,
                    "files": [
                        "list.png",
                        str(work / "article.png"),
                        "gone.png",
                        "notes.txt",
                    ],
                    "status": "normal",
                    "display": "render",
                },
            }
        ),
        user([{"type": "tool_result", "tool_use_id": "send", "content": "ok"}]),
        claude(
            {
                "type": "tool_use",
                "id": "read",
                "name": "Read",
                "input": {"file_path": str(work / "seen.png")},
            }
        ),
        user(
            [
                {
                    "type": "tool_result",
                    "tool_use_id": "read",
                    "content": [pasted(picture(PURPLE))],
                }
            ]
        ),
        claude(
            {
                "type": "tool_use",
                "id": "edit",
                "name": "Edit",
                "input": {
                    "file_path": str(work / "notes.txt"),
                    "old_string": "old",
                    "new_string": "new",
                },
            }
        ),
        user([{"type": "tool_result", "tool_use_id": "edit", "content": "ok"}]),
        claude(text("**做好了。**\n现在能连接。")),
    ]


def exercise(api):
    home = Path.home()
    work = home / "pictures"
    work.mkdir()
    shutil.copy("/usr/bin/python3", home / "claude")
    (work / "agent.py").write_text(PTY)
    (work / "list.png").write_bytes(picture(BLUE))
    (work / "article.png").write_bytes(picture(ORANGE))
    # The program saw another picture in this file than it holds now.
    (work / "seen.png").write_bytes(picture(GREEN))
    (work / "notes.txt").write_text("note\n" * 500)
    for name in ("list.png", "article.png", "seen.png"):
        # A file that just changed waits for the program that writes it.
        os.utime(work / name, (1_700_000_000,) * 2)
    claude = home / ".claude"
    project = claude / "projects" / re.sub("[^A-Za-z0-9]", "-", str(work))
    for folder in (project, claude / "sessions"):
        folder.mkdir(parents=True)
    log = project / f"{SESSION}.jsonl"
    rows = conversation(work)
    log.write_text("".join(json.dumps(row) + "\n" for row in rows))

    def foreground():
        target = api.call("foreground", id=1).get("target")
        return target and target["program"] == "claude" and target["group"]

    with window(cli=[APP, "open", "--cd", work, "--", *BASH]):
        x("type", "exec ~/claude -I agent.py")
        x("key", "Return")
        pid = wait("the program", foreground)
        start = Path(f"/proc/{pid}/stat").read_text().rpartition(")")[2].split()[19]
        advert = {
            "pid": pid,
            "procStart": start,
            "sessionId": SESSION,
            "cwd": str(work),
            "status": "idle",
        }
        (claude / "sessions" / f"{pid}.json").write_text(json.dumps(advert))
        wait("Chat offered for it", terminal_selected)
        click(CHAT_X, 26)
        wait("Chat", chat_active)
        for color in (BLUE, ORANGE, PURPLE):
            wait(f"preview {color}", lambda c=color: shown(c) > 1500)
        at_rest(CHAT)
        capture("chat-pictures-sent")
        x("mousemove", 500, 400, "click", "--repeat", 20, 4)
        wait("pasted picture", lambda: shown(PINK) > 1500)
        at_rest(CHAT)
        capture("chat-pictures-pasted")
        # The caption and the paths are text of the message.
        copied = select((530, 181), (400, 538))
        assert "[Image #4]和[Image #5]\n能做吗？" in copied, copied
        for name in (
            CAPTION,
            "list.png (4.",
            "article.png (4.",
            "gone.png\n",
            "notes.txt (2.4 KiB)",
        ):
            assert name in copied, (name, copied)
        x("key", "Escape")
        x("click", "--repeat", 20, 5)
        wait("end of the conversation", lambda: not shown(PINK))
        at_rest(CHAT)
        # Single line breaks stay, as in the program.
        copied = select((40, 647), (140, 674))
        assert copied == "做好了。\n现在能连接。", copied
        x("key", "Escape")

        # A new message keeps the pictures, and a picture can come last.
        again = conversation(work)[0]
        again["message"]["content"][1]["source"]["data"] = base64.b64encode(
            picture(GREEN)
        ).decode()
        with log.open("a") as file:
            file.write(json.dumps(again) + "\n")
        wait("preview of the new message", lambda: shown(GREEN) > 1500)
        at_rest(CHAT)

        # A click opens a preview in the Editor, also of a pasted picture.
        for color, bounds in ((GREEN, CHAT), (ORANGE, BESIDE)):
            click(*middle(color, bounds))
            wait(f"{color} in the Editor", lambda c=color: shown(c, EDITOR) > 60000)
            at_rest()
        capture("chat-pictures-opened")

        # Pictures stay below a group of calls and its changes. Each opens with
        # a click or a key.
        folded = middle(PURPLE, BESIDE)
        before = screen().crop(BESIDE).tobytes()
        click(folded[0], folded[1] - 78)
        wait("open group", lambda: screen().crop(BESIDE).tobytes() != before)
        at_rest()
        capture("chat-pictures-group")
        click(*middle(PURPLE, BESIDE))
        wait("seen picture", lambda: shown(PURPLE, EDITOR) > 60000)
        at_rest()

        # A pasted picture has no file that stays, so Save asks for one.
        x("mousemove", 700, 400, "click", "--repeat", 20, 5)
        wait("last message", lambda: shown(GREEN, BESIDE) > 1500)
        at_rest()
        click(*middle(GREEN, BESIDE))
        wait("pasted picture", lambda: shown(GREEN, EDITOR) > 60000)
        at_rest()
        click(296, 842)  # Pencil
        at_rest()
        capture("chat-pictures-edit")
        x("mousemove", 150, 450, "mousedown", 1, "sleep", 0.2)
        x("mousemove", 300, 520, "sleep", 0.2, "mouseup", 1)
        x("sleep", 0.5, "key", "ctrl+s", "sleep", 1)
        capture("chat-pictures-save")
        x("key", "Return")
        wait("saved copy", lambda: list(home.rglob("Image 4-edited.png")))
        [copy] = home.rglob("Image 4-edited.png")
        assert "gladterm-pictures-" not in str(copy), copy
        at_rest()

        # From the last message to the group: heading, Copy, changes, picture.
        click(700, 755)
        x("key", "ctrl+shift+e", "sleep", 0.5, "key", "Up", "Up", "sleep", 0.3)
        x("key", "Tab", "Tab", "Tab", "Tab", "sleep", 0.5)
        capture("chat-pictures-keys")
        x("key", "Return")
        wait("picture by keyboard", lambda: shown(PURPLE, EDITOR) > 60000)
    print("Chat showed the files of Claude and the pictures of the user.")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with ordinary_service() as api:
        exercise(api)
