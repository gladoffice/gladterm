"""Check what maintenance scripts delete, without a network."""

import contextlib
import io
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[1]
sys.path.append(str(ROOT / "scripts"))

import fetch_7zip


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
            (self.temp / name).touch()
        run = [ROOT / "scripts/winget.py", self.temp, self.temp / "out"]
        done = subprocess.run(run, check=False, capture_output=True, text=True)
        self.assertIn("one installer", done.stderr)

    def test_another_7zip_stays(self):
        file = self.temp / "7zip/7z2606-linux-x64.tar.xz"
        folder = self.temp / "release"
        folder.mkdir()
        program = folder / "7zz"

        def unpack(_, work):
            (work / "7zz").write_text("ours")
            (work / "License.txt").write_text(fetch_7zip.LICENSE.read_text())
            return ["7zz"]

        def fetch(optional):
            with (
                mock.patch.object(fetch_7zip, "download", return_value=file),
                mock.patch.object(fetch_7zip, "unpack", unpack),
                contextlib.redirect_stdout(io.StringIO()),
            ):
                fetch_7zip.fetch("x86_64-unknown-linux-gnu", folder, optional)

        earlier = file.parent / "7z2600-linux-x64/7zz"
        earlier.parent.mkdir(parents=True)
        earlier.write_text("earlier")
        for before in (None, "ours", "earlier"):
            if before:
                program.write_text(before)
            fetch(optional=False)
            self.assertEqual(program.read_text(), "ours")
        program.write_text("mine")
        fetch(optional=True)
        with self.assertRaisesRegex(SystemExit, "did not put it there"):
            fetch(optional=False)
        self.assertEqual(program.read_text(), "mine")

    def test_a_repository_names_a_missing_tool(self):
        tools = self.temp / "bin"
        tools.mkdir()
        for name in ("apt-ftparchive", "createrepo_c", "gpg"):
            (tools / name).touch(0o755)
        script = ROOT / "scripts/linux_repository.sh"
        output = self.temp / "repository"
        done = subprocess.run(
            ["/bin/bash", script, self.temp, output, "KEY"],
            env={"PATH": str(tools)},
            check=False,
            capture_output=True,
            text=True,
        )
        self.assertIn("Install sqv first", done.stderr)
        self.assertFalse(output.exists())

    def test_a_package_needs_the_checksum_of_its_archive(self):
        archive = self.temp / "gladterm-1.0.0-linux-x86_64.tar.gz"
        other = self.temp / "gladterm-1.0.0-linux-aarch64.tar.gz"
        for file in (archive, other):
            file.write_text(file.name)
        sums = subprocess.check_output(["sha256sum", other.name], cwd=self.temp)
        Path(f"{archive}.sha256").write_bytes(sums)
        run = [ROOT / "scripts/package-formats.sh", archive]
        done = subprocess.run(run, check=False, capture_output=True, text=True)
        self.assertNotEqual(done.returncode, 0)
        self.assertIn("is not the checksum of this archive", done.stderr)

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
