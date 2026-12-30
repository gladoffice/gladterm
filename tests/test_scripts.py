"""Check what maintenance scripts delete, without a network."""

import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


class Scripts(unittest.TestCase):
    def setUp(self):
        self.temp = Path(self.enterContext(tempfile.TemporaryDirectory()))

    def script(self, name, *args, **env):
        return subprocess.run(
            [sys.executable, ROOT / "scripts" / name, *args],
            env={"HOME": str(self.temp), "PATH": "/usr/bin:/bin", **env},
            capture_output=True,
            text=True,
            check=True,
        ).stdout

    def test_new_agent_rules_leave_other_files_alone(self):
        source, output = self.temp / "herdr", self.temp / "rules"
        rules = source / "src/detect/manifests"
        rules.mkdir(parents=True)
        output.mkdir()
        (source / "LICENSE").write_text("license")
        (rules / "new.toml").write_text("new")
        git = ("git", "-C", source, "-c", "user.name=Test", "-c", "user.email=t@t")
        for command in (("init", "-q"), ("add", "."), ("commit", "-qm", "Rules")):
            subprocess.run([*git, *command], check=True)
        (output / "COMMIT").write_text("0" * 40)
        (output / "old.toml").write_text("old")
        for name in ("notes.md", "old.toml~", ".old.toml.swp"):
            (output / name).write_text("mine")
        (output / "drafts").mkdir()
        run = ("update_agent_rules.py", "--source", source, "--output", output)
        self.assertIn(": LICENSE, new.toml, old.toml", self.script(*run))
        self.assertEqual(
            sorted(path.name for path in output.iterdir()),
            [
                *(".old.toml.swp", "COMMIT", "LICENSE", "drafts"),
                *("new.toml", "notes.md", "old.toml~"),
            ],
        )
        self.assertIn("Same rules", self.script(*run))

    def test_winget_never_chooses_between_two_installers(self):
        for build in ("", "-test-abc"):
            name = f"gladterm-1.0.0-windows-x86_64{build}-setup.exe"
            (self.temp / f"{name}.sha256").write_text(f"{'0' * 64}  {name}\n")
        run = [ROOT / "scripts/winget.py", self.temp, self.temp / "out"]
        done = subprocess.run(run, check=False, capture_output=True, text=True)
        self.assertIn("one installer", done.stderr)

    def test_a_skipped_ffmpeg_leaves_no_earlier_one(self):
        # Neither a built FFmpeg nor the tools for it.
        root = self.temp / "checkout"
        (root / "scripts").mkdir(parents=True)
        for name in ("build_ffmpeg.py", "build_ghostty.py", "fetch_7zip.py"):
            shutil.copy(ROOT / "scripts" / name, root / "scripts")
        for target, name in (
            ("x86_64-unknown-linux-gnu", "ffmpeg"),
            ("x86_64-pc-windows-msvc", "gladterm-ffmpeg.exe"),
        ):
            built = root / "target/ffmpeg" / target / name.removeprefix("gladterm-")
            built.parent.mkdir(parents=True)
            built.write_text("ours")
            (self.temp / name).write_text("ours")
            script = root / "scripts/build_ffmpeg.py"
            output = self.script(
                *(script, "--optional", "--target", target, self.temp),
                PATH=str(self.temp),
            )
            self.assertIn("videos need the ffmpeg of the system", output)
            self.assertFalse((self.temp / name).exists(), name)
            # A build for another CPU went to the same folder before.
            other = built.parent.with_name("other") / built.name
            other.parent.mkdir(exist_ok=True)
            other.write_text("other")
            (self.temp / name).write_text("other")
            self.script(
                *(script, "--optional", "--target", target, self.temp),
                PATH=str(self.temp),
            )
            self.assertFalse((self.temp / name).exists(), name)
            (self.temp / name).write_text("mine")
            output = self.script(
                *(script, "--optional", "--target", target, self.temp),
                PATH=str(self.temp),
            )
            self.assertIn("This script did not put it there", output)
            self.assertEqual((self.temp / name).read_text(), "mine")
