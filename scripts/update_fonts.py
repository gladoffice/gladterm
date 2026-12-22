#!/usr/bin/env python3
"""Compare the bundled symbol fonts with their latest releases, or update them.

NOTICE.md holds the pinned release tags. Icons and emoji are added every year,
so an old copy leaves gaps in tools such as Yazi.
"""

import argparse
import io
import json
import re
import tarfile
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
FONTS = ROOT / "assets/fonts"
NOTICE = ROOT / "NOTICE.md"


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "font-updater"})
    with urllib.request.urlopen(request, timeout=120) as reply:
        return reply.read()


def release_archive(asset, files):
    def load(repo, tag):
        data = fetch(f"https://github.com/{repo}/releases/download/{tag}/{asset}")
        with tarfile.open(fileobj=io.BytesIO(data)) as archive:
            members = {Path(m.name).name: m for m in archive if m.isfile()}
            return {
                target: archive.extractfile(members[name]).read()
                for name, target in files.items()
            }

    return load


def repository_files(files):
    def load(repo, tag):
        base = f"https://raw.githubusercontent.com/{repo}/{tag}"
        return {target: fetch(f"{base}/{path}") for path, target in files.items()}

    return load


SOURCES = {
    "ryanoasis/nerd-fonts": release_archive(
        "NerdFontsSymbolsOnly.tar.xz",
        {
            "SymbolsNerdFontMono-Regular.ttf": "SymbolsNerdFontMono-Regular.ttf",
            "LICENSE": "SymbolsNerdFont-LICENSE.txt",
        },
    ),
    "googlefonts/noto-emoji": repository_files(
        {
            "2D/fonts/NotoColorEmoji.ttf": "NotoColorEmoji.ttf",
            "2D/fonts/LICENSE": "NotoColorEmoji-OFL.txt",
        }
    ),
    "cormullion/juliamono": release_archive(
        "JuliaMono-ttf.tar.gz",
        {
            "JuliaMono-Regular.ttf": "JuliaMono-Regular.ttf",
            "LICENSE": "JuliaMono-OFL.txt",
        },
    ),
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check", action="store_true", help="fail if a newer release is available"
    )
    check = parser.parse_args().check
    notice = NOTICE.read_text()
    outdated = False
    for repo, load in SOURCES.items():
        url = f"https://github.com/{repo}/releases/tag/"
        pinned = re.search(re.escape(url) + r"([^)\s]+)", notice)[1]
        latest = json.loads(
            fetch(f"https://api.github.com/repos/{repo}/releases/latest")
        )["tag_name"]
        print(f"{repo}: {pinned}" + (f" -> {latest}" if latest != pinned else ""))
        if latest == pinned:
            continue
        outdated = True
        if not check:
            for name, data in load(repo, latest).items():
                if name.endswith(".ttf") and data[:4] != b"\0\1\0\0":
                    raise SystemExit(
                        f"{name} from {repo} {latest} is not a TrueType font."
                    )
                (FONTS / name).write_bytes(data)
            notice = notice.replace(pinned, latest)
            NOTICE.write_text(notice)
    if check and outdated:
        raise SystemExit("Run python3 scripts/update_fonts.py and check the terminal.")


if __name__ == "__main__":
    main()
