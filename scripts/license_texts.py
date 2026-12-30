#!/usr/bin/env python3
"""Collect distribution notices for one platform from local Cargo sources."""

import argparse
import html
import os
import re
import subprocess
from collections import defaultdict
from pathlib import Path

from notices import ROOT, VENDOR

SEPARATOR = "\n" + "=" * 72 + "\n"

# These crates offer Apache-2.0 but include no text.
APACHE = {
    "dispatch2-0.3.1",
    "objc2-app-kit-0.3.2",
    "objc2-core-foundation-0.3.2",
    "objc2-core-graphics-0.3.2",
    "objc2-core-text-0.3.2",
    "objc2-core-video-0.3.2",
    "objc2-metal-0.3.2",
    "objc2-quartz-core-0.3.2",
    "objc2-security-0.3.2",
    "objc2-uniform-type-identifiers-0.3.2",
    "objc2-user-notifications-0.3.2",
    "pathfinder_geometry-0.5.1",
    "spirv-0.4.0+sdk-1.4.341.0",
}


def packages(target):
    for project in (ROOT, ROOT / "native-ui"):
        lines = subprocess.check_output(
            [
                "cargo",
                "tree",
                "--offline",
                "--locked",
                "--edges",
                "normal,build",
                "--prefix",
                "none",
                "--format",
                "{p}|{l}",
                *(["--target", target] if target else []),
            ],
            cwd=project,
            text=True,
        )
        for line in lines.splitlines():
            package, license = line.removesuffix(" (*)").split("|")
            name, version, *_ = package.split()
            if re.search(r" \((/|[A-Z]:\\)", package) and not (VENDOR / name).is_dir():
                continue
            yield name, version.removeprefix("v"), license


def texts(directory):
    root_license = False
    for path in sorted(directory.rglob("*")):
        # Some crates keep one file for each license in a folder of this name.
        folder = path.parent == directory / "LICENSES"
        if not folder and not re.match(
            r"^(unlicen[cs]e|licen[cs]e|copying|copyright|notices?|ftl)([._-]|$)",
            path.name,
            re.IGNORECASE,
        ):
            continue
        if path.is_file():
            root_license |= folder or path.parent == directory
            yield path.relative_to(directory), path.read_text()
    if not root_license:
        extra = ROOT / "licenses/rust" / (directory.name + ".txt")
        if extra.exists():
            yield extra.name, extra.read_text()
        elif directory.name in APACHE:
            yield "Apache-2.0", (ROOT / "LICENSE").read_text()
        else:
            raise SystemExit(f"Review the missing license text for {directory.name}.")
    if directory.name.startswith("lua-src-"):
        header = next(directory.glob("lua-5.4.*/lua.h"))
        content = header.read_text()
        start = content.index("* Copyright (C) 1994-")
        yield (
            header.relative_to(directory),
            content[start : content.index("****", start)],
        )


def standard_library():
    """The notices that the toolchain has for its library, which every program
    links. They are the same for all targets."""
    root = subprocess.check_output(
        ("rustc", "--print", "sysroot"), cwd=ROOT, text=True
    ).strip()
    file = Path(root) / "share/doc/rust/COPYRIGHT-library.html"
    if not file.is_file():
        raise SystemExit(f"{file} is missing. Install the rustc component again.")
    page = file.read_text("utf-8")

    def plain(part):
        lines = html.unescape(re.sub(r"<[^>]+>", "", part)).splitlines()
        lines = (" ".join(line.split()) for line in lines)
        return "\n".join(line for line in lines if line)

    title = "Rust standard library"
    own, crates = page.split('id="out-of-tree-dependencies"')
    yield title, plain(own[own.index("<h2") :].rsplit("<h2", 1)[0])
    for crate in crates.split("<h3>")[1:]:
        name = plain(crate.split("</h3>")[0]).split()[-1]
        texts = re.findall(
            r"<code>([^<]+)</code></summary>\s*<pre>(.*?)</pre>", crate, re.DOTALL
        )
        # Crates for WebAssembly and other rare targets come without a text.
        if not texts:
            yield f"{title}, {name}", plain(crate.split("</h3>")[1])
        for path, body in texts:
            yield f"{title}, {name}  {path}", html.unescape(body)


def collect(output, target):
    registry = (
        Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/src"
    )
    groups = defaultdict(list)
    crates = sorted(set(packages(target)))
    for name, version, license in crates:
        directory = VENDOR / name
        if not directory.is_dir():
            directory = next(registry.glob(f"index.crates.io-*/{name}-{version}"), None)
        if directory is None:
            raise SystemExit(
                f"Run cargo fetch --locked for {name} {version} before packaging."
            )
        for filename, body in texts(directory):
            groups[body.strip()].append(
                f"https://crates.io/crates/{name}/{version}  ({license})  {filename}"
            )
    for source, body in standard_library():
        groups[body.strip()].append(source)
    for path in [
        *sorted(ROOT.glob("assets/harness/*-LICENSE")),
        *sorted(ROOT.glob("assets/files/*-LICENSE")),
        ROOT / "licenses/OpenCode-MIT.txt",
    ]:
        groups[path.read_text().strip()].append(
            f"Launcher and file artwork: {path.relative_to(ROOT)} (see NOTICE.md for sources)"
        )
    groups[(ROOT / "licenses/libghostty-vt.txt").read_text().strip()].append(
        "Terminal engine: libghostty-vt and what it links (see NOTICE.md)"
    )
    groups[(ROOT / "licenses/Ghostty-MIT.txt").read_text().strip()].append(
        "Order of the Git branch symbols: native-ui/src/grid/blocks.rs (see NOTICE.md)"
    )
    groups[(ROOT / "vendor/herdr/LICENSE").read_text().strip()].append(
        "Agent status rules: vendor/herdr (see NOTICE.md for the source)"
    )
    with output.open("w", encoding="utf-8") as file:
        systems = {"darwin": "macOS", "windows": "Windows"}
        system = next((s for t, s in systems.items() if t in (target or "")), "Linux")
        print(f"GladTerm {system} third-party notices\n", file=file)
        print(
            "Includes normal and build dependencies. Each text follows its source list.",
            file=file,
        )
        print(
            "See NOTICE.md for launcher artwork sources and local changes.",
            file=file,
        )
        for body, sources in groups.items():
            print(SEPARATOR + "\n".join([*sources, "", body]), file=file)
    print(
        f"Collected {len(groups)} distinct texts for {len(crates)} third-party packages."
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--target", help="Rust target, by default this computer")
    args = parser.parse_args()
    collect(args.output, args.target)
