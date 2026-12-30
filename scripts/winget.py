#!/usr/bin/env python3
"""Fill in the WinGet manifests for the installers in a folder. Submits nothing.

A release can lack the ARM64 installer. The manifest then leaves it out.
"""

import argparse
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def write(installers, output):
    """Take the SHA-256 of each installer by its file name."""
    script = (ROOT / "packaging/windows/gladterm.iss").read_text("utf-8")
    # Inno Setup adds _is1 to the ID in the list of installed programs.
    product = re.search(r"^AppId=\{(\{.+\})$", script, re.MULTILINE)[1]
    fields = {"PRODUCT": f"{product}_is1"}
    for name, digest in installers.items():
        version, arch = re.match(
            r"gladterm-(.+)-windows-(x86_64|aarch64)", name
        ).groups()
        file = f"{arch.upper()}_FILE"
        if fields.setdefault("VERSION", version) != version or file in fields:
            raise SystemExit("Pass one installer of the same version for each CPU.")
        fields[file] = name
        fields[f"{arch.upper()}_SHA256"] = digest.upper()
    fields["URL"] = (
        f"https://github.com/gladoffice/gladterm/releases/download/v{fields['VERSION']}"
    )
    output.mkdir(parents=True, exist_ok=True)
    for template in (ROOT / "packaging/winget").glob("*.yaml"):
        text = template.read_text("utf-8")
        if "AARCH64_FILE" not in fields:
            text = re.sub(r"  - Architecture: arm64\n(    .+\n)+", "", text)
        text = re.sub(r"@([A-Z0-9_]+)@", lambda m: fields[m[1]], text)
        (output / template.name).write_text(text, "utf-8", newline="\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("packages", type=Path, help="folder with the installers")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    lines = [
        file.read_text("utf-8").split()
        for file in args.packages.glob("gladterm-*-windows-*-setup.exe.sha256")
    ]
    write({name: digest for digest, name in lines}, args.output)


if __name__ == "__main__":
    main()
