"""Do daily work by keyboard with the real Orca, and check what it says.

Orca speaks to a stand-in for Speech Dispatcher that makes no sound and keeps
every sentence. The whole transcript goes to native-ui/target/orca-speech.txt.
GLADTERM_ORCA names the folder that has Orca's usr/bin/orca, for an Orca that is
unpacked and not installed. Like screen_reader.py, everything runs on a private
D-Bus and X display."""

import html
import os
import re
import socket
import subprocess as sp
import sys
import threading
from contextlib import contextmanager
from pathlib import Path
from time import monotonic, sleep

import gi
from accessibility import accessibility_bus
from crash import shell, window
from flow import CLI, return_to_main, settings_window, wait, x
from hosts import local_service
from screen_reader import AGENT, SECRET, drain, find, focused, nodes, settled, text
from workspace import send

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

ORCA = Path(os.environ.get("GLADTERM_ORCA") or "/")
# What the speechd client wants to know. Anything else gets a plain OK.
ANSWERS = {
    "HISTORY GET CLIENT_ID": ("1",),
    "GET LANGUAGE": ("en",),
    "GET OUTPUT_MODULE": ("silent",),
    "GET PUNCTUATION": ("some",),
    "GET ": ("0",),
    "LIST OUTPUT_MODULES": ("silent",),
    "LIST SYNTHESIS_VOICES": ("silent\ten\tnone",),
}


class Voice:
    """Speech Dispatcher's protocol, as far as Orca uses it."""

    def __init__(self, path, transcript):
        self.said = []
        self.transcript = transcript
        self.server = socket.socket(socket.AF_UNIX)
        self.server.bind(str(path))
        self.server.listen()
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        while True:
            client, _ = self.server.accept()
            threading.Thread(target=self.talk, args=(client,), daemon=True).start()

    def talk(self, client):
        def reply(*lines):
            *data, last = lines
            out = [f"225-{line}" for line in data] + [f"225 {last}"]
            client.sendall("".join(f"{line}\r\n" for line in out).encode())

        with client, client.makefile("r", encoding="utf-8", newline="\r\n") as lines:
            for line in lines:
                line = line.rstrip("\r\n")
                command, _, rest = line.partition(" ")
                if command == "SPEAK":
                    reply("OK RECEIVING DATA")
                    parts = []
                    while (part := next(lines, ".\r\n")) != ".\r\n":
                        # The client doubles a dot at the start of a line.
                        parts.append(part.removeprefix("."))
                    self.say(re.sub(r"<[^>]*>", "", "".join(parts)))
                    reply("1", "OK MESSAGE QUEUED")
                elif command in ("CHAR", "KEY"):
                    self.say(rest)
                    reply("1", "OK MESSAGE QUEUED")
                else:
                    if command in ("CANCEL", "STOP"):
                        self.note("  (silence)")
                    known = (v for k, v in ANSWERS.items() if line.startswith(k))
                    reply(*next(known, ()), "OK")

    def note(self, line):
        self.transcript.write(line + "\n")

    def say(self, words):
        words = " ".join(html.unescape(words).split())
        if words:
            self.said.append(words)
            self.note(f"  {words}")


@contextmanager
def orca():
    """The voice of an Orca that belongs to this test alone."""
    program = ORCA / "usr/bin/orca"
    if not program.exists():
        sys.exit(f"{program} is missing. Install Orca or set GLADTERM_ORCA.")
    home = Path.home()
    schemas = home / "schemas"
    schemas.mkdir()
    source = ORCA / "usr/share/glib-2.0/schemas"
    if ORCA != Path("/"):
        sp.check_call(["glib-compile-schemas", f"--targetdir={schemas}", source])
    libraries = next(ORCA.glob("usr/lib/*-linux-gnu*"))
    env = os.environ | {
        "SPEECHD_ADDRESS": f"unix_socket:{home / 'voice'}",
        # Never start the real one.
        "SPEECHD_CMD": "/bin/false",
        "PYTHONPATH": str(ORCA / "usr/lib/python3/dist-packages"),
        "LD_LIBRARY_PATH": str(libraries),
        "GI_TYPELIB_PATH": str(libraries / "girepository-1.0"),
        "GSETTINGS_SCHEMA_DIR": str(schemas),
    }
    if ORCA == Path("/"):
        for name in (
            "PYTHONPATH",
            "LD_LIBRARY_PATH",
            "GI_TYPELIB_PATH",
            "GSETTINGS_SCHEMA_DIR",
        ):
            env.pop(name, None)
    with (
        Path("native-ui/target/orca-speech.txt").open("w", buffering=1) as transcript,
        Path("native-ui/target/orca-output.txt").open("w") as output,
    ):
        voice = Voice(home / "voice", transcript)
        with sp.Popen(
            ["/usr/bin/python3", program], env=env, stdout=output, stderr=output
        ) as child:
            try:
                wait("Orca to speak", lambda: voice.said, timeout=30)
                yield voice
            finally:
                # Orca can wait for a speech server that is gone.
                child.terminate()
                try:
                    child.wait(10)
                except sp.TimeoutExpired:
                    child.kill()


