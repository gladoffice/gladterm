"""Expected GPUI colors of Classic Black, the default dark scheme."""

ACCENT = (102, 204, 255)
SELECTED = (34, 54, 64)
HOVER = (28, 41, 47)
CONTROL = (41, 41, 41)
TOOLBAR = (24, 24, 24)
BACKGROUND = (0, 0, 0)
PANEL = (17, 17, 17)
COMPOSER = (24, 24, 24)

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


def theme(config, key):
    import json

    name = json.loads(config.read_bytes())[key].removeprefix("user:")
    return json.loads(
        (config.parent / "themes" / f"{name}.gladtheme.json").read_bytes()
    )


def custom(config, ui, editor):
    import json
    from pathlib import Path

    palettes = dict(
        json.loads((Path(__file__).parents[1] / "src/theme/builtins.json").read_bytes())
    )
    pair = palettes["gladterm"]
    pair["name"] = "Example"
    for mode in ("light", "dark"):
        pair[mode]["ui"] = palettes["classic"][mode]["ui"]
    pair["dark"]["ui"].update(ui)
    pair["dark"]["editor"]["background"] = editor
    pair["dark"]["terminal"]["background"] = ui["background"]
    folder = config.parent / "themes"
    folder.mkdir(exist_ok=True)
    (folder / "Example.gladtheme.json").write_text(json.dumps(pair))
    return dict.fromkeys(
        ["color_scheme", "terminal_theme", "editor_theme"], "user:Example"
    )
