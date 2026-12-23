#!/usr/bin/env python3
"""Print the Homebrew Cask of a release. It submits and publishes nothing.

The checksums come from the .dmg.sha256 files of the release on GitHub, or from
a folder with the files of a workflow run.
"""

import argparse
import re
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TEMPLATE = ROOT / "packaging/homebrew/gladterm.rb.in"
RELEASES = "https://github.com/gladoffice/gladterm/releases/download"


def checksum(version, arch, folder):
    image = f"gladterm-{version}-macos-{arch}.dmg"
    if folder:
        text = (folder / f"{image}.sha256").read_text()
    else:
        url = f"{RELEASES}/v{version}/{image}.sha256"
        try:
            with urllib.request.urlopen(url, timeout=30) as response:
                text = response.read(1000).decode()
        except urllib.error.HTTPError as error:
            raise SystemExit(f"{url}: {error}") from None
    found = re.fullmatch(rf"([0-9a-f]{{64}})  {re.escape(image)}\n", text)
    if not found:
        raise SystemExit(f"Check the checksum file of {image}.")
    return found[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version", help="such as 1.0.0-alpha.1")
    parser.add_argument("--dist", type=Path, metavar="DIR", help="use local files")
    args = parser.parse_args()
    if not re.fullmatch(r"\d+\.\d+\.\d+(-[\w.]+)?", args.version):
        parser.error("Pass a version without the v.")
    text = TEMPLATE.read_text().replace("@version@", args.version)
    for arch in ("x86_64", "aarch64"):
        text = text.replace(f"@{arch}@", checksum(args.version, arch, args.dist))
    print(text, end="")


if __name__ == "__main__":
    main()
