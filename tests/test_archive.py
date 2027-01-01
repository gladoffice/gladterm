"""Refuse unintended material before a Linux archive is shared."""

import hashlib
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import unittest
from io import BytesIO
from pathlib import Path

sys.path.append(str(Path(__file__).resolve().parents[1] / "scripts"))

from check_archive import ROOT, check
from license_texts import SEPARATOR, standard_library


class Install(unittest.TestCase):
    """Install small stand-ins for the programs into a temporary home."""

    def setUp(self):
        temp = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.home = temp / "home"
        self.home.mkdir()
        self.installed = self.home / ".local/lib/gladterm"
        self.checkout = self.sources(temp / "checkout")
        (self.checkout / "Cargo.toml").touch()
        self.archive = self.sources(temp / "archive")
        (self.archive / "THIRD-PARTY-LICENSES.txt").touch()

    def sources(self, root):
        (root / "scripts").mkdir(parents=True)
        script = shutil.copy(ROOT / "scripts/install.sh", root / "scripts")
        for name in (
            *("LICENSE", "NOTICE.md"),
            *("assets", "licenses", "packaging", "shell", "ui", "vendor"),
        ):
            (root / name).symlink_to(ROOT / name)
        payload = subprocess.check_output([script, "--payload"], text=True)
        for name in payload.splitlines():
            if "target/release/" in name:
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).touch()
        for name in ("7zz", "ffmpeg"):
            (root / "native-ui/target/release" / name).write_text("ours")
        return root

    def run_script(self, root, *args, path="/usr/bin:/bin"):
        return subprocess.run(
            [root / "scripts/install.sh", *args],
            env={"HOME": str(self.home), "PATH": path},
            capture_output=True,
            text=True,
            check=False,
        )

    def install(self, root, *args):
        result = self.run_script(root, *args)
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_install_and_update_from_a_checkout(self):
        # Two notices with one name stop the installer or hide the license.
        ffmpeg = self.checkout / "native-ui/target/release/ffmpeg"
        self.install(self.checkout)
        self.assertTrue((self.installed / "ffmpeg").exists())
        for folder in ("assets/harness", "assets/files"):
            for notice in (ROOT / folder).glob("*-LICENSE"):
                self.assertTrue((self.installed / notice.name).exists(), notice)
        ffmpeg.unlink()
        for _ in range(2):
            self.install(self.checkout)
            self.assertFalse((self.installed / "ffmpeg").exists())
            self.assertEqual(
                (self.installed / "LICENSE").read_bytes(),
                (ROOT / "LICENSE").read_bytes(),
            )
        self.install(self.checkout, "--uninstall")
        self.assertFalse(self.installed.exists())

    def test_files_of_the_user_stay(self):
        # NOTICE.md allows other builds in the place of our FFmpeg and 7-Zip.
        # Another notice would hide the licenses of the new version.
        for root, name in (
            (self.archive, "LICENSE-APACHE"),
            (self.checkout, "THIRD-PARTY-LICENSES.txt"),
            (self.archive, "ffmpeg"),
            (self.checkout, "ffmpeg"),
            (self.archive, "7zz"),
            (self.checkout, "7zz"),
        ):
            with self.subTest(root=root.name, name=name):
                self.install(root)
                mine = self.installed / name
                mine.write_text("mine")
                for other in (root, self.checkout, self.archive):
                    before = sorted(self.home.rglob("*"))
                    record = (self.installed / "installed.sha256").read_text()
                    result = self.run_script(other)
                    self.assertEqual(mine.read_text(), "mine")
                    if other == root or name in ("ffmpeg", "7zz"):
                        self.assertEqual(result.returncode, 0, result.stderr)
                        continue
                    self.assertIn(f"Move the existing {mine}", result.stderr)
                    self.assertEqual(sorted(self.home.rglob("*")), before)
                    self.assertEqual(
                        (self.installed / "installed.sha256").read_text(), record
                    )
                self.assertNotEqual(self.run_script(root, "--uninstall").returncode, 0)
                self.assertEqual(list(self.installed.iterdir()), [mine])
                mine.unlink()
                self.installed.rmdir()

    def test_links_of_the_user_stay(self):
        # One leads to the same build, the other to nothing.
        self.install(self.archive)
        same = self.home / "7zz"
        same.write_text("ours")
        targets = {"7zz": same, "ffmpeg": self.home / "missing"}
        for name, target in targets.items():
            (self.installed / name).unlink()
            (self.installed / name).symlink_to(target)
        self.install(self.archive)
        for name, target in targets.items():
            self.assertEqual((self.installed / name).readlink(), target)
        self.assertEqual(same.read_text(), "ours")

    def test_a_foreign_record_deletes_nothing(self):
        self.install(self.archive)
        record = self.installed / "installed.sha256"
        original = record.read_text()
        inside, outside = self.installed / "notes", self.installed.parent / "notes"
        lines = ""
        (self.installed / "linked").symlink_to(self.installed.parent)
        for file, name in (
            (inside, "notes"),
            (outside, "../notes"),
            (outside, "linked/notes"),
        ):
            file.write_text("mine")
            lines += f"{hashlib.sha256(b'mine').hexdigest()}  {name}\n"
        record.write_text(lines)
        before = sorted(self.home.rglob("*"))
        for args in ((), ("--uninstall",)):
            result = self.run_script(self.archive, *args)
            self.assertIn(f"Move the existing {record}", result.stderr)
            self.assertEqual(sorted(self.home.rglob("*")), before)
            self.assertEqual(record.read_text(), lines)
        # Even our own record reaches only the files of GladTerm.
        for args in ((), ("--uninstall",)):
            record.write_text(original + lines)
            self.run_script(self.archive, *args)
            self.assertTrue(inside.exists() and outside.exists())
        self.assertFalse((self.installed / "gladterm").exists())

    def forget(self):
        """Leave no record, as 1.0.0-alpha.1, whose notices the script knows."""
        record = self.installed / "installed.sha256"
        newer = ("NOTICE.md", "gladterm-chat.sh")
        lines = record.read_text().splitlines()
        changed = "\n".join(line for line in lines if line.endswith(newer))
        script = self.archive / "scripts/install.sh"
        text = script.read_text().replace("unrecorded='", f"unrecorded='{changed}\n")
        script.write_text(text)
        record.unlink()

    def test_an_edited_file_stops_the_removal_without_a_record(self):
        self.install(self.archive)
        self.forget()
        (self.installed / "gladtermd").write_text("built from source")
        for name in ("gladterm-bashrc", "ui/app.py", "gladterm.desktop", "LICENSE"):
            file = self.installed / name
            original = file.read_bytes()
            file.write_text("mine")
            before = sorted(self.home.rglob("*"))
            result = self.run_script(self.archive, "--uninstall")
            self.assertIn(f"Nothing was removed, because {file}", result.stderr)
            self.assertEqual(sorted(self.home.rglob("*")), before)
            self.assertEqual(file.read_text(), "mine")
            file.write_bytes(original)
        for name in ("7zz", "ffmpeg", "THIRD-PARTY-LICENSES.txt"):
            (self.installed / name).unlink()
        self.install(self.archive, "--uninstall")
        self.assertFalse(self.installed.exists())

    def test_a_record_knows_better_than_an_earlier_version(self):
        self.install(self.archive)
        entry = self.installed / "gladterm.desktop"
        # As dev.8 wrote it, but here somebody removed the files to open.
        text = (
            entry.read_text().replace(" %F", "").replace("MimeType=text/plain;\n", "")
        )
        entry.write_text(text)
        result = self.run_script(self.archive, "--uninstall")
        self.assertIn(f"Nothing was removed, because {entry}", result.stderr)
        self.assertEqual(entry.read_text(), text)

    def test_an_interrupted_removal_can_run_again(self):
        tools = self.home / "tools"
        tools.mkdir()
        stop = tools / "rm"
        for record in (True, False):
            for name in ("gladterm-ui", "installed.sha256"):
                with self.subTest(record=record, name=name):
                    self.install(self.archive)
                    if not record:
                        self.forget()
                        for other in ("7zz", "ffmpeg", "THIRD-PARTY-LICENSES.txt"):
                            (self.installed / other).unlink()
                    stop.write_text(
                        f'#!/bin/sh\ncase "$*" in *{name}) kill $PPID; exit 1 ;; esac\n'
                        'exec /usr/bin/rm "$@"\n'
                    )
                    stop.chmod(0o755)
                    path = f"{tools}:/usr/bin:/bin"
                    done = self.run_script(self.archive, "--uninstall", path=path)
                    self.assertNotEqual(done.returncode, 0)
                    self.assertTrue(self.installed.exists())
                    self.install(self.archive, "--uninstall")
                    self.assertFalse(self.installed.exists())

    def test_an_installation_without_a_record(self):
        self.install(self.archive)
        self.forget()
        names = ["7zz", "THIRD-PARTY-LICENSES.txt", "ffmpeg"]
        for name in names:
            (self.installed / name).write_text("unknown")
        self.assertNotEqual(self.run_script(self.archive, "--uninstall").returncode, 0)
        self.assertEqual(sorted(p.name for p in self.installed.iterdir()), names)

    def test_an_archive_after_a_checkout_without_a_record(self):
        # As 1.0.0-alpha.1 left it. Nobody knows an FFmpeg built from source.
        self.install(self.checkout)
        (self.installed / "installed.sha256").unlink()
        (self.installed / "ffmpeg").write_text("built here")
        for _ in range(2):
            self.install(self.archive)
            self.assertFalse(list(self.installed.glob("*-LICENSE")))
            self.assertFalse((self.installed / "LICENSE-APACHE").exists())
            result = self.run_script(self.archive, "--uninstall")
            self.assertIn("Kept additional files", result.stderr)
            self.assertEqual([p.name for p in self.installed.iterdir()], ["ffmpeg"])
        self.assertEqual((self.installed / "ffmpeg").read_text(), "built here")

    def test_going_back_to_an_installer_without_a_record(self):
        links = [
            self.home / ".local/bin/gladterm",
            self.home / ".local/share/applications/gladterm.desktop",
            self.home / ".local/share/icons/hicolor/scalable/apps/gladterm.svg",
        ]
        record = self.installed / "installed.sha256"
        program = self.installed / "gladtermd"

        # 1.0.0-alpha.1 removes its links and files, but not the record or the
        # notices that it does not know.
        def uninstall_alpha():
            for link in links:
                link.unlink()
            for file in [p for p in self.installed.rglob("*") if p.is_file()]:
                if file not in (record, self.installed / "SYMBOLS-LICENSE"):
                    file.unlink()
            for folder in ("ui", "plugins", "gladterm-zsh"):
                if (self.installed / folder).exists():
                    (self.installed / folder).rmdir()

        for args in ((), ("--uninstall",)):
            self.install(self.checkout)
            uninstall_alpha()
            # A program that somebody put there since then stays.
            program.write_text("mine")
            result = self.run_script(self.archive, *args)
            self.assertIn("Cannot replace unmanaged", result.stderr)
            self.assertEqual(program.read_text(), "mine")
            program.unlink()
            self.install(self.archive, *args)
            self.assertEqual(program.exists(), not args)
        self.assertFalse(self.installed.exists())

        # Its programs over ours. The record does not know them.
        self.install(self.archive)
        program.write_text("alpha.1")
        before = sorted(self.home.rglob("*"))
        result = self.run_script(self.archive, "--uninstall")
        self.assertIn(f"Nothing was removed, because {program}", result.stderr)
        self.assertEqual(sorted(self.home.rglob("*")), before)
        self.install(self.archive)
        self.assertEqual(program.read_text(), "")
        self.install(self.archive, "--uninstall")
        self.assertFalse(self.installed.exists())

    def test_a_checkout_and_an_archive_replace_each_other(self):
        def names(root):
            self.install(root)
            return sorted(p for p in self.installed.rglob("*") if p.is_file())

        archive = names(self.archive)
        self.install(self.archive, "--uninstall")
        checkout = names(self.checkout)
        self.assertNotEqual(archive, checkout)
        self.assertEqual(names(self.archive), archive)
        self.assertEqual(names(self.checkout), checkout)
        self.install(self.archive, "--uninstall")
        self.assertFalse(self.installed.exists())

    @unittest.skipIf(os.geteuid() == 0, "root may write everywhere")
    def test_a_failed_first_installation_can_run_again(self):
        commands = self.home / ".local/bin"
        commands.mkdir(parents=True)
        commands.chmod(0o500)
        self.addCleanup(commands.chmod, 0o700)
        self.assertNotEqual(self.run_script(self.archive).returncode, 0)
        self.assertFalse(self.installed.exists())
        commands.chmod(0o700)
        self.install(self.archive)
        self.assertTrue((commands / "gladterm").exists())
        self.assertEqual(list(self.installed.parent.iterdir()), [self.installed])


