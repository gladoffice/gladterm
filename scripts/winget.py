#!/usr/bin/env python3
"""Fill in the WinGet manifests for the installers in a folder. Submits nothing."""

import argparse
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("packages", type=Path, help="folder with both installers")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    script = (ROOT / "packaging/windows/gladterm.iss").read_text("utf-8")
    # Inno Setup adds _is1 to the ID in the list of installed programs.
    product = re.search(r"^AppId=\{(\{.+\})$", script, re.MULTILINE)[1]
    fields = {"PRODUCT": f"{product}_is1"}
    for arch in ("x86_64", "aarch64"):
        (file,) = args.packages.glob(f"gladterm-*-windows-{arch}*-setup.exe.sha256")
        digest, name = file.read_text("utf-8").split()
        version = re.match(r"gladterm-(.+)-windows-", name)[1]
        if fields.setdefault("VERSION", version) != version:
            raise SystemExit("Both installers need the same version.")
        fields[f"{arch.upper()}_FILE"] = name
        fields[f"{arch.upper()}_SHA256"] = digest.upper()
    fields["URL"] = (
        f"https://github.com/gladoffice/gladterm/releases/download/v{fields['VERSION']}"
    )
    args.output.mkdir(parents=True, exist_ok=True)
    for template in (ROOT / "packaging/winget").glob("*.yaml"):
        text = re.sub(
            r"@([A-Z0-9_]+)@", lambda m: fields[m[1]], template.read_text("utf-8")
        )
        (args.output / template.name).write_text(text, "utf-8", newline="\n")


if __name__ == "__main__":
    main()
