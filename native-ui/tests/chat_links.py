"""Open and copy real Chat links, including file positions, on a private display."""

import os
from pathlib import Path

import classic
from crash import window
from editor import clipboard, keys
from file_browser import copy_path
from flow import CLI, ROOT, click, count, drag, screen, wait
from hosts import local_service
from workspace import send

from tests.opencode_acp import ready
from tests.test_acp import RPC

URL = "https://example.test/help?q=1#ref"
REFERENCE = "src/main.rs:2:5"
CODE = "let test = 123;"
REPLY = f"{URL}\n\n{REFERENCE}\n\n./src/\n\n```rust\n{CODE}\n```\n\nbackup.zip"


def agent(reply):
    return (
        RPC
        + f"""
send(id=read()["id"], result={{"sessionId": "active"}})
turn = read()
assert turn["method"] == "session/prompt"
send(method="session/update", params={{"sessionId": "active", "update": {{
    "sessionUpdate": "agent_message_chunk",
    "content": {{"type": "text", "text": {reply!r}}}
}}}})
send(id=turn["id"], result={{"stopReason":"end_turn"}})
read()
"""
    )


def exercise():
    home = Path.home()
    project = home / "example"
    source = project / "src/main.rs"
    source.parent.mkdir(parents=True)
    source.write_text("fn main() {\n    let x = 1;\n}\n")
    (project / "backup.zip").write_bytes(b"not listed")
    # Record the system browser handoff without starting a browser.
    opener = home / "xdg-open"
    opener.write_text('#!/bin/sh\necho "$1" > "$HOME/browser"\n')
    opener.chmod(0o700)
    os.environ["PATH"] = f"{home}:{os.environ['PATH']}"
    cli = [CLI[0], "run", "python3", "--acp", "--cd", project, "--", "-c", agent(REPLY)]
    with local_service(), window(cli=cli):
        wait("Chat open", ready)
        send("show links")
        wait("code header", lambda: count((32, 44, 60), (400, 180, 401, 610)) > 12)
        image = screen()
        if os.getenv("GLADTERM_CAPTURE"):
            image.save(ROOT / "native-ui/target/chat-links.png")
        header = [
            y for y in range(180, 610) if image.getpixel((400, y)) == (32, 44, 60)
        ]
        y = (header[0] + header[-1]) // 2
        icon = image.crop((882, header[0], 903, header[-1] + 1)).getchannel("G")
        _, top, _, bottom = icon.point(lambda v: 255 if v > 115 else 0).getbbox()
        assert abs(top - (icon.height - bottom)) <= 2, (top, icon.height - bottom)
        click(892, y)
        wait("copy code without fence", lambda: clipboard() == CODE)
        click(272, 254)
        wait("copy displayed URL", lambda: clipboard() == URL)
        click(148, 289)
        wait("copy reference including position", lambda: clipboard() == REFERENCE)
        opened = home / "browser"
        drag(52, 253, 176, 253)
        keys("ctrl+c")
        wait("copied part of the URL", lambda: "example" in clipboard())
        assert not opened.exists()
        # Selected text brings the Quote button to the input box.
        selected = clipboard()
        click(108, 775)
        keys("ctrl+a", "ctrl+c")
        wait("quoted text", lambda: clipboard() == f"> {selected}\n")
        keys("BackSpace")
        click(78, 253)
        wait("default browser received the URL", opened.is_file)
        assert opened.read_text().strip() == URL
        click(55, 324)
        wait(
            "directory in Files only",
            lambda: count(classic.CONTROL, (10, 91, 190, 112)) > 700,
        )
        assert not count(classic.CURRENT_LINE, (790, 135, 940, 204))
        click(146, 142)
        keys("ctrl+a", "ctrl+c")
        wait(
            "directory resolved from the agent",
            lambda: clipboard() == str(source.parent),
        )
        if os.getenv("GLADTERM_CAPTURE"):
            screen().save(ROOT / "native-ui/target/chat-links-folder.png")
        keys("Escape")  # The folder menu of the path covers the links.
        click(320, 289)
        wait(
            "editor on line two",
            lambda: screen().getpixel((929, 173)) == classic.CURRENT_LINE,
        )
        keys("shift+End", "ctrl+c")
        wait("editor at line two, column five", lambda: clipboard() == "let x = 1;")
        wait(
            "file selected", lambda: count(classic.SELECTED, (3, 167, 248, 188)) > 2500
        )
        copy_path(0, source)
        # An archive is selected in Files. Editor has no Alt+C for names.
        image = screen()
        underline = []
        for y in range(header[-1], 610):
            for x in range(255, 600):
                red, _, blue = image.getpixel((x, y))
                if blue > 180 and blue - red > 80:
                    underline.append((x, y))
        x, y = underline[-1]
        click(x - 10, y - 5)

        def archive_selected():
            keys("alt+c")
            return clipboard() == "backup.zip"

        wait("archive selected in Files", archive_selected)


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    exercise()
