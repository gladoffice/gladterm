"""Measure glyph advances in the real terminal, source editor and Chat composer."""

import json
import os
import unittest
from pathlib import Path

import classic
from builtin_views import ProjectDesktop, open_row, text_at
from crash import serve, title, window
from editor import check_draft, clipboard, keys
from flow import CLI, ROOT, click, count, return_to_main, screen, wait, x
from harness import plugin, ready
from input_punctuation import width
from workspace import send

CONFIG = Path.home() / ".config/gladterm/settings.json"


def edge(frame, x0, y):
    row = frame.crop((x0, y - 8, x0 + 158, y + 9)).getchannel("G")
    ink = row.point(lambda v: 255 if v > 110 else 0)
    return ink.getbbox()[2] if ink.getbbox() else 0


class Spacing(ProjectDesktop):
    def setUp(self):
        super().setUp()
        CONFIG.parent.mkdir(parents=True, exist_ok=True)
        self.addCleanup(CONFIG.unlink, missing_ok=True)

    def test_geist_operators_keep_both_neighbors_and_columns(self):
        CONFIG.write_text(
            '{"font_size":15,"editor_size":15,"font_family":"Geist Mono","editor_family":"Geist Mono","font_ligatures":true}'
        )
        samples = ["z4!=9", "z4==9", "z4->9", "z4===9", "z4!==9"]
        self.source.write_text("\n".join("// " + name for name in samples))
        for name in samples:
            Path("src", name).touch()
        with self.project_window() as wid:
            open_row(58, 1)
            wait(
                "highlighted comments",
                lambda: count(classic.COMMENT, (626, 146, 730, 252)) > 80,
            )
            click(380, 380)
            image = screen()
            terminal = self.raw().splitlines()
            x("key", "ctrl+comma")
            title(wid, "Settings")
            x(
                "key",
                "ctrl+2",
                "alt+1",
                *(["Tab"] * 7),
                "space",
                "alt+2",
                *(["Tab"] * 7),
                "space",
                "ctrl+s",
            )
            return_to_main(wid)
            wait(
                "ligatures disabled",
                lambda: not json.loads(CONFIG.read_text())["font_ligatures"],
            )
            wait(
                "editor operators split",
                lambda: (
                    screen().crop((686, 149, 704, 163))
                    != image.crop((686, 149, 704, 163))
                ),
            )
            plain = screen()
            for row, name in enumerate(samples):
                idx = next(
                    i for i, line in enumerate(terminal) if line.strip("'") == name
                )
                for origin, center in [
                    (641 + 3 * 9, 156 + 21 * row),
                    (278 + terminal[idx].index("z") * 9, 74 + 19 * idx),
                ]:
                    for col in (1, len(name) - 1):
                        left = origin + col * 9
                        box = (left, center - 7, left + 8, center + 7)
                        self.assertTrue(text_at(box))
                        self.assertEqual(image.crop(box), plain.crop(box), (name, box))
                    operators = (
                        origin + 18,
                        center - 7,
                        origin + 9 * (len(name) - 1),
                        center + 7,
                    )
                    self.assertNotEqual(
                        image.crop(operators), plain.crop(operators), name
                    )

    def test_two_columns_leaves_proportional_editor_at_natural_width(self):
        CONFIG.write_text('{"editor_family":"Inter"}')
        self.source.write_text("// i中W中0中i")
        with self.project_window() as wid:
            open_row(58, 1)
            wait(
                "comment highlighted",
                lambda: count(classic.COMMENT, (626, 146, 743, 166)) > 10,
            )
            click(380, 380)
            before = edge(screen(), 625, 156)
            x("key", "ctrl+comma")
            title(wid, "Settings")
            x("key", "ctrl+6", *(["Tab"] * 3), "space", "ctrl+s")
            return_to_main(wid)
            self.assertTrue(json.loads(CONFIG.read_text())["editor_cjk_columns"])
            self.assertEqual(edge(screen(), 625, 156), before)
            click(680, 156)
            check_draft(self.source.read_text())
            click(380, 380)

    def test_wide_editor_is_opt_in_and_does_not_change_terminal(self):
        # Use the same 16 px em on both surfaces for the advance comparison.
        CONFIG.write_text('{"font_size":16,"editor_size":16}')
        sample = "zaaaaaaaaaaX\nz中中中中中X"
        self.source.write_text(sample)
        for name in sample.splitlines():
            Path("src", name).touch()
        with self.project_window() as wid:
            open_row(58, 1)
            wait("editor loaded", lambda: text_at((626, 170, 737, 182)))
            click(380, 380)
            before = screen()
            self.assertEqual(edge(before, 625, 156) - edge(before, 625, 178), 16)
            self.assertEqual(edge(before, 270, 134), edge(before, 270, 154))
            x("key", "ctrl+comma")
            title(wid, "Settings")
            x("key", "ctrl+6", *(["Tab"] * 3), "space")
            x("key", "ctrl+s")
            return_to_main(wid)

            def aligned():
                image = screen()
                return edge(image, 625, 156) == edge(image, 625, 178) > 100

            wait("five Han characters now occupy ten columns", aligned)
            after = screen()
            self.assertEqual(
                before.crop((270, 122, 410, 158)), after.crop((270, 122, 410, 158))
            )
            after.save(ROOT / "native-ui/target/aligned-editor.png")
            click(682, 176)
            check_draft(sample)
            click(380, 380)


