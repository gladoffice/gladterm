"""Answer the dialogs of a local stand-in for Claude Code with forms in Chat."""

import json
import os
import re
import shutil
import signal
import subprocess as sp
import threading
from contextlib import contextmanager
from pathlib import Path
from random import uniform
from time import monotonic, sleep

import classic
from automation import APP, BASH
from builtin_views import text_at
from chat_recovery import ordinary_service
from cli import DENIED
from crash import window
from editor import check_draft, clipboard, keys
from flow import (
    CHAT_X,
    at_rest,
    capture,
    chat_active,
    click,
    count,
    screen,
    terminal_active,
    terminal_selected,
    wait,
    x,
)

# Where a form can be above the composer.
FORM = (20, 120, 920, 700)

# A new page takes no keys before this many seconds.
READ = 0.8

HEADER = (240, 55, 925, 98)
INK, FRAME = (200, 100, 40), (40, 160, 100)
SHADES = "░░░░▒▒▒▒▓▓▓▓████"
STATUS = "".join(
    f"\r\n  \x1b[38;2;{r};{g};{b}m{text}\x1b[0m"
    for (r, g, b), text in [(INK, SHADES), (INK, SHADES), (FRAME, "┌──────┐")]
)

# Draws the dialogs of Claude Code 2.1.358 and reacts to the keys that their
# footers name. Everything it receives and answers goes to a file.
AGENT = r"""
import json, os, signal, sys, time, tty

DIM, BLUE, GREEN, INVERSE, END = "\x1b[2m", "\x1b[34m", "\x1b[32m", "\x1b[1;7m", "\x1b[0m"
OTHER, CHANGE = "Type something else", "Tell Claude what to change"
ONE = {"title": "Lunch", "question": "What do you want to eat today?",
       "options": [("Noodles", "Hot, with an egg"), ("Rice", "Ready in ten minutes")]}
MANY = {"title": "工具", "question": "平时用哪些工具？", "several": True,
        "options": [("搜索", "查找文件"), ("编辑器", "修改文件"), ("终端", "运行命令")]}
PLAN = {"question": "Would you like to proceed?", "plan": True, "options": [
    ("Yes, and switch to BYPASS PERMISSIONS (no further prompts) for this session", ""),
    ("Yes, manually approve edits", "")]}
FREE = {**PLAN, "options": [("Yes, and auto-accept edits", ""), PLAN["options"][1]]}
RUN = {"command": "touch new.txt && echo done", "options": [
    ("Yes", ""), ("Yes, and don't ask again for touch * commands", "")]}
LIE = {**RUN, "command": "touch new.txt"}
DIALOGS = {"run": [RUN], "lie": [LIE], "one": [ONE], "many": [MANY], "tabs": [ONE, MANY], "plan": [PLAN], "free": [FREE], "stuck": [ONE], "typed": [ONE]}


class Dialog:
    def __init__(self, name):
        self.name, self.pages = name, DIALOGS[name]
        self.tab = self.row = 0
        self.checked = [set() for _ in self.pages]
        self.text = ["" for _ in self.pages]
        self.answers = [None for _ in self.pages]
        if name == "typed":
            self.text, self.row = ["Soup"], 2
        self.done = None
        # The last row of a permission has its text field only after Tab.
        self.open = "command" not in self.pages[0]

    @property
    def summary(self):
        return self.tab == len(self.pages)

    @property
    def page(self):
        return self.pages[self.tab]

    def rows(self):
        if self.summary:
            return 2
        return len(self.page["options"]) + 1 + bool(self.page.get("several"))

    def typing(self):
        last = not self.summary and self.row == len(self.page["options"])
        return last and self.open

    def answer(self):
        page, text = self.page, self.text[self.tab]
        if self.row == len(page["options"]) and not self.open:
            return "No"
        if not page.get("several"):
            return text if self.typing() else page["options"][self.row][0]
        labels = [page["options"][i][0] for i in sorted(self.checked[self.tab])]
        return ", ".join(labels + [text] * bool(text))

    def advance(self, answer):
        if self.summary:
            self.done = self.answers if self.row == 0 else "cancelled"
            return
        self.answers[self.tab] = answer
        self.tab, self.row = self.tab + 1, 0
        if len(self.pages) == 1:
            self.tab, self.done = 0, self.answers

    def key(self, key):
        text = self.typing() and self.text[self.tab]
        if key == "\x1b":
            self.done = "cancelled"
        elif key in ("\x1b[A", "\x1b[B") and self.name != "stuck":
            self.row = max(0, min(self.rows() - 1, self.row + (1 if key[-1] == "B" else -1)))
        elif key in ("\x1b[C", "\x1b[D") and len(self.pages) > 1 and not text:
            self.tab = max(0, min(len(self.pages), self.tab + (1 if key[-1] == "C" else -1)))
            self.row = 0
        elif key == "\x1b[Z" and self.page.get("plan") and text:
            self.done = "approved: " + text
        elif key == "\r" and not (self.typing() and not text):
            several = not self.summary and self.page.get("several")
            if not several or self.row == self.rows() - 1:
                self.advance(None if self.summary else self.answer())
        elif key == "\t" and self.row == len(self.page["options"]):
            self.open = True
        elif self.typing() and key.isprintable():
            self.text[self.tab] += key
        elif key == " " and not self.summary and self.row < len(self.page["options"]):
            self.checked[self.tab] ^= {self.row}

    def tabs(self):
        names = [page["title"] + (" ✔" if done else "") for page, done in zip(self.pages, self.answers)]
        cells = [f" {name} " for name in [*names, "Submit"]]
        cells[self.tab] = INVERSE + cells[self.tab] + END
        return "  Ask " + " ".join(cells)

    def lines(self, cols):
        single = len(self.pages) == 1
        plan = not self.summary and self.page.get("plan")
        switch = "" if single else "←/→ to switch · "
        if self.summary:
            yield "─" * cols
            yield self.tabs()
            yield ""
            for page, answer in zip(self.pages, self.answers):
                yield f"  {page['title']}:  {answer}"
            yield ""
            for i, label in enumerate(["Submit answers", "Cancel"]):
                yield f"  {self.arrow(i)}{i + 1}. {label}"
            yield ""
            yield f"  ↑/↓ to navigate · {switch}enter to select · esc to cancel"
            return
        page, text = self.page, self.text[self.tab]
        several = page.get("several")
        if "command" in page:
            cut = "╌" * cols
            agent, right = read("agent"), read("count").strip()
            left = " Bash command" + agent
            # An agent has a hint there. A narrow window leaves out both.
            if agent and not right:
                right = "ctrl+x r to report unwanted prompt"
            if len(left) + 2 + len(right) >= cols:
                right = ""
            yield from ("─" * cols, left + right.rjust(cols - 1 - len(left)))
            yield from (" Create a file", "", cut)
            yield from (" " + page["command"], cut, "", " Do you want to proceed?")
            for i, (label, _) in enumerate(page["options"]):
                yield f" {self.arrow(i)}{i + 1}. {label}"
            told = text or "and tell Claude what to do differently"
            yield f" {self.arrow(2)}3. No" + (f", {told}" if self.open else "")
            yield ""
            amend = "" if self.open or self.row == 1 else "tab to amend · "
            report = "ctrl+x r to report unwanted prompt · " if cols > 80 else ""
            yield f" {amend}{report}esc to cancel"
            return
        if plan:
            yield " Here is Claude's plan:"
            yield "  " + "─" * (cols - 4)
            yield f"   {page['question']}"
            yield ""
        else:
            yield "─" * cols
            yield f"  \x1b[1mAsk {END}· {page['title']}" if single else self.tabs()
            yield ""
            yield f"  {DIM}│ {END}{page['question']}" if single else f"  {page['question']}"
        base = "   " if plan else "  "
        for i, (label, detail) in enumerate(page["options"]):
            box = f"[{'✔' if i in self.checked[self.tab] else ' '}] " if several else ""
            tick = f"{GREEN} ✔{END}" if not several and self.answers[self.tab] == label else ""
            yield f"{base}{self.arrow(i)}{i + 1}. {box}{label}{tick}"
            if detail:
                yield base + " " * (9 if several else 5) + detail
        last = len(page["options"])
        box = f"[{'✔' if text else ' '}] " if several else ""
        yield f"{base}{self.arrow(last)}{last + 1}. {box}{text or (CHANGE if plan else OTHER)}"
        if several:
            finish = "Submit" if single else "Next"
            yield f"  {self.arrow(last + 1)}   {finish}"
        if plan:
            yield "        shift+tab to approve with this feedback"
            yield ""
            yield "   ctrl+g to edit in Editor · ~…/calm-lake-of-f00.md · esc to cancel"
            return
        yield ""
        if self.typing() and text:
            yield "  ↑/↓ to navigate · enter to confirm · ctrl+g to edit in Editor · esc to cancel"
        else:
            action = "space to toggle" if several else "enter to select"
            yield f"  ↑/↓ to navigate · {switch}{action} · esc to cancel"

    def arrow(self, row):
        return f"{BLUE}❯{END} " if row == self.row else "  "


def read(name):
    return open(name, newline="").read() if os.path.exists(name) else ""


dialog = None


def draw(*_):
    cols = os.get_terminal_size(1).columns
    with open("cols", "w") as file:
        file.write(str(cols))
    if dialog:
        text = "\x1b[?25l" + "\r\n".join(["● Earlier output", *dialog.lines(cols)])
    else:
        line = "─" * cols
        text = f"{line}\r\n\x1b[1m❯{END}\u00a0\r\n{line}{read('status')}\x1b[2;3H\x1b[?25h"
    # One update per frame, as Claude does.
    os.write(1, f"\x1b[?2026h\x1b[?2004h\x1b[H\x1b[2J{text}\x1b[?2026l".encode())


def keys(data):
    while data:
        size = 3 if data.startswith("\x1b[") else 1
        if data[0].isprintable() and data != " ":
            size = len(data)
        yield data[:size]
        data = data[size:]


def note(**row):
    with open("events", "a") as file:
        file.write(json.dumps(row) + "\n")


def opened(*_):
    global dialog
    dialog = Dialog(open("dialog").read())
    draw()
    note(opened=dialog.name)


def closed(*_):
    global dialog
    if dialog:
        dialog = None
        draw()
        note(closed=True)


def main():
    global dialog
    tty.setraw(0)
    signal.signal(signal.SIGWINCH, draw)
    signal.signal(signal.SIGUSR1, opened)
    signal.signal(signal.SIGUSR2, closed)
    draw()
    note(ready=True)
    while data := os.read(0, 4096):
        for key in keys(data.decode()):
            note(key=key)
            if dialog:
                dialog.key(key)
                if swap := read("swap"):
                    # Something behind the dialog changes with the effect of a key.
                    os.unlink("swap")
                    path, text = json.loads(swap)
                    with open(path, "a") as file:
                        file.write(text)
                if dialog.done is not None:
                    note(done=dialog.done)
                    # The next request can follow without an empty prompt between.
                    dialog = Dialog(dialog.name) if os.path.exists("next") else None
                    if dialog:
                        os.replace("next", "count")
                elif race := read("race"):
                    # The count changes together with the effect of this key, and
                    # nothing else does. More changes can follow at once.
                    now, _, race = race.partition("\n")
                    with open("race", "w") as file:
                        file.write(race)
                    for i, change in enumerate(now.split(", ")):
                        if i:
                            draw()
                            time.sleep(0.03)
                        if change == "up":
                            dialog.row -= 1
                            continue
                        with open("count", "w") as file:
                            file.write(change)
        draw()


if __name__ == "__main__":
    main()
"""


