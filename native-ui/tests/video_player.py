"""Play a video in Editor with a sound player that only writes down what it gets."""

import os
import shutil
import signal
import subprocess as sp
import unittest
from contextlib import contextmanager, suppress
from pathlib import Path
from time import monotonic, sleep

import audio_player
import classic
from audio_player import PANE
from builtin_views import open_row
from cli import APP, main
from editor import keys
from flow import ROOT, capture, click, count, editor_at_right, wait, x
from PIL import Image, ImageGrab

# 640 × 360 pixels for 12 seconds. Each second has its own color and gets louder.
VIDEO = ROOT / "native-ui/tests/data/colors.mkv"
# Its first eight seconds, as an iPhone stores them.
LIVE = ROOT / "native-ui/tests/data/live.mov"
COLORS = [
    *((255, 0, 0), (0, 255, 0), (0, 0, 255), (255, 255, 0), (255, 0, 255)),
    *((0, 255, 255), (255, 255, 255), (0, 0, 0), (128, 128, 128), (255, 165, 0)),
    *((128, 0, 128), (0, 128, 0)),
]
# FFmpeg spreads the one channel over two with the same power.
LOUDER = 707
# Inside of the picture, which lies in the middle of the pane.
MIDDLE = (761, 465)


# No second has this color.
PHOTO = (90, 160, 40)


def pixel(point):
    x, y = point
    box = (x, y, x + 1, y + 1)
    return ImageGrab.grab(xdisplay=os.environ["DISPLAY"], bbox=box).getpixel((0, 0))


def near(shown, expected):
    return all(abs(a - b) < 12 for a, b in zip(shown, expected, strict=True))


def color():
    """The second of the video whose color the pane shows, or nothing."""
    shown = pixel(MIDDLE)
    for second, expected in enumerate(COLORS):
        if near(shown, expected):
            return second
    return None


def later(second):
    """Wait until the video shows this second. A slow runner can miss some."""
    wait(f"second {second}", lambda: (color() or 0) >= second)


def decoders():
    """Every FFmpeg that a program of this test started, by its private home."""
    home = f"HOME={Path.home()}".encode()
    found = []
    for process in Path("/proc").glob("[0-9]*"):
        try:
            program = (process / "cmdline").read_bytes().split(b"\0")[0]
        except OSError:
            continue
        if program.rsplit(b"/", 1)[-1] != b"ffmpeg":
            continue
        # Its own environment is empty. Others belong to other users.
        try:
            parent = (process / "stat").read_text().rsplit(")", 1)[1].split()[1]
            environment = Path(f"/proc/{parent}/environ").read_bytes()
        except OSError:
            continue
        if home in environment.split(b"\0"):
            found.append(process.name)
    return found


def memory(pid):
    """What belongs to the window alone, in MiB."""
    text = Path(f"/proc/{pid}/smaps_rollup").read_text()
    return int(text.split("Private_Dirty:")[1].split()[0]) // 1024


