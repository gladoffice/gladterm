#!/usr/bin/env python3
"""Fail if the desktop's translations contain a text that the desktop never uses."""

import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CATALOGS = ROOT / "native-ui/locales"
SOURCES = [
    *(ROOT / "native-ui/src").rglob("*.rs"),
    *(ROOT / "native-ui").glob("*.json"),
    *(ROOT / "control/src").rglob("*.rs"),
    *(ROOT / "shared").rglob("*.rs"),
    *(ROOT / "src").rglob("*.rs"),
]


def unused(texts, code):
    # Rust can break a text over lines and writes some characters as escapes.
    code = re.sub(r"\\\n\s*", "", code)
    code = re.sub(r"\\u\{([0-9a-fA-F]+)\}", lambda m: chr(int(m[1], 16)), code)
    # The messages of the regex library appear in no code of ours.
    return [
        text
        for text in texts
        if not text.startswith("error: ")
        and f'"{json.dumps(text, ensure_ascii=False)[1:-1]}"' not in code
        and f'"{text}"' not in code
    ]


if __name__ == "__main__":
    code = "\n".join(path.read_text(encoding="utf-8") for path in SOURCES)
    catalog = {}
    for path in sorted(CATALOGS.glob("*.json")):
        catalog |= json.loads(path.read_text(encoding="utf-8"))
    texts = unused(catalog, code)
    if texts:
        raise SystemExit(
            "Remove unused texts from native-ui/locales:\n" + "\n".join(texts)
        )
