"""Refuse unintended material before a Linux archive is shared."""

import subprocess
import tarfile
import tempfile
import unittest
from io import BytesIO
from pathlib import Path

from scripts.check_archive import ROOT, check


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

    def test_complete_archive(self):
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
                        data += artwork
                    info = tarfile.TarInfo(f"gladterm-test-linux-x86_64/{name}")
                    info.size = len(data)
                    info.mode = 0o755
                    package.addfile(info, BytesIO(data))
            check(archive)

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
