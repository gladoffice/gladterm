"""Generate embedded Files assets from an extracted material-icon-theme 5.41.0 npm package."""

import json
import sys
from pathlib import Path
from xml.etree import ElementTree

assets = Path(__file__).resolve().parents[1] / "assets/files"
package = Path(sys.argv[1])
theme = json.loads((package / "dist/material-icons.json").read_text())
icons = {"file", "folder", "folder-open"}
index = []
for group in ("fileNames", "fileExtensions", "folderNames", "folderNamesExpanded"):
    entries = []
    for key, name in theme[group].items():
        light = theme["light"][group].get(key, name)
        entries.append(f"{key.lower()}\t{name}\t{light}")
        icons.update((name, light))
    index.append("\n".join(sorted(entries)))

with (assets / "material.tsv").open("w") as out:
    for name in sorted(icons):
        path = theme["iconDefinitions"][name]["iconPath"]
        svg = (package / "dist" / path).read_text().strip()
        assert ElementTree.fromstring(svg).tag.endswith("}svg")
        assert "\n" not in svg and "\t" not in svg
        print(name, svg, sep="\t", file=out)
(assets / "index.tsv").write_text("\n\n".join(index) + "\n")
