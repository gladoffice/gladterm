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


def card_actions():
    image = screen()
    # The button strip starts at the left of the card, above the source.
    y = next((y for y in range(90, 510) if image.getpixel((48, y)) == PURPLE), None)
    if y is None:
        return []
    return [
        (px + 10, y + 13)
        for px in range(25, 916)
        if image.getpixel((px, y + 4)) == PURPLE
        and image.getpixel((px - 1, y + 4)) != PURPLE
    ]


def open_review():
    click(*wait("review actions", card_actions)[0])
    wait("review form", form)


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
            open_review()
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
            open_review()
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
            self.assertFalse(card_actions())
            click(75, y + 63)
            self.assertEqual(clipboard(), "Lines 1–4")
            x("type", "readonly")
            self.assertFalse(form())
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
            open_review()
            x("type", "discard me")
            x("key", "Escape")
            wait("cancelled", lambda: not form())
            self.assertEqual(copy_draft(), "Prior note")
            open_review()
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

    def test_git_facts_wrap_and_actions_use_the_source_under_the_summary(self):
        (HOME / "original.rs").write_text(CODE + "\n")
        (HOME / "changed.rs").write_text(
            CODE.replace("attempt < 3", "let limit = 5;\n    attempt < limit") + "\n"
        )
        self.start(
            "sh",
            "-c",
            "printf '# Retry policy\\n'; git diff --no-index -U1 original.rs changed.rs | sed -n '/^@@ /,$p'; exec bash --noprofile --norc -i",
        )
        wait("diff ready", lambda: "bracketed" in self.frame()["modes"])
        hunk = self.raw().split("@@ ", 1)[1].split("\n$")[0]
        hunk = "@@ " + hunk
        self.assertIn("@@ -2,3 +2,4 @@ pub fn should_retry", hunk)
        with self.window(plugin=LUA) as app:
            before = self.frame()
            x("key", "F6")
            actions = wait("three actions", card_actions)
            self.assertEqual(len(actions), 3)
            y = headers()[0]
            capture("card-layout")
            for px, expected in [(100, "Lines 2–4"), (425, "Lines 2–5"), (750, "+1")]:
                click(px, y + 61)
                self.assertEqual(clipboard(), expected)
            click(760, y + 126)
            self.assertEqual(clipboard(), CODE.splitlines()[0])
            click(815, y)
            self.assertEqual(clipboard(), hunk)
            click(879, y)
            quote = "".join("> " + line + "\n" for line in hunk.splitlines())
            self.assertEqual(copy_draft(), quote)
            click(*actions[1])
            plan = quote + "Suggest a focused test plan for this change.\n" + hunk
            wait("test plan added", lambda: copy_draft() == plan)
            click(*actions[2])
            wait("explanation form", form)
            click(191, 604)
            x("type", "Why?")
            submit()
            wait("explanation added", lambda: not form())
            self.assertEqual(
                copy_draft(),
                plan + "\nExplain this change for a Maintainer.\nWhy?\n" + hunk,
            )
            click(42, y)
            wait("summary and buttons folded", lambda: not card_actions())
            click(42, y)
            wait("expanded", card_actions)
            win = x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            x("windowsize", win, 540, 866)
            wait(
                "third fact wraps into the next row",
                lambda: (
                    (narrow := card_actions()) and narrow[0][1] > actions[0][1] + 45
                ),
            )
            click(100, y + 126)
            self.assertEqual(clipboard(), "+1")
            self.assertEqual(self.frame(), before)

    def test_rust_url_group_can_copy_a_count_and_append_only_unique_links(self):
        other = LINK + "/guide"
        self.start(
            "sh",
            "-c",
            f"printf '{LINK}\\n{other}\\n{LINK}\\n'; exec bash --noprofile --norc -i",
        )
        wait("links ready", lambda: "bracketed" in self.frame()["modes"])
        with self.window(plugin=RUST):
            before = self.frame()
            x("key", "F6")
            actions = wait("URL actions", card_actions)
            click(690, headers()[0] + 60)
            self.assertEqual(clipboard(), "2")
            click(*actions[1])
            wait(
                "deduplicated in source order",
                lambda: copy_draft() == LINK + "\n" + other,
            )
            self.assertEqual(self.frame(), before)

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

    def test_summary_change_alone_invalidates_the_open_form(self):
        plugin = HOME / "jobs.lua"
        plugin.write_text("""
        function handle(e)
            if e.kind == "draft" then return {text=e.fields.note.." "..e.text} end
            return {readonly=false, blocks={{style="body", text=e.lines[2]}},
                sections={{id="job", kind="card", title="Build", start=0, count=1,
                    facts={{label="Job", value=e.lines[1]}},
                    actions={{id="note", label="Note", fields={
                        {id="note", label="Note", kind="text"}
                    }}}
                }}}
        end
        """)
        fd = self.output_trigger()
        self.start(
            "sh",
            "-c",
            r"printf 'first\nsame output\n'; (read go < trigger; printf '\033[1;1Hsecond\033[K') & exec bash --noprofile --norc -i",
        )
        wait("first build", lambda: "bracketed" in self.frame()["modes"])
        with self.window(plugin=plugin):
            x("key", "F6")
            open_form()
            x("type", "private")
            os.write(fd, b"go\n")

            def copied_second_job():
                click(130, headers()[0] + 60)
                return clipboard() == "second"

            wait("only summary value changed", copied_second_job)
            submit()
            self.assertTrue(form())
            self.assertEqual(copy_draft(), "private")
            x("key", "Escape")
            wait("cancelled", lambda: not form())
            open_form()
            x("type", "new")
            submit()
            wait("new build draft", lambda: not form())
            self.assertEqual(copy_draft(), "new same output")


if __name__ == "__main__":
    unittest.main(verbosity=2)
