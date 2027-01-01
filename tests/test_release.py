"""Run the publishing step of the release workflow with a stand-in for gh."""

import hashlib
import os
import shutil
import subprocess
import tempfile
import textwrap
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GH = """#!/bin/bash
echo "$*" >> "$LOG"
case "$*" in
    'run list '*) echo 1 ;;
    'release view --json tagName '*) echo "$LATEST" ;;
    'release list '*) printf '%s\n' $LATEST ;;
    'release view '*) cat "$PUBLISHED" ;;
    'release download '*) cp "$DIST"/* .; eval "$CHANGE" ;;
    'attestation verify '*) (cd "$DIST" && sha256sum -- *.*) ;;
esac
"""


class Publish(unittest.TestCase):
    def setUp(self):
        self.temp = Path(self.enterContext(tempfile.TemporaryDirectory()))
        program = self.temp / "bin/gh"
        program.parent.mkdir()
        program.write_text(GH)
        program.chmod(0o755)
        workflow = (ROOT / ".github/workflows/preview.yml").read_text()
        step = workflow.split("- name: Publish the tested release\n")[1]
        lines = step.split("        run: |\n")[1].split("\n")
        end = next(i for i, x in enumerate(lines) if x and not x.startswith(" " * 10))
        self.script = textwrap.dedent("\n".join(lines[:end]))

    def names(self, version):
        linux = f"gladterm-{version}-linux"
        packages = [
            *(f"{linux}-{cpu}" for cpu in ("amd64.deb", "arm64.deb")),
            *(
                f"{linux}-{cpu}.{kind}"
                for cpu in ("x86_64", "aarch64")
                for kind in ("tar.gz", "rpm", "AppImage")
            ),
            *(
                f"gladterm-{version.replace('-', '', 1)}-1-{cpu}.pkg.tar.zst"
                for cpu in ("x86_64", "aarch64")
            ),
        ]
        others = [
            f"gladterm-{version}-{name}"
            for cpu in ("x86_64", "aarch64")
            for name in (
                f"macos-{cpu}.dmg",
                f"windows-{cpu}-setup.exe",
                f"windows-{cpu}.zip",
            )
        ]
        return packages, others

    def publish(self, version, latest, published="", change="", local=None):
        """Return the exit code and how gh was asked to create the release."""
        run = Path(tempfile.mkdtemp(dir=self.temp))
        dist = run / "dist"
        dist.mkdir()
        packages, others = self.names(version)
        for name in packages + others:
            (dist / name).write_text(name)
            digest = hashlib.sha256(name.encode()).hexdigest()
            (dist / f"{name}.sha256").write_text(f"{digest}  {name}\n")
        for name, checksum in (local or {}).items():
            shutil.copy(dist / checksum, dist / f"{name}.sha256")
        (run / "assets").write_text(published)
        log = run / "log"
        done = subprocess.run(
            ["bash", "-e", "-c", self.script],
            cwd=dist,
            env={
                "PATH": f"{self.temp / 'bin'}:{os.environ['PATH']}",
                "LOG": str(log),
                "DIST": str(dist),
                "LATEST": latest,
                "PUBLISHED": str(run / "assets"),
                "CHANGE": change,
                "PHASE": "Beta",
                "NEWS": "- News.",
                "NOTARIZED": "false",
                "WINDOWS": "x86_64 aarch64",
                "GH_REPO": "gladoffice/gladterm",
                "GITHUB_REF": f"refs/tags/v{version}",
                "GITHUB_REF_NAME": f"v{version}",
                "GITHUB_SHA": "0" * 40,
                "RUNNER_TEMP": str(run),
            },
            capture_output=True,
            text=True,
            check=False,
        )
        calls = log.read_text().splitlines()
        return done, [c for c in calls if c.startswith("release create")], calls

    def test_only_a_newer_version_becomes_the_latest(self):
        for version, latest, kind in (
            ("1.0.0-beta.1", "v1.0.0-alpha.1", "--latest"),
            ("1.0.0-beta.10", "v1.0.0-beta.9", "--latest"),
            ("1.0.0", "v1.0.0-rc.1", "--latest"),
            ("1.0.0-beta.1", "v1.0.0", "--latest=false"),
            ("1.0.0", "v1.0.1", "--latest=false"),
            ("1.1.0-beta.1", "v1.0.0", "--prerelease --latest=false"),
        ):
            with self.subTest(version=version, latest=latest):
                done, created, _ = self.publish(version, latest)
                self.assertEqual(done.returncode, 0, done.stderr)
                (call,) = created
                self.assertIn(f"v{version} --verify-tag {kind} --title", call)

    def test_a_checksum_file_names_its_own_package(self):
        version = "1.0.0-beta.1"
        packages, others = self.names(version)
        for one, other in (packages[:2], others[:2]):
            done, created, _ = self.publish(
                version, "v1.0.0-alpha.1", local={one: f"{other}.sha256"}
            )
            self.assertNotEqual(done.returncode, 0)
            self.assertIn(one, done.stdout)
            self.assertEqual(created, [])

    def test_the_previous_version_is_always_older(self):
        # In the order of publication.
        tags = "v1.1.0-beta.1 v1.0.1 v1.0.0 v1.0.0-beta.10 v1.0.0-beta.9"
        for tag, previous in (
            ("v1.0.1", "v1.0.0"),
            ("v1.0.0", "v1.0.0-beta.10"),
            ("v1.0.0-beta.11", "v1.0.0-beta.10"),
            ("v1.0.0-beta.10", "v1.0.0-beta.9"),
            ("v1.0.0-beta.9", ""),
        ):
            with self.subTest(tag):
                done = subprocess.run(
                    [ROOT / ".github/previous-tag.sh", tag],
                    env={
                        "PATH": f"{self.temp / 'bin'}:{os.environ['PATH']}",
                        "LOG": "/dev/null",
                        "LATEST": tags,
                    },
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(done.stdout.strip(), previous)
                self.assertEqual(done.returncode == 0, bool(previous))

    def test_a_retry_accepts_only_the_same_release(self):
        version = "1.0.0-beta.1"
        packages, others = self.names(version)
        assets = [*packages, *others, *(f"{name}.sha256" for name in others)]
        complete = [f"{name} uploaded" for name in reversed(assets)]
        wrong = {
            "another file": [*complete[1:], "notes.txt uploaded"],
            "a missing file": complete[1:],
            "a half upload": [f"{assets[-1]} starter", *complete[1:]],
        }
        for what, lines in wrong.items():
            with self.subTest(what):
                done, created, _ = self.publish(version, "", "\n".join(lines))
                self.assertNotEqual(done.returncode, 0)
                self.assertIn("does not have the expected files", done.stderr)
                self.assertEqual(created, [])
        done, created, calls = self.publish(version, "", "\n".join(complete))
        self.assertEqual((done.returncode, created), (0, []), done.stderr)
        verified = {c.split()[2] for c in calls if c.startswith("attestation")}
        self.assertEqual(verified, set(packages + others))
        x64, arm64 = (n for n in packages if n.endswith(".tar.gz"))
        intel, apple = (n for n in others if n.endswith(".dmg"))
        for change in (
            f"echo > {x64}",
            f"mv {x64} x; mv {arm64} {x64}; mv x {arm64}",
            f"cp {intel}.sha256 {apple}.sha256",
            # Both lines in one file look right only if the files are joined.
            f"cat {apple}.sha256 >> {intel}.sha256; : > {apple}.sha256",
        ):
            with self.subTest(change):
                done, created, _ = self.publish(
                    version, "", "\n".join(complete), change
                )
                self.assertNotEqual(done.returncode, 0)
                self.assertEqual(created, [])


if __name__ == "__main__":
    unittest.main()
