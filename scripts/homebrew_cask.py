#!/usr/bin/env python3
"""Print the Homebrew Cask of a release. It submits and publishes nothing.

GitHub names the SHA-256 of each file of a published release. GH_TOKEN is
optional. With --dist the checksums come from local files instead.
"""

import argparse
import hashlib
import json
import os
import re
import urllib.error
import urllib.request
from functools import partial
from pathlib import Path

TEMPLATE = Path(__file__).resolve().parents[1] / "packaging/homebrew/gladterm.rb.in"
RELEASES = "https://api.github.com/repos/gladoffice/gladterm/releases/tags"


def published(version):
    request = urllib.request.Request(f"{RELEASES}/v{version}")
    if token := os.getenv("GH_TOKEN"):
        request.add_header("Authorization", f"Bearer {token}")
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            assets = json.load(response)["assets"]
    except urllib.error.HTTPError as error:
        raise SystemExit(f"Release v{version}: {error}") from None
    return {asset["name"]: asset["digest"].removeprefix("sha256:") for asset in assets}


def fill(template, version, checksum):
    """Replace @version@ and the end of each file name, such as @linux-amd64.deb@."""
    text = template.read_text("utf-8").replace("@version@", version)
    return re.sub(
        r"@((?:macos|linux|windows)-[\w.-]+)@",
        lambda match: checksum(f"gladterm-{version}-{match[1]}"),
        text,
    )


def checked(known, name):
    if not re.fullmatch("[0-9a-f]{64}", known.get(name, "")):
        raise SystemExit(f"The release has no checksum of {name}.")
    return known[name]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("version", help="such as 1.0.0-alpha.1")
    parser.add_argument("--dist", type=Path, metavar="DIR", help="use local files")
    args = parser.parse_args()
    if not re.fullmatch(r"\d+\.\d+\.\d+(-[\w.]+)?", args.version):
        parser.error("Pass a version without the v.")
    if args.dist:

        def checksum(name):
            return hashlib.sha256((args.dist / name).read_bytes()).hexdigest()
    else:
        checksum = partial(checked, published(args.version))
    print(fill(TEMPLATE, args.version, checksum), end="")


if __name__ == "__main__":
    main()
