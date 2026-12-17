# Moving from WezTerm to GladTerm

Start with [one local Linux window](guide/README.md#first-launch). Keep your shell configuration. Recreate bindings in GladTerm and port scripts by what they do. GladTerm does not load `wezterm.lua`, accept WezTerm mux connections or share live PTYs with another terminal.

- **Find a command** with Ctrl+Shift+X. Search by label, action ID or shortcut. Ctrl+Shift+P opens Plugins.
- **Change keys** with Ctrl+Alt+K. Ctrl+Alt+H opens help. Use `gladterm actions` for the action IDs installed with your build.
- **Keep a program running** with Ctrl+Shift+W. This detaches the pane. Ctrl+Shift+O lists sessions on the active host so you can attach again.
- **Return to the original screen** with F6 from Reader or a Chat backed by a TUI. A [live ACP session](extensions/chat.md#live-acp) opens diagnostics instead. In Terminal, Shift+F6 sends F6 to the application when Reader uses that key.

Jump to [scripts](#port-a-script), [keys](#move-your-key-bindings), [CLI](#control-a-window-from-the-shell), [events](#replace-window-event-handlers), [remote sessions](#move-between-machines) or [terminal behavior](#check-terminal-behavior).

## Port a script

Choose the owner of the change first. A **session** lives on a host. A **pane** can show a terminal session or a tool. A **tab** holds a [layout of splits and stacks](guide/workspace.md#arrange-existing-views). Reopening a session can give it a different pane and tab. A host session number is only meaningful on the service instance that issued it. A pane number belongs to its window. A tab index refers to a position that can change.

| WezTerm feature | Start here in GladTerm |
|---|---|
| [Mux](https://wezterm.org/config/lua/wezterm.mux/index.html) to keep jobs alive | `gladterm open --detach -- top` starts a PTY without a window. `gladterm list --json` lists host sessions including detached ones. `gladterm attach ID --watch` opens a read-only view. |
| [MuxWindow](https://wezterm.org/config/lua/mux-window/index.html) and [MuxTab](https://wezterm.org/config/lua/MuxTab/index.html) to lay out a project | Use [`gladterm cli`](cli.md#control-a-running-desktop) or run a Lua file against an open window. GladTerm stores split geometry on the desktop. Creating two detached sessions alone leaves them unarranged. |
| [Window](https://wezterm.org/config/lua/window/index.html) to run actions | Use `gladterm.perform("pane.balance")` in a window script. Placement, key tables, IME state and arbitrary per-window configuration overrides have no equivalent Lua object. |
| [Pane](https://wezterm.org/config/lua/pane/index.html) to inspect a program | List panes and read terminal text explicitly. For host process information try `gladterm list --details`. There is no complete semantic zone, escape-preserving selection or output injection API. |
| [GUI startup](https://wezterm.org/config/lua/gui-events/gui-startup.html) to arrange tabs | Run [a window script](cli.md#trusted-lua-scripts) manually with `gladterm lua FILE`. See the [startup rules](cli.md#on-startup) before automating this. Each new PTY it creates has its own startup hook. |
| Setting up the environment for child processes | [Host startup](extensions/startup.md#global-startup) runs once per **new PTY**, including splits. It can change `argv`, `cwd` and `env`. Reattaching skips this script. Avoid starting new terminals from it. |
| Content-dependent actions | A [Reader plugin](extensions/reader.md) can transform visible text and add buttons. [Chat adapters](extensions/chat.md#write-an-adapter) can consume explicit harness events. Neither grants a general handle to other windows. |

### Open a tab and split it

Open one local GladTerm window. Run these commands in a separate terminal so you can type the next command after GladTerm moves focus. From a source checkout use `./gladterm` in the repository root.

```sh
gladterm cli list-windows
gladterm cli spawn --cwd "$PWD"
gladterm cli set-tab-title "Build"
gladterm cli split-pane --right --cwd "$PWD" -- top
gladterm cli perform pane.balance
gladterm cli list --json
```

You should see a shell and `top` side by side in **Build**. Press `q` in `top` to exit it. With several windows, pick a PID from `list-windows` and add `--window PID` immediately after `cli` on the remaining commands. Each command uses the pane focused when it runs. Avoid switching panes mid-script.

To group these operations, save the following as `layout.lua` and run `gladterm lua layout.lua` once with a local window open. The [three-shell example](../examples/window.lua) uses the same API without starting `top`.

```lua
local shell = gladterm.spawn({cwd = "/tmp"})
gladterm.set_tab_title("Monitor")
gladterm.split_pane({direction = "right", cwd = "/tmp", argv = {"top"}})
gladterm.perform("pane.balance")
gladterm.activate_pane(shell.pane)
```

Pass a program as an argument array to launch it. This avoids typing a shell command into whichever program happens to be reading the PTY. Run only scripts you trust.

For Rust integrations, map the same action IDs to the [shared Rust catalog](../control/src/lib.rs). For example, `pane.balance` is `Action::Balance`. Enumerate `Action::ALL` to build a picker from labels, shortcut defaults and descriptions.

## Move your key bindings

The [WezTerm key assignment index](https://wezterm.org/config/lua/keyassignment/index.html) lists 84 names, including aliases and version-specific entries. The left column groups those names by task. The right column gives the closest workflow and calls out differences. See the [desktop action catalog](cli.md#actions) for bindable commands. Mouse gestures and shell commands below are alternatives.

A few [WezTerm defaults](https://wezterm.org/config/default-keys.html) deserve special care.

- Hover over **+**, choose a split direction, then select **Terminal** to start a shell. Use **Ctrl+Alt+arrow** to move focus.
- **Ctrl+Shift+K** opens or focuses the [Editor](guide/workspace.md#edit-a-local-file). Your scrollback remains intact. **Ctrl+Shift+R** opens Rename.
- **Ctrl+Shift+Space** cycles panes. **Ctrl+Shift+X** opens the command palette.
- **Ctrl+Alt+9** selects the ninth tab, even if more follow it. To find the last tab by name use Ctrl+Shift+G. `tab.last` refers to the tab you previously used.

**Restore the familiar Ctrl+Shift+P binding.** Open [Keyboard shortcuts](guide/configuration.md#keyboard-shortcuts) with Ctrl+Alt+K. Search for `plugins.open`, press Enter, then Delete to free the combination. Change the search to `commands.open`, press Enter and press Ctrl+Shift+P. You can still open Plugins from the palette. To undo, use Backspace while recording each shortcut, resetting `commands.open` first.

### Tabs, panes and workspaces

| WezTerm assignment | GladTerm workflow |
|---|---|
| [`SpawnTab`](https://wezterm.org/config/lua/keyassignment/SpawnTab.html), [`SpawnCommandInNewTab`](https://wezterm.org/config/lua/keyassignment/SpawnCommandInNewTab.html) | `tab.new` (Ctrl+Shift+T) starts a shell in the session's launch directory. A dedicated launcher may use the host default. Use `cli spawn` for a specific directory and program. |
| [`SpawnWindow`](https://wezterm.org/config/lua/keyassignment/SpawnWindow.html), [`SpawnCommandInNewWindow`](https://wezterm.org/config/lua/keyassignment/SpawnCommandInNewWindow.html) | `gladterm open` or `gladterm open -- top` from a shell. |
| [`ShowTabNavigator`](https://wezterm.org/config/lua/keyassignment/ShowTabNavigator.html), [`ActivateTab`](https://wezterm.org/config/lua/keyassignment/ActivateTab.html) | `tab.search` (Ctrl+Shift+G) or Ctrl+Alt+1 through 9. GladTerm counts from 1. |
| [`ActivateTabRelative`](https://wezterm.org/config/lua/keyassignment/ActivateTabRelative.html), [`ActivateTabRelativeNoWrap`](https://wezterm.org/config/lua/keyassignment/ActivateTabRelativeNoWrap.html), [`ActivateLastTab`](https://wezterm.org/config/lua/keyassignment/ActivateLastTab.html) | `tab.next` and `tab.previous` wrap. `tab.last` returns to the previously active tab. No separate stop-at-edge binding. |
| [`MoveTab`](https://wezterm.org/config/lua/keyassignment/MoveTab.html), [`MoveTabRelative`](https://wezterm.org/config/lua/keyassignment/MoveTabRelative.html) | Drag the tab to any insertion line. `tab.move_left` and `tab.move_right` move one position. There is no absolute index argument. |
| [`SplitHorizontal`](https://wezterm.org/config/lua/keyassignment/SplitHorizontal.html), [`SplitVertical`](https://wezterm.org/config/lua/keyassignment/SplitVertical.html), [`SplitPane`](https://wezterm.org/config/lua/keyassignment/SplitPane.html) | Use `pane.split_right`, `pane.split_down`, `pane.split_left` or `pane.split_up`. Use `cli split-pane` to supply a command. |
| [`ActivatePaneDirection`](https://wezterm.org/config/lua/keyassignment/ActivatePaneDirection.html), [`ActivatePaneByIndex`](https://wezterm.org/config/lua/keyassignment/ActivatePaneByIndex.html), [`PaneSelect`](https://wezterm.org/config/lua/keyassignment/PaneSelect.html) | Ctrl+Alt+arrow focuses a neighbor. `pane.next` and `pane.previous` cycle in layout order. Use `cli activate-pane` with a **pane ID**. No numbered selection overlay. |
| [`AdjustPaneSize`](https://wezterm.org/config/lua/keyassignment/AdjustPaneSize.html) | Drag the divider or use `pane.widen`, `pane.narrow`, `pane.taller` and `pane.shorter`. These move the closest matching divider in steps of five percentage points, subject to size limits. `pane.balance` halves each split. |
| [`RotatePanes`](https://wezterm.org/config/lua/keyassignment/RotatePanes.html) | `pane.rotate` moves each terminal to the next position in the layout. There is no direction argument. |
| [`TogglePaneZoomState`](https://wezterm.org/config/lua/keyassignment/TogglePaneZoomState.html), [`SetPaneZoomState`](https://wezterm.org/config/lua/keyassignment/SetPaneZoomState.html) | `pane.zoom` (Ctrl+Shift+Z) toggles zoom. Do not retry a toggle blindly. |
| [`CloseCurrentPane`](https://wezterm.org/config/lua/keyassignment/CloseCurrentPane.html), [`CloseCurrentTab`](https://wezterm.org/config/lua/keyassignment/CloseCurrentTab.html) | Use `pane.detach` for one pane, `tab.close` for the whole tab. The [tab menu](guide/workspace.md#close-panes-and-tabs) also offers `tab.close_others` and `tab.close_right`. Sessions remain on the host. End individual jobs in Sessions. |
| [`SwitchToWorkspace`](https://wezterm.org/config/lua/keyassignment/SwitchToWorkspace.html), [`SwitchWorkspaceRelative`](https://wezterm.org/config/lua/keyassignment/SwitchWorkspaceRelative.html) | Open `session.list` (Ctrl+Shift+O), then press G to group by launch directory or workspace name (`--workspace NAME`). Choose a session to attach. Groups do not hide or cycle whole windows. |
| [`AttachDomain`](https://wezterm.org/config/lua/keyassignment/AttachDomain.html), [`DetachDomain`](https://wezterm.org/config/lua/keyassignment/DetachDomain.html) | `host.connect` (Ctrl+Shift+H) opens Hosts. Detach views individually. See [remote sessions](#move-between-machines). |

### Selection, input and history

| WezTerm assignment | GladTerm workflow |
|---|---|
| [`SelectTextAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/SelectTextAtMouseCursor.html), [`ExtendSelectionToMouseCursor`](https://wezterm.org/config/lua/keyassignment/ExtendSelectionToMouseCursor.html), [`ClearSelection`](https://wezterm.org/config/lua/keyassignment/ClearSelection.html) | Drag to select, double-click a token, triple-click a visible logical line, or single-click to clear. Hold Shift to select when the application handles the mouse. |
| [`CompleteSelection`](https://wezterm.org/config/lua/keyassignment/CompleteSelection.html), [`Copy`](https://wezterm.org/config/lua/keyassignment/Copy.html), [`CopyTo`](https://wezterm.org/config/lua/keyassignment/CopyTo.html) | Release to set the Linux primary selection. `terminal.copy` (Ctrl+Shift+C or Ctrl+Insert) writes the clipboard. Selected text may be readable by other desktop applications. |
| [`Paste`](https://wezterm.org/config/lua/keyassignment/Paste.html), [`PasteFrom`](https://wezterm.org/config/lua/keyassignment/PasteFrom.html), [`PastePrimarySelection`](https://wezterm.org/config/lua/keyassignment/PastePrimarySelection.html) | `terminal.paste` (Ctrl+Shift+V) uses the clipboard. `terminal.primary` (Shift+Insert) uses the primary selection. Review any paste prompt. |
| [`OpenLinkAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/OpenLinkAtMouseCursor.html), [`CompleteSelectionOrOpenLinkAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/CompleteSelectionOrOpenLinkAtMouseCursor.html) | Double-click a visible URL and copy, or use the Rust Lens Reader's URL copy button. This does not resolve hidden OSC 8 destinations or launch a browser. |
| [`ActivateCopyMode`](https://wezterm.org/config/lua/keyassignment/ActivateCopyMode.html) | Use mouse selection or **Search in terminal** to copy a result. There is no modal keyboard selection cursor. |
| [`QuickSelect`](https://wezterm.org/config/lua/keyassignment/QuickSelect.html), [`QuickSelectArgs`](https://wezterm.org/config/lua/keyassignment/QuickSelectArgs.html) | Open [Quick Select](guide/quick-select.md) with `terminal.quick_select` or press Alt+Q in **Search in terminal**. Filter URLs, paths and commit IDs with text or a regex. Select from a list and copy. No labeled overlay or callback. |
| [`Search`](https://wezterm.org/config/lua/keyassignment/Search.html) | In Terminal, `terminal.find` (Ctrl+Shift+F) starts with case-sensitive literal matching. [Choose terminals](guide/quick-select.md#choose-terminals) to search across panes. Alt+C toggles case sensitivity and Alt+R toggles regular expressions. Ctrl+Shift+C copies the result line. Enter jumps when you control the session. |
| [`ScrollByPage`](https://wezterm.org/config/lua/keyassignment/ScrollByPage.html), [`ScrollToTop`](https://wezterm.org/config/lua/keyassignment/ScrollToTop.html), [`ScrollToBottom`](https://wezterm.org/config/lua/keyassignment/ScrollToBottom.html) | Shift+PageUp or Shift+PageDown, Shift+Home or Shift+End. These apply to normal history. Alternate-screen programs control their own scrolling. |
| [`ScrollByCurrentEventWheelDelta`](https://wezterm.org/config/lua/keyassignment/ScrollByCurrentEventWheelDelta.html), [`ScrollByLine`](https://wezterm.org/config/lua/keyassignment/ScrollByLine.html) | Bind `scroll.line_up` and `scroll.line_down` for one row at a time. Set the wheel distance in Settings. |
| [`ScrollToPrompt`](https://wezterm.org/config/lua/keyassignment/ScrollToPrompt.html) | Find a recognizable command in history. Shell prompt boundaries are unavailable. |
| [`ClearScrollback`](https://wezterm.org/config/lua/keyassignment/ClearScrollback.html), [`ResetTerminal`](https://wezterm.org/config/lua/keyassignment/ResetTerminal.html) | Choose **Clear scrollback** in the command palette or bind `terminal.clear_scrollback`. This removes the host session's earlier rows for everyone and keeps the live grid intact. Resetting the terminal is a separate operation with no desktop action. |
| [`SendKey`](https://wezterm.org/config/lua/keyassignment/SendKey.html), [`SendString`](https://wezterm.org/config/lua/keyassignment/SendString.html) | Use the keyboard for application keys. `cli send-text` targets text at a pane with separate input checks. There is no general synthetic key binding. |
| [`CharSelect`](https://wezterm.org/config/lua/keyassignment/CharSelect.html) | Use the desktop input method or paste from your system's character picker. |

### Command palette, key maps and prompts

| WezTerm assignment | GladTerm workflow |
|---|---|
| [`ActivateCommandPalette`](https://wezterm.org/config/lua/keyassignment/ActivateCommandPalette.html) | `commands.open` (Ctrl+Shift+X). Some actions require Terminal, an active connection or a split. |
| [`ShowLauncher`](https://wezterm.org/config/lua/keyassignment/ShowLauncher.html), [`ShowLauncherArgs`](https://wezterm.org/config/lua/keyassignment/ShowLauncherArgs.html) | Use the palette for registered commands, `session.list` to attach, or `chat.claude` and `chat.codex` for local launchers. No configurable launcher flags. |
| [`DisableDefaultAssignment`](https://wezterm.org/config/lua/keyassignment/DisableDefaultAssignment.html), [`Nop`](https://wezterm.org/config/lua/keyassignment/Nop.html) | Remove a shortcut in `keys.open` to free it. The application may receive the key. This does not create a key-swallowing action. |
| [`ActivateKeyTable`](https://wezterm.org/config/lua/keyassignment/ActivateKeyTable.html), [`PopKeyTable`](https://wezterm.org/config/lua/keyassignment/PopKeyTable.html), [`ClearKeyTableStack`](https://wezterm.org/config/lua/keyassignment/ClearKeyTableStack.html) | Bind individual actions. No user-defined modal stack, leader sequence or timeout. |
| [`Multiple`](https://wezterm.org/config/lua/keyassignment/Multiple.html), [`EmitEvent`](https://wezterm.org/config/lua/keyassignment/EmitEvent.html) | Call several actions in an explicit Lua script. Calls are separate operations. No general user event bus or multi-action shortcut. |
| [`PromptInputLine`](https://wezterm.org/config/lua/keyassignment/PromptInputLine.html), [`InputSelector`](https://wezterm.org/config/lua/keyassignment/InputSelector.html), [`Confirmation`](https://wezterm.org/config/lua/keyassignment/Confirmation.html) | Built-in rename, search and review prompts handle specific tasks. [Reader forms](extensions/reader.md#actions-and-forms) accept plugin input. No general key-bound dialog callbacks. |
| [`ReloadConfiguration`](https://wezterm.org/config/lua/keyassignment/ReloadConfiguration.html) | Edit settings and bindings in the UI. F5 in Reader reloads its plugin. Host startup files apply to future PTYs. There is no single global Lua reload. |
| [`ShowDebugOverlay`](https://wezterm.org/config/lua/keyassignment/ShowDebugOverlay.html) | Start GladTerm from a shell to see diagnostics. No interactive in-window Lua console. |

### Desktop windows and fonts

| WezTerm assignment | GladTerm workflow |
|---|---|
| [`ActivateWindow`](https://wezterm.org/config/lua/keyassignment/ActivateWindow.html), [`ActivateWindowRelative`](https://wezterm.org/config/lua/keyassignment/ActivateWindowRelative.html), [`ActivateWindowRelativeNoWrap`](https://wezterm.org/config/lua/keyassignment/ActivateWindowRelativeNoWrap.html) | Switch windows with the desktop. `cli --window PID` selects where to act without serving as a desktop focus shortcut. |
| [`ToggleFullScreen`](https://wezterm.org/config/lua/keyassignment/ToggleFullScreen.html), [`StartWindowDrag`](https://wezterm.org/config/lua/keyassignment/StartWindowDrag.html) | Use `window.fullscreen` for full screen. Drag an empty part of the title bar to move the window. |
| [`SetWindowLevel`](https://wezterm.org/config/lua/keyassignment/SetWindowLevel.html), [`ToggleAlwaysOnBottom`](https://wezterm.org/config/lua/keyassignment/ToggleAlwaysOnBottom.html), [`ToggleAlwaysOnTop`](https://wezterm.org/config/lua/keyassignment/ToggleAlwaysOnTop.html) | Use your window manager's stacking controls where supported. |
| [`Hide`](https://wezterm.org/config/lua/keyassignment/Hide.html), [`HideApplication`](https://wezterm.org/config/lua/keyassignment/HideApplication.html), [`Show`](https://wezterm.org/config/lua/keyassignment/Show.html), [`QuitApplication`](https://wezterm.org/config/lua/keyassignment/QuitApplication.html) | Use `window.minimize` or `window.maximize` for the current desktop window. Closing a window leaves sessions running. There is no global application hide or quit binding. |
| [`IncreaseFontSize`](https://wezterm.org/config/lua/keyassignment/IncreaseFontSize.html), [`DecreaseFontSize`](https://wezterm.org/config/lua/keyassignment/DecreaseFontSize.html), [`ResetFontSize`](https://wezterm.org/config/lua/keyassignment/ResetFontSize.html) | Ctrl+=, Ctrl+- and Ctrl+0 change or restore the active grid's text size. Set the default in `settings.open` (Ctrl+,). |
| [`ResetFontAndWindowSize`](https://wezterm.org/config/lua/keyassignment/ResetFontAndWindowSize.html) | `font.reset` restores the configured size. Resize the window separately. |

## Control a window from the shell

The [WezTerm CLI index](https://wezterm.org/cli/cli/index.html) lists 17 subcommands under `wezterm cli`. In the table, append code starting with a subcommand to `gladterm cli --window PID`. Commands starting with `gladterm` run independently. Query `gladterm cli list-windows --json` for targets before copying a script across windows.

| WezTerm subcommand | GladTerm equivalent or alternative |
|---|---|
| [`list`](https://wezterm.org/cli/cli/list.html) | `list --json` returns one window and its panes. Use `gladterm list --json` for the separate host session inventory. |
| [`list-clients`](https://wezterm.org/cli/cli/list-clients.html) | `gladterm cli list-windows --json` shows local windows. It omits clients on other machines. |
| [`spawn`](https://wezterm.org/cli/cli/spawn.html) | `spawn --cwd /tmp -- top` opens a tab. For a separate window use `gladterm open --cd /tmp -- top`. |
| [`split-pane`](https://wezterm.org/cli/cli/split-pane.html) | `split-pane --right --cwd /tmp -- top` splits the active pane. Other sides are `--left`, `--top` or `--bottom` (default). Spawn and split return pane numbers. |
| [`activate-tab`](https://wezterm.org/cli/cli/activate-tab.html) | `activate-tab --tab-index 1` selects the first tab. Convert WezTerm's zero-based positions. For a relative move use `perform tab.next` or `perform tab.previous`. |
| [`activate-pane`](https://wezterm.org/cli/cli/activate-pane.html) | `activate-pane --pane-id N` takes the window's pane number. Look it up again after detaching or restoring. |
| [`get-pane-direction`](https://wezterm.org/cli/cli/get-pane-direction.html) | `get-pane-direction left` queries the neighbor of the active pane. |
| [`activate-pane-direction`](https://wezterm.org/cli/cli/activate-pane-direction.html) | `activate-pane-direction right` switches focus to that neighbor. |
| [`adjust-pane-size`](https://wezterm.org/cli/cli/adjust-pane-size.html) | `adjust-pane-size wider`. Other choices are `narrower`, `taller` and `shorter`. These use proportional steps. |
| [`zoom-pane`](https://wezterm.org/cli/cli/zoom-pane.html) | `zoom-pane` toggles the focused pane. |
| [`move-pane-to-new-tab`](https://wezterm.org/cli/cli/move-pane-to-new-tab.html) | `move-pane-to-new-tab` promotes a pane out of a split without restarting its program. |
| [`set-tab-title`](https://wezterm.org/cli/cli/set-tab-title.html) | `set-tab-title "Tests"` labels the active tab. |
| [`set-window-title`](https://wezterm.org/cli/cli/set-window-title.html) | Use `gladterm cli set-window-title "Build"` for this window. Pass `""` to return to the automatic title. |
| [`rename-workspace`](https://wezterm.org/cli/cli/rename-workspace.html) | Pick a group name when creating a session with `gladterm open --workspace Web`. No bulk rename. |
| [`get-text`](https://wezterm.org/cli/cli/get-text.html) | `get-text --pane-id N` reads the latest visible grid snapshot. Inactive panes may be stale. No scrollback ranges, escape formatting or selection flags. |
| [`send-text`](https://wezterm.org/cli/cli/send-text.html) | `send-text --pane-id N "hello"` targets the active pane. Newlines are rejected. No Enter is appended. Even one character can trigger a command in a TUI. Check the target before sending. |
| [`kill-pane`](https://wezterm.org/cli/cli/kill-pane.html) | `perform pane.detach` keeps the program. To intentionally end a host session, check `gladterm list --details` on that host and use `gladterm close ID` with its **session ID**. This affects every attached client. |

For a local AI client, [`gladterm mcp`](mcp.md) exposes a narrower interface over stdio. Its default tool lists window and pane metadata without titles or terminal text. `gladterm mcp --window PID --layout` also permits selected layout and focus changes. Those tools cannot type, launch programs or end sessions.

## Replace window event handlers

The [12 WezTerm window events](https://wezterm.org/config/lua/window-events/index.html) are distinct from [GUI events](https://wezterm.org/config/lua/gui-events/index.html). The [GladTerm window callback](automation.md#format-a-running-window-with-lua) receives snapshots when visible state changes. Port your formatters to `function window(e)`. GladTerm does not load `wezterm.on` handlers.

| WezTerm event | What to use or leave out |
|---|---|
| [`augment-command-palette`](https://wezterm.org/config/lua/window-events/augment-command-palette.html) | The palette reads the shared desktop action catalog. User scripts cannot append commands here. |
| [`format-tab-title`](https://wezterm.org/config/lua/window-events/format-tab-title.html) | Return `tab_title` from the callback for the active local tab. Use Ctrl+Shift+R or `gladterm.set_tab_title` to change the stored name. |
| [`format-window-title`](https://wezterm.org/config/lua/window-events/format-window-title.html) | Return `title`. Use `e.title` to include a static name from `gladterm.set_window_title`. Watching and SSH indicators remain under desktop control. |
| [`new-tab-button-click`](https://wezterm.org/config/lua/window-events/new-tab-button-click.html) | Bind `tab.new` or use a launch script. No click interception. |
| [`update-status`](https://wezterm.org/config/lua/window-events/update-status.html), [`update-right-status`](https://wezterm.org/config/lua/window-events/update-right-status.html) | Return `status` for a short label on wide windows. Updates follow events without a periodic timer. |
| [`open-uri`](https://wezterm.org/config/lua/window-events/open-uri.html) | Use URL copy or a Reader action. There is no global URI opener override. |
| [`bell`](https://wezterm.org/config/lua/window-events/bell.html) | No user callback for the terminal bell. The activity inbox is a separate source of notifications. |
| [`user-var-changed`](https://wezterm.org/config/lua/window-events/user-var-changed.html) | Use an [event file](extensions/reader.md#event-files) in Reader or [semantic events](extensions/chat.md#semantic-events) in Chat for cooperating programs. No pane variable change subscription. |
| [`window-config-reloaded`](https://wezterm.org/config/lua/window-events/window-config-reloaded.html) | Save Settings to reload the Lua file. The new state receives `window-config-reloaded`. |
| [`window-focus-changed`](https://wezterm.org/config/lua/window-events/window-focus-changed.html) | Check `e.focused` on `window-focus-changed` or any other update. |
| [`window-resized`](https://wezterm.org/config/lua/window-events/window-resized.html) | Use `e.width` and `e.height` for logical pixels. Read PTY cell dimensions with `cli list --json`. |

## Move between machines

WezTerm offers [multiplexer domains](https://wezterm.org/multiplexing.html) and an [SSH client](https://wezterm.org/ssh.html). For an ordinary remote shell, keep using `ssh host` in Terminal. To keep sessions alive independently of that connection, use GladTerm's [remote host setup](guide/remote.md).

1. Run the same GladTerm version on two trusted Linux machines. On the host, start a service and a session with `gladterm open --detach` if needed. The host owns the PTY, scrollback, shell and application.
2. Verify the host key and configure your OpenSSH alias on the desktop. Open Hosts with Ctrl+Shift+H and supply the alias and the host's control socket path. The connection uses Unix socket forwarding.
3. Attach or watch from Sessions. Several viewers can share the screen. One client controls input and terminal size. Choose **Release** on that client, then **Take control** on the other to switch. New tabs follow the active host. Files and Git views still refer to the desktop project.
4. After disconnection, use F5 in the disconnected pane to reconnect. Inspect the screen before resuming input. Never replay a previous command just because the reply was lost.

A client can leave and return while the host service remains alive. To [save a layout](guide/workspace.md#restore-a-window), close the whole window with your tabs open. Run `gladterm` to restore it automatically. Reconnect extra SSH targets separately. A restarted daemon cannot resurrect those processes. Keep the desktop window control interface local. Forwarding the host socket grants session access and should be limited to a trusted account.

## Check terminal behavior

**Rendering.** GladTerm uses GPUI on Linux, with separate Terminal and Reader layouts. The active application sees rows and columns. Reader buttons and Chat cards can wrap without moving the application cursor. Use [Settings](guide/configuration.md) to choose an installed monospaced family, text size, wheel behavior and colors. Translate your preferred palette manually. WezTerm's [font configuration](https://wezterm.org/config/lua/config/font.html) and [renderer option](https://wezterm.org/config/lua/config/front_end.html) are specific to its engine.

**Protocols.** The default [Alacritty-based grid](../src/screen.rs) reports `TERM=xterm-256color` via the [session launcher](../src/session.rs). Try application cursor keys, SGR mouse reporting, focus and bracketed paste with the actual programs you use. OSC 52 clipboard access is disabled. Use text previews for [inline images](https://wezterm.org/imgcat.html). The [grid keyboard encoder](../native-ui/src/grid.rs) handles conventional key sequences. Recheck applications that rely on the [Kitty keyboard protocol](https://wezterm.org/config/lua/config/enable_kitty_keyboard.html) or specific [WezTerm escape sequences](https://wezterm.org/escape-sequences.html). A matching `TERM` value alone cannot establish compatibility.

**History and shell integration.** The default grid retains 1,000 history rows and limits each terminal's search snapshot to 4 MiB. Search joins soft wraps. If your workflow depends on larger [scrollback](https://wezterm.org/config/lua/config/scrollback_lines.html), capture important output explicitly. [WezTerm shell integration](https://wezterm.org/shell-integration.html) uses OSC 7 for working directories, OSC 133 for prompt boundaries and OSC 1337 for pane variables. Do not rely on these signals for navigation or script triggers in GladTerm. GladTerm groups sessions by their recorded launch directory unless you supply a workspace. A later `cd` does not regroup the session. Use `gladterm cli spawn --cwd "$PWD"` from a local shell to pass its current directory explicitly.
