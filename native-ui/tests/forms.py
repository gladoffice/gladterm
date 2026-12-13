"""Use real Git output and standalone Rust and Lua plugins on an isolated PTY."""

import os
import signal
import subprocess as sp
import unittest
from time import sleep

from actions import PURPLE, rust_process
from editor import clipboard
from flow import ROOT, Desktop, capture, click, count, reader, screen, wait, x
from layout import headers
from rich import CODE, HOME, HUNK

from plugins import command, copy_draft

LUA = ROOT / "plugins/review.lua"
RUST = ROOT / "native-ui/target/release/examples/rust_lens"
LINK = "https://example.org/terminal"


def form():
    return count((58, 48, 85), (10, 480, 250, 810)) > 250


def open_form(index=0):
    y = wait("card header", headers)[index]
    image = screen()
    left = next(px for px in range(510, 790) if image.getpixel((px, y - 6)) == PURPLE)
    click(left + 12, y)
    wait("form opened", form)


def submit():
    click(863, 807)


def paste(text):
    sp.run(["xclip", "-selection", "clipboard", "-i"], input=text.encode(), check=True)
    x("key", "ctrl+v")


class Forms(Desktop):
    def git(self):
        (HOME / "before.rs").write_text(CODE + "\n")
        (HOME / "after.rs").write_text(CODE.replace("3", "5") + "\n")
        self.start(
            "sh",
            "-c",
            "printf '# Retry policy\\n'; git diff --no-index before.rs after.rs | sed -n '/^@@ /,$p'; exec bash --noprofile --norc -i",
        )
        wait("git diff and Bash", lambda: "bracketed" in self.frame()["modes"])
        self.assertIn(HUNK, self.raw())

    def test_resize_keeps_notes_and_reload_clears_just_the_form(self):
        self.git()
        with self.window(plugin=LUA) as app:
            x("key", "F6")
            wait("review", headers)
            x("type", "draft")
            open_form()
            x("type", "temporary")
            win = x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            x("windowsize", win, 1280, 866)
            wait("side form", lambda: count((58, 48, 85), (820, 52, 940, 140)) > 150)
            self.assertEqual(copy_draft(), "temporary")
            x("windowsize", win, 540, 360)
            wait("compact form", lambda: count((58, 48, 85), (0, 90, 170, 230)) > 150)
            self.assertEqual(copy_draft(), "temporary")
            x("key", "F5")
            x("windowsize", win, 940, 866)
            wait("card ready after reload", lambda: bool(headers()) and not form())
            self.assertEqual(copy_draft(), "draft")
            open_form()
            submit()
            wait("defaults", lambda: not form())
            self.assertEqual(
                copy_draft(),
                "draft\nReview this change. Focus on Correctness. Suggest tests.\n"
                + HUNK,
            )

    def test_readonly_does_not_open_form_or_change_the_shell(self):
        self.git()
        with self.window("--observe", plugin=LUA):
            before = self.frame()
            x("key", "F6")
            y = wait("read-only card", headers)[0]
            click(736, y)
            x("type", "readonly")
            self.assertFalse(form())
            if screen().getpixel((880, y)) == (28, 42, 60):
                click(42, y)
            click(878, y)
            self.assertEqual(clipboard(), HUNK)
            self.assertEqual(before, self.frame())

    def test_fill_cancel_and_submit_hunk_without_sharing_the_existing_draft(self):
        self.git()
        with self.window(plugin=LUA):
            before = self.frame()
            x("key", "F6")
            wait("review", headers)
            x("type", "Prior note")
            open_form()
            x("type", "discard me")
            x("key", "Escape")
            wait("cancelled", lambda: not form())
            self.assertEqual(copy_draft(), "Prior note")
            open_form()
            click(166, 601)
            click(135, 645)
            paste("请检查弱网下的重试次数。")
            x("key", "Return")
            x("type", "Keep the API stable.")
            capture("form")
            self.assertEqual(
                copy_draft(), "请检查弱网下的重试次数。\nKeep the API stable."
            )
            submit()
            wait("new draft", lambda: not form())
            expected = (
                "Prior note\nReview this change. Focus on Performance.\n请检查弱网下的重试次数。\nKeep the API stable.\n"
                + HUNK
            )
            self.assertEqual(copy_draft(), expected)
            self.assertEqual(self.frame(), before)
            x("key", "F6")
            wait("original shell", lambda: not reader())
            command("echo $((7*9))")
            wait("same PTY", lambda: "\n63\n" in self.raw())

    def test_rust_link_form_ignores_reply_after_typing(self):
        self.start("sh", "-c", f"echo {LINK}; exec bash --noprofile --norc -i")
        wait("link", lambda: "bracketed" in self.frame()["modes"])
        with self.window(plugin=RUST) as app:
            before = self.frame()
            x("key", "F6")
            open_form()
            win = x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            pid = rust_process(win, RUST.parent)
            x("type", "Guide")
            os.kill(pid, signal.SIGSTOP)
            try:
                x("mousemove", 863, 807, "click", "--delay", 15, 1, "key", "period")
            finally:
                os.kill(pid, signal.SIGCONT)
            sleep(0.18)
            self.assertTrue(form())
            self.assertEqual(copy_draft(), "Guide.")
            submit()
            wait("formatted link", lambda: not form())
            self.assertEqual(copy_draft(), f"[Guide.](<{LINK}>)")
            self.assertEqual(self.frame(), before)

    def test_changed_card_keeps_notes_but_does_not_apply_to_replacement(self):
        fd = self.output_trigger()
        self.start(
            "sh",
            "-c",
            f"echo {LINK}; (read go < trigger; printf '\\033[1;1H{LINK}/new\\033[K') & exec bash --noprofile --norc -i",
        )
        wait("first link", lambda: "bracketed" in self.frame()["modes"])
        with self.window(plugin=RUST):
            x("key", "F6")
            open_form()
            x("type", "Old label")
            os.write(fd, b"go\n")
            wait("new link in Bash", lambda: LINK + "/new" in self.raw())
            sleep(0.2)
            submit()
            self.assertTrue(form())
            self.assertEqual(copy_draft(), "Old label")
            x("key", "Escape")
            wait("cancelled", lambda: not form())
            open_form()
            submit()
            wait("new card applied", lambda: not form())
            self.assertEqual(copy_draft(), LINK + "/new")


if __name__ == "__main__":
    unittest.main(verbosity=2)
