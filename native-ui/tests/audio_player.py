"""Play sound files in Editor with a program that only writes down what it gets."""

import json
import os
import shutil
import subprocess as sp
import sys
import unittest
import wave
from array import array
from contextlib import contextmanager
from pathlib import Path
from time import sleep
from unittest.mock import patch

import classic
import shared_editor
from builtin_views import ProjectDesktop, open_row
from cli import main
from editor import keys
from flow import ROOT, capture, click, count, editor_at_right, screen, wait, x

RATE = 8000
# Below the path and above the end of the pane.
PANE = (586, 140, 936, 850)
# The same for an Editor on top of Files in the left dock.
LEFT = (4, 140, 250, 850)
# Reads as fast as the sound would last and notes the loudness and time of each
# twentieth of a second.
PLAYER = """#!/usr/bin/python3
import json, os, sys, time
name, args = os.path.basename(sys.argv[0]), sys.argv[1:]
home = os.path.dirname(os.path.dirname(os.path.abspath(sys.argv[0])))
heard = open(f"{home}/heard", "a", buffering=1)
print(json.dumps({"player": name, "args": args, "pid": os.getpid()}), file=heard)
if os.path.exists(f"{home}/{name}-refuses"):
    sys.exit(1)
options = dict(option.split("=") for option in args if "=" in option)
second = 2 * int(options["--rate"]) * int(options["--channels"])
sound, size, start = open(args[-1], "rb", buffering=0), 0, time.monotonic()
while part := sound.read(second // 20):
    print(int.from_bytes(part[:2], "little"), time.monotonic(), file=heard)
    size += len(part)
    time.sleep(max(0, start + size / second - time.monotonic()))
"""


