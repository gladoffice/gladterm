"""Chat shows files that Claude Code sends and pictures that the user adds."""

import base64
import io
import json
import os
import re
import shutil
import subprocess as sp
from contextlib import ExitStack, suppress
from pathlib import Path
from time import sleep
from unittest.mock import patch

from audio_player import PLAYER
from automation import APP, BASH
from chat_recovery import ordinary_service
from cli_screenshot import portal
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
from picture_menu import DEFAULT, FILES, IMAGE, PATH, SAVE
from PIL import Image
from video_player import COLORS, VIDEO, near

CHAT = (20, 110, 922, 690)
# The Editor opens on the left of Chat.
EDITOR, BESIDE = (10, 140, 455, 820), (470, 110, 930, 700)
TABS = (0, 138, 458, 165)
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


def choose(entry):
    """Choose an entry of the open menu with the keyboard."""
    at_rest()
    x("key", *["Down"] * (entry + 1), "Return")


def picture_menu(color, entry, bounds=BESIDE):
    x("mousemove", *middle(color, bounds), "click", 3, "mousemove", 1200, 980)
    choose(entry)


def copied_path():
    path = Path(wait("copied path", lambda: clipboard() != "before" and clipboard()))
    set_clipboard("before")
    return path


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


def sent_video():
    """A video and a file that only has the name of one."""
    files = {"caption": "The demo", "files": ["demo.mkv", "broken.mp4"]}
    call = {"type": "tool_use", "id": "video", "name": "SendUserFile", "input": files}
    result = {"type": "tool_result", "tool_use_id": "video", "content": "ok"}
    return [
        {"type": "assistant", "message": {"role": "assistant", "content": [call]}},
        {"type": "user", "message": {"role": "user", "content": [result]}},
    ]


def second(number, bounds):
    """Where this second of the video is on the screen."""
    left, top, right, bottom = bounds
    image = screen()
    return [
        (i, j)
        for j in range(top, bottom, 4)
        for i in range(left, right, 4)
        if near(image.getpixel((i, j))[:3], COLORS[number])
    ]