class PreviewArchive(unittest.TestCase):
    def rejected(self, name, data, message):
        with tempfile.TemporaryDirectory() as temp:
            archive = Path(temp) / "gladterm-test-linux-x86_64.tar.gz"
            with tarfile.open(archive, "w:gz") as package:
                info = tarfile.TarInfo(f"gladterm-test-linux-x86_64/{name}")
                info.size = len(data)
                info.mode = 0o755
                package.addfile(info, BytesIO(data))
            with self.assertRaisesRegex(ValueError, message):
                check(archive)

    def complete(self, notices, desktop=b""):
        payload = subprocess.check_output(
            [ROOT / "scripts/install.sh", "--payload"], text=True
        ).splitlines()
        elf = b"\x7fELF\x02\x01" + bytes(12) + b"\x3e\0"
        artwork = b"".join(
            p.read_bytes()
            for pattern in ("assets/harness/**/*.svg", "assets/files/*.gladicons")
            for p in ROOT.glob(pattern)
        )
        with tempfile.TemporaryDirectory() as temp:
            archive = Path(temp) / "gladterm-test-linux-x86_64.tar.gz"
            with tarfile.open(archive, "w:gz") as package:
                for name in [*payload, "THIRD-PARTY-LICENSES.txt"]:
                    data = elf if "target/release/" in name else b"text"
                    if name.endswith("/gladterm-ui"):
                        data += artwork + desktop
                    if name == "THIRD-PARTY-LICENSES.txt":
                        data = notices
                    info = tarfile.TarInfo(f"gladterm-test-linux-x86_64/{name}")
                    info.size = len(data)
                    info.mode = 0o755
                    package.addfile(info, BytesIO(data))
            check(archive)

    def test_license_texts_of_the_programs(self):
        source = b"\0/builder/.cargo/registry/src/index-1/some-crate-1.2.0/src/lib.rs"

        def notice(source, body):
            return f"{SEPARATOR}{source}\n\n{body}\n".encode()

        texts = [notice(*text) for text in standard_library()]
        library = b"".join(texts)
        url = "https://crates.io/crates/some-crate/1.2.0  (MIT)  LICENSE"
        crate = notice(url, "Copyright Somebody")
        self.complete(library + crate, source)
        with self.assertRaisesRegex(ValueError, "license texts of some-crate-1.2.0"):
            self.complete(library + notice(url, ""), source)
        with self.assertRaisesRegex(ValueError, "license texts of some-crate-1.2.0"):
            self.complete(library + crate.replace(b"1.2.0", b"1.1.0"), source)
        with self.assertRaisesRegex(ValueError, "text of Rust standard library"):
            self.complete(b"".join(texts[1:]) + crate, source)
        with self.assertRaisesRegex(ValueError, "text of Rust standard library"):
            self.complete(notice("Rust standard library", "") + crate, source)

    def test_license_texts_of_the_standard_library(self):
        texts = dict(standard_library())
        self.assertIn("Unicode-3.0", texts["Rust standard library"])
        self.assertTrue(any(", gimli-" in title for title in texts))

    def test_screenshot_is_not_a_release_file(self):
        self.rejected("docs/screenshot.png", b"private", "unexpected files")

    def test_builder_path_in_a_binary(self):
        self.rejected(
            "target/release/gladterm",
            bytes(Path.home() / "toolchain"),
            "local build paths",
        )

    def test_private_key_header_in_a_notice(self):
        self.rejected(
            "NOTICE.md", b"-----BEGIN " + b"OPENSSH PRIVATE KEY-----", "private keys"
        )

    def test_wrong_cpu(self):
        self.rejected(
            "target/release/gladterm",
            b"\x7fELF\x02\x01" + bytes(12) + b"\xb7\0",
            "CPU architecture",
        )

    def test_missing_artwork(self):
        self.rejected(
            "native-ui/target/release/gladterm-ui",
            b"\x7fELF\x02\x01" + bytes(12) + b"\x3e\0",
            "missing artwork",
        )

    def test_missing_licenses_and_programs(self):
        self.rejected("NOTICE.md", b"notices", "missing files")
