"""Bash and Zsh tabs mark prompts and commands with OSC 133. Exact bytes on a PTY."""

import os
import pty
import re
import select
import shutil
import tempfile
import time
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MARK = re.compile(rb"\x1b\]133;([^\a\x1b]*)\a")
BASH = [
    "/bin/bash",
    "--noprofile",
    "--rcfile",
    str(ROOT / "shell/gladterm-bashrc"),
    "-i",
]


class Shell(unittest.TestCase):
    def start(self, argv, files, **env):
        self.home = Path(self.enterContext(tempfile.TemporaryDirectory()))
        for name, text in files.items():
            (self.home / name).write_text(text)
        env = {
            "HOME": str(self.home),
            "TERM": "xterm-256color",
            "PATH": "/usr/bin:/bin",
            "GLADTERM_SHELL_MARKS": "1",
            **env,
        }
        self.output = b""
        self.pid, self.tty = pty.fork()
        if self.pid == 0:
            os.chdir(self.home)
            os.execve(argv[0], argv, env)
        self.addCleanup(os.waitpid, self.pid, 0)
        self.addCleanup(os.close, self.tty)

    def until(self, text):
        """The output up to and including this text."""
        deadline = time.monotonic() + 15
        while text not in self.output:
            left = deadline - time.monotonic()
            self.assertGreater(left, 0, f"Expected {text!r}, saw {self.output!r}")
            if select.select([self.tty], [], [], left)[0]:
                self.output += os.read(self.tty, 65536)
        before, _, self.output = self.output.partition(text)
        return before + text

    def run_line(self, line, end):
        os.write(self.tty, line.encode() + b"\r")
        return self.until(end)


class Bash(Shell):
    PROMPT = b"P> \x1b]133;B\a"

    def bash(self, rc, prompt=PROMPT, **env):
        self.start(BASH, {".bashrc": rc}, **env)
        return self.until(prompt)

    def test_prompt_command_and_exit_code(self):
        first = self.bash("PS1='P> '\n")
        self.assertIn(b"\x1b]133;D;0\a\x1b]133;A\aP> \x1b]133;B\a", first)
        # Bracketed paste of readline surrounds the marks. The output does not.
        out = self.run_line("(printf 'o\\n'; exit 3)", self.PROMPT)
        self.assertIn(b"\x1b]133;C\ao\r\n", out)
        self.assertEqual(MARK.findall(out), [b"C", b"D;3", b"A", b"B"])
        # An empty line runs nothing.
        self.assertNotIn(b"C", MARK.findall(self.run_line("", self.PROMPT)))

    def test_the_setting_turns_marks_off(self):
        out = self.bash("PS1='P> '\n", b"P> ", GLADTERM_SHELL_MARKS="0")
        out += self.run_line("echo $PS1", b"\rP>\r\n")
        self.assertEqual(MARK.findall(out), [])

    def test_hooks_of_the_user_see_the_same_state(self):
        self.bash(
            "PS1='P> '\n"
            "PROMPT_COMMAND=('S=\"$? ${PIPESTATUS[*]}\"' 'T=$?')\n"
            "trap 'L=$BASH_COMMAND' DEBUG\n"
        )
        self.run_line("false | (exit 4)", self.PROMPT)
        out = self.run_line('echo "<$S>"', self.PROMPT)
        self.assertIn(b"<4 1 4>", out)

    def test_marks_of_the_user_are_not_doubled(self):
        own = r"PS1='\[\e]133;A\a\]P> \[\e]133;B\a\]'"
        self.assertEqual(MARK.findall(self.bash(own + "\n")), [b"A", b"B"])

    def test_strict_and_nested_shells(self):
        self.bash("set -u\nPS1='P> '\n")
        self.run_line("PS1='N''> ' bash --norc", b"N> ")
        out = self.run_line("echo $GLADTERM_SHELL_MARKS.", b"N> ")
        self.assertIn(b"\r.\r\n", out)
        self.assertEqual(MARK.findall(out), [])


@unittest.skipUnless(shutil.which("zsh"), "zsh missing")
class Zsh(Shell):
    def zsh(self, rc, prompt, **env):
        folder = str(ROOT / "shell/gladterm-zsh")
        # Debian and Ubuntu would ask about the owner of completion folders.
        files = {
            ".zshrc": "unsetopt global_rcs\n" + rc,
            ".zshenv": "skip_global_compinit=1\n",
        }
        self.start([shutil.which("zsh"), "-i"], files, ZDOTDIR=folder, **env)
        return self.until(prompt)

    def test_prompt_command_and_exit_code(self):
        end = b"P> \x1b]133;B\a"
        first = self.zsh("PS1='P> '\n", end)
        self.assertEqual(MARK.findall(first), [b"A", b"B"])
        out = self.run_line("(print o; exit 3)", end)
        self.assertIn(b"\x1b]133;C\ao\r\n", out)
        self.assertEqual(MARK.findall(out), [b"C", b"D;3", b"A", b"B"])
        self.assertEqual(MARK.findall(self.run_line("", end)), [b"A", b"B"])

    def test_the_setting_turns_marks_off(self):
        out = self.zsh("PS1='P> '\n", b"P> ", GLADTERM_SHELL_MARKS="0")
        out += self.run_line("print -r -- done.", b"\ndone.")
        self.assertEqual(MARK.findall(out), [])

    def test_hooks_of_the_user_see_the_same_state(self):
        end = b"P> \x1b]133;B\a"
        self.zsh("PS1='P> '\nprecmd() { S=\"$? $pipestatus\" }\n", end)
        self.run_line("false | (exit 4)", end)
        self.assertIn(b"<4 1 4>", self.run_line('print "<$S>"', end))


if __name__ == "__main__":
    unittest.main()