def focus():
    """The object with the keyboard. Only the active window has one."""
    return next((node for node in nodes() if focused(node)), None)


class Listener:
    def __init__(self, voice):
        self.voice = voice

    def step(self, title, act, *expected, quiet=0.7):
        """Act, wait for each expected text and return all that was said."""
        self.voice.note(f"\n{title}")
        start = len(self.voice.said)
        act()

        def said():
            drain()
            return self.voice.said[start:]

        for words in expected:
            wait(
                f"“{words}” after: {title}",
                lambda words=words: any(words in line for line in said()),
            )
        settled(quiet)
        lines = said()
        for words in expected:
            # A short word can also be part of another sentence.
            count = lines.count(words)
            assert count < 2, f"{title}: said {count} times: {words}"
        return lines

    def press(self, title, *keys, expected=()):
        return self.step(title, lambda: x("key", *keys), *expected)

    def walk(self, page, limit=120):
        """Tab through a page. Each stop speaks, and the first one comes again."""
        first, last = None, "the start"
        for number in range(1, limit):
            said = self.press(f"{page}: Tab {number}", "Tab")
            assert said, f"{page}: silent after {last}"
            # Two controls can have the same words.
            stop = wait(f"{page}: a focus", focus)
            if stop == first:
                return
            first, last = first or stop, said
        raise AssertionError(f"{page}: Tab never came back, at last {last}")


def terminals(listen):
    settled(1)
    # The result differs from the command, which Orca can read as well.
    said = listen.step("Run a command", lambda: send("echo $((40+2))"), "42")
    assert sum("42" in line for line in said) == 1, said
    # Nor does this command have the word that it prints.
    long = "seq 1 200000; echo fin''ished"
    said = listen.step("Run a long command", lambda: send(long), "finished", quiet=2)
    assert sum(map(len, said)) < 6000, "Orca reads the whole flood"

    send("sleep 3; echo words of a hidden tab")
    said = listen.press("Open a tab", "ctrl+shift+t", expected=["PTY 2"])
    said += listen.step("Wait for the hidden tab", lambda: sleep(4))
    assert not any("hidden" in line for line in said), said
    listen.press("Back to the first tab", "ctrl+Tab", expected=["PTY 1"])

    def password():
        send("read -sp Word: word; echo ${#word}")
        wait("password", lambda: find(Atspi.Role.PASSWORD_TEXT))

    listen.step("Ask for a password", password)
    said = listen.step("Type a password", lambda: x("type", SECRET))
    # Orca can speak keys one by one.
    assert SECRET not in "".join(said).replace(" ", ""), said
    listen.press("Send the password", "Return", expected=[str(len(SECRET))])


