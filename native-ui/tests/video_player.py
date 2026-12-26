"""Play a video in Editor with a sound player that only writes down what it gets."""

import json
import os
import shutil
import subprocess as sp
import unittest
from pathlib import Path
from time import monotonic, sleep

import audio_player
import classic
from audio_player import PANE
from builtin_views import open_row
from editor import keys
from flow import ROOT, capture, click, count, wait, x
from PIL import ImageGrab

# 640 × 360 pixels for 12 seconds. Each second has its own color and gets louder.
VIDEO = ROOT / "native-ui/tests/data/colors.mkv"
COLORS = [
    *((255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0), (255, 0, 255)),
    *((0, 255, 255), (255, 255, 255), (0, 0, 0), (128, 128, 128), (255, 165, 0)),
    *((128, 0, 128), (0, 128, 0)),
]
# FFmpeg spreads the one channel over two with the same power.
LOUDER = 707
# Inside of the picture, which lies in the middle of the pane.
MIDDLE = (761, 465)


def color():
    """The second of the video whose color the pane shows, or nothing."""
    x, y = MIDDLE
    box = (x, y, x + 1, y + 1)
    shown = ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=box).getpixel((0, 0))
    for second, expected in enumerate(COLORS):
        if all(abs(a - b) < 12 for a, b in zip(shown, expected, strict=True)):
            return second
    return None


def later(second):
    """Wait until the video shows this second. A slow runner can miss some."""
    wait(f"second {second}", lambda: (color() or 0) >= second)


def decoders():
    """Every FFmpeg that is running."""
    found = []
    for process in Path("/proc").glob("[0-9]*"):
        try:
            program = (process / "cmdline").read_bytes().split(b"\0")[0]
        except OSError:
            continue
        if program.rsplit(b"/", 1)[-1] == b"ffmpeg":
            found.append(process.name)
    return found


def gladterm(*args):
    command = [ROOT / "gladterm", *args, "--json"]
    return json.loads(sp.check_output(command, timeout=30))


def memory(app):
    """What belongs to the window alone, in MiB."""
    text = Path(f"/proc/{app.pid}/smaps_rollup").read_text()
    return int(text.split("Private_Dirty:")[1].split()[0]) // 1024


