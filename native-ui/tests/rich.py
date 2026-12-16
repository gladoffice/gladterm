"""Read real Markdown and git output, then inspect a streaming local event card."""

import json
import unittest
from pathlib import Path

from editor import check_draft, clipboard
from flow import Desktop, capture, click, count, reader, screen, wait, x
from layout import drag, headers

from plugins import command

HOME = Path.home()
CODE = """pub fn should_retry(attempt: u8) -> bool {
    // Limit retries on a slow connection.
    attempt < 3
}"""
URL = "https://example.org/retries_(HTTP)"
HUNK = """@@ -1,4 +1,4 @@
 pub fn should_retry(attempt: u8) -> bool {
     // Limit retries on a slow connection.
-    attempt < 3
+    attempt < 5
 }"""


class RichReader(Desktop):
    def test_select_filter_and_quote_git_output_without_changing_shell(self):
        def copied(expected):
            wait(f"copied {expected!r}", lambda: clipboard() == expected)

        (HOME / "guide.md").write_text(
            "# Retry policy\n"
            "Increase the **retry limit** from `3` to `5` for *slow connections*.\n"
            f"设计说明   **[Connection guide]({URL})**\n"
            f"```rust\n{CODE}\n```\n"
        )
        (HOME / "before.rs").write_text(CODE + "\n")
        (HOME / "after.rs").write_text(CODE.replace("3", "5") + "\n")
        self.start(
            "sh",
            "-c",
            "cat guide.md; git diff --no-index before.rs after.rs | sed -n '/^@@ /,$p'; "
            "exec bash --noprofile --norc -i",
        )
        wait("Bash after git diff", lambda: "bracketed" in self.frame()["modes"])
        with self.window():
            before = self.frame()
            self.assertIn(HUNK, self.raw())
            x("key", "F6")
            wait("fenced Rust and unified diff", lambda: len(headers()) == 2)
            code, diff = headers()
            capture("rich-reader")
            self.assertGreater(
                count((212, 173, 255), (60, code + 21, 800, diff - 30)), 0
            )
            self.assertGreater(count((120, 56, 72), (120, diff + 22, 705, 650)), 0)
            self.assertGreater(count((35, 100, 81), (120, diff + 22, 705, 650)), 0)
            img = screen()
            pos = next(
                (i, j)
                for j in range(90, code)
                for i in range(255, 830)
                if img.getpixel((i, j)) == (33, 55, 83)
            )
            click(pos[0] + 12, pos[1] + 10)
            copied(URL)
            drag(code - 80, code - 47)
            copied(
                "Increase the retry limit from 3 to 5 for slow connections.\n设计说明   Connection guide  "
                + URL
            )
            click(815, code)
            copied(CODE)
            click(720, diff)
            wait(
                "context hidden",
                lambda: screen().getpixel((880, diff + 62)) == (56, 35, 46),
            )
            drag(diff + 34, diff + 85)
            copied("@@ -1,4 +1,4 @@\n-    attempt < 3\n+    attempt < 5")
            click(815, diff)
            copied(HUNK)
            click(875, diff)
            check_draft("".join(f"> {line}\n" for line in HUNK.splitlines()))
            click(715, diff)
            wait(
                "context restored",
                lambda: screen().getpixel((880, diff + 62)) == (21, 31, 44),
            )
            self.assertEqual(before, self.frame())
            x("key", "F6")
            wait("return to grid", lambda: not reader())
            command("echo $((7*9))")
            wait("same shell", lambda: "\n63\n" in self.raw())

    def test_lua_chooses_markdown_for_only_one_paragraph(self):
        source = "**Notice** on `main`"
        (HOME / "note.md").write_text(source + "\n")
        plugin = HOME / "note.lua"
        plugin.write_text("""
function handle(e)
    return {readonly=true, blocks={
        {text=e.lines[1], style="body"},
        {text=e.lines[1], style="markdown"}
    }, sections={{id="one", title="Comparison", kind="card", start=0, count=2}}}
end
""")
        self.start("sh", "-c", "cat note.md; exec bash --noprofile --norc -i")
        wait("visible file", lambda: source in self.raw())
        with self.window(plugin=plugin):
            x("key", "F6")
            head = wait("Lua comparison", headers)[0]
            self.assertEqual(drag(head + 38, head + 70), source + "\nNotice on main")
            click(800, head)
            self.assertEqual(drag(head + 38, head + 70), source + "\n" + source)
            click(800, head)
            self.assertEqual(drag(head + 38, head + 70), source + "\nNotice on main")

    def test_card_source_preview_and_repaint(self):
        self.shell()
        log = HOME / "response.jsonl"

        def append(index, text):
            with log.open("a") as out:
                print(
                    json.dumps(
                        {
                            "event": "message",
                            "session_id": "demo",
                            "message_id": "one",
                            "index": index,
                            "delta": text,
                            "final": index == 1,
                        }
                    ),
                    file=out,
                )

        original = "Review **配置** with `read`\n  - [x] **Retry**"
        snippet = "\n```python\ndef read():\n    return '你好'\n```"
        snippet += "\n```diff\n@@ -3 +8 @@\n-v1\n+v2\n```"
        append(0, original + snippet)
        with self.window("--events", str(log)):
            before = self.frame()
            x("key", "F6")
            head = wait("streaming message", headers)[0]
            bounds = (120, head + 22, 705, 650)
            self.assertGreater(count((120, 56, 72), bounds), 0)
            self.assertGreater(count((35, 100, 81), bounds), 0)
            self.assertEqual(
                drag(head + 38, head + 70), "Review 配置 with read\n  ☑  Retry"
            )
            click(800, head)
            self.assertEqual(drag(head + 38, head + 70), original)
            self.assertEqual(count((120, 56, 72), bounds), 0)
            click(879, head)
            self.assertEqual(clipboard(), original + snippet)
            # The replacement opens in Preview. Releasing the old Preview
            # button over the new Source button must not switch it back.
            x("mousemove", 800, head, "mousedown", 1)
            try:
                append(1, "\n**Done**")
                wait("updated preview", lambda: count((35, 100, 81), bounds) > 0)
            finally:
                x("mouseup", 1)

            def complete():
                click(879, head)
                return clipboard() == original + snippet + "\n**Done**"

            wait("full message including markdown", complete)
            self.assertEqual(drag(head + 38, head + 38), "Review 配置 with read")
            self.assertEqual(before, self.frame())


if __name__ == "__main__":
    unittest.main()
