# GladTerm appearance and terminal settings

In a Linux GPUI window, press **Ctrl+,** or click the icon in the upper left and choose **Settings**. You can also click **Settings** in the session list at startup.

- **Sky** is the default blue theme. Click **Orchid** or **Ember** to switch palettes. Choosing a preset resets all custom colors, including the 16 ANSI colors.
- Click a swatch and enter a color in `#RRGGBB` format. The preview above updates as you type. **Terminal** sets the grid background and **Text** sets the default foreground. The active tab uses the Terminal or Chat background. **Tab** colors inactive tabs. **Prompt** sets the background of your messages in Chat. **Composer** colors the area around the text box and **Input** colors the box itself.
- Choose a [language](languages.md) or follow your system locale. **Reset** restores System.
- In **Monospace font**, type part of a name and click a matching installed font, or enter the full name. The panel compares the widths of `i` and `W` to screen out clearly proportional fonts. The terminal and Chat code blocks share this font.
- **Terminal px** sets the grid font size (10–32 pixels). **Wheel lines** sets how many lines to scroll per wheel step (1–20). Changing the terminal font or its size resets zoom across the window's tabs and requests a resize of the active PTY if you have write access.
- **Chat px** sets the font size for body text and the composer (12–24 pixels, default 16). Headings, tables and code scale with it. Changing only Chat size or colors preserves terminal zoom.
- Press **Tab** to move between the color and font fields. **Reset** previews the default colors, fonts and scrolling settings. Save to apply them.
- Click **Save** or press **Ctrl+S** or **Enter** to save. Click **Cancel** or press **Esc** to discard the preview. Saved settings apply immediately to this window and to any windows you open later. Other open windows keep their settings. Save or cancel any edits before opening **Remote hosts**.
- The Settings panel keeps a dark background so you can recover from a low-contrast theme. Dark backgrounds work best because plugins, syntax highlighting, warnings and some secondary text use their own colors.

![Default theme, suggested fonts and separate font sizes for Terminal and Chat](images/native-settings.png)

## Edit the file by hand

Edit `~/.config/gladterm/ui.json`. If `XDG_CONFIG_HOME` is an absolute path, use `$XDG_CONFIG_HOME/gladterm/ui.json` instead. Include only the fields you want to override. Open a new window to load manual edits. Saving from Settings writes every field, so the last window to save determines the file contents.

```json
{
  "language": "system",
  "font_family": "DejaVu Sans Mono",
  "font_size": 15,
  "chat_size": 16,
  "wheel_lines": 3,
  "theme": {
    "accent": "#38bdf8",
    "toolbar": "#1b2839",
    "tab": "#223146",
    "status": "#151f2c",
    "foreground": "#d9e2ef",
    "background": "#10151e",
    "chat": "#111823",
    "message": "#213149",
    "composer": "#182333",
    "input": "#10151e",
    "ansi": [
      "#1e2634", "#f77d87", "#68d5a5", "#f2c57c",
      "#82aaff", "#ca9bf8", "#68d4de", "#d9e2ef",
      "#7d8ba1", "#ff929f", "#99e2b4", "#ffdb9c",
      "#99befd", "#e2befd", "#90eeed", "#ffffff"
    ]
  }
}
```

If you include `ansi`, supply all 16 colors in ANSI index order from 0 to 15. GladTerm reports malformed files, unknown fields and out-of-range values at startup. Fix the file in an editor or move it aside and restart with the defaults.

## Which terminal colors change

The client applies your colors when drawing the grid. It preserves explicit RGB colors, palette indices 16–255 and colors the application sets through OSC. Queries for default colors through OSC still return the host defaults. A program that chooses a light or dark background based on those values may pick a different background from your local preference. Chat input checks and plugins still read the original frame.

Older services and the experimental Ghostty backend may lack information about where a color came from. Grid text and backgrounds may then keep the host colors. For full control over ANSI and default colors, run a current version of the default Alacritty backend on the host. You can change colors without ending active sessions.

From the repository root, run `native-ui/tests/run.sh native-ui/tests/preferences.py` to test the settings with a real Bash shell and a sample Chat adapter on an isolated X11 display with a temporary home directory.
