"""Exercise release preparation on real manifests without changing the checkout."""

import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path

from scripts.version import CRATES, ROOT, phase


class ReleaseVersion(unittest.TestCase):
    def test_release_phases(self):
        for suffix, label in [
            ("-alpha.0", "Pre-alpha"),
            ("-alpha.0.dev.4", "Pre-alpha"),
            ("-alpha.1", "Alpha"),
            ("-alpha.10.dev.3", "Alpha"),
            ("-beta.0", "Beta"),
            ("-rc.2", "RC"),
            ("", "Stable"),
        ]:
            self.assertEqual(phase("1.2.3" + suffix), label)
        with self.assertRaises(SystemExit):
            phase("1.2.3-alpha.01")

    def test_prepare_and_verify_install_instructions(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            paths = [
                "scripts/version.py",
                "docs/linux-release.md",
                "docs/packaging.md",
                "docs/alpha-notes.md",
                "README.md",
                "README.zh.md",
                "mobile/ios/project.yml",
                "mobile/android/app/build.gradle.kts",
            ]
            translated = [
                path.relative_to(ROOT)
                for path in ROOT.glob("docs/i18n/*/linux-release.md")
            ]
            self.assertTrue(translated)
            paths.extend(translated)
            for crate in CRATES:
                paths.extend(
                    path.relative_to(ROOT) for path in (ROOT / crate).glob("Cargo.*")
                )
            for path in paths:
                (root / path).parent.mkdir(exist_ok=True, parents=True)
                shutil.copyfile(ROOT / path, root / path)

            def run(*args, check=True):
                return subprocess.run(
                    # Windows reads files in the encoding of its language.
                    [
                        *(sys.executable, "-X", "warn_default_encoding"),
                        *("-W", "error::EncodingWarning", "scripts/version.py", *args),
                    ],
                    cwd=root,
                    capture_output=True,
                    text=True,
                    check=check,
                )

            def metadata():
                return tomllib.loads((root / "Cargo.toml").read_text())["package"][
                    "metadata"
                ]["gladterm"]

            guide = root / "docs/linux-release.md"
            rollback = guide.read_text().split("## Remove or roll back")[1]
            command = "\n./scripts/install.sh --uninstall\n"
            history = {
                path: (root / path).read_text().split(command)[1] for path in translated
            }
            build = metadata()["build-number"]
            run("--set", "7.8.9-beta.2.dev.8")
            run("--next-dev")
            run("--set", "7.8.9-beta.2.dev.9")
            run("--check")
            self.assertEqual(metadata()["build-number"], build + 2)
            self.assertEqual(metadata()["release-phase"], "Beta")
            self.assertIn(
                "v7.8.9-beta.2.dev.9`Beta", (root / "README.zh.md").read_text()
            )
            self.assertIn(
                "gladterm-7.8.9beta.2.dev.9-1-x86_64.pkg.tar.zst", guide.read_text()
            )
            self.assertIn(
                "--source-ref refs/tags/v7.8.9-beta.2.dev.9", guide.read_text()
            )
            self.assertTrue(guide.read_text().endswith(rollback))
            self.assertIn(
                "tests/linux-packages.sh target/dist 7.8.9-beta.2.dev.9",
                (root / "docs/packaging.md").read_text(),
            )
            self.assertIn(
                'CFBundleShortVersionString: "7.8.9"',
                (root / "mobile/ios/project.yml").read_text(),
            )
            # The one command there that moves a file of the user.
            (backup,) = re.findall(r"```bash\n(config=[^`]*)```", rollback)
            for path in translated:
                text = (root / path).read_text()
                self.assertIn(backup, history[path])
                self.assertNotIn("settings-newer.json", text)
                current, rest = text.split(command)
                self.assertEqual(rest, history[path])
                self.assertTrue(current.split("\n")[0].endswith("v7.8.9-beta.2.dev.9"))
                self.assertIn("**v7.8.9-beta.2.dev.9**", current)
                self.assertIn("refs/tags/v7.8.9-beta.2.dev.9\n", current)
                self.assertIn("gladterm-7.8.9beta.2.dev.9-1-x86_64.pkg", current)
                self.assertNotRegex(current, r"gladterm-1\.0\.0|tags/v1")
            stale = root / translated[0]
            stale.write_text(stale.read_text().replace("tags/v7.8.9", "tags/v7.8.8", 1))
            failure = run("--check", check=False)
            self.assertIn(str(translated[0]), failure.stderr)
            guide.write_text(guide.read_text().replace("7.8.9", "7.8.8", 1))
            failure = run("--check", check=False)
            self.assertNotEqual(failure.returncode, 0)
            self.assertIn("docs/linux-release.md", failure.stderr)
            self.assertIn("7.8.8", guide.read_text())


class WebsiteInstaller(unittest.TestCase):
    """Run the script of the website without a network."""

    SCRIPT = ROOT / "scripts/install-web.sh"

    def run_script(self, answer, *args):
        """Return the errors and whether the download began."""
        with tempfile.TemporaryDirectory() as temp:
            tools = Path(temp) / "bin"
            tools.mkdir()
            for name, text in (
                ("getconf", answer),
                ("curl", "touch $HOME/began; exit 1"),
            ):
                (tools / name).write_text(f"#!/bin/sh\n{text}\n")
                (tools / name).chmod(0o755)
            done = subprocess.run(
                ["sh", self.SCRIPT, *args],
                env={"HOME": temp, "TMPDIR": temp, "PATH": f"{tools}:/usr/bin:/bin"},
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(done.returncode, 0)
            return done.stderr, (Path(temp) / "began").exists()

    def test_an_older_or_missing_glibc_stops_before_the_download(self):
        for answer, found in (
            ("echo glibc 2.35", "This system has glibc 2.35."),
            ("echo glibc 2.4", "This system has glibc 2.4."),
            # As on Alpine Linux, and without the program.
            (
                "echo 'getconf: unknown variable' >&2; exit 1",
                "This system has no glibc",
            ),
            ("exit 127", "This system has no glibc"),
        ):
            with self.subTest(answer):
                error, began = self.run_script(answer)
                self.assertIn(found, error)
                self.assertIn("#install-from-source", error)
                self.assertFalse(began)
                # Removal needs none of the programs.
                self.assertTrue(self.run_script(answer, "--uninstall")[1])
        for version in ("2.39", "2.40", "2.100", "3.0"):
            with self.subTest(version):
                error, began = self.run_script(f"echo glibc {version}")
                self.assertIn("Download failed", error)
                self.assertTrue(began)

    def test_the_guides_name_the_same_glibc(self):
        (needed,) = re.findall(r"^ *glibc=(.+)$", self.SCRIPT.read_text(), re.MULTILINE)
        for name in (
            *("docs/alpha-notes.md", "docs/compatibility.md", "docs/linux-release.md"),
            *("packaging/homebrew/README.md", "packaging/snap/snapcraft.yaml.in"),
        ):
            named = re.findall(r"glibc (\d+\.\d+) or later", (ROOT / name).read_text())
            self.assertEqual(set(named), {needed}, name)
