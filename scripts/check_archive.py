"""Inspect the completed Linux archive before it becomes a download or package input."""

import os
import re
import subprocess
import sys
import tarfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MACHINES = {"x86_64": 62, "aarch64": 183}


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
            if path.name == "gladterm-ui":
                for asset in ROOT.glob("assets/harness/**/*.svg"):
                    if asset.read_bytes() not in data:
                        raise ValueError(
                            f"Restore the missing launcher icon {asset.name}."
                        )
                for asset in ROOT.glob("assets/files/*.tsv"):
                    if asset.read_bytes() in data:
                        raise ValueError(
                            f"Remove development artwork {asset.name} from the desktop."
                        )
    if pending:
        raise ValueError(
            f"Restore missing files in the archive: {sorted(map(str, pending))}"
        )
    print(f"Checked {archive.name} including {len(payload) + 1} files.")


if __name__ == "__main__":
    check(Path(sys.argv[1]))