class Composer(unittest.TestCase):
    def test_short_chat_draft_is_centered_and_menu_enter_never_sends(self):
        from primary import put

        plugin("install", ROOT / "plugins/length.chat.lua")
        self.addCleanup(plugin, "remove", "length.chat.lua")
        with serve(), window(cli=[*CLI, "run", "length"]):
            wait("Chat ready", ready)
            put("clipboard", "Hello 中文")
            x("mousemove", 97, 741, "click", 3)
            keys("Down", "Return")

            def centered():
                # At this size the two-row input spans y=722..779. The
                # 14 px input uses a 20 px caret centered inside the border.
                frame = screen()
                caret = [
                    y
                    for y in range(723, 779)
                    if any(
                        frame.getpixel((x, y)) == classic.ACCENT for x in range(53, 200)
                    )
                ]
                return (
                    len(caret) == 20 and abs((caret[0] - 723) - (778 - caret[-1])) <= 1
                )

            wait("centered 14 px draft", centered)
            check_draft("Hello 中文")
            x("click", 3)
            put("clipboard", "old")
            keys("Home", "Return")
            wait("cut from Chat", lambda: clipboard() == "Hello 中文")
            x("type", "only this")
            check_draft("only this")

    def test_chat_prose_normalizes_but_code_keeps_its_spaces(self):
        CONFIG.parent.mkdir(parents=True, exist_ok=True)
        self.addCleanup(CONFIG.unlink, missing_ok=True)
        CONFIG.write_text('{"font_size":16,"ui_size":16,"chat_size":16}')
        # Use the local example adapter to display a reply with both forms.
        adapter = (ROOT / "plugins/length.chat.lua").read_text()
        lines = "中A文9中\n中 A 文 9 中"
        reply = "中A文9中\n\n中 A 文 9 中\n\n```\n" + lines + "\n```"
        example = Path.home() / "spacing.chat.lua"
        example.write_text(
            adapter.replace(
                'string.format("Your message has **%d** characters.", row.size)',
                "[[" + reply + "]]",
            )
        )
        plugin("install", example)
        with serve(), window(cli=[*CLI, "run", "spacing"]):
            wait("Chat ready", ready)
            send("show sample")
            wait("both code rows", lambda: text_at((113, 409, 136, 427)))
            image = screen()
            self.assertGreater(edge(image, 42, 274), 70)
            self.assertEqual(
                image.crop((42, 266, 176, 283)), image.crop((42, 303, 176, 320))
            )
            self.assertGreater(edge(image, 42, 417), edge(image, 42, 391) + 25)
            click(749, 359)
            wait("Copy code keeps the spaces", lambda: clipboard() == lines)
            x("mousemove", 737, 270, "sleep", 0.5)
            click(737, 229)
            wait(
                "Copy reply keeps both originals",
                lambda: lines.splitlines()[1] in clipboard() and "```" in clipboard(),
            )

    def test_input_adds_a_gap_and_shows_every_space(self):
        plugin("install", ROOT / "plugins/length.chat.lua")
        self.addCleanup(plugin, "remove", "length.chat.lua")
        self.addCleanup(CONFIG.unlink, missing_ok=True)
        CONFIG.write_text('{"composer_size":16}')
        compact = width("中A文9中")
        spaced = width("中 A 文 9 中")
        self.assertGreater(spaced, compact)
        self.assertGreater(width("中  A  文  9  中"), spaced)
        CONFIG.write_text('{"composer_size":16,"normalize_spaces":false}')
        self.assertEqual(width("中 A 文 9 中"), spaced)
        CONFIG.write_text('{"composer_size":16,"auto_spacing":false}')
        self.assertEqual(compact - width("中A文9中"), 8)


if __name__ == "__main__":
    if os.environ.get("GLADTERM_NATIVE_TEST") != "1":
        raise RuntimeError("Run via native-ui/tests/run.sh")
    unittest.main()