def palette(listen):
    main = x("getwindowfocus")

    def open_palette():
        x("key", "ctrl+shift+p")
        settings_window(main, "GladTerm · Command palette")

    listen.step("Open the palette", open_palette)

    def hold():
        x("key", "--delay", "30", "--repeat", "12", "Down")

    listen.step("Hold Down in the palette", hold)

    def current():
        # The row that Orca should have said last.
        rows = find(Atspi.Role.LIST_BOX)
        for i in range(rows.get_child_count()):
            row = rows.get_child_at_index(i)
            if row and row.get_state_set().contains(Atspi.StateType.SELECTED):
                return row.get_name()
        return None

    row = wait("selected row", current)
    assert listen.voice.said[-1].startswith(row), (row, listen.voice.said[-5:])
    listen.step("Find a command", lambda: x("type", "split right"), "Split right")
    x("key", "Return")
    return_to_main(main)
    settled()
    listen.press("Open the Tools menu", "ctrl+shift+j", expected=["Screenshot"])
    listen.press("Go down in the menu", "Down", expected=["Pick a color"])
    x("key", "Escape")


def docks(listen):
    folder = Path.home() / "work"
    folder.mkdir()
    for name in ("apple.txt", "banana.txt"):
        (folder / name).write_text(name)
    x("key", "ctrl+shift+b", "ctrl+l")
    x("type", str(folder))
    x("key", "Return", "ctrl+shift+b")
    wait("files", lambda: find(Atspi.Role.TREE_ITEM, "banana.txt"))
    x("key", "Home")
    listen.press("Next file", "Down", expected=["banana.txt"])
    listen.press("Previous file", "Up", expected=["apple.txt"])
    x("key", "Escape")
    wait("terminal", lambda: focused(find(Atspi.Role.TERMINAL)))

    sp.check_call([CLI[0], "editor", "show", "--focus"])
    settled()
    listen.step("Write in the editor", lambda: x("type", "draft"))
    listen.press(
        "Close a file with unsaved text", "ctrl+shift+w", expected=["Save changes to"]
    )
    listen.press("Another answer", "Left", expected=["Don’t save"])
    x("key", "Return")
    wait("question closed", lambda: find(Atspi.Role.DIALOG) is None)


def settings(listen):
    main = x("getwindowfocus")

    def open_settings():
        x("key", "ctrl+comma")
        settings_window(main, "GladTerm · Settings")

    listen.step("Open Settings", open_settings, "Settings")
    for page in "1234567890":
        said = listen.press(f"Settings page {page}", f"ctrl+{page}")
        assert said, f"Nothing said on page {page}"
        listen.walk(f"Settings page {page}")
    x("key", "Escape")
    return_to_main(main)


def chat(listen):
    main = x("getwindowfocus")
    entry = wait("composer", lambda: find(Atspi.Role.ENTRY), timeout=50)
    wait("Chat ready", lambda: find(Atspi.Role.BUTTON, "Send"), timeout=50)
    settled(1)
    question = "Tool permission requested"

    def ask():
        send("first")
        wait("card", lambda: find(Atspi.Role.ALERT, question), timeout=30)

    said = listen.step("Ask in Chat", ask, question)
    assert not any("word3" in line for line in said), "Orca reads the stream"
    listen.press("Go to the question", "ctrl+alt+g", expected=["Reject"])
    said = listen.press("Reject", "Return", expected=["word39"])
    assert sum("word39" in line for line in said) == 1, said

    Atspi.Component.grab_focus(entry)
    wait("composer again", lambda: focused(entry))

    def leave():
        send("second")
        wait("sent", lambda: text(entry) == "")
        x("key", "ctrl+comma")
        settings_window(main, "GladTerm · Settings")
        wait("card", lambda: find(Atspi.Role.ALERT, question), timeout=30)

    said = listen.step("Go to Settings meanwhile", leave)
    assert not any(question in line or "make check" in line for line in said), said

    def back():
        x("key", "Escape")
        return_to_main(main)

    listen.step("Come back", back, question)


if __name__ == "__main__":
    bus = accessibility_bus()
    Atspi.init()
    began = monotonic()
    try:
        with orca() as voice, local_service() as api:
            listen = Listener(voice)
            if "--chat" in sys.argv:
                cli = [CLI[0], "run", "python3", "--acp", "--", "-c", AGENT]
                with window(cli=cli):
                    chat(listen)
            else:
                shell(api)
                with window(cli=CLI[:1]):
                    terminals(listen)
                    palette(listen)
                    docks(listen)
                    settings(listen)
    finally:
        Atspi.exit()
        bus.down()
    print(f"Orca said {len(voice.said)} sentences in {monotonic() - began:.0f} s.")
