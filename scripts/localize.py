#!/usr/bin/env python3
"""Generate Taiwan Chinese UI resources using upstream OpenCC's s2twp profile."""

import argparse
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DESKTOP = ROOT / "native-ui/locales"
ANDROID = ROOT / "mobile/android/app/src/main/res"
IOS = ROOT / "mobile/ios/App"
WINDOWS = ROOT / "packaging/windows"

# Where a phrase of OpenCC gives the wrong term: its result and the right one.
TERMS = {"區域性測光": "局部測光"}

# Resource identifiers and markup are ASCII. OpenCC only changes text in Chinese.
PAIRS = {
    "desktop": [(DESKTOP / "zh-CN.json", DESKTOP / "zh-TW.json")],
    "android": [
        (ANDROID / "values-zh-rCN/strings.xml", ANDROID / "values-zh-rTW/strings.xml"),
    ],
    "windows": [(WINDOWS / "zh-CN.isl", WINDOWS / "zh-TW.isl")],
    "ios": [
        (IOS / "zh-Hans.lproj" / name, IOS / "zh-Hant.lproj" / name)
        for name in ("Localizable.strings", "InfoPlist.strings")
    ],
}


def generate(src, dest, check):
    try:
        converted = subprocess.run(
            ["opencc", "-c", "s2twp.json"],
            input="字体\n" + src.read_text(encoding="utf-8"),
            stdout=subprocess.PIPE,
            encoding="utf-8",
            check=True,
        ).stdout
    except FileNotFoundError:
        raise SystemExit(
            "Install OpenCC with python3 -m pip install OpenCC==1.4.1"
        ) from None
    probe, _, catalog = converted.partition("\n")
    if probe != "字型":
        raise SystemExit(
            "Install upstream OpenCC 1.4.1 with the Taiwan phrase dictionaries."
        )
    for wrong, right in TERMS.items():
        catalog = catalog.replace(wrong, right)
    if dest.exists() and dest.read_text(encoding="utf-8") == catalog:
        return
    if check:
        raise SystemExit(
            f"Run python3 scripts/localize.py to refresh {dest.relative_to(ROOT)}."
        )
    dest.parent.mkdir(parents=True, exist_ok=True)
    dest.write_text(catalog, encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check", action="store_true", help="Fail on stale translations"
    )
    parser.add_argument("--platform", choices=PAIRS)
    parser.add_argument(
        "--changed", action="store_true", help="Skip up-to-date build inputs"
    )
    args = parser.parse_args()
    for platform, files in PAIRS.items():
        if args.platform and args.platform != platform:
            continue
        for src, dest in files:
            if (
                args.changed
                and dest.exists()
                and src.stat().st_mtime_ns <= dest.stat().st_mtime_ns
            ):
                continue
            generate(src, dest, args.check)
