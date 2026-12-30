#!/usr/bin/env python3
"""Synchronize GladTerm release identifiers without resolving any dependencies."""

import argparse
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CRATES = ("", "control", "pair", "mobile/core", "native-ui", "native-ui/plugin-api")
NUMBER = r"(?:0|[1-9][0-9]*)"
VERSION = rf"{NUMBER}\.{NUMBER}\.{NUMBER}(?:-(alpha|beta|rc)\.({NUMBER})(?:\.dev\.{NUMBER})?)?"
CHINESE = {
    "Pre-alpha": "预览开发版",
    "Alpha": "Alpha",
    "Beta": "Beta",
    "RC": "候选版",
    "Stable": "正式版",
}


def phase(version):
    match = re.fullmatch(VERSION, version)
    if not match:
        raise SystemExit(
            "Use X.Y.Z, X.Y.Z-alpha.N, -beta.N or -rc.N, optionally followed by .dev.N"
        )
    stage, sequence = match.groups()
    if stage == "alpha" and sequence == "0":
        return "Pre-alpha"
    return {"alpha": "Alpha", "beta": "Beta", "rc": "RC", None: "Stable"}[stage]


def update(version, build):
    label = phase(version)
    changes = {}

    def edit(path, pattern, replacement):
        file = ROOT / path
        text = changes[file] if file in changes else file.read_text("utf-8")
        result, count = re.subn(pattern, replacement, text, flags=re.MULTILINE)
        if not count:
            raise SystemExit(
                f"Cannot locate the release field in {path}. Check scripts/version.py."
            )
        changes[file] = result

    for crate in CRATES:
        manifest = Path(crate) / "Cargo.toml"
        edit(manifest, r'^version = "[^"]+"$', f'version = "{version}"')
        if crate != "native-ui/plugin-api":  # Shares the desktop lockfile.
            edit(
                manifest.with_suffix(".lock"),
                r'^(name = "gladterm(?:d|-[a-z]+)"\n)version = "[^"]+"$',
                rf'\g<1>version = "{version}"',
            )
    edit("Cargo.toml", r'^release-phase = ".*"$', f'release-phase = "{label}"')
    edit("Cargo.toml", r"^build-number = \d+$", f"build-number = {build}")
    android = "mobile/android/app/build.gradle.kts"
    edit(android, r'^( +)versionName = ".*"$', rf'\g<1>versionName = "{version}"')
    edit(android, r"^( +)versionCode = \d+$", rf"\g<1>versionCode = {build}")
    ios = "mobile/ios/project.yml"
    edit(
        ios,
        r'^( +)CFBundleShortVersionString: ".*"$',
        rf'\g<1>CFBundleShortVersionString: "{version.split("-")[0]}"',
    )
    edit(ios, r'^( +)CFBundleVersion: ".*"$', rf'\g<1>CFBundleVersion: "{build}"')

    edit(
        "README.md",
        r"^([*][*]Linux .*? · )`v[^`]+` [^*]+",
        rf"\g<1>`v{version}` {label.lower()}",
    )
    edit(
        "README.zh.md",
        r"^([*][*]Linux .*?·)`v[^`]+`[^*]+",
        rf"\g<1>`v{version}`{CHINESE[label]}",
    )
    guide = "docs/linux-release.md"
    edit(
        "docs/alpha-notes.md",
        r"^# GladTerm v.*",
        f"# GladTerm v{version} {label.lower()}",
    )
    edit(
        guide,
        r"^# GladTerm for Linux · .*",
        f"# GladTerm for Linux · v{version} {label.lower()}",
    )
    edit(
        guide,
        r"^These instructions target [*][*]v[^*]+",
        f"These instructions target **v{version}",
    )
    guides = [guide]
    for file in sorted(ROOT.glob("docs/i18n/*/linux-release.md")):
        guides.append(file.relative_to(ROOT))
        edit(guides[-1], r"\A((?:.*\n)*?.*?[*][*]v)[0-9A-Za-z.-]+", rf"\g<1>{version}")
        # A new version drops the translated phase. The number already tells it.
        if not re.match(rf"# .*?v{re.escape(version)}(?![0-9A-Za-z.-])", changes[file]):
            edit(guides[-1], r"\A(# .*?v)[0-9].*", rf"\g<1>{version}")
    # Rewrite current install examples only. Rollback commands and historical notes
    # stay pinned. They follow this command in every language.
    rollback = "```bash\n./scripts/install.sh --uninstall\n```"
    for guide in guides:
        file = ROOT / guide
        current, boundary, history = changes[file].partition(rollback)
        if not boundary:
            raise SystemExit(f"Check the rollback section in {guide}")
        changes[file] = current
        edit(guide, r"(?<=gladterm-)[\w.-]+(?=-linux-)", version)
        edit(
            guide,
            r"(?<=gladterm-)[\w.]+(?=-1-x86_64.pkg.tar.zst)",
            version.replace("-", ""),
        )
        edit(guide, r"(?<=--source-ref refs/tags/v)[\w.-]+", version)
        changes[file] += boundary + history
    packaging = "docs/packaging.md"
    edit(packaging, r"(?<=gladterm-)[\w.-]+(?=-linux-)", version)
    edit(packaging, r"(?<=tests/linux-packages.sh target/dist )[\w.-]+", version)
    return {
        path: text for path, text in changes.items() if path.read_text("utf-8") != text
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument(
        "--check", action="store_true", help="fail if any release fields disagree"
    )
    action.add_argument("--set", metavar="VERSION", help="prepare a specific release")
    action.add_argument(
        "--next-dev", action="store_true", help="increment the final .dev.N"
    )
    args = parser.parse_args()
    package = tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))["package"]
    old = package["version"]
    version = args.set or old
    if args.next_dev:
        base, sep, number = old.rpartition(".dev.")
        if not sep or not number.isdigit():
            parser.error("Use --set to start a new development series.")
        version = f"{base}.dev.{int(number) + 1}"
    build = package["metadata"]["gladterm"]["build-number"] + (version != old)
    changes = update(version, build)
    if args.check and changes:
        for path in changes:
            print(f"Stale version in {path.relative_to(ROOT)}", file=sys.stderr)
        raise SystemExit(f"Run python3 scripts/version.py --set {version}")
    for path, text in changes.items():
        path.write_text(text, "utf-8", newline="\n")
    print(f"v{version} ({phase(version)}), build {build}")


if __name__ == "__main__":
    main()
