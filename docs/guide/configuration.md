# Preferences

[Guide](README.md) · [Action reference](../actions.md) · [Extension guide](../extensions/README.md)

Configuration lives in `~/.config/gladterm/`. An absolute `XDG_CONFIG_HOME` changes this to `$XDG_CONFIG_HOME/gladterm/`. Appearance, keyboard shortcuts, host profiles and Reader plugins belong to the desktop computer. The startup script belongs to the machine running the terminal service.

## Language

Choose a [language](../languages.md) in Settings and save with **Ctrl+S**. The language changes in the current window without restarting the shell.

## Appearance and scrolling

Open [Settings](../images/native-settings.png) with **Ctrl+,** or the GladTerm menu. You can also reach it from the startup session picker.

1. Choose **Sky**, **Orchid** or **Ember**. Selecting a preset replaces all custom colors, including the 16 ANSI swatches. Click a swatch and enter a six-digit color such as `#38bdf8`. The sample updates as you type.
2. In **Monospace font**, type part of a family name and select an installed font. Terminal text and Chat code blocks share the family. Set **Terminal px** (10–32), **Chat px** (12–24) and **Wheel lines** (1–20 per wheel step in normal history).
3. **Tab** cycles between inputs. **Reset** previews all defaults. **Save**, **Ctrl+S** or **Enter** applies the changes. **Esc** or **Cancel** discards the preview.

Saved changes affect the current window and new windows. Other open windows keep their settings. Changing the terminal font family or size resets text zoom in every pane and can resize the active terminal. Chat size and color changes leave grid font sizes alone.

### Edit ui.json

You can set only the fields you need. This is the complete default `ui.json`. Use an array of exactly 16 entries in ANSI index order if you specify `ansi`.

```json
{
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

`tab` colors inactive tabs. The active tab follows the terminal or Chat background. `message` is the user's prompt background. `composer` surrounds the `input` box. Open a new window to load manual edits. Saving from Settings writes all fields, so a later save from another window can overwrite earlier edits.

The default backend identifies default colors and ANSI 0–15 for local recoloring. Explicit RGB, indices 16–255 and program-defined palette overrides retain their colors. Terminal queries see host defaults. Some syntax colors, warnings and plugin elements have their own palette. Older services and the experimental Ghostty backend may lack the information needed for local recoloring.

## Keyboard shortcuts

Use **Ctrl+Alt+K** and search for an action such as `pane.balance`. Select it with **↑** or **↓**, press **Enter**, then type a combination using **Ctrl** or **Alt**. Changes save immediately. While recording, **Delete** clears the binding, **Backspace** restores the default and **Esc** cancels. Clear a conflicting binding on the other action first. Avoid shortcuts your shell, editor or desktop already uses. Esc, F5, F6 and unshifted Alt shortcuts with digits 1 through 9 are reserved.

Inside the panel, **Ctrl+Tab** cycles through Commands, Shortcuts and Help. In Commands, a dimmed row explains the missing condition in the footer. For example, split a pane before running **Balance splits**.

To configure by hand, use [action IDs](../actions.md) in `keys.json`. A custom shortcut replaces the entire set of defaults for that action. An empty string clears its bindings. Omitting the entry restores the defaults. Open a new window to load manual edits.

```json
{
  "pane.balance": "ctrl-alt-b",
  "tab.move_left": "ctrl-alt-shift-left",
  "tab.move_right": "ctrl-alt-shift-right",
  "pane.zoom": ""
}
```

## Window automation

See [CLI and Lua](../cli.md#trusted-lua-scripts) for scripts that work with an open desktop. The [window startup hook](../cli.md#on-startup) handles an initial layout. Use the per-session hook below for environment and launch settings.

## What runs when a session starts

The host reads a trusted [Lua startup script](../extensions/startup.md) from `startup.lua` once per new terminal, including splits, Yazi and detached sessions. Reattaching and switching views leave the running program alone. For example, save this line in the service user's `startup.lua`.

```lua
env.EDITOR = "vim"
```

Open a new shell and run `printenv EDITOR`. A shell startup file can override the value later. Edit or move the Lua file to change future launches without restarting the service. This script runs with your account's permissions.

For a compiled startup program, set `GLADTERM_STARTUP_EXEC` to its absolute path in the **service** environment. It takes precedence over Lua. `GLADTERM_NO_STARTUP=1` disables both when starting a service. To experiment while other terminals are running, use an [isolated service](README.md#isolate-a-development-build).
