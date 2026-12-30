"""Inspect the completed Linux archive before it becomes a download or package input."""

import os
import re
import subprocess
import sys
import tarfile
from pathlib import Path

from license_texts import SEPARATOR, standard_library

ROOT = Path(__file__).resolve().parents[1]
MACHINES = {"x86_64": 62, "aarch64": 183}
# Error messages in a program name the source files of the crates in it.
CRATE = re.compile(rb"/registry/src/[^/\0]+/([A-Za-z0-9_+.-]+-\d[A-Za-z0-9_+.-]*)/")
NOTICE = re.compile(rb"^https://crates\.io/crates/([^/\s]+)/(\S+)", re.MULTILINE)
LEGAL = re.compile(rb"licen[sc]e|copyright|permission", re.IGNORECASE)


def check(archive):
    folder = Path(archive.name.removesuffix(".tar.gz"))
    machine = MACHINES[folder.name.rsplit("-", 1)[-1]]
    payload = subprocess.check_output(
        [ROOT / "scripts/install.sh", "--payload"], text=True
    ).splitlines()
    pending = {folder / name for name in [*payload, "THIRD-PARTY-LICENSES.txt"]}
    directories = {d for p in pending for d in p.parents if d != Path(".")}
    paths = (os.fsencode(Path.home()) + b"/", os.fsencode(ROOT) + b"/")
    private_key = re.compile(rb"-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY-----")
    crates, notices = set(), b""
    with tarfile.open(archive, "r|gz") as package:
        for member in package:
            path = Path(member.name)
            if member.uid or member.gid or member.mode & 0o6002:
                raise ValueError("Check file ownership and permissions in the archive.")
            if member.isdir() and path in directories:
                directories.remove(path)
                continue
            if not member.isfile() or path not in pending:
                raise ValueError(
                    "Remove unexpected files, duplicates or links from the archive."
                )
            pending.remove(path)
            data = package.extractfile(member).read()
            if any(prefix in data for prefix in paths) or private_key.search(data):
                raise ValueError(f"Check {path} for local build paths or private keys.")
            if path.parent.parts[-2:] == ("target", "release") and (
                not data.startswith(b"\x7fELF\x02\x01")
                or int.from_bytes(data[18:20], "little") != machine
                or member.mode & 0o111 != 0o111
            ):
                raise ValueError(
                    f"Check the CPU architecture and executable bits of {path}."
                )
            crates.update(CRATE.findall(data))
            if path.name == "THIRD-PARTY-LICENSES.txt":
                notices = data
            if path.name == "gladterm-ui":
                for asset in [
                    *ROOT.glob("assets/harness/**/*.svg"),
                    *ROOT.glob("assets/files/*.gladicons"),
                ]:
                    if asset.read_bytes() not in data:
                        raise ValueError(f"Restore the missing artwork {asset.name}.")
    if pending:
        raise ValueError(
            f"Restore missing files in the archive: {sorted(map(str, pending))}"
        )
    known, bodies = set(), set()
    for group in notices.split(SEPARATOR.encode()):
        sources, _, body = group.partition(b"\n\n")
        bodies.add(body.strip())
        if LEGAL.search(body):
            known.update(b"-".join(crate) for crate in NOTICE.findall(sources))
    if missing := crates - known:
        names = b", ".join(sorted(missing)).decode()
        raise ValueError(f"Add the missing license texts of {names}.")
    for source, body in standard_library():
        if body.strip().encode() not in bodies:
            raise ValueError(f"Add the missing license text of {source}.")
    print(
        f"Checked {archive.name} including {len(payload) + 1} files "
        f"and the license texts of {len(crates)} crates in the programs."
    )


if __name__ == "__main__":
    check(Path(sys.argv[1]))
