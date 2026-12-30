"""Refuse unintended material before a Linux archive is shared."""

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


class SourceInstall(unittest.TestCase):
    def test_install_and_update_from_a_checkout(self):
        # Two notices with one name stop the installer or hide the license.
        with tempfile.TemporaryDirectory() as temp:
            root, home = Path(temp) / "source", Path(temp) / "home"
            home.mkdir()
            (root / "scripts").mkdir(parents=True)
            script = shutil.copy(ROOT / "scripts/install.sh", root / "scripts")
            files = ("LICENSE", "NOTICE.md", "Cargo.toml")
            folders = ("assets", "licenses", "packaging", "shell", "ui", "vendor")
            for name in (*files, *folders):
                (root / name).symlink_to(ROOT / name)
            payload = subprocess.check_output([script, "--payload"], text=True)
            for name in payload.splitlines():
                if "target/release/" in name:
                    (root / name).parent.mkdir(parents=True, exist_ok=True)
                    (root / name).touch()
            env = {"HOME": str(home), "PATH": "/usr/bin:/bin"}
            installed = home / ".local/lib/gladterm"
            ffmpeg = root / "native-ui/target/release/ffmpeg"
            # The last two installations are from a checkout without FFmpeg.
            for bundled in (True, False, False):
                if not bundled:
                    ffmpeg.unlink(missing_ok=True)
                subprocess.run([script], env=env, check=True, stdout=subprocess.DEVNULL)
                self.assertEqual(
                    (installed / "LICENSE").read_bytes(),
                    (ROOT / "LICENSE").read_bytes(),
                )
            subprocess.run(
                [script, "--uninstall"], env=env, check=True, stdout=subprocess.DEVNULL
            )
            self.assertFalse(installed.exists())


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
