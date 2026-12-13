"""Use inline Lua forms and Rust draft actions on a live Bash screen."""

import os
import unittest
from time import sleep

from editor import clipboard
from events import open_draft
from flow import ROOT, Desktop, capture, click, reader, screen, wait, x
from forms import LINK, RUST, form, paste, submit
from layout import HOME, drag

from plugins import copy_draft

LUA = ROOT / "plugins/inline.lua"
LINE = "**构建**  Track #42 before merging the fix for #107 today."
ASK = (48, 43, 73)
COPY = (33, 55, 83)


def buttons(color=ASK):
    # Find the top edge of each control. Its position depends on font shaping,
    # Markdown, window width and any controls inserted before it.
    pixels = screen().load()
    points = []
    y = 55
    while y < 470:
        edges = [
            i
            for i in range(25, 916)
            if pixels[i, y] == color
            and pixels[i - 1, y] != color
            and pixels[i + 8, y] == color
        ]
        if edges:
            points.extend((i + 10, y + 10) for i in edges)
            y += 24
        else:
            y += 1
    return points


class Inline(Desktop):
    def notes(self):
        (HOME / "release.md").write_text(
            "# Release checklist\n"
            "## Issues\n" + LINE + "\n"
            "## Verification\n"
            "Run `cargo test` and check the **Linux** build.\n"
        )
        self.start("sh", "-c", "cat release.md; exec bash --noprofile --norc -i")
        wait("Bash after cat", lambda: "bracketed" in self.frame()["modes"])

    def test_select_text_across_controls_and_ask_about_the_second_issue(self):
        self.notes()
        with self.window(plugin=LUA) as app:
            before = self.frame()
            x("key", "F6")
            first, second = wait("both issue references", buttons)
            self.assertEqual(first[1], second[1])
            x("type", "Release notes")
            self.assertEqual(drag(first[1], second[1]), LINE.replace("**", ""))
            click(*buttons(COPY)[0])
            self.assertEqual(clipboard(), "#42")
            click(*second)
            wait("issue form", form)
            paste("请确认回滚方案。")
            submit()
            wait("question appended", lambda: not form())
            self.assertEqual(
                copy_draft(), "Release notes\nWhat is next for #107?\n请确认回滚方案。"
            )
            x("key", "Right")
            capture("inline")
            win = x("search", "--onlyvisible", "--pid", app.pid).splitlines()[0]
            x("windowsize", win, 540, 866)

            def wrapped():
                points = buttons()
                if len(points) == 2 and points[1][1] > points[0][1]:
                    return points

            narrow = wait("second action moved to another line", wrapped)
            click(*narrow[0])
            wait("form on narrow screen", form)
            x("windowsize", win, 940, 866)
            wait("form at full width", form)
            submit()
            wait("first question appended", lambda: not form())
            self.assertTrue(copy_draft().endswith("\nWhat is next for #42?"))
            self.assertEqual(self.frame(), before)

    def test_redraw_during_an_inline_form_keeps_notes_and_draft_separate(self):
        fd = self.output_trigger()
        self.start(
            "sh",
            "-c",
            r"echo 'Track #42'; (read go < trigger; printf '\033[5;1HUpdated') & exec bash --noprofile --norc -i",
        )
        wait("Bash", lambda: "bracketed" in self.frame()["modes"])
        with self.window(plugin=LUA):
            x("key", "F6")
            point = wait("issue", buttons)[0]
            x("type", "Draft")
            click(*point)
            wait("issue form", form)
            x("type", "Private notes")
            os.write(fd, b"go\n")
            wait("new frame with the same issue", lambda: "Updated" in self.raw())
            sleep(0.2)
            submit()
            self.assertTrue(form())
            self.assertEqual(copy_draft(), "Private notes")
            x("key", "Escape")
            wait("cancel", lambda: not form())
            self.assertEqual(copy_draft(), "Draft")

    def test_observer_can_copy_the_issue_but_cannot_run_its_action(self):
        self.notes()
        with self.window("--observe", plugin=LUA):
            before = self.frame()
            x("key", "F6")
            wait("read-only Reader", reader)
            copy = wait("inline Copy", lambda: buttons(COPY))
            self.assertFalse(buttons())
            click(*copy[1])
            self.assertEqual(clipboard(), "#107")
            x("type", "ignored")
            x("key", "F6")
            wait("Bash", lambda: not reader())
            self.assertEqual(self.frame(), before)

    def test_event_plugin_cannot_install_actions_in_the_local_editor(self):
        self.shell()
        log = HOME / "issues.jsonl"
        log.write_text('{"issue":"#107"}\n')
        plugin = HOME / "issues.lua"
        plugin.write_text("""
        function handle(e)
            assert(e.kind == "events")
            return {readonly=false, blocks={{style="body", text=e.records[1].issue,
                links={{start=0, stop=4, copy=true, id="ask", label="Ask"}}}}}
        end
        """)
        with self.window("--events", log, plugin=plugin):
            before = self.frame()
            x("key", "F6")
            wait("event loaded", lambda: buttons(COPY))
            open_draft()
            x("type", "Private")
            self.assertFalse(buttons())
            click(*buttons(COPY)[0])
            self.assertEqual(clipboard(), "#107")
            self.assertEqual(copy_draft(), "Private")
            self.assertEqual(self.frame(), before)

    def test_rust_cites_the_url_without_other_words_or_sending_input(self):
        self.start(
            "sh", "-c", f"echo 'See {LINK} for more'; exec bash --noprofile --norc -i"
        )
        wait("Bash", lambda: "bracketed" in self.frame()["modes"])
        with self.window(plugin=RUST):
            before = self.frame()
            x("key", "F6")
            # The card header has a separate Format link button of the same color.
            copy = wait("inline Copy", lambda: buttons(COPY))[0]
            row = screen()
            cite = next(
                i for i in range(copy[0], 916) if row.getpixel((i, copy[1] - 6)) == ASK
            )
            click(*copy)
            self.assertEqual(clipboard(), LINK)
            click(cite + 10, copy[1])
            wait("only the URL in the draft", lambda: copy_draft() == f"<{LINK}>")
            self.assertEqual(self.frame(), before)


if __name__ == "__main__":
    unittest.main(verbosity=2)
