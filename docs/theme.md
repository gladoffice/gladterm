# GladTerm appearance and terminal settings

Click the logo or press **Ctrl+,** to open the Settings window. **Ctrl+1** opens **Appearance**, **Ctrl+2** opens **Fonts & layout** and **Ctrl+5** opens **Language**. In a small window, scroll the page with the wheel or **Page Up** and **Page Down**. **Reset**, **Cancel** and **Save** stay in view.

Press **Ctrl+F** to search across all pages in English or the current language. Results update as you type. Press **Enter** to open the best match. **Esc** clears a search. You can still use **Ctrl+1** through **Ctrl+9** and **Ctrl+0** to change pages or **Ctrl+S** to save while the search box has focus. Use the info button to show or hide descriptions.

On the appearance and font pages, **Tab** starts at the **Hex** field or the font name, then moves through the controls in order. **Shift+Tab** moves back. An outline marks the current control. **←/→** or **↑/↓** change a choice or a number. **Enter** or **Space** presses a button, opens a list or moves to the next choice. On a number or in a text field, **Enter** saves.

## Appearance

**Vertical scrollbars** defaults to **On**. When content overflows, drag the thumb at the right edge to scroll or click the track to jump. A second bar at the bottom moves enlarged pictures, pages and code without line wrapping sideways. The thumb widens on hover. Turning this setting off hides the overlay and keeps wheel input and keyboard shortcuts working. In Terminal, **Shift+Home** and **Shift+End** move to the oldest and newest output. Arrow keys still go to the running program.

Under **Color mode**, choose **Dark** (default) or **Light**. Press **Alt+4** to switch between them.

