"""Find a real local edit request without launching a harness or losing focus."""

import json
import unittest
from pathlib import Path

from builtin_views import ProjectDesktop, file_row, text_at
from editor import check_draft, clipboard, keys
from file_browser import choose
from flow import click, return_to_main, title, wait
from primary import put


class Related(ProjectDesktop):
    def test_file_and_editor_find_the_prompt_for_an_edit(self):
        log = Path.home() / ".claude/projects/demo/session.jsonl"
        log.parent.mkdir(parents=True, exist_ok=True)
        prompt = "Fix the greeting for 中文 names."
        edit = {
            "type": "tool_use",
            "name": "Edit",
            "input": {"file_path": str(self.source.resolve())},
        }
        with log.open("w") as stream:
            for role, content in [
                ("user", prompt),
                ("assistant", [edit]),
                ("user", "Read src/main.rs later"),
            ]:
                record = {
                    "type": role,
                    "sessionId": "demo",
                    "cwd": str(Path.cwd()),
                    "message": {"role": role, "content": content},
                }
                print(json.dumps(record), file=stream)

        def verify(wid):
            title(wid, "AI conversations")
            put("clipboard", "waiting")

            def copied():
                keys("ctrl+shift+c")
                return clipboard() == prompt

            wait("original prompt for this file", copied)
            keys("Escape")
            return_to_main(wid)

        with self.project_window() as wid:
            choose(1, "related")
            verify(wid)
            click(58, file_row(1))
            wait("editor code", lambda: text_at((630, 145, 741, 160)))
            click(670, 150)
            keys("alt+h")
            verify(wid)
            click(670, 150)
            check_draft(self.source.read_text())
            click(380, 380)


if __name__ == "__main__":
    unittest.main(verbosity=2)