def video(home, work, log):
    """A preview of a video plays it, and its menu only shows it."""
    heard = home / "heard"

    def running():
        starts = [line for line in heard.read_text().splitlines() if line[0] == "{"]
        return Path(f"/proc/{json.loads(starts[-1])['pid']}").exists()

    shutil.copy(VIDEO, work / "demo.mkv")
    (work / "broken.mp4").write_bytes(bytes(range(256)) * 9)
    for name in ("demo.mkv", "broken.mp4"):
        os.utime(work / name, (1_700_000_000,) * 2)
    with log.open("a") as file:
        for row in sent_video():
            file.write(json.dumps({"cwd": str(work), **row}) + "\n")
    x("mousemove", 700, 400, "click", "--repeat", 20, 5)
    wait("first picture of the video", lambda: len(second(0, BESIDE)) > 300)
    at_rest()
    capture("chat-video")
    spot = min(second(0, BESIDE))
    left, top = spot[0] + 20, spot[1] + 20
    menu = ("mousemove", left, top, "click", 3, "mousemove", 1200, 980)

    x(*menu)
    at_rest()
    capture("chat-video-menu")
    choose(2)
    assert copied_path() == work / "demo.mkv"
    (home / "opened").unlink()
    x(*menu)
    choose(1)
    wait("default app", (home / "opened").exists)
    assert (home / "opened").read_text().splitlines() == [
        "open",
        str(work / "demo.mkv"),
    ]
    x(*menu)
    choose(0)
    wait("the video in Player", lambda: len(second(0, EDITOR)) > 1000)
    sleep(1)
    assert second(0, EDITOR) and not heard.exists(), "The menu only shows it"

    def play():
        # On a slow runner, a click can be over before the video is ready.
        for _ in range(3):
            click(left, top)
            with suppress(TimeoutError):
                return wait("sound", heard.exists, timeout=5)
        raise TimeoutError("sound")

    # A click plays what is open already, also in place of its bytes.
    click(358, 110)  # Hex
    wait("the bytes", lambda: not second(0, EDITOR))
    play()
    wait("the next second", lambda: len(second(1, EDITOR)) > 1000)
    capture("chat-video-plays")
    click(358, 110)
    wait("the bytes", lambda: len(second(1, EDITOR)) + len(second(2, EDITOR)) < 99)
    click(left, top)
    wait("the video again", lambda: any(len(second(n, EDITOR)) > 999 for n in range(7)))
    other = middle(GREEN, BESIDE)
    click(*other)
    wait("another picture", lambda: shown(GREEN, EDITOR) > 60000)
    wait("silence", lambda: not running())

    def close():
        """Its tab is behind the other picture. The next click loads it again."""
        before = screen().crop(TABS).tobytes()
        click(252, 151)
        wait("closed tab", lambda: screen().crop(TABS).tobytes() != before)
        heard.unlink()

    close()
    play()
    # Going elsewhere right after a click leaves nothing that sounds later.
    click(*other)
    wait("silence", lambda: not running())
    close()
    x("mousemove", left, top, "click", 1, "mousemove", *other, "click", 1)
    wait("another picture", lambda: shown(GREEN, EDITOR) > 60000)
    sleep(2.5)
    assert shown(GREEN, EDITOR) > 60000
    assert not heard.exists() or not running()

    # The keys work as for pictures.
    heard.unlink(missing_ok=True)
    # From the message: heading, Markdown, Copy, two links with Copy, video.
    click(900, 600)
    x("key", "Up", "sleep", 0.3, "key", *["Tab"] * 8, "sleep", 0.5)
    capture("chat-video-keys")
    x("key", "Menu")
    choose(2)
    assert copied_path() == work / "demo.mkv"
    x("key", "Return")
    wait("sound", heard.exists)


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

    tools = home / "tools"
    tools.mkdir()
    (tools / "gio").write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$HOME/opened"\n')
    (tools / "gio").chmod(0o755)
    (tools / "pw-play").write_text(PLAYER)
    (tools / "pw-play").chmod(0o755)
    path = f"{tools}:{os.environ['PATH']}"
    with (
        patch.dict(os.environ, PATH=path),
        window(cli=[APP, "open", "--cd", work, "--", *BASH]),
    ):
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
        # The picture beside it cannot be read, so it has no menu.
        x("mousemove", 1200, 980)
        at_rest()
        before = screen().crop(CHAT).tobytes()
        left, top = middle(PINK, CHAT)
        x("mousemove", left + 176, top, "click", 3, "mousemove", 1200, 980)
        x("sleep", 0.5)
        at_rest()
        assert screen().crop(CHAT).tobytes() == before, "Menu without a picture"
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

        # A new message keeps the pictures, and a picture can come last, also
        # below a table.
        again = conversation(work)[0]
        again["message"]["content"][0]["text"] = "| A | B |\n|---|---|"
        again["message"]["content"][1]["source"]["data"] = base64.b64encode(
            picture(GREEN)
        ).decode()
        with log.open("a") as file:
            file.write(json.dumps(again) + "\n")
        wait("preview of the new message", lambda: shown(GREEN) > 1500)
        at_rest(CHAT)

        # A click opens a preview in the Editor, also of a pasted picture.
        for color, bounds in ((GREEN, CHAT), (ORANGE, BESIDE)):
            if color == ORANGE:
                x("mousemove", 700, 400, "click", 4)
                at_rest()
            click(*middle(color, bounds))
            wait(f"{color} in the Editor", lambda c=color: shown(c, EDITOR) > 60000)
            at_rest()
        capture("chat-pictures-opened")

        # Pictures stay below a group of calls and its changes. Each opens with
        # a click or a key.
        folded = middle(PURPLE, BESIDE)
        before = screen().crop(BESIDE).tobytes()
        # A group with an edit starts open.
        click(folded[0], folded[1] - 150)
        wait("folded group", lambda: screen().crop(BESIDE).tobytes() != before)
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
        # The Menu key opens the menu of this picture. It is the one that the
        # program saw, and nothing is written before the choice.
        set_clipboard("before")
        x("key", "Menu")
        at_rest()
        capture("chat-pictures-menu")
        assert not FILES.exists(), "Nothing is written before the choice"
        choose(PATH)
        seen = copied_path()
        assert seen.parent == FILES and seen.stat().st_mode & 0o777 == 0o600, seen
        with Image.open(seen) as image:
            assert (image.size, image.getpixel((9, 9))[:3]) == ((1280, 800), PURPLE)
        x("key", "Return")
        wait("picture by keyboard", lambda: shown(PURPLE, EDITOR) > 60000)
        at_rest()

        # A file that Claude sent is used itself, a pasted picture gets a file.
        x("mousemove", 700, 400, "click", "--repeat", 20, 5)
        wait(
            "sent and pasted",
            lambda: min(shown(c, BESIDE) for c in (ORANGE, GREEN)) > 999,
        )
        at_rest()
        picture_menu(ORANGE, PATH)
        assert copied_path() == work / "article.png"
        picture_menu(ORANGE, DEFAULT)
        opened = home / "opened"
        wait("default app", opened.exists)
        assert opened.read_text().splitlines() == ["open", str(work / "article.png")]
        assert list(FILES.iterdir()) == [seen]
        picture_menu(GREEN, PATH)
        pasted = copied_path()
        assert set(FILES.iterdir()) == {seen, pasted}
        picture_menu(ORANGE, IMAGE)
        png = ["xclip", "-selection", "clipboard", "-t", "image/png", "-o"]

        def image():
            data = sp.run(png, capture_output=True, timeout=4, check=False).stdout
            return data.startswith(b"\x89PNG") and data

        with Image.open(io.BytesIO(wait("copied image", image))) as copied:
            assert (copied.size, copied.getpixel((9, 9))[:3]) == ((1280, 800), ORANGE)

        # Save as offers the name of each picture.
        saved, calls = home / "portal/mine.png", home / "portal/calls"
        for color, name in [(ORANGE, "article.png"), (GREEN, "Image 4.png")]:
            picture_menu(color, SAVE)
            wait(
                f"saved {name}",
                lambda n=name: calls.exists() and n in calls.read_text(),
            )
            wait(f"picture of {name}", lambda: saved.exists() and saved.read_bytes())
            with Image.open(saved) as image:
                assert image.getpixel((9, 9))[:3] == color, name
            saved.unlink()

        video(home, work, log)
    print("Chat showed the files of Claude and the pictures of the user.")


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with ordinary_service() as api, ExitStack() as programs, patch.dict(os.environ):
        portal(Path.home() / "portal", programs)
        exercise(api)