def check_status_line():
    """Shades are one even color, and neither rows nor columns leave a gap."""

    def area(color):
        image = screen().convert("RGB")
        below = image.crop((0, 700, image.width, image.height))
        points = [
            (i % below.width, 700 + i // below.width)
            for i, pixel in enumerate(below.get_flattened_data())
            if pixel == color
        ]
        if not points:
            return None
        xs, ys = zip(*points, strict=True)
        return image, min(xs), min(ys), max(xs) + 1, max(ys) + 1

    wait("status line", lambda: area(INK) and area(FRAME))
    at_rest()
    capture("chat-status")
    image, left, top, right, bottom = area(INK)
    width = right - left
    shades = [
        image.crop((left - i * width + 2, top, right - i * width - 2, bottom))
        for i in range(4)
    ]
    colors = [shade.getcolors() for shade in shades]
    assert [len(found or []) for found in colors] == [1] * 4, colors
    assert len({found[0][1] for found in colors}) == 4, colors
    image, left, top, right, _ = area(FRAME)
    line = image.crop((left, top, right, top + 1))
    assert line.getcolors() == [(line.width, FRAME)], line.getcolors()

    # Even before the first message, copy the real box characters from Chat.
    x("mousemove", (left + right) // 2, top, "click", "--repeat", 3, 1)
    x("key", "ctrl+c")
    wait("copy the status row", lambda: clipboard().strip() == "┌──────┐")
    wait("status highlight", lambda: count((52, 100, 144), (left, top, right, top + 6)))
    selected = screen().convert("RGB").crop((left, top, right, top + 1))
    assert selected.getcolors() == [(line.width, FRAME)], selected.getcolors()
    # Typed text still goes to the message, as after a click on a reply.
    x("type", "Hi")
    keys("ctrl+a", "ctrl+c")
    wait("typing goes on", lambda: clipboard() == "Hi")
    keys("BackSpace")


# The desktop reads the session file of Claude Code slowly while `slow` says so.
SLOW = r"""
#define _GNU_SOURCE
#include <dlfcn.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

int open64(const char *path, int flags, ...) {
    static int (*real)(const char *, int, ...);
    if (!real) real = dlsym(RTLD_NEXT, "open64");
    va_list args;
    va_start(args, flags);
    int file = real(path, flags, va_arg(args, int));
    va_end(args);
    if (strstr(path, "/.claude/sessions/")) {
        int wait = 0;
        FILE *slow = fopen(getenv("SLOW"), "r");
        if (slow) {
            if (fscanf(slow, "%d", &wait) != 1) wait = 0;
            fclose(slow);
        }
        usleep(wait * 1000);
    }
    return file;
}
"""


def exercise(api):
    home = Path.home()
    library, slow = home / "slow.so", home / "slow"
    sp.run(
        ["cc", "-shared", "-fPIC", "-x", "c", "-", "-o", library, "-ldl"],
        input=SLOW,
        text=True,
        check=True,
    )
    work = home / "forms"
    work.mkdir()
    program = home / "claude"
    shutil.copy("/usr/bin/python3", program)
    script = work / "agent.py"
    script.write_text(AGENT)
    claude = home / ".claude"
    project = claude / "projects" / re.sub("[^A-Za-z0-9]", "-", str(work))
    for folder in (project, claude / "sessions", claude / "plans"):
        folder.mkdir(parents=True, exist_ok=True)
    log = project / "f00.jsonl"
    log.write_text(
        json.dumps({"type": "user", "message": {"content": "Ask me"}}) + "\n"
    )
    plan = claude / "plans/calm-lake-of-f00.md"
    harbor = work / "harbor"
    harbor.mkdir()
    plan.write_text("# Paint the boat\n\n1. Sand it\n2. Paint it\n")
    events = work / "events"

    def notes(kind):
        rows = (
            map(json.loads, events.read_text().splitlines()) if events.exists() else []
        )
        return [row[kind] for row in rows if kind in row]

    def foreground():
        target = api.call("foreground", id=1).get("target")
        return target and target["program"] == "claude" and target["group"]

    def report(status, waiting=None, **more):
        row = {
            "pid": pid,
            "procStart": start,
            "sessionId": "f00",
            "cwd": str(work),
            "status": status,
        }
        if waiting:
            row["waitingFor"] = waiting
        new = home / "status"
        new.write_text(json.dumps(row | more))
        new.replace(claude / "sessions" / f"{pid}.json")

    def form():
        """Only a form has a large area of these colors above the composer."""
        return any(count(c, FORM) > 30000 for c in (classic.PANEL, classic.PERMISSION))

    def asks():
        """The badge above Chat says that Claude waits for an answer."""
        return count((56, 47, 36), (145, 65, 166, 86)) > 200

    def show(name, waiting):
        before = len(notes("opened"))
        (work / "dialog").write_text(name)
        os.kill(pid, 10)
        wait(f"dialog {name}", lambda: notes("opened")[before:] == [name])
        report("waiting", waiting)

    def ask(name, waiting="input needed"):
        show(name, waiting)
        wait(f"form of {name}", form)
        x("key", "Tab", "sleep", READ)

    def stays(what, test):
        """A wrong form or key can also come late."""
        end = monotonic() + 4
        while monotonic() < end:
            assert test(), what
            sleep(0.1)

    def no_form(name, waiting):
        show(name, waiting)
        wait(f"badge for {name}", asks)
        stays(f"original prompt of {name}", lambda: not form())

    def close():
        """End a dialog without an answer. Python can run the handlers of two
        signals in another order, so the next dialog waits for this one."""
        before = len(notes("closed"))
        os.kill(pid, 12)
        wait("closed dialog", lambda: len(notes("closed")) > before)
        report("idle")
        wait("badge gone", lambda: not asks())

    def step(key, *presses):
        """Go to another page and wait until the form shows it."""
        page, sent = screen().crop(FORM).tobytes(), len(notes("key"))
        x("key", *presses)
        wait("key in the program", lambda: notes("key")[sent:][-1:] == [key])
        wait("next page", lambda: form() and screen().crop(FORM).tobytes() != page)
        # The form takes no keys while it checks the last one.
        at_rest(FORM)
        sleep(READ)

    def done(answer):
        count_before = len(answers)
        wait("answer", lambda: len(notes("done")) > count_before)
        assert notes("done")[-1] == answer, notes("key")
        answers.append(answer)
        report("idle")
        wait("form closed", lambda: not form() and not asks())
        # A key for the form that comes too late does not join the draft.
        x("key", "z", "space", "ctrl+shift+e")

    @contextmanager
    def redrawing():
        """The program draws the same again and again, also between a check and its
        key and faster than a dialog has to stand still."""
        stop = threading.Event()

        def draw():
            while not stop.wait(uniform(0.02, 0.04)):
                os.kill(pid, signal.SIGWINCH)

        thread = threading.Thread(target=draw)
        thread.start()
        try:
            yield
        finally:
            stop.set()
            thread.join()

    answers = []
    app = ["env", f"LD_PRELOAD={library}", f"SLOW={slow}", APP]
    with window(cli=[*app, "open", "--cd", work, "--", *BASH]):
        wait("shell", terminal_active)
        x("type", f"{program} -I {script}")
        x("key", "Return")
        pid = wait("plain Claude", foreground)
        wait("its prompt", lambda: notes("ready"))
        stat = Path(f"/proc/{pid}/stat").read_text()
        start = stat.rpartition(")")[2].split()[19]
        report("idle")
        wait("Chat offered for it", terminal_selected)
        click(CHAT_X, 26)
        wait("Chat", chat_active)

        # Chat shows the rows below the prompt. It draws blocks as the terminal does.
        (work / "status").write_text(STATUS)
        os.kill(pid, signal.SIGWINCH)
        check_status_line()
        (work / "status").unlink()
        os.kill(pid, signal.SIGWINCH)
        wait("no status line", lambda: not count(INK, (0, 700, 940, 860)))

        # /rename changes only this record. Claude also finds names by itself.
        def title():
            tabs = sp.check_output([APP, "tab", "list", "--json"], text=True)
            return json.loads(tabs)["tabs"][0]["title"]

        plain = title()
        report("idle", name="Lunch plans", nameSource="user")
        wait("name in the tab", lambda: title() == "Lunch plans")
        report("idle", name="Another", nameSource="auto")
        wait("tab without the name", lambda: title() == plain)

        # Shift+Tab goes to the program, and Escape only the second time. More of
        # them would clear a draft there.
        x("key", "Escape", "Escape")
        x("key", "shift+Tab")
        wait("Shift+Tab in the program", lambda: notes("key") == ["\x1b[Z"])
        report("busy")
        wait("Stop", lambda: count((60, 40, 45), HEADER) > 200)
        x("key", "Escape")
        x("sleep", "1.5")
        x("key", "Escape")
        x("sleep", "0.5")
        assert notes("key") == ["\x1b[Z"]
        x("key", "Escape", "Escape", "Escape", "Escape")
        wait("Escape in the program", lambda: len(notes("key")) > 1)
        x("sleep", "1")
        assert notes("key") == ["\x1b[Z", "\x1b"]
        report("idle")
        wait("no Stop", lambda: not count((60, 40, 45), HEADER) > 200)

        before = len(notes("key"))
        # The status can come before the dialog is drawn. Nothing is typed then.
        report("waiting", "input needed")
        wait("badge", asks)
        command = [APP, "agent", "message", "Hello", "--session", "1"]
        sent = sp.run(command, check=False, capture_output=True, text=True, timeout=60)
        assert sent.returncode == DENIED and "approval" in sent.stderr, sent
        assert notes("key")[before:] == []
        report("idle")
        wait("badge gone", lambda: not asks())

        # A form can open and close while the messages have the keyboard. A click
        # from before does not send the next keys to the draft.
        click(500, 500)
        show("one", "input needed")
        wait("form beside the messages", form)
        close()
        wait("form gone", lambda: not form())
        x("key", "z", "Return", "ctrl+shift+e")
        x("type", "free")
        check_draft("free")
        x("key", "BackSpace")
        assert notes("key")[before:] == []

        # Enter chooses the marked row first and confirms it the second time.
        ask("one")
        x("key", "Down", "Return")
        stays("no key after the first Enter", lambda: notes("key")[before:] == [])
        x("key", "Return")
        done(["Rice"])
        assert notes("key")[before:] == ["\x1b[B", "\r"]

        # Tab also leaves a draft for the form, and the draft stays.
        # A held Tab goes no further, and Enter right after it does nothing.
        x("type", "keep this")
        show("one", "input needed")
        wait("form above a draft", form)
        before = len(notes("key"))
        held = ("keydown", "Tab", "sleep", 1.5, "keyup", "Tab")
        x("sleep", 0.6, *held)
        x("key", "2", "Tab", "ctrl+a", "ctrl+c")
        wait("draft kept", lambda: clipboard() == "keep this")
        x("key", "End", "Tab", "Return", "sleep", 0.6)
        x("key", "Tab", "ctrl+a", "BackSpace")
        x("type", "/mo")
        x("sleep", 0.3, *held)
        x("type", "x")
        x("key", "ctrl+a", "ctrl+c")
        wait("completed draft", lambda: re.fullmatch(r"/mo\w+ ?x", clipboard()))
        assert notes("key")[before:] == []
        x("key", "BackSpace", "Tab", "Return")
        done(["Rice"])

        def hurry(*presses):
            """Keys that were on their way when the next page appeared."""
            x("key", *presses, *["1", "Return"] * 16)

        def takes_keys():
            """The last answer has arrived, and the page was there long enough."""
            x("sleep", 1)
            button = (850, 600, 920, 700)
            wait("no answer on its way", lambda: count(classic.ACCENT, button) > 500)
            sleep(READ)

        # A choice waits while Terminal shows the same dialog.
        ask("one")
        x("key", "2", "F6")
        wait("Terminal", terminal_active)
        x("key", "F6")
        wait("the form again", form)
        x("key", "Tab", "sleep", READ, "key", "Return")
        done(["Rice"])

        # Digits only change the form. Typed text checks its own box.
        ask("many")
        x("key", "1", "3", "4")
        x("type", "red, green")
        x("key", "Return")
        done(["搜索, 终端, red, green"])

        # A key that a new drawing kept out was not written. Chat looks again.
        for _ in range(3):
            ask("many")
            x("key", "1", "3")
            with redrawing():
                x("key", "Return")
                done(["搜索, 终端"])
        row = {
            "type": "user",
            "message": {"content": [{"type": "tool_result", "tool_use_id": "q"}]},
            "toolUseResult": {
                "questions": [{"question": "平时用哪些工具？", "multiSelect": True}],
                "answers": {"平时用哪些工具？": "搜索"},
            },
        }
        with log.open("a") as file:
            file.write(json.dumps(row) + "\n")

        # Each question takes its own confirmation, and one can be revised.
        ask("tabs")
        step("\r", "1", "Return")
        step("\x1b[D", "Left")
        step("\r", "2", "Return")
        step("\r", "2", "Return")
        # Submit refuses while another tab has a choice that was not sent.
        step("\x1b[D", "Left")
        step("\x1b[C", "3", "Right")
        before = len(notes("key"))
        x("key", "Return")
        at_rest()
        assert len(notes("key")) == before
        step("\x1b[D", "Left")
        step("\r", "Return")
        x("key", "Return")
        done(["Rice", "编辑器, 终端"])

        # The next page does not start in the text field of the one before, also
        # when it has none. An equal dialog that follows at once is another one.
        (work / "next").write_text("")
        ask("tabs")
        x("key", "3")
        x("type", "Soup")
        before = len(notes("key"))
        hurry("Return")
        takes_keys()
        assert notes("key")[before:] == ["\x1b[B", "\x1b[B", "Soup", "\r"]
        step("\r", "2", "Return")
        step("\x1b[D", "Left")
        x("key", "4")
        x("type", "ink")
        step("\r", "Return")
        before = len(notes("key"))
        hurry("Return")
        wait("first dialog", lambda: len(notes("done")) > len(answers))
        answers.append(["Soup", "编辑器, ink"])
        takes_keys()
        assert form() and notes("key")[before:] == ["\r"]
        (work / "count").unlink()
        step("\r", "1", "Return")
        step("\r", "1", "Return")
        x("key", "Return")
        done(["Noodles", "搜索"])

        # The keyboard starts below the choice that drops all prompts.
        ask("plan", "permission prompt")
        before = len(notes("key"))
        x("key", "Return")
        stays("no key after the first Enter", lambda: len(notes("key")) == before)
        x("key", "Return")
        done(["Yes, manually approve edits"])
        assert notes("key")[before:] == ["\x1b[B", "\r"]

        # Nothing is chosen in advance. Escape cancels in the program.
        ask("plan", "permission prompt")
        before = len(notes("key"))
        x("key", "3")
        x("type", "Use blue")
        x("key", "Return")
        done(["Use blue"])
        assert notes("key")[before:] == ["\x1b[B", "\x1b[B", "Use blue", "\r"]

        # Ctrl+Enter approves with the typed text. Without a text it does nothing.
        ask("free", "permission prompt")
        before = len(notes("key"))
        x("key", "ctrl+Return", "3", "ctrl+Return")
        at_rest(FORM)
        assert len(notes("key")) == before
        x("type", "Use blue")
        x("key", "ctrl+Return")
        done("approved: Use blue")

        def swapped(path, text, *presses):
            """No key follows the one that a change came with."""
            (work / "swap").write_text(json.dumps([str(path), text]))
            before = len(notes("key"))
            x("key", *presses)
            wait("change", lambda: not (work / "swap").exists())
            stays(
                "no key after the change", lambda: notes("key")[before:] == ["\x1b[B"]
            )
            assert notes("done") == answers
            close()
            x("key", "ctrl+shift+e")

        # The dialog looks the same after an editor changed its plan.
        ask("plan", "permission prompt")
        swapped(plan, "3. Sink it\n", "2", "Return")
        ask("one")
        x("key", "Escape")
        done("cancelled")

        # A command needs the same words on screen and in the transcript. The
        # keyboard starts at Yes, but nothing is chosen.
        call = {
            "type": "tool_use",
            "id": "t",
            "name": "Bash",
            "input": {
                "command": "touch new.txt && echo done",
                "description": "Create a file",
            },
        }
        row = {
            "type": "assistant",
            "cwd": str(work),
            "message": {"content": [call]},
        }
        with log.open("a") as file:
            file.write(json.dumps(row) + "\n")
        ask("run", "permission prompt")
        assert count(classic.PERMISSION, FORM) > 30000
        before = len(notes("key"))
        x("key", "Return")
        stays("no key after the first Enter", lambda: len(notes("key")) == before)
        x("key", "Return")
        done(["Yes"])
        assert notes("key")[before:] == ["\r"]
        ask("run", "permission prompt")
        before = len(notes("key"))
        x("key", "3")
        x("type", "Use blue")
        x("key", "Return")
        done(["Use blue"])
        assert notes("key")[before:] == ["\x1b[B", "\x1b[B", "\t", "Use blue", "\r"]

        def add(row):
            with log.open("a") as file:
                file.write(json.dumps(row) + "\n")

        # More requests come while a message is typed. It stays, whoever asks.
        def recount(text):
            before = screen().crop(FORM).tobytes()
            (work / "count").write_text(text)
            os.kill(pid, signal.SIGWINCH)
            wait("new count", lambda: screen().crop(FORM).tobytes() != before)
            at_rest(FORM)
            assert form()

        def fit(width):
            """Only Terminal gives the program the width of the window."""
            before = (work / "cols").read_text()
            x("windowsize", x("getwindowfocus"), width, 866)
            x("key", "F6")
            wait("new width", lambda: (work / "cols").read_text() not in ("", before))
            x("key", "F6")

        for agent in ("", " · from the general-purpose testing agent"):
            (work / "agent").write_text(agent)
            ask("run", "permission prompt")
            x("key", "3")
            x("type", "Use blue")
            recount("1 of 2")
            x("type", ", not red")
            recount("1 of 3")
            capture("chat-form-count")
            if agent:
                # A narrow terminal hides the place. The text waits for it.
                fit(520)
                wait("original prompt without the place", lambda: asks() and not form())
                stays("no form without the place", lambda: not form())
                capture("chat-form-narrow")
                fit(940)
                wait("form with the place", form)
                x("sleep", READ, "key", "Tab")
                # An equal request of another agent does not clear it either.
                add({**row, "message": {"content": [{**call, "id": "twin"}]}})
            x("key", "Return")
            done(["Use blue, not red"])
            result = {"type": "tool_result", "tool_use_id": "twin"}
            add({"type": "user", "message": {"content": [result]}})
            (work / "count").unlink()

        # Neither do they stop an answer on its way to the program.
        def refuse(race):
            (work / "count").write_text("1 of 2")
            (work / "race").write_text("\n".join(race))
            ask("run", "permission prompt")
            before = len(notes("key"))
            x("key", "3")
            x("type", "Use blue")
            x("key", "Return")
            return before

        whole = ["\x1b[B", "\x1b[B", "\t", "Use blue", "\r"]
        before = refuse([f"1 of {n}" for n in range(3, 7)])
        done(["Use blue"])
        assert notes("key")[before:] == whole

        # An equal request that takes the place of this one gets no key.
        def replaced(sent, change="2 of 3"):
            before = refuse(["1 of 3"] * (sent - 1) + [change])
            wait("keys before the change", lambda: len(notes("key")) >= before + sent)
            stays(
                "no key for the next request",
                lambda: notes("key")[before:] == whole[:sent],
            )
            assert notes("done") == answers
            close()
            x("key", "ctrl+shift+e")

        for sent in (1, 3, 4):
            replaced(sent)
        # It is the last one, only passes by, or the arrow moves back.
        for change in (" ", "2 of 3, 1 of 3", "1 of 3, up"):
            replaced(2, change)

        # Neither does one that looks the same and that only the transcript tells apart.
        ask("run", "permission prompt")
        result = {"type": "tool_result", "tool_use_id": "t"}
        call["id"] = "t1"
        rows = [{"type": "user", "message": {"content": [result]}}, row]
        swapped(log, "".join(json.dumps(r) + "\n" for r in rows), "3", "Return")

        # An equal request that follows at once has its own answer.
        call["id"] = "t2"
        with log.open("a") as file:
            file.write(json.dumps(row) + "\n")
        (work / "count").write_text("1 of 2")
        (work / "next").write_text("2 of 2")
        ask("run", "permission prompt")
        before = len(notes("key"))
        page = screen().crop(FORM).tobytes()
        hurry("Return", "Return")
        wait("first answer", lambda: len(notes("done")) > len(answers))
        answers.append(["Yes"])
        # Longer than an answer without an effect takes to fail.
        stays("form of the next request", form)
        assert screen().crop(FORM).tobytes() != page
        x("key", "3", "Return")
        done(["No"])
        assert notes("key")[before:] == ["\r", "\x1b[B", "\x1b[B", "\r"]
        # The next request gets none of the keys on their way, also after typed
        # text. Later it does.
        (work / "count").write_text("1 of 2")
        (work / "next").write_text("2 of 2")
        ask("run", "permission prompt")
        x("key", "3")
        x("type", "Use blue")
        hurry("Return")
        wait("typed answer", lambda: len(notes("done")) > len(answers))
        answers.append(["Use blue"])
        stays("form after the typed answer", form)
        assert notes("done") == answers
        x("key", "1", "Return")
        done(["Yes"])
        (work / "count").unlink()
        # In the original prompt a held Enter answers only the first of two, also
        # when the second has no form, as without a place.
        for second in ("2 of 2", ""):
            (work / "count").write_text("1 of 2")
            (work / "next").write_text(second)
            show("run", "permission prompt")
            wait("form of two requests", form)
            click(820, 75)
            wait("original prompt", lambda: not form())
            x("sleep", READ)
            before = len(notes("key"))
            x("keydown", "Return", "sleep", 2.5, "keyup", "Return")
            assert notes("key")[before:] == ["\r"]
            answers.append(["Yes"])
            x("key", "Return")
            done(["Yes"])
            (work / "count").unlink()
        # Without a place nothing tells the two equal requests apart.
        no_form("run", "permission prompt")
        close()
        # Both are over once the user goes on. The next equal one is alone.
        add({"type": "user", "message": {"content": "Go on"}})
        call["id"] = "t3"
        add(row)
        ask("run", "permission prompt")
        x("key", "1", "Return")
        done(["Yes"])
        (work / "agent").unlink()
        no_form("lie", "permission prompt")
        close()

        # One key without its effect ends the attempt.
        ask("stuck")
        before = len(notes("key"))
        x("key", "2", "Return")
        wait("original prompt instead", lambda: not form())
        stays("no key after the first", lambda: notes("key")[before:] == ["\x1b[B"])
        close()

        # Text from before the form could be another choice.
        no_form("typed", "input needed")
        close()

        # The preview would cut a long title. The plan shows as source instead.
        plan.write_text("# " + "Sand it. " * 3000 + "Then burn it\n")
        ask("plan", "permission prompt")
        at_rest(FORM)
        # Into the text of the plan, below the messages.
        click(300, 350)
        x("key", "ctrl+a", "ctrl+c")
        wait(
            "source of the plan", lambda: clipboard().startswith("```markdown\n# Sand")
        )
        close()

        # A link in the plan shows its folder in Files and answers nothing.
        plan.write_text("[harbor](../../forms/harbor)\n\n1. Sand it\n")
        ask("plan", "permission prompt")
        wait("link in the plan", lambda: text_at((60, 355, 116, 375)))
        click(88, 365)

        def folders():
            reply = sp.check_output([APP, "file", "views", "--json"], timeout=30)
            return [view["folder"] for view in json.loads(reply)["views"]]

        wait("folder of the plan", lambda: folders() == [str(harbor.resolve())])
        assert notes("done") == answers
        sp.run([APP, "dock", "hide", "left"], check=True, timeout=30)
        at_rest()
        close()

        # Without its file a plan stays in the original prompt.
        plan.unlink()
        no_form("plan", "permission prompt")
        assert notes("done") == answers
        close()

        # A click and the keyboard do not go over to another conversation.
        other = project / "b00.jsonl"
        row = {"type": "user", "message": {"content": "Another one\n" * 6}}
        other.write_text(json.dumps(row) + "\n")
        ask("tabs")
        step("\r", "1", "Return")
        step("\r", "2", "Return")
        before = len(notes("key"))
        x("mousemove", 879, 678, "mousedown", 1)

        above = (0, 110, 940, 380)

        def switch():
            """The same dialog waits in another conversation."""
            shown = screen().crop(above).tobytes()
            report("waiting", "input needed", sessionId="b00")
            wait("the other one", lambda: screen().crop(above).tobytes() != shown)

        def back():
            """End the dialog and go on in the first conversation."""
            at_rest()
            shown = screen().crop(above).tobytes()
            close()
            wait("the first one", lambda: screen().crop(above).tobytes() != shown)
            x("key", "ctrl+shift+e")
            at_rest()

        switch()
        at_rest()
        x("mouseup", 1)
        x("key", "Return")
        stays("no key for the other one", lambda: notes("key")[before:] == [])
        # A new click answers it.
        click(879, 678)
        done(["Noodles", "编辑器"])

        # A send ends with its form and does not touch the next one.
        ask("stuck")
        before = len(notes("key"))
        x("key", "2", "Return")
        wait("first key", lambda: notes("key")[before:] == ["\x1b[B"])
        switch()
        wait("form of the other one", form)
        stays("form of the other one", form)
        assert notes("key")[before:] == ["\x1b[B"]
        back()

        # It can come while the file that names the conversation is read.
        ask("one")
        before = len(notes("key"))
        page = screen().crop(FORM).tobytes()
        slow.write_text("600")
        x("key", "2", "Return")
        x("sleep", 0.3)
        assert screen().crop(FORM).tobytes() != page
        report("waiting", "input needed", sessionId="b00")
        os.kill(pid, signal.SIGWINCH)
        stays("no key after a slow check", lambda: notes("key")[before:] == [])
        slow.unlink()
        back()

        # The same question again, after a prompt, is another one.
        ask("stuck")
        before = len(notes("key"))
        x("key", "2", "Return")
        wait("first key", lambda: notes("key")[before:] == ["\x1b[B"])
        os.kill(pid, signal.SIGUSR2)
        x("sleep", 0.3)
        show("stuck", "input needed")
        wait("form of the next one", form)
        stays("form of the next one", form)
        assert notes("key")[before:] == ["\x1b[B"]
        close()

        # Only the form of the first one has seen that its last row takes text.
        ask("one")
        show("typed", "input needed")
        stays("form with the typed text", form)
        switch()
        wait("original prompt of the other one", lambda: not form())
        stays("original prompt of the other one", lambda: not form())
        close()

        # Without its file nobody can tell which conversation this is.
        ask("one")
        before = len(notes("key"))
        x("key", "Down", "Return")
        (claude / "sessions" / f"{pid}.json").unlink()
        x("key", "Return")
        x("sleep", "1.5")
        assert notes("key")[before:] == [] and notes("done") == answers
        close()

        # An answer never reaches another conversation with the same dialog.
        ask("one")
        before = len(notes("key"))
        x("key", "Down", "Return")
        report("waiting", "input needed", sessionId="b00")
        x("key", "Return")
        x("sleep", "1.5")
        assert notes("key")[before:] == [] and notes("done") == answers


if __name__ == "__main__":
    if os.getenv("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    with ordinary_service() as api:
        exercise(api)
    print(
        "Answered a choice, boxes, tabs, a plan and a permission, and cancelled a question."
    )
