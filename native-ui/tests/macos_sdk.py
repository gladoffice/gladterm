#!/usr/bin/env python3
"""Find what a program uses that is newer than its oldest supported macOS.

Such an import keeps the program from starting there, so it fails the check.
Methods and classes are looked up when they are used. They are listed, because
their callers must ask for the version first.
"""

import re
import subprocess
import sys
from pathlib import Path

program, oldest = sys.argv[1], int(sys.argv[2])


def output(*command):
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout


imports = {line.split()[-1][1:] for line in output("nm", "-gu", program).splitlines() if line}
words = set(output("strings", "-a", "-n", "4", program).splitlines())
sdk = Path(output("xcrun", "--show-sdk-path").strip())
headers = [*sdk.glob("usr/include/**/*.h"), *sdk.glob("System/Library/Frameworks/*/Headers/*.h")]


def newer(text):
    return any(int(v) > oldest for v in re.findall(r"\bmacos\((\d+)", text))


def names(declaration):
    """The selectors or symbols that a declaration introduces."""
    text = re.sub(r"\b(API|NS|CF|__API|__OSX)_\w+(\((?:[^()]|\([^()]*\))*\))?", " ", declaration)
    method = re.search(r"(?:^|\n)\s*[-+]\s*\(", text)
    if method:
        text = text[method.start():]
        while (flat := re.sub(r"\([^()]*\)", " ", text)) != text:
            text = flat
        return {"".join(re.findall(r"\w+:", text)) or re.findall(r"\w+", text)[0]}
    if "@property" in text:
        found = set(re.findall(r"[gs]etter\s*=\s*(\w+:?)", text))
        name = re.findall(r"\w+", re.sub(r"\([^()]*\)", " ", text))[-1]
        return found | {name, f"set{name[0].upper()}{name[1:]}:"}
    return set(re.findall(r"\w+", text)) & imports


missing, dynamic = set(), set()
for header in headers:
    text = header.read_text(errors="replace")
    text = re.sub(r"/\*.*?\*/|//[^\n]*", "", text, flags=re.S)
    inside = False
    for declaration in re.split(r";|(?=@end)", text):
        if "@end" in declaration:
            inside = False
        if at := re.search(r"@(?:interface|protocol)\s+(\w+)", declaration):
            inside = newer(declaration[: at.start()])
            if inside and at[1] in words:
                dynamic.add(f"{at[1]} ({header.name})")
        if not (inside or newer(declaration)):
            continue
        for name in names(declaration):
            if name in imports:
                missing.add(f"{name} ({header.name})")
            elif name in words:
                dynamic.add(f"{name} ({header.name})")

print(f"Looked up at run time and newer than macOS {oldest}:", *sorted(dynamic), sep="\n  ")
if missing:
    print("::error::Missing on the oldest macOS:", *sorted(missing), sep="\n  ")
    sys.exit(1)
