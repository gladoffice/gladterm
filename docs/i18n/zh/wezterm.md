# 从WezTerm迁移到GladTerm

从[一个本地Linux窗口](guide/README.md#first-launch)开始。保留你的Shell配置。在GladTerm中重新配置快捷键，并根据脚本实现的功能移植脚本。GladTerm不加载`wezterm.lua`，不接受WezTerm mux连接，也不与其他终端共享运行中的PTY。

- 按Ctrl+Shift+P**查找命令**。可按标签、操作ID或快捷键搜索。Ctrl+Shift+X打开插件。
- 按Ctrl+Alt+K**更改快捷键**。Ctrl+Alt+H打开帮助。用`gladterm actions`查看当前构建版本中安装的操作ID。
- 按Ctrl+Shift+W并选择**保持运行**，或在命令面板中选择**分离窗格**，即可**让程序继续运行**。Ctrl+Shift+O列出活动主机的会话以便重新连接。
- 在受管理的TUI会话中按F6可**返回原程序的画面**。[实时ACP会话](extensions/chat.md#live-acp)则会打开诊断信息。如果是从正在运行的TUI启动了另一段独立的ACP对话，请返回其原来的标签页。

跳转到[脚本](#port-a-script)、[快捷键](#move-your-key-bindings)、[CLI](#control-a-window-from-the-shell)、[事件](#replace-window-event-handlers)、[远程会话](#move-between-machines)或[终端行为](#check-terminal-behavior)。

## 移植脚本

先确定要改变的是哪一部分。**会话**存在于主机上。**窗格**可以显示终端会话或工具。**标签页**包含[分屏和视图栈的布局](guide/workspace.md#arrange-existing-views)。重新打开一个会话时，其窗格和标签页可能会变化。主机会话编号只有在分配该编号的服务实例上才有意义。窗格编号属于其窗口。标签页下标表示可能变化的位置。

| WezTerm功能 | GladTerm中的对应入门方式 |
|---|---|
| 用[Mux](https://wezterm.org/config/lua/wezterm.mux/index.html)保持任务运行 | `gladterm open --detach -- top`可启动无窗口的PTY。`gladterm list --json`列出主机会话，包括分离的会话。`gladterm attach ID --watch`打开只读视图。 |
| 用[MuxWindow](https://wezterm.org/config/lua/mux-window/index.html)和[MuxTab](https://wezterm.org/config/lua/MuxTab/index.html)布置项目布局 | 使用[`gladterm cli`](cli.md#control-a-running-desktop)或对打开的窗口运行Lua文件。GladTerm在桌面端保存分屏的几何信息。仅创建两个分离的会话并不会为它们安排布局。 |
| 用[Window](https://wezterm.org/config/lua/window/index.html)执行操作 | 在窗口脚本中使用`gladterm.perform("pane.balance")`。窗口放置、键位表、输入法状态和任意的逐窗口配置覆盖均没有对应的Lua对象。 |
| 用[Pane](https://wezterm.org/config/lua/pane/index.html)检查程序 | 显式列出窗格，并读取终端文本。可用`gladterm list --details`获取主机进程信息。没有完整的语义区域、保留转义序列的选区或输出注入API。 |
| 用[GUI启动事件](https://wezterm.org/config/lua/gui-events/gui-startup.html)排列标签页 | 用`gladterm lua FILE`手动运行[窗口脚本](cli.md#trusted-lua-scripts)。自动化前请阅读[启动规则](cli.md#on-startup)。它创建的每个新PTY都有自己的启动钩子。 |
| 为子进程设置环境 | [主机启动脚本](extensions/startup.md#global-startup)对每个**新PTY**运行一次，包括分屏。它可以修改`argv`、`cwd`和`env`。重新连接已有会话时会跳过此脚本。不要从脚本中启动新终端。 |
| 依赖内容的操作 | [对话适配器](extensions/chat.md#write-an-adapter)接收并处理智能体显式发出的事件。 |

### 打开标签页并分屏

打开一个本地GladTerm窗口。在另一个终端中运行这些命令，这样GladTerm移动焦点后，你还能在那里输入下一条命令。如果使用源码目录，则在仓库根目录用`./gladterm`。

```sh
gladterm cli list-windows
gladterm cli spawn --cwd "$PWD"
gladterm cli set-tab-title "Build"
gladterm cli split-pane --right --cwd "$PWD" -- top
gladterm cli perform pane.balance
gladterm cli list --json
```

你应当能在**Build**标签页中看到并排的Shell和`top`。在`top`中按`q`退出。如果有多个窗口，从`list-windows`选择窗口ID，在其余命令中的`cli`后紧接着添加`--window ID`。每条命令都作用于执行时有焦点的窗格。不要在脚本运行期间切换窗格。

要成组执行这些操作，将以下内容保存为`layout.lua`，并在有本地窗口打开时运行一次`gladterm lua layout.lua`。[三Shell示例](../examples/window.lua)使用相同API，但不启动`top`。

```lua
local shell = gladterm.spawn({cwd = "/tmp"})
gladterm.set_tab_title("Monitor")
gladterm.split_pane({direction = "right", cwd = "/tmp", argv = {"top"}})
gladterm.perform("pane.balance")
gladterm.activate_pane(shell.pane)
```

通过参数数组指定要启动的程序。这样不会把Shell命令键入当时恰好在读取该PTY的程序。只运行你信任的脚本。

对于Rust集成，将相同的操作ID映射到[共用的Rust操作目录](../control/src/lib.rs)。例如，`pane.balance`对应`Action::Balance`。遍历`Action::ALL`，即可使用操作标签、默认快捷键和说明构建选择器。

## 迁移按键绑定

[WezTerm按键操作索引](https://wezterm.org/config/lua/keyassignment/index.html)列出84个名称，包括别名和特定版本的条目。下表左列按用途排列这些名称，右列给出最接近的操作方法，并指出差异。可绑定的命令见[桌面操作目录](cli.md#actions)。下文的鼠标操作和Shell命令也可作为替代方式。

部分[WezTerm默认快捷键](https://wezterm.org/config/default-keys.html)尤其需要注意。

- 悬停在加号（**+**）上，选择分屏方向，再选**终端**启动Shell。使用**Ctrl+Alt+arrow**移动焦点。
- **Ctrl+Shift+K**打开[编辑器](guide/workspace.md#edit-a-local-file)或将焦点移到其中。滚动历史保持不变。**Ctrl+Shift+R**打开重命名。
- **Ctrl+Shift+Space**循环切换窗格。**Ctrl+Shift+P**打开命令面板。
- **Ctrl+Alt+9**选择第九个标签页，即使其后还有其他标签页。如果要按名称找到最后一个标签页，按Ctrl+Alt+P并选择匹配项。`tab.last`表示上次使用的标签页。

### 标签页、窗格和工作区

| WezTerm操作 | GladTerm操作方法 |
|---|---|
| [`SpawnTab`](https://wezterm.org/config/lua/keyassignment/SpawnTab.html), [`SpawnCommandInNewTab`](https://wezterm.org/config/lua/keyassignment/SpawnCommandInNewTab.html) | `tab.new`（Ctrl+Shift+T）在所选终端的当前目录启动Shell。使用`cli spawn`可指定目录和程序。 |
| [`SpawnWindow`](https://wezterm.org/config/lua/keyassignment/SpawnWindow.html), [`SpawnCommandInNewWindow`](https://wezterm.org/config/lua/keyassignment/SpawnCommandInNewWindow.html) | `window.new`（Ctrl+Shift+N）打开一个带Shell的窗口。要运行其他程序，可使用`gladterm open -- top`。 |
| [`ShowTabNavigator`](https://wezterm.org/config/lua/keyassignment/ShowTabNavigator.html), [`ActivateTab`](https://wezterm.org/config/lua/keyassignment/ActivateTab.html) | `terminal.search_window`（Ctrl+Alt+P）可搜索标签页、窗格及终端输出。Ctrl+Alt+1至9按位置跳转。GladTerm从1开始计数。 |
| [`ActivateTabRelative`](https://wezterm.org/config/lua/keyassignment/ActivateTabRelative.html), [`ActivateTabRelativeNoWrap`](https://wezterm.org/config/lua/keyassignment/ActivateTabRelativeNoWrap.html), [`ActivateLastTab`](https://wezterm.org/config/lua/keyassignment/ActivateLastTab.html) | `tab.next`和`tab.previous`会循环切换。`tab.last`返回上次活动的标签页。没有单独的到边缘就停止的按键绑定。 |
| [`MoveTab`](https://wezterm.org/config/lua/keyassignment/MoveTab.html), [`MoveTabRelative`](https://wezterm.org/config/lua/keyassignment/MoveTabRelative.html) | 将标签页拖放到任意插入线处。`tab.move_left`和`tab.move_right`移动一个位置。没有绝对下标参数。 |
| [`SplitHorizontal`](https://wezterm.org/config/lua/keyassignment/SplitHorizontal.html), [`SplitVertical`](https://wezterm.org/config/lua/keyassignment/SplitVertical.html), [`SplitPane`](https://wezterm.org/config/lua/keyassignment/SplitPane.html) | 使用`pane.split_right`、`pane.split_down`、`pane.split_left`或`pane.split_up`。使用`cli split-pane`可指定命令。 |
| [`ActivatePaneDirection`](https://wezterm.org/config/lua/keyassignment/ActivatePaneDirection.html), [`ActivatePaneByIndex`](https://wezterm.org/config/lua/keyassignment/ActivatePaneByIndex.html), [`PaneSelect`](https://wezterm.org/config/lua/keyassignment/PaneSelect.html) | Ctrl+Alt+arrow将焦点移到相邻窗格。`pane.next`和`pane.previous`按布局顺序循环切换。使用`cli activate-pane`时需指定**窗格ID**。没有显示编号供选择的浮层。 |
| [`AdjustPaneSize`](https://wezterm.org/config/lua/keyassignment/AdjustPaneSize.html) | 拖动分隔线，或使用`pane.widen`、`pane.narrow`、`pane.taller`和`pane.shorter`。它们会将距离最近且方向相符的分隔线每次移动五个百分点，受窗格尺寸限制。`pane.balance`将每处分屏平分。 |
| [`RotatePanes`](https://wezterm.org/config/lua/keyassignment/RotatePanes.html) | `pane.rotate`将每个终端移动到布局中的下一位置。没有方向参数。 |
| [`TogglePaneZoomState`](https://wezterm.org/config/lua/keyassignment/TogglePaneZoomState.html), [`SetPaneZoomState`](https://wezterm.org/config/lua/keyassignment/SetPaneZoomState.html) | `pane.zoom`（Ctrl+Shift+Z）切换放大状态。不要在不核实状态的情况下重试切换操作。 |
| [`CloseCurrentPane`](https://wezterm.org/config/lua/keyassignment/CloseCurrentPane.html), [`CloseCurrentTab`](https://wezterm.org/config/lua/keyassignment/CloseCurrentTab.html) | 用`pane.close`关闭单个窗格，用`tab.close`关闭整个标签页。[标签页菜单](guide/workspace.md#close-panes-and-tabs)还提供`tab.close_others`和`tab.close_right`。这些操作遵循[关闭设置](guide/configuration.md#closing)。若要始终保持会话运行，用`pane.detach`。 |
| [`SwitchToWorkspace`](https://wezterm.org/config/lua/keyassignment/SwitchToWorkspace.html), [`SwitchWorkspaceRelative`](https://wezterm.org/config/lua/keyassignment/SwitchWorkspaceRelative.html) | 打开`session.list`（Ctrl+Shift+O），按G，按项目、目录或工作区名称（`--workspace NAME`）分组。选择会话进行连接。分组不会隐藏或轮换整个窗口。 |
| [`AttachDomain`](https://wezterm.org/config/lua/keyassignment/AttachDomain.html), [`DetachDomain`](https://wezterm.org/config/lua/keyassignment/DetachDomain.html) | `host.connect`（Ctrl+Shift+H）打开主机。逐个分离视图。见[远程会话](#move-between-machines)。 |

### 选择、输入和滚动历史

| WezTerm操作 | GladTerm操作方法 |
|---|---|
| [`SelectTextAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/SelectTextAtMouseCursor.html), [`ExtendSelectionToMouseCursor`](https://wezterm.org/config/lua/keyassignment/ExtendSelectionToMouseCursor.html), [`ClearSelection`](https://wezterm.org/config/lua/keyassignment/ClearSelection.html) | 拖动选择，双击一个词，三击可见的逻辑行，或单击清除选区。当应用程序自己处理鼠标事件时，按住Shift选择。 |
| [`CompleteSelection`](https://wezterm.org/config/lua/keyassignment/CompleteSelection.html), [`Copy`](https://wezterm.org/config/lua/keyassignment/Copy.html), [`CopyTo`](https://wezterm.org/config/lua/keyassignment/CopyTo.html) | 松开鼠标可设置Linux主选区。`terminal.copy`（Ctrl+Shift+C或Ctrl+Insert）写入剪贴板。选中的文本可能会被其他桌面应用读取。 |
| [`Paste`](https://wezterm.org/config/lua/keyassignment/Paste.html), [`PasteFrom`](https://wezterm.org/config/lua/keyassignment/PasteFrom.html), [`PastePrimarySelection`](https://wezterm.org/config/lua/keyassignment/PastePrimarySelection.html) | `terminal.paste`（Ctrl+Shift+V）使用剪贴板。`terminal.primary`（Shift+Insert）使用主选区。如出现粘贴前询问，请核查内容。 |
| [`OpenLinkAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/OpenLinkAtMouseCursor.html), [`CompleteSelectionOrOpenLinkAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/CompleteSelectionOrOpenLinkAtMouseCursor.html) | 按住Ctrl点击（macOS上按住Cmd点击）指向网页或本机文件的OSC 8链接，或带行号的路径（如`src/main.rs:12`），即可打开。在全屏程序中只能打开网页。悬停可查看目标。 |
| [`ActivateCopyMode`](https://wezterm.org/config/lua/keyassignment/ActivateCopyMode.html) | 使用鼠标选择内容，或通过**在终端中搜索**复制结果。不支持独立的键盘选区模式及其光标。 |
| [`QuickSelect`](https://wezterm.org/config/lua/keyassignment/QuickSelect.html), [`QuickSelectArgs`](https://wezterm.org/config/lua/keyassignment/QuickSelectArgs.html) | 无对应功能。通过`terminal.find`搜索输出并复制所在行，或在网格中选择文本。 |
| [`Search`](https://wezterm.org/config/lua/keyassignment/Search.html) | 在终端视图中，`terminal.find`（Ctrl+Shift+F）会在独立窗口中搜索当前终端的字面文本。[勾选更多会话](guide/terminal.md#choose-sessions)可跨窗格搜索。Alt+C切换是否区分大小写，Alt+R切换正则表达式。Ctrl+Shift+C复制结果所在行。拥有会话控制权时，按回车可跳转并保留搜索窗口。 |
| [`ScrollByPage`](https://wezterm.org/config/lua/keyassignment/ScrollByPage.html), [`ScrollToTop`](https://wezterm.org/config/lua/keyassignment/ScrollToTop.html), [`ScrollToBottom`](https://wezterm.org/config/lua/keyassignment/ScrollToBottom.html) | 使用Shift+PageUp或Shift+PageDown、Shift+Home或Shift+End。这些适用于普通滚动历史。使用备用屏幕的程序会自行处理滚动。 |
| [`ScrollByCurrentEventWheelDelta`](https://wezterm.org/config/lua/keyassignment/ScrollByCurrentEventWheelDelta.html), [`ScrollByLine`](https://wezterm.org/config/lua/keyassignment/ScrollByLine.html) | 绑定`scroll.line_up`和`scroll.line_down`可一次移动一行。在设置中调整滚轮距离。 |
| [`ScrollToPrompt`](https://wezterm.org/config/lua/keyassignment/ScrollToPrompt.html) | Ctrl+Shift+Up和Ctrl+Shift+Down在不同提示符间跳转。新建的Bash和Zsh标签页会[为它们添加标记](startup.md#marks-of-prompts-and-commands)。 |
| [`ClearScrollback`](https://wezterm.org/config/lua/keyassignment/ClearScrollback.html), [`ResetTerminal`](https://wezterm.org/config/lua/keyassignment/ResetTerminal.html) | 在命令面板选择**清空滚动历史**或绑定`terminal.clear_scrollback`。这会为所有用户清除主机会话之前的历史行，但保留当前的终端网格。重置终端没有对应的桌面操作。请运行`gladterm terminal reset --session N`，它会删除屏幕内容和滚动历史，程序继续运行。 |
| [`SendKey`](https://wezterm.org/config/lua/keyassignment/SendKey.html), [`SendString`](https://wezterm.org/config/lua/keyassignment/SendString.html) | 使用键盘向应用程序发送按键。`cli send-text`针对指定窗格输入文本，并有单独的输入检查。没有通用的模拟按键绑定。 |
| [`CharSelect`](https://wezterm.org/config/lua/keyassignment/CharSelect.html) | 使用桌面输入法，或从系统字符选择器复制后粘贴。 |

### 命令面板、键位映射和询问

| WezTerm操作 | GladTerm操作方法 |
|---|---|
| [`ActivateCommandPalette`](https://wezterm.org/config/lua/keyassignment/ActivateCommandPalette.html) | `commands.open`（Ctrl+Shift+P）。部分操作需要终端视图、活动连接或分屏。 |
| [`ShowLauncher`](https://wezterm.org/config/lua/keyassignment/ShowLauncher.html), [`ShowLauncherArgs`](https://wezterm.org/config/lua/keyassignment/ShowLauncherArgs.html) | 已注册的命令可通过命令面板执行；用`session.list`连接会话，用`chat.claude`和`chat.codex`启动本地智能体。没有可配置的启动器标志。 |
| [`DisableDefaultAssignment`](https://wezterm.org/config/lua/keyassignment/DisableDefaultAssignment.html), [`Nop`](https://wezterm.org/config/lua/keyassignment/Nop.html) | 在`keys.open`中移除快捷键以释放该键。应用程序可能收到这个键。这样做不会创建一个吞掉按键的操作。 |
| [`ActivateKeyTable`](https://wezterm.org/config/lua/keyassignment/ActivateKeyTable.html), [`PopKeyTable`](https://wezterm.org/config/lua/keyassignment/PopKeyTable.html), [`ClearKeyTableStack`](https://wezterm.org/config/lua/keyassignment/ClearKeyTableStack.html) | 分别绑定单项操作。不支持自定义模式栈、前导键序列或超时。 |
| [`Multiple`](https://wezterm.org/config/lua/keyassignment/Multiple.html), [`EmitEvent`](https://wezterm.org/config/lua/keyassignment/EmitEvent.html) | 在显式Lua脚本中调用多项操作。每次调用是独立的操作。没有通用的用户事件总线或单键绑定多操作的功能。 |
| [`PromptInputLine`](https://wezterm.org/config/lua/keyassignment/PromptInputLine.html), [`InputSelector`](https://wezterm.org/config/lua/keyassignment/InputSelector.html), [`Confirmation`](https://wezterm.org/config/lua/keyassignment/Confirmation.html) | 内置的重命名、搜索和确认询问用于完成特定任务。不支持通用的按键绑定对话框回调。 |
| [`ReloadConfiguration`](https://wezterm.org/config/lua/keyassignment/ReloadConfiguration.html) | 已打开的窗口立即应用设置、快捷键和主题的更改。F5可重新加载对话钩子。主机启动文件作用于之后的新PTY。没有单一的全局Lua重载操作。 |
| [`ShowDebugOverlay`](https://wezterm.org/config/lua/keyassignment/ShowDebugOverlay.html) | 从Shell启动GladTerm以查看诊断信息。窗口内没有交互式Lua控制台。 |

### 桌面窗口和字体

| WezTerm操作 | GladTerm操作方法 |
|---|---|
| [`ActivateWindow`](https://wezterm.org/config/lua/keyassignment/ActivateWindow.html), [`ActivateWindowRelative`](https://wezterm.org/config/lua/keyassignment/ActivateWindowRelative.html), [`ActivateWindowRelativeNoWrap`](https://wezterm.org/config/lua/keyassignment/ActivateWindowRelativeNoWrap.html) | 使用桌面环境切换窗口。`cli --window ID`指定操作目标，但不作为桌面焦点切换快捷键。 |
| [`ToggleFullScreen`](https://wezterm.org/config/lua/keyassignment/ToggleFullScreen.html), [`StartWindowDrag`](https://wezterm.org/config/lua/keyassignment/StartWindowDrag.html) | 用`window.fullscreen`全屏显示。拖动标题栏空白处可移动窗口。 |
| [`SetWindowLevel`](https://wezterm.org/config/lua/keyassignment/SetWindowLevel.html), [`ToggleAlwaysOnBottom`](https://wezterm.org/config/lua/keyassignment/ToggleAlwaysOnBottom.html), [`ToggleAlwaysOnTop`](https://wezterm.org/config/lua/keyassignment/ToggleAlwaysOnTop.html) | 在支持的情况下，使用窗口管理器中的窗口层叠顺序控件。 |
| [`Hide`](https://wezterm.org/config/lua/keyassignment/Hide.html), [`HideApplication`](https://wezterm.org/config/lua/keyassignment/HideApplication.html), [`Show`](https://wezterm.org/config/lua/keyassignment/Show.html), [`QuitApplication`](https://wezterm.org/config/lua/keyassignment/QuitApplication.html) | 对当前桌面窗口使用`window.minimize`或`window.maximize`。关闭窗口时会[询问如何处理其中的会话](guide/configuration.md#closing)。没有针对整个应用的全局隐藏或退出快捷键。 |
| [`IncreaseFontSize`](https://wezterm.org/config/lua/keyassignment/IncreaseFontSize.html), [`DecreaseFontSize`](https://wezterm.org/config/lua/keyassignment/DecreaseFontSize.html), [`ResetFontSize`](https://wezterm.org/config/lua/keyassignment/ResetFontSize.html) | Ctrl+=、Ctrl+-和Ctrl+0更改或恢复活动终端网格的字号。在`settings.open`（Ctrl+,）中设置默认值。 |
| [`ResetFontAndWindowSize`](https://wezterm.org/config/lua/keyassignment/ResetFontAndWindowSize.html) | `font.reset`恢复配置的字号。窗口大小需另行调整。 |

## 从Shell控制窗口

[WezTerm CLI索引](https://wezterm.org/cli/cli/index.html)列出`wezterm cli`的17个子命令。在下表中，以子命令开头的代码应加在`gladterm cli --window ID`之后。以`gladterm`开头的命令则独立运行。跨窗口复制脚本前，请先用`gladterm cli list-windows --json`查询目标。

| WezTerm子命令 | GladTerm对应命令或替代方案 |
|---|---|
| [`list`](https://wezterm.org/cli/cli/list.html) | `list --json`返回一个窗口及其窗格。另用`gladterm list --json`列出主机会话。 |
| [`list-clients`](https://wezterm.org/cli/cli/list-clients.html) | `gladterm cli list-windows --json`显示本地窗口。不会列出其他计算机上的客户端。 |
| [`spawn`](https://wezterm.org/cli/cli/spawn.html) | `spawn --cwd /tmp -- top`打开标签页。若要独立窗口，用`gladterm open --cd /tmp -- top`。 |
| [`split-pane`](https://wezterm.org/cli/cli/split-pane.html) | `split-pane --right --cwd /tmp -- top`拆分活动窗格。其他方向为`--left`、`--top`或`--bottom`（默认）。启动和分屏均返回窗格编号。 |
| [`activate-tab`](https://wezterm.org/cli/cli/activate-tab.html) | `activate-tab --tab-index 1`选择第一个标签页。需要换算WezTerm从零开始计数的位置。若要相对切换，用`perform tab.next`或`perform tab.previous`。 |
| [`activate-pane`](https://wezterm.org/cli/cli/activate-pane.html) | `activate-pane --pane-id N`接收窗口的窗格编号。分离或恢复后，请重新查询编号。 |
| [`get-pane-direction`](https://wezterm.org/cli/cli/get-pane-direction.html) | `get-pane-direction left`查询活动窗格的左侧相邻窗格。 |
| [`activate-pane-direction`](https://wezterm.org/cli/cli/activate-pane-direction.html) | `activate-pane-direction right`将焦点移至右侧相邻窗格。 |
| [`adjust-pane-size`](https://wezterm.org/cli/cli/adjust-pane-size.html) | `adjust-pane-size wider`。其他选项为`narrower`、`taller`和`shorter`。按相应比例逐步调整。 |
| [`zoom-pane`](https://wezterm.org/cli/cli/zoom-pane.html) | `zoom-pane`切换有焦点的窗格的放大状态。 |
| [`move-pane-to-new-tab`](https://wezterm.org/cli/cli/move-pane-to-new-tab.html) | `move-pane-to-new-tab`将分屏中的窗格移至独立标签页，不会重启其程序。 |
| [`set-tab-title`](https://wezterm.org/cli/cli/set-tab-title.html) | `set-tab-title "Tests"`为活动标签页命名。 |
| [`set-window-title`](https://wezterm.org/cli/cli/set-window-title.html) | 对此窗口使用`gladterm cli set-window-title "Build"`。传入`""`恢复自动标题。 |
| [`rename-workspace`](https://wezterm.org/cli/cli/rename-workspace.html) | 使用`gladterm open --workspace Web`创建会话时选择分组名称。不支持批量重命名。 |
| [`get-text`](https://wezterm.org/cli/cli/get-text.html) | `get-text --pane-id N`读取最近的可见网格快照。非活动窗格可能是旧画面。要读取历史、指定范围或使用`--ansi`，请用`gladterm terminal read`。 |
| [`send-text`](https://wezterm.org/cli/cli/send-text.html) | `send-text --pane-id N "hello"`向活动窗格输入内容。拒绝换行，不会自动添加回车。需要向其他窗格发送、多行输入或发送按键时，可使用[`gladterm terminal send`](cli.md#terminals)。即使一个字符也能触发TUI中的命令。发送前请核对目标。 |
| [`kill-pane`](https://wezterm.org/cli/cli/kill-pane.html) | `gladterm pane close --pane N --keep`保留程序继续运行。`--end`会为所有已连接的客户端结束会话。 |

对于本地AI客户端，[`gladterm mcp`](mcp.md)提供范围更窄的标准输入输出接口。其默认工具会列出窗口和窗格的元数据，不包含标题或终端文本。`gladterm mcp --window ID --layout`还允许执行部分布局和焦点更改。这些工具无法输入文本、启动程序或结束会话。

## 替换窗口事件处理程序

[WezTerm的12种窗口事件](https://wezterm.org/config/lua/window-events/index.html)有别于[GUI事件](https://wezterm.org/config/lua/gui-events/index.html)。可见状态变化时，[GladTerm窗口回调](automation.md#format-a-running-window-with-lua)接收状态快照。把格式化函数移植为`function window(e)`。GladTerm不加载`wezterm.on`处理程序。

| WezTerm事件 | 应使用的方式或需要省略的功能 |
|---|---|
| [`augment-command-palette`](https://wezterm.org/config/lua/window-events/augment-command-palette.html) | 命令面板读取共用的桌面操作目录。用户脚本不能在其中添加命令。 |
| [`format-tab-title`](https://wezterm.org/config/lua/window-events/format-tab-title.html) | 对于活动的本地标签页，回调返回`tab_title`。使用Ctrl+Shift+R或`gladterm.set_tab_title`可更改保存的名称。 |
| [`format-window-title`](https://wezterm.org/config/lua/window-events/format-window-title.html) | 返回`title`。使用`e.title`可纳入`gladterm.set_window_title`设置的静态名称。观察和SSH指示标记仍由桌面端控制。 |
| [`new-tab-button-click`](https://wezterm.org/config/lua/window-events/new-tab-button-click.html) | 绑定`tab.new`或使用启动脚本。不支持拦截点击事件。 |
| [`update-status`](https://wezterm.org/config/lua/window-events/update-status.html), [`update-right-status`](https://wezterm.org/config/lua/window-events/update-right-status.html) | 返回`status`，可在宽窗口中显示简短的标签。更新跟随事件，无周期计时器。 |
| [`open-uri`](https://wezterm.org/config/lua/window-events/open-uri.html) | 按住Ctrl点击（macOS上按住Cmd点击）[链接](guide/terminal.md)。没有全局URI打开方式的覆盖设置。 |
| [`bell`](https://wezterm.org/config/lua/window-events/bell.html) | 终端响铃没有用户回调。[通知](guide/workspace.md#read-notifications)则是单独的功能。 |
| [`user-var-changed`](https://wezterm.org/config/lua/window-events/user-var-changed.html) | 对于能够配合的程序，可在对话视图中使用[语义事件](extensions/chat.md#semantic-events)。不支持订阅窗格变量更改。 |
| [`window-config-reloaded`](https://wezterm.org/config/lua/window-events/window-config-reloaded.html) | 保存设置或运行`gladterm plugin reload window-events`重新加载Lua文件。新状态会收到`window-config-reloaded`。 |
| [`window-focus-changed`](https://wezterm.org/config/lua/window-events/window-focus-changed.html) | 收到`window-focus-changed`或其他更新时，检查`e.focused`。 |
| [`window-resized`](https://wezterm.org/config/lua/window-events/window-resized.html) | 用`e.width`和`e.height`获取逻辑像素尺寸。用`cli list --json`读取PTY单元格尺寸。 |

## 在多台计算机之间切换

WezTerm提供[多路复用域](https://wezterm.org/multiplexing.html)和[SSH客户端](https://wezterm.org/ssh.html)。对于普通的远程Shell，可以继续在终端视图中使用`ssh host`。要让会话独立于该连接而继续运行，请使用GladTerm的[远程主机配置](guide/remote.md)。

1. 在两台受信任的计算机上运行相同版本的GladTerm。请参阅[哪些系统可以作主机和桌面端](guide/remote.md)。根据需要在主机上用`gladterm open --detach`启动服务和会话。PTY、滚动历史、Shell和应用程序都属于主机。
2. 核实主机密钥，并在桌面端配置OpenSSH别名。按Ctrl+Shift+H打开主机，填写别名和主机的控制套接字路径。连接通过Unix套接字转发。
3. 从会话视图连接或观察。多个观察者可以共享屏幕。一个客户端控制输入和终端尺寸。在该客户端选择**交出控制权**，然后在另一个客户端选择**接管**即可切换控制权。新标签页跟随活动主机。文件和Git视图仍指向桌面端的项目。
4. 断开连接后，可在已断线的窗格中按F5重新连接。继续输入前请检查屏幕。切勿仅因回复丢失就重放之前的命令。

只要主机服务仍在运行，客户端就可以离开再回来。要[保存布局](guide/workspace.md#restore-a-window)，请保持标签页打开并关闭整个窗口。运行`gladterm`自动恢复布局。其他SSH目标需要单独重新连接。服务重启后，无法恢复原来的进程。保持桌面窗口控制接口仅供本地使用。转发主机套接字将授予会话访问权限，因此应仅限受信任的账号。

## 检查终端行为

**渲染**。GladTerm使用GPUI绘制界面，终端和对话视图使用各自的布局。活动应用程序看到的是行和列。对话卡片可以换行，而不移动应用程序的光标。在[设置](guide/configuration.md)中选择已安装的等宽字体、字号、滚轮行为和配色。可以从WezTerm等终端[导入配色](theme.md#save-and-exchange-colors)。WezTerm的[字体配置](https://wezterm.org/config/lua/config/font.html)和[渲染器选项](https://wezterm.org/config/lua/config/front_end.html)是其引擎专用的。

**协议**。[网格](../src/screen.rs)通过[会话启动器](../src/session.rs)报告`TERM=xterm-256color`。请使用自己实际使用的程序，验证应用程序光标键模式、SGR鼠标报告、焦点和括号粘贴等功能。有焦点的窗格内的程序可通过OSC 52复制内容，却绝不能读取剪贴板。GladTerm支持SIXEL、通过终端发送的Kitty图形（包括动画）、iTerm2内联PNG、Kitty键盘协议协商和xterm modifyOtherKeys。`TERM`值一致并不能证明兼容。

**滚动历史和Shell集成**。网格保留4,000行历史，并将每个终端的搜索快照限制在4MiB以内。搜索会将自动换行的文本拼接起来。如果工作流程依赖更长的[滚动历史](https://wezterm.org/config/lua/config/scrollback_lines.html)，请显式保存重要输出。[WezTerm的Shell集成](https://wezterm.org/shell-integration.html)使用OSC 7指定工作目录、OSC 133标记提示符边界，并用OSC 1337处理窗格变量。GladTerm使用OSC 133在提示符间跳转，以及用于[`gladterm events`](cli.md#events)。它从不用OSC 7选择文件夹，也没有窗格变量。会话可以[按项目、当前文件夹或工作区分组](guide/workspace.md#how-groups-work)。执行`cd`后，下次刷新时会话会移到新的项目或文件夹。从本地Shell中使用`gladterm cli spawn --cwd "$PWD"`，可明确传递其当前目录。
