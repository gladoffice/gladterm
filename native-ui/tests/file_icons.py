"""Choose, import, export and delete file icon themes in a real window."""

import json
import unittest
import zipfile
from pathlib import Path

from builtin_views import ProjectDesktop, file_row, src_folder
from crash import title
from editor import keys
from flow import capture, click, count, wait
from preferences import settings
from tab_titles import paste


def extension(path):
    """Write a VS Code extension with two plain icon themes."""
    themes = {"Cyan": "#00ffff", "Magenta": "#ff00ff"}
    with zipfile.ZipFile(path, "w", zipfile.ZIP_DEFLATED) as package:
        listed = [
            {"id": name, "label": name, "path": f"./{name}.json"} for name in themes
        ]
        package.writestr(
            "extension/package.json",
            json.dumps({"contributes": {"iconThemes": listed}}),
        )
        for name, color in themes.items():
            package.writestr(
                f"extension/{name}.svg",
                '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">'
                f'<path fill="{color}" d="M0 0h16v16H0z"/></svg>',
            )
            theme = {
                "iconDefinitions": {"i": {"iconPath": f"./{name}.svg"}},
                "file": "i",
                "folder": "i",
            }
            package.writestr(f"extension/{name}.json", json.dumps(theme))


class FileIcons(ProjectDesktop):
    def test_choose_import_export_and_delete(self):
        config = Path.home() / ".config/gladterm/settings.json"
        config.parent.mkdir(parents=True, exist_ok=True)
        config.write_text('{"language":"en"}')
        source, exported = (Path.home() / name for name in ("two.vsix", "Out.vsix"))
        extension(source)
        for path in (config, source, exported):
            self.addCleanup(path.unlink, missing_ok=True)
        installed = config.parent / "icons/Magenta.gladicons"

        def icon(color):
            y = file_row(0)
            return count(color, (26, y - 8, 42, y + 8)) > 150

        def open_field(wid):
            settings(wid)
            keys("ctrl+f")
            paste("File icon theme")
            keys("Return")

        def save(wid):
            keys("ctrl+s")
            title(wid, f"Session {self.sid}")
            return json.loads(config.read_text())["file_icons"]

        with self.project_window() as wid:
            open_field(wid)
            keys("Return", "Down")
            capture("file-icon-themes")
            keys("Return")
            self.assertEqual(save(wid), "catppuccin")
            wait("Catppuccin in Files", lambda: not src_folder())

            open_field(wid)
            keys("Tab", "Return", "Return")
            paste(str(source))
            keys("Return")
            cyan = lambda: count((0, 255, 255), (0, 0, 1000, 900)) > 100
            wait("themes of the file", cyan)
            keys("Down")
            capture("file-icon-import")
            keys("Return")
            wait("theme chosen", lambda: not cyan())
            self.assertFalse(installed.exists())
            self.assertEqual(save(wid), "user:Magenta")
            self.assertTrue(installed.exists())
            wait("imported icons in Files", lambda: icon((255, 0, 255)))

            open_field(wid)
            keys("Tab", "Return", "Down", "Return", "ctrl+a")
            paste(str(exported))
            keys("Return")
            wait("exported extension", exported.exists)
            with zipfile.ZipFile(exported) as package:
                manifest = json.loads(package.read("extension/package.json"))
            self.assertEqual(manifest["displayName"], "Magenta")

            keys("Return", "Up", "Up", "Return", "ctrl+a")
            paste("Pink")
            keys("Return")
            renamed = installed.with_name("Pink.gladicons")
            self.addCleanup(renamed.unlink, missing_ok=True)
            self.addCleanup(installed.unlink, missing_ok=True)
            newer = installed.read_text().replace("#ff00ff", "#ff0011")
            self.assertNotEqual(newer, installed.read_text())
            installed.write_text(newer)
            self.assertEqual(save(wid), "user:Pink")
            self.assertEqual(installed.read_text(), newer)
            self.assertIn("#ff00ff", renamed.read_text())

            open_field(wid)
            keys("Tab", "Return", "Up", "Return", "Return")
            self.assertEqual(save(wid), "material")
            self.assertFalse(renamed.exists())
            wait("default icons in Files", src_folder)
            click(380, 380)


if __name__ == "__main__":
    unittest.main()