class VideoPlayer(audio_player.Player):
    def open_video(self, video=VIDEO):
        shutil.copy(video, self.source.with_name("a.mkv"))
        self.open_player()
        wait("first picture", lambda: color() == 0)

    def silence(self):
        wait("silence", lambda: not self.running())
        wait("no decoder", lambda: not decoders())
        wait("play icon", lambda: self.icon() == self.idle)

    def test_play_pause_and_seek(self):
        with self.project_window():
            self.open_video()
            capture("video-player")
            sleep(0.5)
            self.assertEqual((color(), self.runs(), decoders()), (0, [], []))

            keys("space")
            self.plays(1)
            wait("pause icon", lambda: self.icon() != self.idle)
            later(1)
            capture("video-player-playing")
            click(*MIDDLE)
            self.silence()
            here = color()
            self.assertIn(int(self.done() * 12), (here - 1, here, here + 1))
            sleep(1.2)
            self.assertEqual(color(), here)

            # Pictures at other times, still without any sound.
            keys("Home")
            wait("the start", lambda: color() == 0)
            self.assertEqual(self.done(), 0)
            keys("Right")
            wait("five seconds on", lambda: color() == 5)
            slider = self.slider()
            click(slider[int(len(slider) * 6.5 / 12)], self.button[1])
            wait("the middle", lambda: color() == 6)
            self.assertEqual(len(self.runs()), 1)

            keys("space")
            self.plays(2)
            wait("sound", lambda: any(self.heard()))
            self.assertEqual(next(filter(None, self.heard())), 7)
            later(7)

            # Another file ends both.
            open_row(58, 2)
            wait("silence", lambda: not self.running())
            wait("no decoder", lambda: not decoders())
            click(380, 380)

    def heard(self):
        """The seconds of the video that the last player got, counted from 1."""
        return [round(level / LOUDER) for level in self.runs()[-1][1]]

    def test_pictures_and_sound_go_together_until_the_end(self):
        with self.project_window():
            self.open_video()
            keys("space")
            self.plays(1)
            shown = {}
            deadline = monotonic() + 60
            while self.running() and monotonic() < deadline:
                now = color()
                shown.setdefault(now, monotonic())
                sleep(0.01)
            heard = {}
            for line in (self.tools / "heard").read_text().splitlines()[1:]:
                level, time = line.split()
                heard.setdefault(round(int(level) / LOUDER) - 1, float(time))
            late = sorted(
                shown[second] - heard[second]
                for second in range(1, 12)
                if second in shown and second in heard
            )
            print("Pictures after their sound left the pipe", late)
            self.assertGreater(len(late), 4)
            # A player holds the sound for 100 ms, so both are together at 0.1.
            # A slow runner draws many pictures late, but hardly all of them.
            self.assertLess(late[0], 0.25)
            self.assertGreater(late[len(late) // 2], 0)

            self.silence()
            wait("the start", lambda: color() == 0)
            self.assertEqual(self.done(), 0)
            click(380, 380)

    def test_pictures_leave_the_memory(self):
        with self.project_window() as app:
            self.open_video()
            command = [ROOT / "gladterm", "editor", "set", "--zoom", "100"]
            sp.run(command, check=True, stdout=sp.DEVNULL)
            keys("space")
            later(2)
            used = [memory(app)]
            while self.running():
                used.append(memory(app))
                sleep(0.3)
            print("MiB of the window while it plays", used)
            # All of the pictures together would need about 200 MiB.
            self.assertLess(max(used) - used[0], 90)
            self.silence()
            click(380, 380)

    def test_hiding_and_closing_the_editor(self):
        with self.project_window():
            self.open_video()
            keys("space")
            self.plays(1)
            later(1)
            # Git covers the Editor, and only the sound goes on.
            gladterm("dock", "new", "git", "--to", "right")
            wait("covered", lambda: color() is None)
            sleep(2.5)
            self.assertTrue(self.running())
            paused = gladterm("editor", "pause")
            self.assertEqual(paused["sound"], "paused")
            wait("silence", lambda: not self.running())
            gladterm("dock", "show", "editor")
            # The next picture can belong to the next second.
            at = paused["position"]
            wait("its picture", lambda: color() in (int(at), int(at + 0.05)))
            sp.run([ROOT / "gladterm", "dock", "hide", "git"], check=True, timeout=30)

            click(*self.button)
            self.plays(2)
            click(924, 69)  # Close the Editor
            wait("silence", lambda: not self.running())
            wait("no decoder", lambda: not decoders())
            wait("closed", lambda: not count(classic.ACCENT, PANE))
            click(380, 380)

    def test_a_computer_without_sound_shows_the_pictures(self):
        for name in ("pw-play", "paplay", "aplay"):
            (self.tools / f"{name}-refuses").touch()
        with self.project_window():
            self.open_video()
            self.assertEqual(gladterm("editor", "play")["sound"], "playing")
            later(2)
            # The message above the picture leaves the picture alone.
            self.assertTrue(gladterm("editor", "show")["error"])
            capture("video-player-no-sound")
            wait("the end", lambda: self.icon() == self.idle)
            wait("the start", lambda: color() == 0)
            click(380, 380)

    @unittest.skipUnless(shutil.which("ffmpeg"), "FFmpeg")
    def test_a_video_without_sound(self):
        silent = self.tools / "silent.mkv"
        copy = ["-an", "-c", "copy", silent]
        sp.run(["ffmpeg", "-v", "error", "-i", VIDEO, *copy], check=True)
        with self.project_window():
            self.open_video(silent)
            keys("space")
            later(1)
            x("mousemove", 760, 800)
            keys("space")
            wait("play icon", lambda: self.icon() == self.idle)
            wait("no decoder", lambda: not decoders())
            here = color()
            sleep(1.2)
            self.assertEqual(color(), here)
            self.assertEqual(self.runs(), [])
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