class VideoPlayer(audio_player.Player):
    @contextmanager
    def project_window(self, video=VIDEO):
        shutil.copy(video, self.source.with_name("a.mkv"))
        with super().project_window() as app:
            yield app

    def with_commands(self, exercise):
        """In a window of its own service, because only that takes commands."""
        video = self.source.with_name("a.mkv")
        shutil.copy(VIDEO, video)

        def start(cli):
            with self.picture_of_failure():
                cli.json("file", "open", video, "--keep", "--focus")
                editor_at_right()
                self.find_player()
                wait("first picture", lambda: color() == 0)
                exercise(cli)

        main(start)

    def open_video(self):
        self.open_player()
        wait("first picture", lambda: color() == 0)

    def silent(self):
        wait("silence", lambda: not self.running())
        wait("no decoder", lambda: not decoders())

    def silence(self):
        self.silent()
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
        def exercise(cli):
            cli.json("editor", "set", "--zoom", "100")
            keys("space")
            later(2)
            used = [memory(cli.window)]
            while self.running():
                used.append(memory(cli.window))
                sleep(0.3)
            print("MiB of the window while it plays", used)
            # All of the pictures together would need about 200 MiB.
            self.assertLess(max(used) - used[0], 90)
            self.silence()

        self.with_commands(exercise)

    def test_hiding_and_closing_the_editor(self):
        def exercise(cli):
            keys("space")
            self.plays(1)
            later(1)
            # Git covers the Editor, and only the sound goes on.
            cli.json("dock", "new", "git", "--to", "right")
            wait("covered", lambda: color() is None)
            wait("pictures at rest", lambda: len(decoders()) == 1)
            sleep(1.2)
            self.assertTrue(self.running())
            paused = cli.json("editor", "pause")
            self.assertEqual(paused["sound"], "paused")
            wait("silence", lambda: not self.running())
            cli.json("dock", "show", "editor")
            # The next picture can belong to the next second.
            at = paused["position"]
            wait("its picture", lambda: color() in (int(at), int(at + 0.05)))
            cli.text("dock", "hide", "git")

            click(*self.button)
            self.plays(2)
            click(924, 69)  # Close the Editor
            wait("silence", lambda: not self.running())
            wait("no decoder", lambda: not decoders())
            wait("closed", lambda: not count(classic.ACCENT, PANE))

        self.with_commands(exercise)

    def test_a_computer_without_sound_shows_the_pictures(self):
        for name in ("pw-play", "paplay", "aplay"):
            (self.tools / f"{name}-refuses").touch()

        def exercise(cli):
            self.assertEqual(cli.json("editor", "play")["sound"], "playing")
            later(2)
            # The message above the picture leaves the picture alone.
            self.assertTrue(cli.json("editor", "show")["error"])
            capture("video-player-no-sound")
            wait("the end", lambda: self.icon() == self.idle)
            wait("the start", lambda: color() == 0)

        self.with_commands(exercise)

    def test_a_photo_plays_the_video_of_the_same_name(self):
        def exercise(cli):
            photo = self.source.with_name("IMG_1.JPG")
            # Another shape than the video.
            Image.new("RGB", (600, 600), PHOTO).save(photo, quality=95)
            shutil.copy(LIVE, photo.with_suffix(".MOV"))
            shown = lambda: near(pixel(MIDDLE), PHOTO)
            cli.json("file", "open", photo, "--focus")
            wait("the photo", shown)
            # The button appears once the video is found.
            wait("the button", lambda: cli.json("editor", "show").get("sound"))
            wait("no decoder", lambda: not decoders())
            self.assertEqual(self.runs(), [])
            capture("live-photo")

            keys("space")
            wait("the sound", lambda: len(self.runs()) == 1)
            later(1)
            capture("live-photo-playing")
            wait("the photo again", shown)
            self.silent()

            # Pausing keeps the moment, and the start is the photo.
            cli.json("editor", "play")
            later(1)
            cli.json("editor", "pause")
            self.silent()
            self.assertIn(color(), range(1, 8))
            keys("Home")
            wait("the photo at the start", shown)

        self.with_commands(exercise)

    def photo(self, name):
        photo = self.source.with_name(name)
        Image.new("RGB", (600, 600), PHOTO).save(photo, quality=95)
        shutil.copy(LIVE, photo.with_suffix(".MOV"))
        return photo

    def test_the_video_of_a_photo_is_found_behind_another_tab(self):
        def held_search(cli, photo):
            """Open a photo and hold the program that looks for its video."""
            command = [APP, "file", "open", photo, "--keep"]
            with sp.Popen(command, stdout=sp.DEVNULL):
                deadline = monotonic() + 10
                # The program lives only for a moment, and a command takes longer.
                look = monotonic() + 0.5
                while monotonic() < deadline:
                    for program in map(int, decoders()):
                        with suppress(ProcessLookupError):
                            os.kill(program, signal.SIGSTOP)
                            return program
                    if monotonic() > look:
                        if cli.json("editor", "show").get("sound"):
                            break
                        look = monotonic() + 0.5
            return None

        def exercise(cli):
            # The keyboard in the Editor would keep commands from showing tabs.
            cli.text("pane", "focus", "--pane", cli.active())
            wait("no decoder", lambda: not decoders())
            for n in range(40):
                photo = self.photo(f"IMG_{n}.JPG")
                if program := held_search(cli, photo):
                    break
            else:
                self.fail("every search ended too soon")
            try:
                documents = cli.json("editor", "list")["documents"]
                self.assertEqual(
                    [d["path"] for d in documents if d["current"]],
                    [str(photo.resolve())],
                )
                cli.json("editor", "show", self.source.with_name("a.mkv"))
            finally:
                with suppress(ProcessLookupError):
                    os.kill(program, signal.SIGCONT)
            wait("the search is over", lambda: not decoders())
            sound = lambda: cli.json("editor", "show", photo).get("sound")
            wait("the button", lambda: sound() == "paused")

        self.with_commands(exercise)

    def test_a_live_photo_keeps_its_video_only_with_its_name(self):
        def exercise(cli):
            terminal = cli.active()
            cli.text("pane", "focus", "--pane", terminal)
            photo, behind = self.photo("IMG_1.JPG"), self.photo("IMG_2.JPG")
            sound = lambda photo: cli.json("editor", "show", photo).get("sound")

            def silent(photo):
                wait("no button", lambda: sound(photo) is None)
                wait("no search", lambda: not decoders())
                self.assertIsNone(sound(photo))

            def rename(old, name):
                cli.text("file", "rename", old, name)
                return old.with_name(name)

            for file in (behind, photo):
                cli.json("file", "open", file, "--keep")
                wait("the button", lambda file=file: sound(file) == "paused")
            # No video has the new name, for the photo that is shown and behind.
            photo, behind = rename(photo, "new-1.JPG"), rename(behind, "new-2.JPG")
            silent(photo)
            silent(behind)
            # The video comes and goes with its own name, too.
            sound(photo)
            movie = rename(photo.with_name("IMG_1.MOV"), "new-1.MOV")
            wait("the button again", lambda: sound(photo) == "paused")
            movie = rename(movie, "old.MOV")
            silent(photo)
            rename(movie, "new-1.MOV")
            wait("the button once more", lambda: sound(photo) == "paused")

            # The bytes keep their history under the new name.
            cli.json("editor", "set", photo, "--preview", "off")
            cli.json("editor", "show", photo, "--focus")
            unsaved = lambda: cli.json("editor", "show", photo)["unsaved"]
            keys("ctrl+Home", "0", "0")
            wait("another byte", unsaved)
            keys("ctrl+z")
            wait("the old byte", lambda: not unsaved())
            photo = rename(photo, "last.JPG")
            keys("ctrl+y")
            wait("the byte again", unsaved)
            # A rename during an edit also ends the old pair.
            photo = rename(photo, "edited.JPG")
            keys("ctrl+z")
            wait("the old byte again", lambda: not unsaved())
            # A command changes nothing where the keyboard is.
            cli.text("pane", "focus", "--pane", terminal)
            cli.json("editor", "set", photo, "--preview", "on")
            silent(photo)

        self.with_commands(exercise)

    @unittest.skipUnless(shutil.which("ffmpeg"), "FFmpeg")
    def test_a_video_without_sound(self):
        silent = self.tools / "silent.mkv"
        copy = ["-an", "-c", "copy", silent]
        sp.run(["ffmpeg", "-v", "error", "-i", VIDEO, *copy], check=True)
        with self.project_window(silent):
            self.open_video()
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