Switching modes keeps the current scheme, including an unsaved selection. For example, choose **Ember** in Dark and switch to Light to preview the light version of **Ember**. Editing an individual color makes the scheme [**Custom**](#save-and-exchange-colors). Each mode keeps its own custom colors. **Cancel** discards changes to both modes.

1. Open **Color scheme** with **Alt+1** and choose **Graphite Gray**, **Sky**, **Classic Black** (**Classic White** in light mode), **Orchid**, **Ember**, **Deep Brown**, **Forest Green**, **Ruby Red**, **Lagoon** or **Honey Gold**. Graphite Gray is the default in both modes. This controls window and Chat colors. Choose the terminal and editor separately.
2. Click the pencil next to the palette you want to edit. Open **Color target** with **Alt+2** and select an element or **ANSI 0** through **ANSI 15**. In either menu, use **↑** and **↓** to move, **Enter** to choose or **Esc** to dismiss. To edit an ANSI color directly, click its swatch in the Terminal preview. Hover to see the index and hex value.
3. Click the **Color** swatch beside the **Hex** field or press **Alt+3**. Drag along the hue strip, then pick a shade in the square. Use the arrow keys to change saturation and brightness, **Alt+←/→** to change hue and **Shift** for smaller steps. **Done** or **Enter** keeps the preview. **Restore** or **Esc** returns to the color you started with. To specify an exact color, press **Tab** after opening the Appearance page and type a hex value such as `#38bdf8`.
4. Lower **Background opacity** to see the desktop through pane backgrounds after you save. Try 90% first. The buttons adjust opacity by five percentage points from 50% to 100%. The default is 100% (opaque). The effect requires a compositor that supports transparent windows. Desktop compositing can take extra GPU time, especially when windows behind the terminal are moving.
5. Turn on **Background blur** or press **Alt+5** on the Appearance page. Blur is off by default. Set opacity below 100% and save. At 100%, GladTerm remembers the switch and skips the blur request. A compatible Wayland compositor controls the blur strength. On X11 and desktops without blur support, the background stays translucent. If scrolling or desktop animations feel slower, turn blur off first.

Terminal, Chat, Sessions, Files, Editor and Git blend their backgrounds with the desktop in both splits and fixed docks. Text, toolbars, menus, input fields, message bubbles, selections and explicit ANSI or RGB backgrounds retain their colors. A full-screen program that paints every cell can cover the transparent area.

Click **Terminal**, **Chat** or **Editor** in the preview on either Appearance or Fonts & layout. The tabs switch the example without touching your work. The Terminal example includes clickable ANSI colors on Appearance. The Chat example shows a message, the composer and a sample statusline. Editor uses the Editor font and highlights a Rust function.

### Terminal and editor themes

Choose a **Terminal theme** (**Alt+7**) for the default foreground, background, cursor, selection and 16 ANSI colors. **Editor theme** (**Alt+6**) starts on **Follow terminal**. Pick a separate editor theme to keep syntax colors independent. The editor palette also applies to the Settings JSON editor and read-only source previews. A terminal-only import has no matching editor colors, so **Follow terminal** uses GladTerm in that case.

Open the [theme comparison](color-study.html) in your browser. If you are browsing GitHub, download the HTML file first. Pick a theme on the left, then use **Terminal theme** to compare it with another terminal palette. Hover over a swatch to see its color and contrast against the displayed background.

After changing built-in palettes or their credits, run `python3 scripts/color_study.py` from the repository root to refresh the standalone page. Use `python3 scripts/color_study.py --check` to check for stale data.

The 17 pairs are GladTerm (default), GitHub, Catppuccin, VS Code 2026, VS Code +, One Dark Pro, Dracula Official, Night Owl, Gruvbox, Kanagawa, Modus, Monokai, Paraiso, Rosé Pine, Solarized, Tokyo Night and Xcode. See the [credits](../NOTICE.md#editor-and-terminal-palettes) for the sources and adaptations.

**Always use scheme background** is on by default. The terminal and editor share the window color scheme’s background and keep their own text, ANSI and syntax colors. Turn it off to use each theme’s own background. For GladTerm, both views use `#11151f` in Dark and `#f8fbff` in Light. The GitHub theme uses `#0d1117` and `#f7f7f7`. Export always uses the underlying palettes.

### Save and exchange colors

Select a pencil, then open **Edit colors** (**Alt+8**). Saving edited colors never changes the theme you started from. They become the theme **Custom**, which follows the built-in themes in the list. The color scheme, the terminal theme and the editor theme each have one **Custom**, and the next edit replaces it. If you change colors of another theme while a different **Custom** is saved, a line above the preview says so. **Save as** keeps your colors under a name of your own instead. You can also rename **Custom**. The next edit then makes a new one. **Custom** and your own themes can be renamed or deleted. **Restore defaults** resets the selected palette. The page's **Reset** button resets all Appearance preferences.

**Export** writes the selected palette immediately. **Export all colors** includes the window, terminal and editor. Pick a format with the mouse or **↑** and **↓**, then choose an unused absolute path. To import, select a file, inspect the preview, choose which sections to use and confirm. **Save** commits the library changes along with Settings. **Cancel** discards staged changes.

GladTerm detects the format of an imported file:

| App | File | Import | Export |
|---|---|---|---|
| GladTerm | `.gladtheme.json` | Window, terminal, editor | Window, terminal, editor |
| VS Code | `.vsix`, a theme `.json` or an extension's `package.json` | Window, terminal, editor | Terminal, editor |
| Zed | Theme `.json` | Window, terminal, editor | Terminal, editor |
| iTerm2 | `.itermcolors` | Terminal | Terminal |
| Ghostty | Theme file | Terminal | Terminal |
| Kitty | `.conf` | Terminal | Terminal |
| Alacritty, WezTerm | `.toml` | Terminal | Terminal |
| Windows Terminal | A scheme `.json` or the whole `settings.json` | Terminal | Terminal |
| Sublime Text | `.sublime-color-scheme` | Editor | |
| Sublime Text, TextMate | `.tmTheme` | Editor | |
| JetBrains | `.icls` | Editor | |

- Many files hold only dark or only light colors. GladTerm fills that mode and keeps your current colors in the other. If a file has a light and a dark version of a theme, GladTerm imports them as a pair. If it has several themes, choose one.
- Terminal formats hold one mode. Export writes the mode shown in Settings.
- The editor has seven syntax colors. Other apps have more, so GladTerm uses the closest match. It blends transparent colors into the background.
- **Always use scheme background** also covers imported themes. Turn it off to see the background of the theme.
- GladTerm reads only colors. It never runs code from an extension. Check the license of a theme before you share it.

**Tab** colors inactive tabs. **Prompt** sets the background of your messages in Chat. **Composer** colors the area around the text box and **Input** colors the box itself.

Settings previews the scheme as you edit. After you save, **Status** also colors panels such as Sessions, **Toolbar** colors menus, **Tab** colors controls and **Accent** marks actions and selections. Plugins, syntax highlighting and warning colors can still use their own palettes. Press **Esc** to discard a hard-to-read preview or **Reset** to start over.

### File icon themes

**File icon theme** at the end of the Appearance page changes the icons in Files and Editor tabs. Choose **Material** (default), **Catppuccin**, **Symbols** or **Seti**. The samples beside the list show the selected theme. Seti has no folder icons, so GladTerm draws a plain folder. Themes with light icons use them in Light mode.

Open **Import / export** to use a theme from another app or share one:

- **Import** reads a `.gladicons` file, a VS Code icon extension in a `.vsix` file, or the `package.json` of an unpacked extension. Download extensions from [Open VSX](https://open-vsx.org). If the file has several themes, choose one. GladTerm reads only the icon rules and SVG files. It never runs code from an extension. Themes that draw icons with a font or bitmaps cannot be imported.
- **Export** writes the selected theme for **GladTerm** (`.gladicons`) or **VS Code** (`.vsix`). In VS Code, choose **Install from VSIX** in the Extensions view.
- **Rename** and **Delete** appear for imported themes.

**Save** keeps an import. **Cancel** discards it.

## Terminal

Open **Terminal** with **Ctrl+3**. **Wheel lines** sets the number of lines per wheel step in terminal history (1–20, default 3). **Right-click to copy or paste** is off by default. Enable it to copy and clear the selection with one right-click, then paste with another. **Shift+right-click** always opens the menu. Applications using mouse reporting receive ordinary right-clicks first.

## Language

Choose a [language](languages.md) by native name, English name or ISO code. GladTerm saves the system language on first launch. Press **Enter** to open the list and again to choose a language. Press **Tab** to move to **CJK form**.

**CJK form** chooses a regional Source Han Sans fallback when the selected font lacks a character. **Auto** uses mainland Chinese for Simplified Chinese, Taiwanese for Traditional Chinese, Japanese for Japanese and Korean for Korean. Other interface languages follow the system locale and default to mainland Chinese if it has no CJK preference. Pick **CN**, **TW**, **HK**, **JP** or **KR** to override the default. Chinese, Japanese and Korean interfaces show local region names instead of codes. Compare the first stroke of **门** in the preview. Changing the region leaves the text unchanged. A primary font that already contains the character takes precedence.

**Use Chinese quotes and ellipses** is off by default in every region. Turn it on to use Source Han Sans for curly quotes and paired ellipses (……) in input fields. TW and HK use their regional forms. All other regions use mainland Chinese punctuation. Apostrophes between ASCII letters or digits retain the input font, as in *don’t*. This affects only the display. The terminal grid and code editor keep their own fonts.

**Align CJK characters to two columns in Editor** is off by default. When enabled with a monospaced font, the editor centers each wide CJK character in two columns. Proportional fonts keep their natural widths. The terminal always uses its grid.

**Automatic spacing between CJK and Latin text** adds a gap of one eighth of a full-width character between CJK text and adjacent letters or decimal digits. It applies to the interface, Chat body, input fields and status line. The editor, terminal and fenced code blocks keep their own spacing.

**Apply automatic spacing to existing spaces between CJK and Latin text or numbers** makes a single ordinary space at the same boundary look like that gap in the sentences of Chat replies. For example, `第3行` and `第 3 行` look alike. Repeated spaces, tabs, nonbreaking spaces and full-width spaces keep their widths. Names, paths, links, code, tables, your own messages, input fields and the rest of the interface show every space. Both spacing switches default to on. Normalization has no effect when automatic spacing is off. Copying or saving preserves the original text.

## Fonts & layout

**Global UI** sets the family and base size for interface text, including Settings, menus, Chat buttons and hints. Descriptions shown by **Help** in Settings use a subtle accent tint and appear 1 px smaller than Global UI, with a minimum size of 10 px. **Tool panes** controls the titles, lists and fields in Sessions, Files, Git and Editor, whether docked or split. Chat messages, the input area and status text use their own roles.

Each role has three font fields, a **Font size (px)** control and a **Ligatures** checkbox. **Second font** and **Third font** supply missing glyphs in order. Leave a field on **Auto** to skip it. All eight roles share the regional Source Han Sans family as their last bundled fallback, followed by the system’s color emoji font, the bundled Symbols Nerd Font Mono for prompt and file icons, and then other system fonts. On Linux, that is the color font Fontconfig selects for `emoji`, or the bundled Noto Color Emoji when there is none. Duplicate families are skipped. On Linux, GPUI checks the primary family first. When a character is missing, it keeps the current fallback if it covers the next character, then searches the list if needed. For example, a Japanese font chosen as the second font can supply **门** even with **CN** selected. Leave both optional slots on **Auto** to try the regional family immediately after the primary font. Use the clear button to return an optional field to **Auto**. For one-column symbols such as ⏺ and ✻, the terminal tries Symbols Nerd Font Mono and the bundled JuliaMono just before the regional family. The edges of prompt segments, such as the Powerline arrows, come from JetBrains Mono or JuliaMono when the terminal font has none. Emoji and flags use the color font first. A symbol that is still wider than its cells shrinks to fit. Icons with private character codes come from the Symbols font even if a proportional font has glyphs for them, as Inter does. A monospaced font keeps its own icons.

Choosing a font role also selects the corresponding example. Click another preview tab to compare the result while keeping the same font controls open. The sample beside **Ligatures** shows `4!=9`, other operators and a mix of writing systems. Change a font or its fallback order to compare characters in the selected role.

Click a role or press **Alt+1** through **Alt+8** in the order shown below. Open the font list with the arrow beside the name or press **↓**. Type part of a name to filter the list. Click a family or use **↑**, **↓** and **Enter**. **Esc** dismisses the list and selects the name for editing.

All three font menus group families by spacing. **Terminal**, **Editor** and **Chat statusline** show monospaced families first. **Global UI**, **Tool panes**, **Chat**, **Input** and **Status bar** reverse the groups. Search keeps the same groups and order for matching families.

- The monospaced group starts with **JetBrains Mono**, **Geist Mono** and **Cascadia Code**, followed by installed monospaced families.
- The other group starts with **Inter**, **IBM Plex Sans** and **Geist**, followed by the remaining families.

Chat statusline defaults to Geist Mono. Each other role defaults to the first font in its list. Saved choices take precedence. Each row previews its family. Terminal requires matching advances for `i` and `W` in the primary font. Editor also allows proportional fonts. Chat code blocks use the Terminal font and size.

**Ligatures** is off by default for Terminal and on for the other seven roles. Turning it off disables standard ligatures (`liga`), contextual ligatures (`clig`) and contextual alternates (`calt`). This can affect both `fi` and operators such as `->`. Turning it on uses the font’s defaults except for Geist Mono. For that family, GladTerm selects its programming ligatures (OpenType `ss11`) and disables the standard ligatures that can overlap neighboring characters. Required shaping for scripts such as Arabic stays active. Colors, styles or terminal cell boundaries can split a run. When an operator wraps between two characters in the editor, each row shows its own part of the operator. Ligatures leave the original text intact. Use the **−** and **+** controls to adjust each size independently.

| Font role | Where it appears | Default (px) | Range (px) |
|---|---|---|---|
| Terminal | Terminal grid and Chat code | 14 | 10–32 |
| Editor | Text files, line numbers, hex editing and read-only file previews | 14 | 10–32 |
| Global UI | Top tabs, Settings, menus and Chat controls | 14 | 10–24 |
| Tool panes | Pane titles, lists, address bars and controls | 14 | 10–24 |
| Chat | Chat text, headings and tables | 14 | 10–24 |
| Input | Chat draft text | 14 | 10–24 |
| Status bar | PTY bars in Terminal and Chat, Files details, Editor, Git, preview and search footers | 12 | 10–24 |
| Chat statusline | CLI status and ACP model and usage information in Chat | 14 | 10–24 |

Every pane status bar uses the Status bar font size plus 14 px for line spacing and padding. At the default 12 px, each bar is 26 px tall. The Files and Editor address bars use **Tool panes**, including its fallback order and ligature setting. A long address shows the end of the path until you move the caret. Hover over a clipped address outside edit mode to see the full path. Controls, menus, keyboard hints and form fields use the selected size directly. **Input** controls the Chat draft. **Editor** also covers hex bytes and Git diffs. Git commit IDs, monospaced fields and Chat code use **Terminal**. Chat Markdown headings add 2 or 4 px to the Chat size. The size is the font’s em size, so different families can have different visible letter heights at the same setting.

Right-click a text field to paste at the pointer or replace the selection. Cut and Copy require a selection in a field. In the file editor, Cut and Copy also work on the current line.

Under **Chat width**, **Full width** uses the entire pane by default. **Reading width** centers messages and the composer in a column up to 840 px wide. The preview illustrates the change in margins.

## Save or cancel

**Reset** previews the defaults for the current page only. Resetting Fonts & layout covers all eight roles, Chat width and line wrapping. It leaves colors and language unchanged. Resetting Language selects the system language and **Auto** for CJK form. It turns off Chinese punctuation and two-column alignment, and turns on both automatic spacing options. Click **Save** or press **Ctrl+S** to apply your changes to all windows. To discard the preview, click **Cancel** or the panel’s **×**, or press **Esc**.

Choose **Reset all** at the bottom of the Settings sidebar or press **Alt+Shift+R**. Confirming restores all preferences and keyboard shortcuts, discards unsaved edits and keeps hosts, custom ACP agents, installed plugins and sessions. The dialog selects **Cancel** first. Press **Esc** to cancel or **Tab** then **Enter** to confirm.

Changing the terminal family or size resets grid zoom across the window and can resize the active PTY if you have control. Changes to other fonts, colors and Chat width preserve grid zoom.

## Edit the file by hand

Click the code button in Appearance, Fonts & layout, Terminal, Language, Tools & Notifications, CLI permissions or About & updates to edit the current preferences as plain JSON. Click it again to validate and preview the changes, or press **Ctrl+S** to save. Omitted fields use their defaults. Invalid JSON stays in the editor and leaves the saved file untouched. **Esc** in the editor discards the text edits. For other pages, see [configuration files](guide/configuration.md).

To use an external editor, edit `~/.config/gladterm/settings.json`. If `XDG_CONFIG_HOME` is an absolute path, use `$XDG_CONFIG_HOME/gladterm/settings.json` instead. Include only the fields you want to override. Open windows [apply the file](guide/configuration.md#changes-from-other-programs) at once. Saving from Settings writes every field. If the file changed or could not be read since Settings opened, Save leaves it alone and keeps your edits in the form. Copy what you need from the JSON view, then reopen Settings.

```json
{
  "appearance": "dark",
  "color_scheme": "graphite-gray",
  "terminal_theme": "gladterm",
  "editor_theme": "follow_terminal",
  "file_icons": "material",
  "use_scheme_background": true,
  "cursor_shape": "solid_block",
  "always_blink": false,
  "minimum_contrast": "4.5",
  "terminal_engine": "libghostty",
  "right_click_copy_paste": false,
  "ctrl_v_paste": false,
  "ctrl_c_copy": false,
  "program_copy": true,
  "shell_marks": true,
  "language": "en",
  "cjk": "auto",
  "chinese_punctuation": false,
  "editor_cjk_columns": false,
  "auto_spacing": true,
  "normalize_spaces": true,
  "font_family": "JetBrains Mono",
  "font_fallbacks": ["", ""],
  "font_ligatures": false,
  "font_size": 14,
  "ui_family": "Inter",
  "ui_fallbacks": ["", ""],
  "ui_ligatures": true,
  "ui_size": 14,
  "pane_family": "Inter",
  "pane_fallbacks": ["", ""],
  "pane_ligatures": true,
  "pane_size": 14,
  "chat_family": "Inter",
  "chat_fallbacks": ["", ""],
  "chat_ligatures": true,
  "chat_size": 14,
  "composer_family": "Inter",
  "composer_fallbacks": ["", ""],
  "composer_ligatures": true,
  "composer_size": 14,
  "editor_family": "JetBrains Mono",
  "editor_fallbacks": ["", ""],
  "editor_ligatures": true,
  "editor_size": 14,
  "bar_family": "Inter",
  "bar_fallbacks": ["", ""],
  "bar_ligatures": true,
  "bar_size": 12,
  "status_family": "Geist Mono",
  "status_fallbacks": ["", ""],
  "status_ligatures": true,
  "status_size": 14,
  "full_width": true,
  "wheel_lines": 3,
  "vertical_scrollbars": true,
  "background_opacity": 100,
  "background_blur": false,
  "editor_wrap": true
}
```

Set `appearance` to `"dark"` or `"light"`. Find the available IDs and complete color definitions in [builtins.json](../native-ui/src/theme/builtins.json). Each entry pairs an ID with a version 1 theme object. A standalone file contains just the object. For example, save this as `themes/Ink.gladtheme.json` next to `settings.json`, then set `color_scheme` to `"user:Ink"`. The IDs of the **Custom** themes are `"custom:interface"`, `"custom:terminal"` and `"custom:editor"`. Their files are `themes/custom-interface.json` and so on. If GladTerm cannot read a custom theme at startup, it uses the default colors, shows the reason over the terminal and keeps your setting. Restore or fix the file. Open windows then apply it.

```json
{
  "version": 1,
  "name": "Ink",
  "light": {
    "ui": {
      "accent": "#0369b1",
      "toolbar": "#e3effb",
      "tab": "#d6e5f5",
      "status": "#eff5fb",
      "foreground": "#193249",
      "background": "#ffffff",
      "chat": "#f7fbff",
      "message": "#dceeff",
      "composer": "#ebf3fc",
      "input": "#ffffff"
    }
  },
  "dark": {
    "ui": {
      "accent": "#38bdf8",
      "toolbar": "#1b2839",
      "tab": "#223146",
      "status": "#151f2c",
      "foreground": "#d9e2ef",
      "background": "#10151e",
      "chat": "#111823",
      "message": "#213149",
      "composer": "#182333",
      "input": "#10151e"
    }
  }
}
```

Use the same sections (`ui`, `terminal`, `editor`, or any combination) in both `light` and `dark`. Each section must include all its colors. If you include `ansi`, supply all 16 colors in ANSI index order from 0 to 15. GladTerm reports malformed files, unknown fields and out-of-range values. Fix the file in an editor or choose another scheme.

## Which terminal colors change

The client applies your colors when drawing the grid. It preserves explicit RGB colors, palette indices 16–255 and colors the application sets through OSC. Chat input checks and plugins still read the original frame.

### Programs follow your theme

Programs can ask for the terminal's colors with OSC 4 (colors 0–15), 10, 11 and 12. They get those of the window that controls the session, so a program that picks its own light or dark theme matches yours. A new session starts with the colors of the last window in control, even when a script creates it. Before any window connects, the service answers with its own dark colors.

`CSI ? 996 n` asks whether the terminal is dark (`CSI ? 997 ; 1 n`) or light (`CSI ? 997 ; 2 n`). A program that sets private mode 2031 gets the same report whenever that changes. The answer follows from the background color in OSC 11. A program that only asks at its start keeps its theme until you restart it. Claude Code follows light and dark if you choose **Auto (match terminal)** in `/theme`.

GladTerm sends this report only to the program that set the mode, while it is in the foreground and reads single keys. If that is uncertain, it sends nothing, because the report would appear as typed text at a prompt. So shells get no reports, and neither do programs behind `ssh`, `docker`, `sudo` or a shell script. They still get an answer whenever they ask. If a command that you ran from an interactive program such as `python` turned the mode on and left it on, a report can still appear as typed text there. A program that you suspended misses a change and learns the next one after it continues.

This needs a current window and a current service. An older service keeps answering with its dark colors, and so does the experimental Ghostty backend.

### Terminal text contrast

Some programs write light gray text even on a light background. **Settings → Appearance → Terminal text contrast** makes such text darker, or lighter on a dark background, until it reaches the chosen [contrast ratio](https://www.w3.org/TR/WCAG22/#dfn-contrast-ratio). Choose **3**, **4.5** (default), **7** or **Off**. Text that is readable already keeps its exact color. Faint text needs two thirds of the ratio, so it still looks weaker.

Box drawing, blocks, Braille patterns and Powerline symbols keep their colors, and so does text over a picture. Text in the color of its background stays hidden. Only the picture changes, in the window and in screenshots. Copied text, plugins and `gladterm terminal read` get the original.

### Limits of older services

Older services may lack information about where a color came from. Grid text and backgrounds may then keep the host colors. For full control over ANSI and default colors, run a current version of the service on the host. You can change colors without ending active sessions.

From the repository root, run `native-ui/tests/run.sh native-ui/tests/preferences.py` to test the settings with a real Bash shell, a sample Chat adapter and a keyboard-only pass on an isolated X11 display with a temporary home directory.

Use the same test runner with [opacity.py](../native-ui/tests/opacity.py) for blending over a changing X11 background and the fallback when blur is unavailable, [appearance.py](../native-ui/tests/appearance.py) for switching and saving both palettes, [colors.py](../native-ui/tests/colors.py) for the picker and [font_selection.py](../native-ui/tests/font_selection.py) for the installed font list.
