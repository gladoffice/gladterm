"""Generate the embedded file icon themes from VS Code icon theme sources.

Usage: python3 scripts/file_icons.py SOURCES
SOURCES holds the folders listed in NOTICE.md: mat, cat and sym (extracted VSIX
packages), seti (theme.json and seti-ui-master) and langs (VS Code extensions).
Needs Pillow and the program resvg.
"""

import io
import json
import re
import subprocess as sp
import sys
from pathlib import Path
from xml.etree import ElementTree

from PIL import Image

SECTIONS = ("fileNames", "fileExtensions", "folderNames", "folderNamesExpanded")
sources = Path(sys.argv[1])
assets = Path(__file__).resolve().parents[1] / "assets/files"

languages = {}
for manifest in sorted((sources / "langs/extensions").glob("*/package.json")):
    for item in (
        json.loads(manifest.read_text()).get("contributes", {}).get("languages", [])
    ):
        names = languages.setdefault(item["id"], set())
        names |= {("." + e.lstrip(".")).lower() for e in item.get("extensions", [])}
        names |= {n.lower() for n in item.get("filenames", [])}
# These common languages come from separate VS Code extensions.
for language, names in {
    "astro": [".astro"],
    "elixir": [".ex", ".exs"],
    "erlang": [".erl", ".hrl"],
    "graphql": [".gql", ".graphql"],
    "haskell": [".hs", ".lhs"],
    "kotlin": [".kt", ".kts"],
    "nim": [".nim"],
    "nix": [".nix"],
    "ocaml": [".ml", ".mli"],
    "svelte": [".svelte"],
    "terraform": [".tf", ".tfvars"],
    "toml": [".toml", "cargo.lock"],
    "vue": [".vue"],
    "zig": [".zig"],
}.items():
    languages.setdefault(language, set()).update(names)
with (assets / "languages.tsv").open("w") as out:
    for language, names in sorted(languages.items()):
        if names:
            print(language, *sorted(names), sep="\t", file=out)


def rules(theme):
    """Return four tables. An empty key holds the default icon."""
    files, extensions, folders, expanded = (
        {k.lower(): v for k, v in theme.get(section, {}).items()}
        for section in SECTIONS
    )
    for language, icon in theme.get("languageIds", {}).items():
        for name in languages.get(language, ()):
            table = extensions if name.startswith(".") else files
            table.setdefault(name.removeprefix("."), icon)
    for table, key in (
        (files, "file"),
        (folders, "folder"),
        (expanded, "folderExpanded"),
    ):
        if key in theme:
            table[""] = theme[key]
    return files, extensions, folders, expanded


def write(name, dark, light, svg):
    used = set()
    out = ["GladTerm file icons 1", name]
    for section, table, bright in zip(
        ("files", "extensions", "folders", "expanded"), dark, light
    ):
        out.append(f"[{section}]")
        for key, icon in sorted(table.items()):
            pair = [i for i in (icon, bright.get(key, icon)) if svg(i)]
            assert "\t" not in key and "\n" not in key
            if pair:
                used.update(pair)
                out.append("\t".join([key, *dict.fromkeys(pair)]))
    out.append("[icons]")
    for icon in sorted(used):
        text = re.sub(r"\s+", " ", svg(icon)).strip()
        assert ElementTree.fromstring(text).tag.endswith("}svg"), icon
        out.append(f"{icon}\t{text}")
    path = assets / f"{name.lower()}.gladicons"
    path.write_text("\n".join(out) + "\n")
    print(name, len(used), "icons", path.stat().st_size, "bytes")


def packaged(name, path, light_path=None):
    """Convert a theme with SVG files. A second theme can supply the light icons."""
    icons = {}

    def load(path, prefix):
        path = sources / path
        theme = json.loads(path.read_text())
        for key, value in theme["iconDefinitions"].items():
            file = path.parent / value["iconPath"]
            text = file.read_text() if file.is_file() else ""
            # Only vector artwork scales cleanly and stays small.
            icons[prefix + key] = "" if "<image" in text else text
        return theme

    theme = load(path, "")
    dark = rules(theme)
    if light_path:
        light = rules(load(light_path, "light:"))
        light = [{k: "light:" + v for k, v in table.items()} for table in light]
    else:
        light = rules(theme.get("light", {}))
    write(name, dark, light, icons.get)


def enlarged(svg, factor):
    """Draw it larger in the same square, but cut nothing off."""
    root = re.search(r"<svg\b[^>]*>", svg).group()
    number = r'="\s*([\d.]+)(?:px)?\s*"'
    if box := re.search(r'\sviewBox="([^"]*)"', root):
        x, y, width, height = map(float, re.split(r"[\s,]+", box[1].strip()))
    else:
        x = y = 0
        width, height = (
            float(re.search(rf"\s{side}{number}", root)[1])
            for side in ("width", "height")
        )
    picture = sp.run(
        ["resvg", "--resources-dir", str(sources), "--width", "480", "-", "-c"],
        input=svg.encode(),
        stdout=sp.PIPE,
        check=True,
    ).stdout
    picture = Image.open(io.BytesIO(picture))
    ink = picture.getchannel("A").getbbox()
    assert ink, svg
    left, top, right, bottom = ink
    center = picture.width / 2, picture.height / 2
    reach = max(right - center[0], center[0] - left) * width / picture.width
    drop = max(bottom - center[1], center[1] - top) * height / picture.height
    side = max(width, height)
    side /= max(1, min(factor, side / 2 / max(reach, drop)))
    box = (x + (width - side) / 2, y + (height - side) / 2, side, side)
    plain = re.sub(r'\s(viewBox|width|height|x|y)="[^"]*"', "", root)
    view = " ".join(f"{value:.6g}" for value in box)
    return svg.replace(root, f'{plain[:-1]} viewBox="{view}">', 1)


def seti():
    """VS Code draws Seti with a font. Use the same shapes from Seti UI."""
    theme = json.loads((sources / "seti/theme.json").read_text())
    shapes = sources / "seti/seti-ui-master/icons"
    # The shapes have wide margins, so the theme asks for larger letters.
    factor = int(theme["fonts"][0]["size"].removesuffix("%")) / 100
    drawn = {}

    def svg(icon):
        if icon not in drawn:
            text = draw(icon)
            drawn[icon] = text and enlarged(text, factor)
        return drawn[icon]

    def draw(icon):
        shape = re.sub(r"(_\d+)?(_light)?$", "", icon.removeprefix("_"))
        file = shapes / f"{shape}.svg"
        if not file.is_file():
            missing.add(shape)
            return ""
        color = theme["iconDefinitions"][icon].get("fontColor", "#d4d7d6")
        root, shape = re.search(
            r"(<svg\b[^>]*)(>.*)", file.read_text(), re.DOTALL
        ).groups()
        root = re.sub(r'\sfill="[^"]*"', "", root) + f' fill="{color}"'
        if "xmlns=" not in root:
            root += ' xmlns="http://www.w3.org/2000/svg"'
        # A group can turn off the color of the root for its shapes.
        fill = f' fill="{color}"'
        shape = re.sub(r'\sfill="(?!none)[^"]*"|\sstyle="fill:[^"]*"', fill, shape)
        return root + shape

    missing = set()
    write("Seti", rules(theme), rules(theme["light"]), svg)
    print("Seti shapes without a file:", sorted(missing))


packaged("Material", "mat/extension/dist/material-icons.json")
packaged(
    "Catppuccin",
    "cat/extension/dist/mocha/theme.json",
    "cat/extension/dist/latte/theme.json",
)
packaged("Symbols", "sym/extension/src/symbol-icon-theme.modified.json")
seti()
