"""Switch Android app languages on the dedicated API 33+ test emulator."""

import xml.etree.ElementTree as ET

from android import APP, ROOT, adb, capture, click, find


def exercise():
    assert adb("emu", "avd", "name").splitlines()[0] == "gladterm-test"
    assert int(adb("shell", "getprop", "ro.build.version.sdk")) >= 33
    res = ROOT / "mobile/android/app/src/main/res"
    try:
        for tag, folder in [
            ("fr", "values-fr"),
            ("zh-Hans-CN", "values-zh-rCN"),
            ("zh-Hant-TW", "values-zh-rTW"),
        ]:
            strings = {
                node.attrib["name"]: node.text
                for node in ET.parse(res / folder / "strings.xml").findall("string")
            }
            adb("shell", "am", "force-stop", APP)
            adb("shell", "cmd", "locale", "set-app-locales", APP, "--locales", tag)
            adb("shell", "am", "start", "-W", "-n", f"{APP}/.MainActivity")
            click(strings["device_key"])
            assert "--control" not in find("restrict,command=")["text"]
            click(strings["allow_control"])
            assert "mobile --control" in find("--control")["text"]
            capture(f"key-{tag}")
            print(f"{tag} authorization choice passed", flush=True)
    finally:
        adb("shell", "am", "force-stop", APP)
        adb("shell", "cmd", "locale", "set-app-locales", APP)


if __name__ == "__main__":
    exercise()
