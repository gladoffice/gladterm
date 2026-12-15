"""Use the native draft history and completions while an actual Bash is live."""

import subprocess as sp
import unittest
from pathlib import Path

import flow
from editor import clipboard
from events import draft_open
from flow import capture, click, editable, wait, x

from plugins import command, copy_draft


def search_open():
    return flow.count((56, 189, 248), (20, 768, 918, 826)) > 550


def choice():
    shot = flow.screen()
    for y in range(460, 816):
        if shot.getpixel((40, y)) == (24, 67, 98):
            return (280, y + 13)


def paste(text):
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=text.encode(), check=True)
    x("key", "ctrl+v")


class History(flow.Desktop):
    def setUp(self):
        self.shell()

    def test_save_filter_click_cancel_and_complete(self):
        with self.window():
            x("key", "F6")
            wait("local draft", editable)
            before = self.raw()
            x("type", "git status --short")
            x("key", "ctrl+s", "ctrl+a")
            x("type", "git diff --stat")
            x("key", "ctrl+s", "ctrl+a")
            x("type", "scratch")
            x("key", "shift+Left", "ctrl+r")
            wait("search editor", search_open)
            x("type", "GIT")
            _, first_of_two = wait("two saved commands", choice)
            capture("draft-history")
            x("key", "Escape")
            wait("restored editor", editable)
            x("type", "!")
            self.assertEqual(copy_draft(), "scratc!")
            x("type", "git")
            wait("prefix match", choice)
            x("key", "Tab")
            self.assertEqual(copy_draft(), "git diff --stat")
            x("key", "ctrl+r")
            wait("history", search_open)
            x("type", "SHORT")

            # The first result moves down when the list shrinks to one row.
            # Do not click its old position while GPUI is still painting.
            def filtered():
                item = choice()
                return item if item and item[1] > first_of_two else None

            click(*wait("filtered result", filtered))
            wait("restored draft", editable)
            self.assertEqual(copy_draft(), "git status --short")
            self.assertEqual(self.raw(), before)

    def test_copy_search_unicode_and_clear_in_event_editor(self):
        path = Path.home() / "empty.jsonl"
        path.touch()
        with self.window("--events", path):
            x("key", "F6")
            wait("events", flow.reader)
            x("key", "ctrl+shift+e")
            wait("draft", draft_open)
            before = self.raw()
            text = "说明👩‍💻\n下一行"
            paste(text)
            click(850, 666)
            wait("copied whole draft", lambda: clipboard() == text)
            x("key", "ctrl+a")
            x("type", "new")
            x("key", "ctrl+r")
            wait("search", search_open)
            paste("下一")
            wait("Chinese match", choice)
            x("key", "Return")
            wait("restored multiline draft", draft_open)
            self.assertEqual(copy_draft(), text)
            x("key", "ctrl+r")
            _, row = wait("history entry", choice)
            click(749, row - 27)
            wait("history cleared", lambda: not choice())
            x("key", "Escape")
            wait("current draft unchanged", draft_open)
            self.assertEqual(copy_draft(), text)
            self.assertEqual(self.raw(), before)

    def test_reload_keeps_history_private_to_one_tab(self):
        with self.window() as app:
            x("key", "F6")
            wait("first editor", editable)
            x("type", "first tab")
            x("key", "ctrl+s", "ctrl+a")
            x("type", "unfinished")
            x("key", "ctrl+r")
            wait("saved entry", choice)
            x("type", "private query")
            x("key", "F5")
            wait("reload", editable)
            self.assertEqual(copy_draft(), "unfinished")
            x("key", "ctrl+shift+t")
            wait("second session", lambda: len(self.api.call("list")["sessions"]) == 2)
            second = next(
                s["id"]
                for s in self.api.call("list")["sessions"]
                if s["id"] != self.sid
            )
            self.addCleanup(self.api.call, "close", id=second)
            wid = x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            wait(
                "second tab",
                lambda: x("getwindowname", wid).endswith(f"Session {second}"),
            )
            # The isolated daemon has no SHELL. Its default /bin/sh does
            # not enable bracketed paste, so explicitly enter a second Bash.
            command("exec /bin/bash --noprofile --norc -i")
            wait(
                "second Bash",
                lambda: (
                    "bracketed"
                    in self.api.call("poll", id=second, after=0, wait=0)["modes"]
                ),
            )
            x("key", "F6")
            wait("second editor", editable)
            x("key", "ctrl+r")
            wait("second history", search_open)
            self.assertFalse(choice())
            x("key", "Escape", "ctrl+Page_Up")
            wait("back to first editor", editable)
            x("key", "ctrl+r", "Return")
            self.assertEqual(copy_draft(), "first tab")
            self.assertNotIn("private query", self.raw())


if __name__ == "__main__":
    unittest.main(verbosity=2)
