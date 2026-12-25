"""Expected GPUI colors of the default dark scheme."""

import json
from pathlib import Path

BUILTINS = Path(__file__).parents[1] / "src/theme/builtins.json"
LIGHT, UI = (
    {
        name: tuple(bytes.fromhex(color[1:]))
        for name, color in json.loads(BUILTINS.read_bytes())[0][1][mode]["ui"].items()
    }
    for mode in ("light", "dark")
)


def mix(base, other, percent):
    pairs = zip(base, other, strict=True)
    return tuple((a * (100 - percent) + b * percent) // 100 for a, b in pairs)


ACCENT = UI["accent"]
CONTROL = UI["tab"]
TOOLBAR = UI["toolbar"]
BACKGROUND = UI["background"]
PANEL = UI["status"]
COMPOSER = UI["composer"]
MESSAGE = UI["message"]
TEXT = UI["foreground"]
MUTED = mix(PANEL, TEXT, 75)
BORDER = mix(PANEL, TEXT, 14)
SELECTED = mix(PANEL, ACCENT, 20)
HOVER = mix(PANEL, ACCENT, 13)

# A request for a permission has its own colors in Chat.
PERMISSION = (36, 31, 32)

# The GladTerm terminal and editor are independent of the window colors.
TERMINAL = (17, 21, 31)
RED = (255, 115, 125)
BRIGHT_WHITE = (245, 250, 255)
STRING = (185, 224, 142)
CURSOR = (82, 200, 255)
CURRENT_LINE = (26, 34, 49)
FUNCTION = (107, 198, 255)
COMMENT = (144, 162, 189)
KEYWORD = (250, 132, 144)


def hexadecimal(color):
    return f"#{bytes(color).hex()}"


def theme(config, key):
    kind, _, name = json.loads(config.read_bytes())[key].partition(":")
    file = f"custom-{name}.json" if kind == "custom" else f"{name}.gladtheme.json"
    return json.loads((config.parent / "themes" / file).read_bytes())


def custom(config, ui, editor):
    builtins = json.loads(BUILTINS.read_bytes())
    pair = dict(builtins)["gladterm"]
    pair["name"] = "Example"
    for mode in ("light", "dark"):
        pair[mode]["ui"] = builtins[0][1][mode]["ui"]
    pair["dark"]["ui"].update(ui)
    pair["dark"]["editor"]["background"] = editor
    pair["dark"]["terminal"]["background"] = ui["background"]
    folder = config.parent / "themes"
    folder.mkdir(exist_ok=True)
    (folder / "Example.gladtheme.json").write_text(json.dumps(pair))
    return dict.fromkeys(
        ["color_scheme", "terminal_theme", "editor_theme"], "user:Example"
    )
