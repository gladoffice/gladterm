"""Generate the desktop spacing table with Python regex 2025.9.18 (Unicode 16).

The desktop reads the checked-in table directly. Regenerate only for Unicode
updates. Rules follow https://www.unicode.org/reports/tr59/#Derivation .
"""

from pathlib import Path

import regex


def prop(name, values):
    return "[" + "".join(r"\p{" + name + "=" + v + "}" for v in values.split()) + "]"


scripts = "Bopo Hani Hang Hira Kana Kits Nshu Tang Yiii"
east = regex.compile(
    prop("sc", scripts) + "|" + "(?!" + prop("ea", "N Na") + ")" + prop("scx", scripts)
)
excluded = regex.compile(r"[\p{ea=H}\p{P}\p{No}\p{Sc}\p{So}\p{Sm}]")
not_wide = "(?!" + prop("ea", "W F H") + ")"
conditional = regex.compile(not_wide + r"\p{Po}")
narrow = regex.compile(not_wide + r"[\p{L}\p{M}\p{Nd}]")


def category(ch):
    if ch == "〓" or (east.fullmatch(ch) and not excluded.fullmatch(ch)):
        return 1
    if conditional.fullmatch(ch) and ch not in "\"'*/·†‡…":
        return 3
    return 2 if narrow.fullmatch(ch) else 0


# One byte per page index, with four two-bit categories per payload byte.
pages = {}
index = bytearray()
for start in range(0, 0x110000, 256):
    page = bytearray(64)
    for i in range(256):
        page[i // 4] |= category(chr(start + i)) << (2 * (i % 4))
    index.append(pages.setdefault(bytes(page), len(pages)))
target = Path(__file__).resolve().parents[1] / "native-ui/src/spacing.bin"
target.write_bytes(index + b"".join(pages))
