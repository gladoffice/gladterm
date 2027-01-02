# Preferences

[Guide](README.md) · [Action reference](../actions.md) · [Extension guide](../extensions/README.md)

Configuration lives in `~/.config/gladterm/`. An absolute `XDG_CONFIG_HOME` changes this to `$XDG_CONFIG_HOME/gladterm/`. On Windows, the folder is `%APPDATA%\gladterm\`. Appearance, keyboard shortcuts, host profiles and Chat adapters belong to the desktop computer. The startup script belongs to the machine running the terminal service.

| Settings page | Local storage |
| --- | --- |
| Appearance, Fonts & layout, Terminal, Language, Tools & Notifications, CLI permissions, About & updates | `settings.json` |
| Custom color palettes | `themes/*.gladtheme.json`, `themes/custom-*.json` |
| Imported file icon themes | `icons/*.gladicons` |
| Keyboard shortcuts | `keys.json` |
| Hosts | `hosts.json` |
| Agents, TUI tab | `tui.json` |
| Agents, ACP tab | `acp.json` |
| Plugins | `plugins/` |

The code button opens the current page’s JSON. In Keyboard shortcuts, Hosts and Agents, **Ctrl+S** validates and saves that file, then returns to the form. **Esc** discards the JSON edits. Save or cancel before changing pages or closing Settings. The folder button on Plugins opens the installed adapters in your file manager. The page also has a switch for each [plugin in a folder](../worker.md#plugins-in-folders-experimental). A new one is off. `enabled_plugins` in `settings.json` lists the folders that are on. `plugin_parts` holds your choice of the plugin for a [part of the window](../worker.md#replace-a-part-of-the-window).

The last window layout lives separately in `~/.local/state/gladterm/last-window.json` or under `XDG_STATE_HOME`. On Windows, look in `%LOCALAPPDATA%\gladterm\`. See [the workspace guide](workspace.md) for what reopens. The [last inputs of the search window](terminal.md#what-search-remembers) are in `search.json` in the same folder.

### Changes from other programs

When an editor, an agent or a script changes `settings.json`, `keys.json`, `tui.json`, `acp.json` or a color theme that you use, all open windows apply it at once. GladTerm reads `hosts.json` whenever it needs the hosts. The options under [Startup](#startup) still count from the next start. The service reads the [rules for agents](#cli-permissions) from the file for each command.

If the file has an error, the windows keep the values in use and one of them shows the file and the place of the error. A theme that is missing or broken keeps the current colors. GladTerm does not save over a `settings.json` or `keys.json` that it cannot read. Only **Reset all** and **Reset all keys** replace it. If a newer version of GladTerm wrote `settings.json`, an older one still opens, from 1.0.0-alpha.1 on. It uses the defaults for entries that it does not know, names them when it starts and keeps them in the file when it saves. If it cannot read the file at all when it starts, it opens with the defaults and says why. Until you correct the file, it neither checks for updates nor resumes agents. Deleting a file changes nothing until the next start.

The files can be links. On Linux, a change of the linked file applies at once too. On macOS and Windows it applies with the next change in the settings folder.

An open Settings window takes over the change and keeps your other unsaved edits. If you have edited the same setting there, your edit stays, a message says that the file changed and **Save** does not overwrite it. Copy what you need and reopen Settings. On the Agents and Hosts pages, save or discard your edits before saving another page or closing Settings. If the agent changed on disk, copy your edits and reopen the form before saving.

## Let an agent change GladTerm

Ask Claude Code or Codex in a GladTerm terminal, for example "make the terminal font larger" or "write me a startup script". [Teach the agent](../cli.md#teach-an-agent) the commands once, or tell it to run `gladterm guide`.

- `gladterm guide TOPIC` prints the guide of the installed version, without a window or network. The topics include `settings`, `shortcuts`, `themes`, `lua` and `plugins`.
- `gladterm settings set font_size=16` checks the value and saves it. GladTerm [asks you first](#cli-permissions). An agent that edits the files with its own tools follows its own permissions instead.
- `gladterm settings export FILE` saves the current settings, [with some exceptions](../cli.md#settings-shortcuts-and-themes). Go back with `gladterm settings import FILE` or `gladterm settings reset font_size`.
- `gladterm settings schema` and `gladterm shortcut schema` print a JSON Schema for `settings.json` and `keys.json`. If your editor needs a `"$schema"` entry in these files, GladTerm keeps it.

When GladTerm creates the settings folder, it adds a short `AGENTS.md` and `CLAUDE.md` that point agents to these commands. You can change or delete them. GladTerm does not write them again.

## Startup

Open **Settings → Terminal → Startup** (**Ctrl+,** then **Ctrl+3**). Save your changes with **Ctrl+S**.

| Option | Default | Key in `settings.json` |
| --- | --- | --- |
| Restore previous layout | On | `restore_layout` |
| Continue agent conversations | On | `resume_agents` |
| Restore additional windows | Off | `restore_windows` |
| Remember window size and position | On | `remember_window` |
| Show Sessions and Files by default | Off | `default_sidebar` |

By default, the first launch opens one terminal. Enable the sidebar to add Files and Sessions on the left when starting fresh, with Files selected. A [restored layout](workspace.md#restore-a-window) takes precedence. Window geometry includes the maximized state. On Wayland, the compositor chooses the position.

**Continue agent conversations** works with **Restore previous layout** on. After the service or computer restarts, saved agent panes [resume their conversations](../agents.md#continuing-after-a-restart) when you show them.

Turn off layout restoration to start fresh each time. You can still remember the window size. With both restore options off, closing the main window removes the saved state. With **Restore previous layout** and **Restore additional windows** on, the main window also saves the other local windows still open in this process. Close an extra window first to leave it out. A separate process started with `gladterm open` or **New terminal window** keeps its own windows out of the saved layout.

**Reset layout** asks for confirmation, then immediately returns the current window to one terminal and the optional sidebar. It keeps the active terminal when possible. Other sessions keep running and can be reopened from **Sessions**. Save editor changes and drafts in other tabs first. Resetting the layout leaves your preferences unchanged.

## Closing

In **Settings → Terminal → Closing**, choose the behavior for **When closing a tab or pane** and **When closing a window** separately. Both start at **Ask every time**. In the prompt, **Enter** keeps sessions running and **Esc** cancels. **Remember my choice** saves just that decision for future closes of the same kind.

| Setting | JSON key | Values |
| --- | --- | --- |
| When closing a tab or pane | `close_tab` | `"ask"`, `"keep"`, `"end"` |
| When closing a window | `close_window` | `"ask"`, `"keep"`, `"end"` |
| Confirm before automatically ending sessions | `confirm_running` | `true` (default), `false` |

**Keep sessions running** detaches the affected views. Reconnect from the [Sessions pane](workspace.md#reattach-and-restore). **End sessions** stops the programs and deletes their terminal history for everyone. Closing a tab or pane affects only the live sessions it controls. Choose **Show sessions** or press the Sessions shortcut (normally **Ctrl+Shift+O**) to cancel closing and review the list.

When you close the last local workspace, the prompt also lists running local sessions without tabs, even if the window is empty. If both groups appear, clear **Also end sessions without tabs** to end only the sessions in the window. The red button updates its count. A saved **Keep sessions running** skips the prompt. A saved **End sessions** still requires confirmation before ending sessions without tabs. This choice never includes finished sessions, read-only tabs, sessions controlled elsewhere or detached sessions on a forwarded socket.

With **Ask every time**, the close prompt lists sessions that may still have running programs. The red button ends all affected sessions immediately. For example, **End 5 sessions** ends all five even if the warning lists only two. Save your work first.

The service checks for an idle interactive shell and looks for child processes, including background jobs. The list shows the foreground program, which may be the shell for a background job. **Status unknown** means the service could not identify the program.

With **End sessions** as the default, GladTerm asks once with **Cancel** selected if any affected session might still be busy. Confirmed idle shells close without a prompt. Without [marks of its commands](../startup.md#marks-of-prompts-and-commands), a shell on Linux or macOS also counts as idle while it waits for input itself, for example in `read`. Turning off **Confirm before automatically ending sessions** skips this protection for automatic closes.

## Notifications

| Setting | JSON key | Values |
| --- | --- | --- |
| Pop-up notifications | `popup_notifications` | `true` (default), `false` |
| Show agent requests on the desktop | `notification_request` | `false` (default), `true` |
| Sound | `notification_sound` | `"marimba"` (default), `"chime"`, `"drop"`, `"glass"`, `"pluck"`, `"off"` or the absolute path of a WAV, MP3, OGG, FLAC or AIFF file |
| Count on the app icon | `notification_badge` | `true` (default), `false`. It has an effect only on Linux. |

[Desktop notifications and sound](workspace.md#desktop-notifications-and-sound) describes them. `python3 scripts/notification_sounds.py` makes the built-in sounds.

## CLI permissions

**Settings → CLI permissions** decides what recognized agents may do with the [command line](../cli.md#permissions-of-agents). Your own commands are not affected, except that nobody can type into a terminal whose agent waits for an approval.

| Setting | JSON key | Values |
| --- | --- | --- |
| Arrange tabs and panes | `agent_layout` | `"allow"` (default), `"ask"`, `"deny"` |
| Read other terminals | `agent_read` | `"ask"` (default), `"allow"`, `"deny"` |
| Type in terminals and start programs | `agent_input` | `"ask"` (default), `"allow"`, `"deny"` |
| Change settings and end sessions | `agent_manage` | `"ask"` (default), `"allow"`, `"deny"` |
| Always allowed | `agent_permissions` | A list of `{"agent": NAME, "level": LEVEL}` |

If one of these rules has an unknown value in the file, the service refuses that level and keeps the other rules. If it cannot read the file, it refuses all of them. **Always allowed** lists the agents for which you chose **Always allow** in a question. **Remove** takes the permission back after you save, also for agents that are running. An agent already reads its own terminal without a question. Answers that last only for a session are not in this list. `gladterm permission list` shows them with their session, and `gladterm permission revoke` takes them back. These rules prevent mistakes, but a program that runs as your user can bypass them. The [command line guide](../cli.md#permissions-of-agents) explains the question and the limits.

## Agents

Open **Settings → Agents** to choose which agents the **+** menu shows and how they start. The **TUI** tab has the programs that open in a terminal. The **ACP** tab has the commands for [Chat over ACP](../acp-agents.md#custom-acp-launchers). See [Choose and change agents](../agents.md#choose-and-change-agents).

`tui.json` and `acp.json` are lists with the same fields. An entry for a built-in agent needs only its `id` and what differs, so the rest follows later versions of GladTerm. Your own entry also needs `name` and `program`.

```json
[
  { "id": "claude", "args": ["--model", "opus"] },
  { "id": "gemini", "off": true },
  { "id": "my-agent", "name": "My Agent", "program": "my-agent", "args": ["--fast"], "svg": "" }
]
```

## Language

In Settings, press **Ctrl+6** to open **Language**. Choose an [interface language](../languages.md) and use **CJK form** to preview or override the default regional glyphs. Turn on **Use Chinese quotes and ellipses** for Chinese punctuation spacing in input fields in any region. Save with **Ctrl+S**. The language changes in the current window without restarting the shell.

## Appearance and scrolling

Click the logo or press **Ctrl+,** to open Settings. You can move and resize this window independently of the terminal. **Ctrl+Tab** and **Ctrl+Shift+Tab** cycle through the pages. **Ctrl+1** through **Ctrl+9** jump to Appearance, Fonts & layout, Terminal, Chat mode, Agents, Language, Hosts, Plugins and Keyboard shortcuts. **Ctrl+0** opens Search. Tools & Notifications, CLI permissions and About & updates have no number. Switching pages preserves edits. On every page except Keyboard shortcuts, **Tab** and **Shift+Tab** move through the controls, **←/→** change a value and **Enter** or **Space** presses a button. In Agents, **Alt+1** and **Alt+2** open the TUI and ACP tabs. The list there is one stop, in which **↑/↓** choose an agent and **Enter** opens it. The next stop is the switch of that agent. See [Appearance](../theme.md) for details.

- In [Appearance](../theme.md), choose the **Color mode** (Alt+4), **Color scheme** (Alt+1), **Terminal theme** (Alt+7) and **Editor theme** (Alt+6) independently. **Always use scheme background** gives both panes the window background. [Compare the pairs offline](../color-study.html). **Edit colors** (Alt+8) [imports and exports](../theme.md#save-and-exchange-colors) themes from VS Code, Zed, iTerm2, Ghostty and other apps. **File icon theme** changes the icons in Files and Editor and [imports VS Code icon extensions](../theme.md#file-icon-themes). **Background opacity** and **Background blur** (Alt+5) let the desktop show through.
- **Search** (Ctrl+0) lets you [manage local file indexes](index.md), exclude folders and enable automatic updates. **Reset** (Alt+R) forgets the [last inputs and filters](terminal.md#what-search-remembers) of the search window. Changes take effect immediately.
- **Tools & Notifications** has [pop-ups, a sound and the count on the app icon](workspace.md#desktop-notifications-and-sound). Below them it sets the folder for [screenshots](terminal.md#save-a-screenshot).
- **About & updates** shows your installed version and links to the homepage, documentation and GitHub repository. Select the version number to open the releases page in your browser. **NOTICE.md** lists the included third-party software, and **FFmpeg** opens the license of the included FFmpeg. **Check for updates** controls the [daily check for a newer release](README.md#update-notices), and **Check now** asks right away. The JSON key is `check_updates` (a boolean, on by default). **Restart window** and **Restart service** [start the installed version](README.md#restart-after-an-update). A note tells you when the running service is not the installed one.
- In **Terminal** (Ctrl+3), adjust **Wheel lines** and optionally enable **Right-click to copy or paste**. **Shift+right-click** opens the menu.
- **Plugin strip height** in Terminal sets the space for [plugins](../worker.md#plugins-in-folders-experimental) below the terminal. The JSON key is `plugin_strip_height` (24 to 96 pixels, by default 48).
- Choose **Cursor shape** in Terminal. **Solid block** uses the terminal background for the character under the cursor. **Hollow block** and **Vertical bar** leave the character unchanged. Programs can override the shape or hide the cursor. **Always blink** is off by default and only affects the focused terminal. The JSON keys are `cursor_shape` (`solid_block`, `hollow_block` or `vertical_bar`) and `always_blink` (a boolean).
- **Terminal engine** in Terminal chooses what interprets the output of programs, libghostty or Alacritty. New sessions use it, and running sessions keep theirs. Try the other one if a program looks wrong, and compare the [differences](../vt.md#protocol-and-platform-limits). `gladterm terminal get` shows the engine of a session. The setting also counts for sessions that `gladterm open`, `gladterm run` and `gladterm terminal new` start, and for those that return after a restart of the service. The JSON key is `terminal_engine` (`"libghostty"`, the default, or `"alacritty"`).
- In **Appearance**, turn **Scrollbars** off to hide them throughout the window. The wheel still works.
- **Terminal text contrast**, also in Appearance, makes [terminal text that is hard to read](../theme.md#terminal-text-contrast) lighter or darker. The JSON key is `minimum_contrast` (`"off"`, `"3"`, `"4.5"` or `"7"`, by default `"4.5"`).
- In [Fonts & layout](../theme.md#fonts--layout), select a role with **Alt+1** through **Alt+8** and set its font, two fallbacks, **Font size (px)** and **Ligatures**. Use a fixed-width family for **Terminal**. The **Wrap lines in text editor** switch controls soft wrapping in text files and the Settings JSON editor. Chat uses **Full width** by default. Choose **Reading width** for a narrower column. Your messages are on the right and the replies on the left. **Messages on one side** puts both on the left. The JSON key is `chat_one_side` (a boolean, off by default).

**Reset** affects only the current page. In Language it restores the system language and automatic glyph selection. **Save** or **Ctrl+S** applies the shared preferences from Appearance, Fonts & layout, Terminal, Language, Tools & Notifications, CLI permissions and About & updates to all windows. **Cancel** discards your changes at once. If you close Settings in any other way, for example with **Esc**, GladTerm asks about changes that you have not saved. **Save** or **Enter** saves them, **Discard** drops them and **Cancel** or **Esc** returns to the form. Changing the terminal family or size resets grid zoom across this window.

Choose **Reset all** at the bottom of the Settings sidebar or press **Alt+Shift+R**. Confirming restores all preferences and keyboard shortcuts, discards unsaved edits and keeps hosts, changed and custom agents, installed plugins and sessions. [Plugins in folders](../worker.md#plugins-in-folders-experimental) are turned off, and you can turn them on again. The dialog selects **Cancel** first. Press **Esc** to cancel or **Tab** then **Enter** to confirm.

Press **Ctrl+F** and type in the sidebar to filter all pages by label, description or keyword. Use English or the current interface language. Press **Enter** or click the magnifying glass to jump to the best match. Clear the query to return to the grouped layout. The info button (**Alt+I**) shows descriptions. The button beside it (**Alt+S**) opens the JSON file of the page, or the folder in **Plugins**. **Search** does not have this button.

### Edit settings.json

In Appearance, Fonts & layout, Terminal, Language, Tools & Notifications, CLI permissions or About & updates, click the code button to edit the same draft as plain JSON. Click it again to preview your edits in the form. **Ctrl+S** validates the draft and saves it. **Esc** in the text editor discards the text changes and returns to the form.

For larger draft text and full-width Chat, set these fields in `settings.json`.

```json
{
  "chat_size": 16,
  "composer_size": 18,
  "full_width": true
}
```

Omitted fields use their defaults. See the [settings file example](../theme.md#edit-the-file-by-hand) for the font families, sizes and color palette.

## Keyboard shortcuts

Use **Ctrl+Alt+K** and search for an action such as `pane.balance`. Select it with **↑** or **↓**, press **Enter**, then type a combination using **Ctrl** or **Alt**. Changes save immediately. An action can have several keys. The dialog shows each of them, followed by a plus for a new one. A combination replaces the highlighted key. Choose another one or the plus with **←**, **→** or a click. **Delete** clears the highlighted key, **Backspace** restores the default and **Cancel** or **Esc** stops recording. Menus and buttons show the first key. Drag the top edge of the dialog to see the shortcut list underneath. Clear a conflicting binding on the other action first. If your key took a default key from an action, its row names the action that has it now. Avoid shortcuts your shell, editor or desktop already uses. Esc, F5, F6, Ctrl+Shift+E and unshifted Alt shortcuts with digits 1 through 9 are reserved.

**Ctrl+Alt+G** goes to the [permission question of an agent](../cli.md#permissions-of-agents) from everywhere in the main window and never reaches a program, whatever key you give it. In a Chat over ACP it goes to the permission request of the agent. The keyboard starts at **Reject**. The arrow keys and **Tab** move, **PageUp** and **PageDown** scroll the request, **Enter** or **Space** presses the marked button and **Esc** returns to the composer.

In a terminal or Chat, pressing a shortcut that is unavailable shows the reason in the footer. Default shortcuts such as **Ctrl+Shift+Z** do not reach the running program. Keys that programs also use go to the program instead. These are the scrolling, font and folding shortcuts, arrow and page keys, and most custom shortcuts without **Shift**.

To restore every shortcut, click **Reset all keys** at the bottom left or press **Alt+R**. The dialog selects **Cancel** first. Press **Tab** then **Enter** to confirm or **Esc** to cancel. Confirmation clears all overrides in `keys.json`, including filtered and invalid entries. It leaves appearance, fonts and other preferences alone.

In the search window, **Ctrl+Tab** cycles through **Terminal**, **File**, **AI conversations**, **Commands** and **Help**. Use **Ctrl+Shift+Tab** to go back.

To change the shortcuts for these searches, look up `terminal.search_window` for the whole window, `terminal.find` for the current terminal or Chat, `file.search` for files and `history.search` for saved AI conversations. Press **Ctrl+Shift+P** to open Commands directly. Select a dimmed row to see the missing condition in the footer. For example, split a pane before running **Balance splits**.

To configure by hand, use [action IDs](../actions.md) in `keys.json`. A custom shortcut replaces the entire set of defaults for that action. Use a list for several keys. An empty string or list clears its bindings. Omitting the entry restores the defaults. Open windows apply manual edits at once. If an entry cannot be used, they keep the current shortcuts and name it.

Your shortcut wins when another action uses the same key by default. That action keeps its other defaults. GladTerm skips an unknown action, an invalid key or a second use of the same key, names it once at the bottom of the command palette and leaves the action on its other keys or its defaults. The entry stays in the file until you change that action. If the file is not valid JSON, all actions use their defaults and you can fix the file or use **Reset all keys** before saving new shortcuts.

```json
{
  "pane.balance": "ctrl-alt-b",
  "tab.new": ["ctrl-shift-t", "ctrl-alt-n"],
  "tab.move_left": "ctrl-alt-shift-left",
  "tab.move_right": "ctrl-alt-shift-right",
  "pane.zoom": ""
}
```

## Window automation

See [CLI and Lua](../cli.md#trusted-lua-scripts) for scripts that work with an open desktop. The [window startup hook](../cli.md#on-startup) handles an initial layout. Use the per-session hook below for environment and launch settings.

## What runs when a session starts

The host reads a trusted [Lua startup script](../extensions/startup.md) from `startup.lua` once per new terminal, including splits and detached sessions. Reattaching and switching views leave the running program alone. For example, save this line in the service user's `startup.lua`.

```lua
env.EDITOR = "vim"
```

Open a new shell and run `printenv EDITOR`. A shell startup file can override the value later. Edit or move the Lua file to change future launches without restarting the service. This script runs with your account's permissions.

For a compiled startup program, set `GLADTERM_STARTUP_EXEC` to its absolute path in the **service** environment. It takes precedence over Lua. `GLADTERM_NO_STARTUP=1` disables both when starting a service. To experiment while other terminals are running, use an [isolated service](README.md#isolate-a-development-build).
