#!/usr/bin/env python3
"""Find what a program uses that is newer than its oldest supported macOS.

Such an import keeps the program from starting there. Methods and classes are
looked up when they are used, and a missing one ends the program then. Both fail
the check, except the methods in REVIEWED.
"""

import re
import subprocess
import sys
from pathlib import Path

# Who calls each of these, and why it is safe on an older system.
REVIEWED = {
    "addToRunLoop:forMode:": "only for display links, see below",
    "displayLinkWithTarget:selector:": "GPUI asks for macOS 14 first",
    "isLowPowerModeEnabled": "platform/text.rs asks for macOS 12 first",
    "maximumFramesPerSecond": "GPUI asks whether NSScreen has it",
    "setAllowsAutomaticKeyEquivalentLocalization:": "GPUI asks for macOS 12 first",
    "setDefaultApplicationAtURL:toOpenURLsWithScheme:completionHandler:":
        "only for URL schemes, which GladTerm does not register",
}


def version(text):
    return tuple(map(int, re.split(r"[._]", text)))


program, oldest = sys.argv[1], version(sys.argv[2])


def output(*command):
    return subprocess.run(command, check=True, capture_output=True, text=True).stdout


imports = {
    line.split()[-1][1:].removeprefix("OBJC_CLASS_$_")
    for line in output("nm", "-gu", program).splitlines()
    if line
}
words = set(output("strings", "-a", "-n", "4", program).splitlines())
sdk = Path(output("xcrun", "--show-sdk-path").strip())
linked = re.findall(r"(\w+)\.framework/", output("otool", "-L", program))
headers = list(sdk.glob("usr/include/**/*.h"))
for name in linked:
    headers += sdk.glob(f"System/Library/Frameworks/{name}.framework/Headers/*.h")


def newer(text):
    found = re.findall(r"\bmacos\(([\d._]*\d)", text)
    # 11 and 11.0 are the same version.
    return any((*version(v), 0, 0)[:3] > (*oldest, 0, 0)[:3] for v in found)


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


missing, dynamic, older = {}, {}, set()
for header in headers:
    text = header.read_text(errors="replace")
    text = re.sub(r"/\*.*?\*/|//[^\n]*", "", text, flags=re.DOTALL)
    inside = False
    for declaration in re.split(r";|(?=@end)", text):
        if "@end" in declaration:
            inside = False
        if at := re.search(r"@(?:interface|protocol)\s+(\w+)\s*(\(?)", declaration):
            inside = newer(declaration[: at.start()])
            # A category adds methods to a class that can be older.
            if inside and not at[2]:
                if at[1] in imports:
                    missing[at[1]] = header.name
                elif at[1] in words:
                    dynamic[at[1]] = header.name
        if not (inside or newer(declaration)):
            older |= names(declaration)
            continue
        method = re.search(r"@property|(?:^|\n)\s*[-+]\s*\(", declaration)
        for name in names(declaration):
            if name in imports and not method:
                missing[name] = header.name
            elif name in words and method:
                dynamic[name] = header.name

# Many names are common. Leave out those that an older declaration has too.
unknown = {name: dynamic[name] for name in dynamic.keys() - older - REVIEWED.keys()}
# A single lowercase word is rather some other text of the program.
plain = {name for name in unknown if name.islower() and ":" not in name}
print("Not checked:", *sorted(plain))
unknown = {name: unknown[name] for name in unknown.keys() - plain}
for title, found in [("Missing imports", missing), ("Unreviewed names", unknown)]:
    if found:
        lines = (f"{name} ({found[name]})" for name in sorted(found))
        print(f"::error::{title} on macOS {sys.argv[2]}:", *lines, sep="\n  ")
if missing or unknown:
    sys.exit(1)
print("Nothing is newer than macOS", sys.argv[2], "except", ", ".join(REVIEWED))
