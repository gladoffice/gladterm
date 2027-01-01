#!/usr/bin/env python3
"""Put the official 7-Zip for one Rust target beside the desktop program.

The download stays below target/7zip. The installer for Windows is itself an
archive that only 7-Zip reads, so install 7-Zip to fetch that one.
"""

import argparse
import filecmp
import hashlib
import json
import os
import platform
import shutil
import subprocess
import tarfile
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
VERSION = "26.06"
REPOSITORY = "ip7z/7zip"
# NOTICE.md names the version and the source. Review both after a change here.
LICENSE = ROOT / "licenses/7-Zip.txt"
# Rust target: release file, checksum.
TARGETS = {
    "x86_64-unknown-linux-gnu": (
        "linux-x64.tar.xz",
        "2b539cf067b2ad48e1baa5093dbaa8818b73542d1222a0ffde9dc5f2922ea62e",
    ),
    "aarch64-unknown-linux-gnu": (
        "linux-arm64.tar.xz",
        "edcc408aacce77da5223728f2eceb5e9f6dc713b8a9df934ad21e2a7f7560627",
    ),
    "x86_64-apple-darwin": (
        "mac-x64.tar.xz",
        "3af68b124052da7fc2a246c96b0bea6a68bfee389baa788f4cead1a133445586",
    ),
    "aarch64-apple-darwin": (
        "mac.tar.xz",
        "b6f17920b4240940461dac8ef4009891881ac44d2a5ead625ede2ec8472185dd",
    ),
    "x86_64-pc-windows-msvc": (
        "x64.exe",
        "9b697f65ecc2d9b0152f5ee96d72dde522a7827690349d9307935dacf40f42ec",
    ),
    "aarch64-pc-windows-msvc": (
        "arm64.exe",
        "036a00d478ef81f4b4b85fb37b0f934d558341f3f51aa7d36d2a26454740e625",
    ),
}


def host():
    machine = platform.machine().lower()
    cpu = {"amd64": "x86_64", "arm64": "aarch64"}.get(machine, machine)
    system = {
        "Linux": "unknown-linux-gnu",
        "Darwin": "apple-darwin",
        "Windows": "pc-windows-msvc",
    }.get(platform.system())
    return f"{cpu}-{system}"


def download(name, checksum):
    file = ROOT / "target/7zip" / f"7z{VERSION.replace('.', '')}-{name}"
    if not file.is_file():
        file.parent.mkdir(parents=True, exist_ok=True)
        part = file.with_name(f"{file.name}.part")
        url = f"https://github.com/{REPOSITORY}/releases/download/{VERSION}/{file.name}"
        subprocess.run(
            (
                "curl",
                "--fail",
                "--location",
                "--retry",
                "3",
                "--retry-all-errors",
                "-o",
                part,
                url,
            ),
            check=True,
        )
        part.replace(file)
    if hashlib.sha256(file.read_bytes()).hexdigest() != checksum:
        raise SystemExit(f"The checksum of {file} is wrong. Remove it and try again.")
    return file


def unpack(file, folder):
    """Return the programs. The license comes with them."""
    if file.suffix == ".xz":
        with tarfile.open(file) as archive:
            for name in ("7zz", "License.txt"):
                archive.extract(name, folder, filter="data")
        return ["7zz"]
    installed = Path(os.environ.get("PROGRAMFILES", ""), "7-Zip/7z.exe")
    program = shutil.which("7z") or shutil.which("7zz") or installed
    names = ["7z.exe", "7z.dll"]
    subprocess.run(
        (program, "x", "-y", "-bso0", f"-o{folder}", file, *names, "License.txt"),
        check=True,
    )
    return names


def terms(text):
    """The systems differ only in the title and the names of the programs."""
    return text[text.index("Redistributions in binary form") :].strip()


def fetch(target, folder, optional):
    file = download(*TARGETS[target])
    # The programs of earlier versions stay here too, so that they are known.
    work = file.parent / file.name.partition(".")[0]
    work.mkdir(exist_ok=True)
    names = unpack(file, work)
    # Text mode reads the line ends of Windows too.
    if terms((work / "License.txt").read_text()) not in LICENSE.read_text():
        raise SystemExit(f"The license has changed. Review {LICENSE}.")
    for name in names:
        # NOTICE.md allows another build in its place.
        if (folder / name).exists() and not any(
            filecmp.cmp(known, folder / name, shallow=False)
            for known in file.parent.glob(f"*/{name}")
        ):
            message = f"Move {folder / name} away to use the 7-Zip of GladTerm. This script did not put it there."
            if not optional:
                raise SystemExit(message)
            print(message)
            return
    folder.mkdir(parents=True, exist_ok=True)
    for name in names:
        # Never write into a program that is running.
        part = folder / f"{name}.part"
        shutil.copy(work / name, part)
        part.replace(folder / name)


def check():
    request = urllib.request.Request(
        f"https://api.github.com/repos/{REPOSITORY}/releases/latest",
        headers={"User-Agent": "7zip-updater"},
    )
    with urllib.request.urlopen(request, timeout=120) as reply:
        latest = json.load(reply)["tag_name"]
    print(f"{REPOSITORY}: {VERSION}" + (f" -> {latest}" if latest != VERSION else ""))
    if latest != VERSION:
        raise SystemExit("Update scripts/fetch_7zip.py and NOTICE.md.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=TARGETS, default=host())
    parser.add_argument(
        "--check", action="store_true", help="fail if a newer release is available"
    )
    parser.add_argument(
        "--optional", action="store_true", help="go on if another build is there"
    )
    parser.add_argument(
        "folder", nargs="?", type=Path, default=ROOT / "native-ui/target/release"
    )
    args = parser.parse_args()
    if args.check:
        check()
    elif args.target not in TARGETS:
        parser.error(f"There is no 7-Zip for {args.target}.")
    else:
        fetch(args.target, args.folder, args.optional)


if __name__ == "__main__":
    main()