class Player(ProjectDesktop):
    """What the tests of sounds and videos share."""

    def setUp(self):
        super().setUp()
        self.tools = Path.cwd() / "tools"
        programs = self.tools / "bin"
        programs.mkdir(parents=True)
        for name in ("pw-play", "paplay", "aplay"):
            (programs / name).write_text(PLAYER)
            (programs / name).chmod(0o755)
        path = f"{programs}:{os.environ['PATH']}"
        self.enterContext(patch.dict(os.environ, PATH=path))

    @contextmanager
    def picture_of_failure(self):
        try:
            yield
        except Exception:
            name = f"failed-{Path(sys.argv[0]).stem}-{self._testMethodName}.png"
            screen().save(ROOT / "native-ui/target" / name)
            raise

    @contextmanager
    def project_window(self):
        with super().project_window() as app, self.picture_of_failure():
            yield app

    def runs(self):
        """Every player that was started, with the loudness of all it played."""
        heard = self.tools / "heard"
        result = []
        for line in heard.read_text().splitlines() if heard.exists() else []:
            if line.startswith("{"):
                result.append((json.loads(line), []))
            elif line:
                result[-1][1].append(int(line.split()[0]))
        return result

    def plays(self, runs):
        """Wait until the latest of this many players gets sound."""
        wait(f"player {runs}", lambda: len(r := self.runs()) == runs and r[-1][1])
        return self.runs()[-1]

    def running(self):
        return Path(f"/proc/{self.runs()[-1][0]['pid']}").exists()

    def open_player(self):
        open_row(58, 1)
        self.find_player()

    def find_player(self):
        wait("play button", lambda: count(classic.ACCENT, PANE) > 500)
        shot = screen()
        spots = [
            (x, y)
            for y in range(PANE[1], PANE[3])
            for x in range(PANE[0], PANE[2])
            if shot.getpixel((x, y)) == classic.ACCENT
        ]
        left, right = (f(x for x, _ in spots) for f in (min, max))
        top, bottom = (f(y for _, y in spots) for f in (min, max))
        # Only the round button has the accent color at the start.
        self.assertLess(abs((right - left) - (bottom - top)), 4)
        self.button = ((left + right) // 2, (top + bottom) // 2)
        middle = self.button[1]
        self.row = (right + 8, middle - 3, PANE[2], middle + 3)
        self.idle = self.icon()

    def icon(self):
        x, y = self.button
        return screen().crop((x - 9, y - 9, x + 9, y + 9)).tobytes()

    def done(self):
        """How much of the slider is filled, and its whole width."""
        filled, rest = (count(c, self.row) for c in (classic.ACCENT, classic.BORDER))
        return filled / max(filled + rest, 1)

    def slider(self):
        shot = screen()
        middle = self.button[1]
        return [
            x
            for x in range(self.row[0], self.row[2])
            if shot.getpixel((x, middle)) in (classic.ACCENT, classic.BORDER)
        ]


class AudioPlayer(Player):
    def write(self, seconds):
        """A sound that gets louder each second, starting with 1."""
        with wave.open(str(self.source.with_name("a.wav")), "wb") as file:
            file.setparams((1, 2, RATE, 0, "NONE", ""))
            for second in range(seconds):
                file.writeframes(array("h", [second + 1] * RATE).tobytes())

    def test_play_pause_and_seek(self):
        self.write(60)
        with self.project_window():
            self.open_player()
            capture("audio-player")
            sleep(0.5)
            self.assertEqual(self.runs(), [])

            keys("space")
            player, seconds = self.plays(1)
            self.assertEqual(player["player"], "pw-play")
            for option in ("--raw", "--format=s16", "--rate=8000", "--channels=1"):
                self.assertIn(option, player["args"])
            self.assertEqual(seconds[0], 1)
            wait("pause icon", lambda: self.icon() != self.idle)
            wait("moving slider", lambda: self.done() > 0.02)
            capture("audio-player-playing")

            keys("space")
            wait("silence", lambda: not self.running())
            wait("play icon", lambda: self.icon() == self.idle)
            stopped = self.runs()[-1][1][-1]
            here = self.done()
            keys("Right")
            wait("five seconds on", lambda: self.done() > here + 0.05)
            self.assertEqual(len(self.runs()), 1)
            keys("space")
            _, seconds = self.plays(2)
            self.assertIn(seconds[0] - stopped, (4, 5, 6))
            keys("Home")
            _, seconds = self.plays(3)
            self.assertEqual(seconds[0], 1)

            # At the very end, one press starts again.
            keys("space")
            wait("silence", lambda: not self.running())
            keys(*["Right"] * 12)
            wait("the end", lambda: self.done() > 0.98)
            keys("space")
            _, seconds = self.plays(4)
            self.assertEqual(seconds[0], 1)

            # Click in the middle and drag to the last quarter.
            slider = self.slider()
            at = [slider[len(slider) * part // 4] for part in range(4)]
            click(at[2], self.button[1])
            _, seconds = self.plays(5)
            self.assertIn(seconds[0], range(29, 33))
            y = self.button[1]
            x("mousemove", at[1], y, "mousedown", 1, "mousemove", at[2], y + 40)
            x("mousemove", at[3], y + 40)
            wait("slider below the pointer", lambda: self.done() > 0.7)
            self.assertEqual(len(self.runs()), 5)
            x("mouseup", 1)
            _, seconds = self.plays(6)
            self.assertIn(seconds[0], range(44, 48))
            x("mousemove", 760, 800)

            # Another file ends the sound.
            open_row(58, 2)
            wait("silence", lambda: not self.running())
            click(380, 380)

    @unittest.skipUnless(shutil.which("ffmpeg"), "FFmpeg")
    def test_sounds_that_ffmpeg_decodes(self):
        # The second half of the twelve seconds is loud.
        sound = r"aevalsrc=if(gte(t\,6)\,0.5*sin(5000*t)\,0):s=48000:d=12"
        files = [self.source.with_name(f"a.{end}") for end in ("m4a", "aac", "opus")]
        for file, codec in zip(files, ("aac", "aac", "libopus"), strict=True):
            made = ["-f", "lavfi", "-i", sound, "-c:a", codec, file]
            sp.run(["ffmpeg", "-v", "error", *made], check=True)

        def loud():
            return [100 < level < 65436 for level in self.runs()[-1][1]]

        def exercise(cli):
            for number, file in enumerate(files):
                cli.json("file", "open", file, "--focus")
                if not number:
                    editor_at_right()

                def shown(file=file):
                    return cli.json("editor", "show", file)

                wait("paused player", lambda: shown().get("sound") == "paused")
                self.assertAlmostEqual(shown()["length"], 12, delta=0.1)
                self.find_player()
                capture(f"audio-player-{file.suffix[1:]}")
                self.assertEqual(len(self.runs()), 2 * number)

                cli.json("editor", "play")
                player, _ = self.plays(2 * number + 1)
                for option in ("--rate=48000", "--channels=1"):
                    self.assertIn(option, player["args"])
                wait("moving slider", lambda: self.done() > 0.05)
                paused = cli.json("editor", "pause")
                wait("silence", lambda: not self.running())
                self.assertFalse(any(loud()), file)

                # From here to the end, which stands at the start again.
                keys("Right")
                at = paused["position"] + 5
                wait("later position", lambda at=at: shown()["position"] > at - 0.1)
                keys("space")
                self.plays(2 * number + 2)
                wait("the end", lambda: not self.running())
                wait("play icon", lambda: self.icon() == self.idle)
                self.assertEqual(self.done(), 0)
                parts = loud()
                self.assertGreater(sum(parts[-60:-20]), 30, file)
                self.assertAlmostEqual(len(parts) / 20, 12 - at, delta=0.5)

        def start(cli):
            with self.picture_of_failure():
                exercise(cli)

        main(start)

    def test_end_stands_at_the_start(self):
        self.write(2)
        with self.project_window():
            self.open_player()
            click(*self.button)
            x("mousemove", 760, 800)
            _, seconds = self.plays(1)
            wait("whole sound", lambda: not self.running())
            _, seconds = self.runs()[-1]
            # 20 parts each, and a few that arrived in two pieces.
            self.assertIn(seconds.count(1), range(20, 24))
            self.assertIn(seconds.count(2), range(20, 24))
            wait("play icon", lambda: self.icon() == self.idle)
            self.assertEqual(self.done(), 0)
            keys("space")
            _, seconds = self.plays(2)
            self.assertEqual(seconds[0], 1)
            click(380, 380)

    def test_a_sound_in_another_editor_pauses_this_one(self):
        self.write(60)
        other = self.source.with_name("b.wav")
        shutil.copy(self.source.with_name("a.wav"), other)
        with self.project_window():
            self.open_player()
            keys("space")
            first, _ = self.plays(1)
            wait("pause icon", lambda: self.icon() != self.idle)
            shared_editor.SharedEditor.open_left(
                self, other, lambda: count(classic.ACCENT, LEFT) > 500
            )
            self.assertTrue(self.running())
            keys("space")
            second, _ = self.plays(2)
            self.assertNotEqual(first["pid"], second["pid"])
            wait("silence", lambda: not Path(f"/proc/{first['pid']}").exists())
            wait("play icon on the right", lambda: self.icon() == self.idle)
            self.assertTrue(self.running())
            click(380, 380)

    def test_closing_the_editor_ends_the_sound(self):
        self.write(60)
        with self.project_window():
            self.open_player()
            keys("space")
            self.plays(1)
            self.assertTrue(self.running())
            click(924, 69)  # Close the Editor
            wait("silence", lambda: not self.running())
            wait("closed", lambda: not count(classic.ACCENT, PANE))
            click(380, 380)

    def test_next_player_if_one_knows_no_raw_sound(self):
        self.write(5)
        (self.tools / "pw-play-refuses").touch()
        with self.project_window():
            self.open_player()
            keys("space")
            player, seconds = self.plays(2)
            self.assertEqual(player["player"], "paplay")
            self.assertIn("--format=s16le", player["args"])
            self.assertEqual(seconds[0], 1)
            wait("moving slider", lambda: self.done() > 0.1)
            click(380, 380)

    def test_no_player_says_what_to_install(self):
        self.write(5)
        # Everything but the players of the system.
        players = {"pw-play", "paplay", "aplay"}
        path = []
        for i, folder in enumerate(map(Path, os.environ["PATH"].split(":"))):
            if not any((folder / name).exists() for name in players):
                path.append(folder)
                continue
            path.append(self.tools / f"system{i}")
            path[-1].mkdir()
            for file in folder.iterdir():
                if file.name not in players:
                    (path[-1] / file.name).symlink_to(file)
        path = ":".join(map(str, path))
        with patch.dict(os.environ, PATH=path), self.project_window():
            self.open_player()
            y = self.button[1]
            below = (PANE[0], y + 24, PANE[2], y + 70)
            quiet = screen().crop(below).tobytes()
            keys("space")
            wait("message", lambda: screen().crop(below).tobytes() != quiet)
            capture("audio-player-missing")
            wait("play icon", lambda: self.icon() == self.idle)
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
