"""Undo edits in a local composer while a real terminal is attached."""

import unittest

from crash import window
from editor import check_draft, clipboard, keys
from flow import CLI, ROOT, Desktop, click, editable, wait, x
from harness import plugin, ready
from history import choice, paste, search_open

from plugins import copy_draft


class Undo(Desktop):
    def test_confirmed_chat_send_starts_a_fresh_undo_history(self):
        plugin("install", ROOT / "plugins/length.chat.lua")
        with window(cli=[*CLI, "run", "length"]):
            wait("automatic Chat", ready)
            self.sid = self.api.call("list")["sessions"][0]["id"]
            self.addCleanup(self.api.call, "close", id=self.sid)
            x("type", "hello")
            keys("x", "BackSpace", "ctrl+z")
            check_draft("hellox")
            keys("ctrl+y", "Return")
            wait("confirmed submission", lambda: "5 characters" in self.raw())
            wait("next Chat prompt", ready)
            keys("ctrl+z", "n")
            check_draft("n")
            self.assertEqual(self.raw().count("characters"), 1)

    def test_paste_grapheme_selection_and_typing_stay_local(self):
        self.shell()
        with self.window():
            keys("F6")
            wait("Reader editor", editable)
            before = self.raw()
            text = "plain\ne\u0301👩‍💻"
            paste(text)
            keys("BackSpace", "ctrl+z")
            check_draft(text)
            keys("ctrl+shift+z")
            check_draft("plain\ne\u0301")
            keys("Right", "shift+Left", "ctrl+x")
            self.assertEqual(clipboard(), "e\u0301")
            keys("ctrl+z", "ctrl+c")
            self.assertEqual(clipboard(), "e\u0301")
            x("type", "new")
            keys("ctrl+z")
            check_draft("plain\ne\u0301")
            keys("ctrl+y")
            check_draft("plain\nnew")
            keys("ctrl+z", "x", "ctrl+y")
            check_draft("plain\nx")
            self.assertEqual(before, self.raw())

    def test_saved_draft_and_transform_undo_back_to_unfinished_text(self):
        self.shell()
        with self.window():
            keys("F6")
            wait("Reader editor", editable)
            before = self.raw()
            x("type", "/upper sample")
            keys("ctrl+s", "ctrl+a")
            x("type", "working")
            keys("ctrl+r")
            wait("history", search_open)
            x("type", "samp")
            wait("saved entry", choice)
            keys("Return")
            wait("Reader editor", editable)
            check_draft("/upper sample")
            keys("ctrl+z")
            check_draft("working")
            keys("ctrl+y")
            click(733, 711)
            wait("transformed text", lambda: copy_draft() == "SAMPLE")
            keys("ctrl+z")
            check_draft("/upper sample")
            self.assertEqual(before, self.raw())


if __name__ == "__main__":
    unittest.main(verbosity=2)
