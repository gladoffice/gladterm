#!/usr/bin/env python3
"""Fill in the files of every package channel for a published release.

It writes winget/, aur/, scoop/, snap/ and homebrew/ below a new folder, submits
nothing and needs Bash. The version is that of packaging/linux.json unless you
pass another. GH_TOKEN is optional.
"""

import argparse
import json
import re
import shutil
import subprocess
from functools import partial
from pathlib import Path

import homebrew_cask
import winget

ROOT = Path(__file__).resolve().parents[1]
PACKAGING = ROOT / "packaging"
# Prints what makepkg --printsrcinfo does for the fields that our PKGBUILD has.
SRCINFO = r"""
set -eu
source "$1"
printf 'pkgbase = %s\n' "$pkgname"
for key in pkgdesc pkgver pkgrel url arch license depends provides conflicts options \
    {source,sha256sums}_x86_64 {source,sha256sums}_aarch64; do
    eval "values=(\"\${$key[@]}\")"
    printf "\t$key = %s\n" "${values[@]}"
done
printf '\npkgname = %s\n' "$pkgname"
"""


def write(path, text):
    path.parent.mkdir(exist_ok=True)
    path.write_text(text, "utf-8", newline="\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="a new folder")
    parser.add_argument("version", nargs="?", help="such as 1.0.0-alpha.1")
    args = parser.parse_args()
    version = (
        args.version or json.loads((PACKAGING / "linux.json").read_text())["version"]
    )
    known = homebrew_cask.published(version)
    args.output.mkdir(parents=True)

    for template in (
        "aur/PKGBUILD",
        "scoop/gladterm.json",
        "snap/snapcraft.yaml",
        "homebrew/gladterm.rb",
    ):
        text = homebrew_cask.fill(
            PACKAGING / f"{template}.in", version, partial(homebrew_cask.checked, known)
        )
        if template == "aur/PKGBUILD":
            # The pacman package names the same licenses and dependencies.
            formats = (ROOT / "scripts/package-formats.sh").read_text("utf-8")
            for name in ("licenses", "depends"):
                values = re.search(rf"^{name}=\((.+)\)$", formats, re.MULTILINE)[1]
                values = " ".join(f"'{value}'" for value in values.split())
                text = text.replace(f"@{name}@", values)
        write(args.output / template, text)
    winget.write(
        {
            name: homebrew_cask.checked(known, name)
            for cpu in ("x86_64", "aarch64")
            if (name := f"gladterm-{version}-windows-{cpu}-setup.exe") in known
        },
        args.output / "winget",
    )
    aur = args.output / "aur"
    shutil.copy(PACKAGING / "aur/LICENSE", aur)
    source = subprocess.run(
        ["bash", "-c", SRCINFO, "bash", aur / "PKGBUILD"],
        stdout=subprocess.PIPE,
        check=True,
    )
    write(aur / ".SRCINFO", source.stdout.decode())
    print(f"Filled in GladTerm {version} at {args.output}. Nothing was submitted.")


if __name__ == "__main__":
    main()
