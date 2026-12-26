#!/usr/bin/env python3
"""Record the English versions that translated guides were made from.

Example: python3 scripts/translated_docs.py v1.2.0 docs/i18n/zh/guide/*.md
"""

import argparse
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "docs/i18n"
SOURCES = FOLDER / "sources.json"

if __name__ == "__main__":
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("commit", help="Commit that the translator worked from")
    parser.add_argument("files", nargs="+", type=Path, help="Translated files")
    args = parser.parse_args()
    sources = json.loads(SOURCES.read_text(encoding="utf-8"))
    for file in args.files:
        name = file.resolve().relative_to(FOLDER)
        original = Path("docs", *name.parts[1:]).as_posix()
        sources[name.as_posix()] = subprocess.run(
            ["git", "-C", ROOT, "rev-parse", "--verify", f"{args.commit}:{original}"],
            stdout=subprocess.PIPE,
            encoding="utf-8",
            check=True,
        ).stdout.strip()
    # Forget translations that no longer exist.
    kept = {name: sources[name] for name in sorted(sources) if (FOLDER / name).exists()}
    SOURCES.write_text(json.dumps(kept, indent=2) + "\n", encoding="utf-8")
