# GladTerm自动化

使用[命令行](cli.md)控制窗口、终端和智能体，使用[窗口操作](actions.md)通过按键或命令面板调用功能，或使用[插件](extensions/README.md)更改内容的显示方式。窗口和主机服务的生命周期不同。重新排列窗格的操作需要桌面应用正在运行。启动分离PTY的命令可以在没有图形界面的主机上运行。

## 从一个窗口开始

在本地GladTerm Shell中运行以下命令。如果使用检出的源代码，请使用已构建启动器的绝对路径，或在仓库根目录中使用`./gladterm`。

```bash
pane=$(gladterm tab new --title Monitor --json -- top | jq .pane)
gladterm pane split right --pane "$pane"
gladterm pane split down --whole-tab --size 25% --pane "$pane"
gladterm window rename Monitoring
```

第一条命令在后台打开新标签页并启动`top`。第一次分屏在其右侧打开一个Shell，第二次在两者下方打开一个Shell。这个名称便于在桌面的窗口切换器中找到目标窗口。`gladterm window rename --reset`恢复自动标题。如果在GladTerm之外操作且打开了多个窗口，请添加`--window N`，其中的编号来自`gladterm window list`。命令和操作的名称在任何界面语言下都相同。

[Lua](cli.md#trusted-lua-scripts)可以保存返回的窗格编号，选择下一个目标并建立完整布局。请在一个临时的本地窗口中试用[三窗格示例](../examples/window.lua)。

```bash
gladterm lua examples/window.lua "$PWD"
```

## 同时打开多个项目

使用[project.lua](../examples/project.lua)，传入一个或多个已存在目录的绝对路径。在仓库根目录中试着在同一个本地窗口打开核心和桌面项目。

```bash
./gladterm lua examples/project.lua "$PWD/control" "$PWD/native-ui"
```

每个目录对应一个有名称的标签页，内含两个等大的窗格，运行主机的Shell。焦点返回第一个项目左侧的窗格。切换回原标签页即可完成尚未结束的命令。脚本传递原样的路径，绝不会向Shell发送输入。

如果有多个窗口，将`--window ID`放在`lua`之后。在脚本退出前，请保持窗口焦点位于新创建的标签页上。标题和分屏命令以活动窗格为目标。如果文件夹不存在，或窗格太小无法分屏，请先查看`./gladterm cli list`再重新运行。已经创建的标签页会保持打开。

## 不打开窗口即可启动会话

要独立于桌面应用创建会话，请使用服务命令。以下示例创建两个分离会话。按Ctrl+Shift+O打开会话列表，就能连接到其中任意一个。

```bash
gladterm open --workspace Web --cd "$PWD" --detach
gladterm open --workspace Web --cd "$PWD" --detach -- top
gladterm list --details
gladterm list --json
```

`gladterm terminal new --wait -- make test`在独立会话中运行一个程序，并打印程序的输出和退出码。即使程序失败，这条命令本身也会成功，因此脚本应使用`--json`读取`.finished.exit_code`。参见[终端](cli.md#terminals)，了解如何输入和等待。

要在智能体需要你时采取行动，请等待其[状态](cli.md#wait-for-a-status)变化。这个操作绝不会发送输入。如需跟踪多项变化，请使用[`gladterm events`](cli.md#events)。

```bash
if state=$(gladterm wait "$id" --until ready,approval --timeout 900); then
  notify-send "Session $id" "$state"
fi
```

`ready`可能来自[智能体显示的状态](agents.md#status-of-agents-without-events)，并不能证明任务已成功完成。[MCP服务器](mcp.md)不提供此功能，因为它不允许访问会话。

## 选择触发条件

| 触发条件 | 执行代码的位置 | 用途 |
|---|---|---|
| 新的PTY | 通过Lua或可执行文件实现的[服务启动](startup.md) | 设置工作目录、参数和环境。重新连接时跳过钩子。 |
| 通过`gladterm open`或`gladterm`新开的本地窗口，没有布局需要恢复 | 独立启动器进程中的[window.lua](cli.md) | 创建一次布局。追加标签页、连接、恢复、托管对话及明确指定的服务均跳过此钩子。 |
| 标签页、窗格、焦点、标题和尺寸发生变化 | 在专用Lua工作线程中运行[窗口事件](#format-a-running-window-with-lua) | 设置活动标签页、窗口标题和简短工具栏状态的显示形式。 |
| 用户输入 | [键盘快捷键和命令面板](actions.md) | 分配按键或搜索命令。仍需满足上下文检查条件。 |
| 主动运行本地自动化操作 | [命令行、Lua](cli.md)或Rust客户端 | 排列窗口、运行程序、读写终端，以及操作智能体和文件。 |
| 窗口或会话发生变化 | 以JSON行输出的[`gladterm events`](cli.md#events) | 在自己的程序中响应已结束的命令、新的智能体状态或已关闭的窗格。 |
| 对话和停靠栏 | [插件API](extensions/README.md) | 渲染文档、处理按钮点击、转换本地草稿或筛选受支持的对话事件。 |
| MCP客户端 | [本地标准I/O](mcp.md) | 列出有限的窗口元数据。可以主动启用针对单个窗口ID的一组固定布局操作。 |

## 用Lua调整运行中的窗口显示

在桌面端创建`~/.config/gladterm/window-events.lua`文件。如果已将配置目录设置为绝对路径，请使用`$XDG_CONFIG_HOME/gladterm`。先按“**Ctrl+,**”再按**Ctrl+S**保存设置，或运行`gladterm plugin reload window-events`，即可加载或重新加载此文件，无需关闭会话。每个窗口有独立的Lua状态。例如，可以统计标签页切换的次数，同时保留原来的名称，供[窗口搜索](guide/terminal.md#scroll-and-find)（**Ctrl+Alt+P**）和CLI使用。

```lua
local switches = 0

function window(e)
  if e.kind == "tab-changed" then switches = switches + 1 end
  local prefix = e.focused and "● " or "○ "
  return {
    title = prefix .. (e.title or "GladTerm") .. " · " .. e.tab_title,
    tab_title = string.format("%d/%d", e.tab, e.tabs),
    status = string.format("Pane %d · %d switches", e.pane, switches),
  }
end
```

每次调用返回一个表。所有字段均为可选。省略某个字段即可恢复它的常规显示，返回`{}`则重置全部三个字段。每个标签使用1–80个可打印字符。`title`会传给桌面窗口管理器，在只读模式下保留**旁观**后缀。`tab_title`更改活动标签页的标签。`status`显示在宽度至少为1,050逻辑像素的窗口的标签页旁。过长的标签可能会被截断。

回调函数会收到一个包含当前数值的新表。始终以这些数值为基础生成标签。快速发生的多项变化可能会合并成一次更新。

| 字段 | 含义 |
|---|---|
| `kind` | 第一个本地窗格使用`window-opened`，保存设置后使用`window-config-reloaded`。之后的事件为`tab-changed`、`pane-changed`、`window-focus-changed`、`access-changed`、`window-resized`、`layout-changed`或`title-changed`。 |
| `pane`、`session`、`tab` | 活动窗口的窗格ID、服务会话编号及从1开始的标签页位置。切换分屏时可能更改窗格，而不更改标签页。 |
| `tabs`、`panes` | 窗口内的数量，包括非活动标签页及其中的窗格。 |
| `title`、`tab_title` | 原自定义窗口名称（或`nil`）和活动标签页的原标签。返回的标签不会取代这些数值。 |
| `focused`、`watching` | 桌面窗口的活动状态标记和只读访问标记。 |
| `width`、`height` | 窗口尺寸，单位为逻辑像素。 |

本地桌面应用在启动时、保存设置时，以及运行`gladterm plugin reload window-events`时检查此文件。重新加载会重建Lua状态。删除该文件并保存设置即可停止运行脚本。使用`--socket`或`GLADTERM_NO_STARTUP=1`启动时会跳过脚本。对话框和SSH窗格使用各自的常规标题。事件处理函数不会收到终端输出或按键操作，也无法发出命令。请使用[布局脚本](cli.md)执行操作。

请只使用你信任的脚本。启用后，工作线程会在两次变化之间休眠，并使用与对话钩子相同的[受限Lua环境](../shared/lua_script.rs)，脚本源码上限256 KiB、Lua内存上限8 MiB，每执行1,000条指令检查一次。钩子不能中断原生函数。脚本出错时，工作线程停止，常规标签恢复。修正文件并保存设置即可重试。

## Rust API

[control crate](../control/src/lib.rs)定义操作ID、分组、标签、说明和默认值。命令面板、快捷键编辑器、CLI、Lua、MCP操作检查及生成的[参考文档](actions.md)共用这一操作目录。用已构建的启动器运行`./gladterm actions --markdown > docs/actions.md`重新生成参考文档。[请求类型和客户端](../control/src/client.rs)还支持带参数的操作。这是一个本地且未发布的crate。在相邻目录中的Cargo项目，可以在`[dependencies]`下添加`gladterm-control = { path = "../gladterm/control" }`。

```rust
use gladterm_control::{Action, Client, Request};

fn main() -> std::io::Result<()> {
    let window = Client::connect(None)?;
    let pane = window.call(Request::Spawn { cwd: None, argv: vec![] })?;
    println!("Opened pane {}", pane["pane"]);
    window.call(Request::Perform { action: Action::Rename })?;
    Ok(())
}
```

每个请求使用短时Unix连接访问[窗口处理器](../native-ui/src/tabs/control.rs)，由处理器在桌面线程中应用更改。创建标签页或分屏时，会等待窗格连接。粘贴操作会等待主机的决定。对话框操作在调用时即返回，之后可能还需要人工完成。启动的程序仍可能立即退出。连接断开或超时可能导致结果未知。发出另一条命令前请检查窗口。

## 标识和信任

- 服务负责管理PTY状态。请将其实例标识符与会话编号一起使用。窗口负责管理窗格编号和从1开始的标签页位置。重新排序后位置会变化。
- 优先使用明确指定的窗口ID，其次是窗口脚本的`GLADTERM_WINDOW`，再其次是调用方PTY的`GLADTERM_SESSION`所对应的控制窗口。没有提示信息时，可以选择唯一的本地窗口。如果有多个窗口，请指定其中一个。在脚本运行期间，客户端会固定套接字的inode。
- 本地桌面应用在用户私有运行时目录下发布端点。以同一用户身份运行的进程可以访问此API。请将CLI调用方、具有进程访问权限的本地插件及布局脚本视为可信代码。已识别的智能体的命令受[智能体权限](cli.md#permissions-of-agents)约束，但这不是安全边界。MCP进程提供较少的操作，其限制仅适用于通过MCP发出的调用。
- 使用明确的`--socket`启动的窗口跳过窗口自动化。`gladterm cli`及较旧的Lua调用在元数据和终端网格读取中省略SSH窗格。对于这类调用的相对操作（例如移到下一个标签页），请使用完全由本地窗格组成的窗口，或明确选择本地窗格。请通过[远程工作流程](remote.md)操作远程服务。
- 读取屏幕会返回终端文字，其中可能包含敏感数据。对于隐藏的窗格，`gladterm cli get-text`可能滞后，`gladterm terminal read`则不会。没有命令会粘贴剪贴板的内容。`gladterm cli send-text`要求目标为活动的本地终端，并拒绝控制字符、正在进行的输入法组词和审核状态。即使单个可打印字符也可能回答TUI的提示。绝不要基于屏幕文字、回放记录或通知批准操作。

## 当前限制

布局脚本会完整执行，直至结束。持续运行的窗口回调只能返回标签。没有命令能回答智能体的批准请求。`gladterm agent draft`会填写对话的消息框，但[绝不会发送](cli.md#agents)。`gladterm editor save-as`可根据尚未命名的文档或编辑过的图片创建文件。创建其他文件和复制路径由Shell处理。一系列请求可能与用户输入交错进行。对较早的选中内容执行操作前，请刷新标识符。参见[WezTerm移植指南](wezterm.md)，了解各项功能的对应关系和差异。

[窗口集成测试](../native-ui/tests/automation.py)测试真实CLI、Lua、基于标准I/O的MCP和两个桌面窗口。在Linux上，从已构建的源码检出目录中运行`native-ui/tests/run.sh native-ui/tests/automation.py`。用`native-ui/tests/run.sh native-ui/tests/window_events.py`测试焦点切换、实时标签、重新加载，以及从循环执行脚本中恢复的能力。
