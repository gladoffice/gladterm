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
        return {"".join(re.findall(r"\w+:", text)) or "".join(re.findall(r"\w+", text)[:1])}
    if "@property" in text:
        found = set(re.findall(r"[gs]etter\s*=\s*(\w+:?)", text))
        name = re.findall(r"\w+", re.sub(r"\([^()]*\)", " ", text))[-1]
        return found | {name, f"set{name[0].upper()}{name[1:]}:"}
    # A function's name comes before its parameters, a constant's comes last.
    function = re.search(r"(\w+)\s*\(", text)
    return {function[1]} if function else set(re.findall(r"\w+", text)[-1:])


missing, dynamic, older = set(), {}, set()
for header in headers:
    text = header.read_text(errors="replace")
    text = re.sub(r"/\*.*?\*/|//[^\n]*", "", text, flags=re.DOTALL)
    inside = False
    for declaration in re.split(r";|(?=@end)", text):
        if "@end" in declaration:
            inside = False
        if at := re.search(r"@(?:interface|protocol)\s+(\w+)", declaration):
            inside = newer(declaration[: at.start()])
            if inside and at[1] in words:
                dynamic[at[1]] = header.name
        if not (inside or newer(declaration)):
            older |= names(declaration)
            continue
        method = re.search(r"@property|(?:^|\n)\s*[-+]\s*\(", declaration)
        for name in names(declaration):
            if name in imports and not method:
                missing.add(f"{name} ({header.name})")
            elif name in words:
                dynamic[name] = header.name

# Many names are common. Leave out those that an older declaration has too.
found = [f"{name} ({dynamic[name]})" for name in sorted(dynamic.keys() - older)]
print(f"Looked up at run time and newer than macOS {oldest}:", *found, sep="\n  ")
if missing:
    print("::error::Missing on the oldest macOS:", *sorted(missing), sep="\n  ")
    sys.exit(1)
