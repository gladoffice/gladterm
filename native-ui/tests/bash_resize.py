"""Check Readline prompt redraw after Files and Editor narrow the terminal."""

import os
import sys
import unittest
from contextlib import chdir
from pathlib import Path
from tempfile import TemporaryDirectory

from builtin_views import file_row, file_visible
from crash import window
from flow import Desktop, click, terminal_active, wait, x

BASH = "/bin/bash"
PROMPT = "demo@desktop-XPS-15-9520:/data/example/projects/gladterm$ "
PS1 = (
    r"\[\e]0;test\a\]\[\033[01;32m\]demo@desktop-XPS-15-9520\[\033[00m\]:"
    r"\[\033[01;34m\]/data/example/projects/gladterm\[\033[00m\]$ "
)


class BashResize(Desktop):
    def test_colored_prompt_reflows_and_erases_at_the_caret(self):
        folder = self.enterContext(TemporaryDirectory(dir=Path.home()))
        self.enterContext(chdir(folder))
        Path("sample.rs").write_text("fn main() {}\n")
        self.start("env", "PS1=" + PS1, BASH, "--noprofile", "--norc", "-i")

        def at_prompt(text):
            frame = self.frame()
            line = "".join(run[1] for row in frame["lines"] for run in row)
            return line.rstrip() == (PROMPT + text).rstrip() and frame["cursor"] == [
                len(PROMPT) + len(text),
                0,
            ]

        with window(self.sid) as wid:
            wait("visible prompt", lambda: terminal_active() and at_prompt(""))
            x("key", "ctrl+shift+b")
            wait("Files", lambda: file_visible(0))
            click(95, file_row(0))
            wait(
                "prompt wrapped beside Editor",
                lambda: self.frame()["cols"] < len(PROMPT),
            )
            click(370, 510)
            for draft in ["", "xyz"]:
                if draft:
                    x("type", draft)
                x("windowsize", wid, 1540, 1040)
                wait(
                    "expanded terminal", lambda: self.frame()["cols"] > len(PROMPT) + 15
                )
                wait(
                    "caret after prompt and draft", lambda draft=draft: at_prompt(draft)
                )
                x("type", "abcde")
                wait("text at caret", lambda draft=draft: at_prompt(draft + "abcde"))
                x("key", *(["BackSpace"] * 5))
                wait(
                    "Backspace removed all five letters",
                    lambda draft=draft: at_prompt(draft),
                )
                x("windowsize", wid, 940, 866)
                wait("wrapped again", lambda: self.frame()["cols"] < len(PROMPT))


if __name__ == "__main__":
    if len(sys.argv) > 1:
        BASH = os.path.abspath(sys.argv.pop())
    unittest.main()
