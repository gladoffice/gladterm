"""Check offline that both phone apps translate every fixed sentence they receive."""

import re
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ANDROID = ROOT / "mobile/android/app/src/main"
IOS = ROOT / "mobile/ios/App"


def sentences(path, functions):
    """Collect the sentence that every call passes first, as a string literal."""
    source = (ROOT / path).read_text().split("#[cfg(test)]\nmod tests")[0]
    call = rf"(?<!fn )\b(?:{functions})\("
    found = re.findall(call + r'\s*"([^"\\]+)"', source)
    assert found and len(found) == len(re.findall(call, source)), (
        f"Pass a string literal to every call of {functions} in {path}"
    )
    return set(found)


def main():
    host = sentences("src/bin/gladterm/mobile.rs", "reject")
    core = sentences("mobile/core/src/lib.rs", "disconnected|failed|unanswered")
    assert all(text.isascii() for text in host)
    messages = host | core

    controller = ANDROID / "kotlin/dev/gladterm/mobile/Controller.kt"
    used = set(re.findall(r"R\.string\.((?:host|core)_\w+)", controller.read_text()))
    for folder in ("values", "values-fr", "values-zh-rCN", "values-zh-rTW"):
        strings = {
            node.attrib["name"]: node.text
            for node in ET.parse(ANDROID / "res" / folder / "strings.xml").iter(
                "string"
            )
        }
        assert used <= strings.keys(), (folder, used - strings.keys())
        if folder == "values":
            catalog = {strings[name] for name in used}
            assert messages == catalog, messages ^ catalog

    for folder in ("en", "fr", "zh-Hans", "zh-Hant"):
        catalog = (IOS / f"{folder}.lproj/Localizable.strings").read_text()
        keys = set(re.findall(r'^"([^"]+)" = "[^"]+";$', catalog, re.MULTILINE))
        assert messages <= keys, (folder, messages - keys)
    print(
        f"{len(host)} host and {len(core)} client messages are in every phone catalog"
    )


if __name__ == "__main__":
    main()
