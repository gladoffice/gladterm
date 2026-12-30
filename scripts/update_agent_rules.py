#!/usr/bin/env python3
"""Replace vendor/herdr with the agent rules on herdr's master branch.

Files are copied as they are and never run. The tests of the service then
decide whether our engine understands them.
"""

import argparse
import io
import json
import re
import subprocess
import tarfile
import urllib.request
from pathlib import Path, PurePosixPath

VENDOR = Path(__file__).resolve().parent.parent / "vendor/herdr"
REPO = "herdrdev/herdr"
RULES = "src/detect/manifests"
LIMIT = 256 * 1024
FILE = re.compile(r"LICENSE|[a-z0-9-]+\.toml")


def fetch(url):
    request = urllib.request.Request(url, headers={"User-Agent": "rule-updater"})
    with urllib.request.urlopen(request, timeout=120) as reply:
        return reply.read()


def latest(source):
    """The commit and an archive of its files."""
    if source:
        git = ["git", "-C", source]
        commit = subprocess.check_output([*git, "rev-parse", "HEAD"], text=True).strip()
        paths = ["LICENSE", RULES]
        return commit, subprocess.check_output([*git, "archive", commit, *paths])
    reply = fetch(f"https://api.github.com/repos/{REPO}/commits/master")
    commit = json.loads(reply)["sha"]
    return commit, fetch(f"https://codeload.github.com/{REPO}/tar.gz/{commit}")


def read(archive):
    files = {}
    with tarfile.open(fileobj=io.BytesIO(archive)) as tar:
        for member in tar:
            path = PurePosixPath(member.name)
            # GitHub puts everything in one folder named after the commit.
            if path.parts[0] not in ("src", "LICENSE"):
                path = PurePosixPath(*path.parts[1:])
            if str(path) != "LICENSE" and (
                str(path.parent) != RULES or path.suffix != ".toml"
            ):
                continue
            if not (
                member.isfile() and member.size <= LIMIT and FILE.fullmatch(path.name)
            ):
                raise SystemExit(f"Unexpected file {member.name}")
            files[path.name] = tar.extractfile(member).read()
    if "LICENSE" not in files or len(files) < 2:
        raise SystemExit(f"No rules in {RULES}. Check where herdr keeps them.")
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail if the rules differ")
    parser.add_argument("--source", help="read a local clone instead of GitHub")
    parser.add_argument(
        "--output", type=Path, default=VENDOR, help="another folder to update"
    )
    args = parser.parse_args()
    pin = args.output / "COMMIT"
    commit, archive = latest(args.source)
    if not re.fullmatch("[0-9a-f]{40}", commit):
        raise SystemExit("Unexpected commit ID")
    new = read(archive)
    # Anything else there is not from herdr and stays.
    old = {
        path.name: path.read_bytes()
        for path in args.output.iterdir()
        if FILE.fullmatch(path.name)
    }
    changed = sorted(name for name in old | new if old.get(name) != new.get(name))
    # Other changes in herdr need no update here.
    if not changed:
        print(f"Same rules as {commit}")
        return
    print(f"{pin.read_text().strip()} -> {commit}: {', '.join(changed)}")
    if args.check:
        raise SystemExit("Run python3 scripts/update_agent_rules.py and the tests.")
    for name in changed:
        if name in new:
            (args.output / name).write_bytes(new[name])
        else:
            (args.output / name).unlink()
    pin.write_text(commit + "\n")


if __name__ == "__main__":
    main()
