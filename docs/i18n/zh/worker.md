# 扩展GladTerm

## 扩展点

使用[对话适配器](chat-adapters.md)启动程序并渲染其消息。[扩展指南](extensions/README.md)介绍对话钩子、启动脚本和停靠栏视图。

### 内置对话和原程序

托管的Claude Code和Codex会话使用内置Rust适配器。有关会话的所有权、权限请求和事件处理，请参见[智能体集成](agents.md)。智能体通过命令行可以执行哪些操作，要遵循[独立的规则](cli.md#permissions-of-agents)。

### 为内置对话添加Lua钩子

从仓库根目录运行以下命令，在你的本地对话中试用示例。GladTerm默认不启用这些示例。

```sh
dir="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/chat-hooks"
mkdir -p "$dir"
cp -i plugins/chat-hooks/10-privacy.lua "$dir/"
cp -i plugins/chat-hooks/20-language.lua "$dir/"
```

返回托管对话并按**F5**。输入`你好`、一个空格和`private@example.com`，然后按Enter。此时草稿的第一行应为`请用中文回答。`，第二行为`你好 [email]`。检查后再次发送。钩子会阻止包含`PRIVATE:`的消息。如需禁用钩子，请将脚本移出该目录，并在每个打开的对话中按F5。[电子邮件示例](../plugins/chat-hooks/10-privacy.lua)替换一个指定的邮件地址。[语言示例](../plugins/chat-hooks/20-language.lua)检查汉字的常用字符范围，可能将日文文字或代码误认为中文。

该目录中的普通`.lua`文件按文件名顺序运行。每个脚本都接收前一个脚本的输出作为输入。它们各自在当前对话的工作线程中使用独立的Lua状态。重新加载会重建这些状态，离开视图则会释放它们。入口点为`function handle(event)`。`event.harness`的值为`claude`、`codex`，或第三方对话适配器去掉`.chat.lua`后缀的文件名。[ACP模式](agents.md#two-way-acp)使用启动时指定的NAME。对于给定名称，两种模式使用相同的钩子。只能编辑草稿的对话没有发送操作。

| event.kind | event.text | 钩子运行的时机 |
| --- | --- | --- |
| `before_prompt_send` | 当前草稿 | 点击发送或按Enter时。如果钩子修改了草稿，对话会显示改写后的文字，并在确认时重新执行整个钩子链。对相同内容再次处理时，应保持原样。 |
| `before_message_display` | 当前已累积的完整助手消息文本 | 每个事件批次中，每条有变更的消息在Markdown布局之前处理一次。重新加载时也会处理已有记录。 |

`event.initial`表示对话是否正在读取初始记录。`event.complete`表示适配器是否已标记消息完成。提交草稿时，两者的值分别为`false`和`true`。返回`{}`保留原文本，返回`{text = "…"}`替换文本，或返回`{block = "reason"}`停止处理。钩子最多可返回64 KiB的文字。发送仍要求草稿不超过64 KiB，且原始画面处于适当状态。如果输入脚本失败，对话会保留草稿。如果输出处理失败，请按F6查看原始画面。脚本无法更改工具、批准请求或发送条件。

钩子在[受限Lua环境](../shared/lua_script.rs)中运行，每个状态最多使用8 MiB的内存。每次调用的预算为大约200万条指令或100 ms的处理器时间，按指令间隔检查。脚本无法访问文件或网络。由于脚本可以读取消息和回复，请只加载你信任的脚本。原始画面和事件文件仍可能包含未经筛选的回复，敏感文字可能在筛选前出现在流式片段中。显示筛选器不是安全边界。

### 添加翻译或脱敏

扩展钩子时，请先让用户选择偏好的语言。自动检测时，只统计自然语言，排除代码、路径和引用。对于较短或混合语言的消息，优先使用会话偏好的语言。如需让原模型使用指定语言回答，通过原程序的提交钩子添加该语言偏好。如需保留原对话，异步逐段翻译已经完成的正文。保留原文本、代码、链接目标及批准请求的准确措辞。回放历史记录绝不能再次向原模型发送消息。

发送前检查外发文本的改动。

## 添加自定义停靠视图

停靠视图可显示检查清单或常用命令列表，拥有独立的Lua状态。

```sh
views="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/views"
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

按**Ctrl+Shift+P**，搜索**snippets**并按**回车**。点击**Show Rust checks**切换命令列表，然后点击某一行的**复制**即可复制相应命令。复制命令不会改变终端。编辑已安装的副本后，点击**重新加载**以重新加载并重置视图的临时状态。点击视图标题栏中的关闭按钮可释放实例。要卸载该视图，请关闭它并删除已安装的副本。

使用命令面板或`gladterm plugin open snippets`打开视图。`gladterm plugin reload snippets`会输出文件中的错误。参见[插件命令](cli.md#plugins-ssh-hosts-and-updates)。

例如，将此文件保存为同一目录下的`review.lua`，重新打开命令面板并选择**review**。

```lua
local checked = false
function view(event)
    if event.id == "check" then checked = not checked end
    return {
        {kind = "heading", text = "Pre-commit checks"},
        {kind = "text", text = event.root},
        {kind = "copy", text = "git diff --cached --check"},
        {kind = "button", id = "check", text = checked and "Checked, click to undo" or "Mark as checked"},
    }
end
```

首次调用`view(event)`时收到`kind = "open"`。点击普通按钮会触发一次调用，参数包括`kind = "click"`和按钮的`id`。每次均返回完整的新布局。各行按数组顺序从上到下显示，溢出时可以滚动。复制按钮由宿主应用直接绘制和处理，不通过Lua回调，也没有待复制的隐藏值。

- 返回1至64行。将每一行的`kind`设置为`heading`、`text`、`copy`或`button`。`text`字段必须为非空单行，最多1024个可打印字符。每个按钮还需要一个在布局内唯一的`id`，包含1至32个ASCII字母、数字、连字符或下划线。
- `event.root`为本地控制端的项目路径。
- 每个打开的视图有自己的Lua工作线程。脚本最大为256 KiB，Lua堆内存上限为8 MiB。加载及每次回调各自有独立预算，约为200万条指令或100 ms处理器时间，以先达到的限制为准。达到某项限制或发生其他错误时，视图会显示原因。修正问题后点击**重新加载**。Shell仍可正常使用。请只安装你信任的脚本。Lua钩子无法中断正在运行的C函数，虚拟机崩溃可能影响整个进程。

构建完成后，运行`native-ui/tests/run.sh native-ui/tests/dock_plugin.py`，在使用独立HOME的Xvfb下测试安装、切换命令列表、复制、超时、修正问题后的重新加载及关闭视图。

## 文件夹插件（实验性）

文件夹插件带有自己的图片，可以在多个位置绘制内容。这套接口仍属实验性质，版本为`api = 0`，任何版本都可能更改它，且不提供过渡期。

```sh
plugins="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/plugins"
mkdir -p "$plugins"
cp -ri plugins/blob "$plugins/"
```

按**Ctrl+Shift+X**打开**插件**，开启**Blob**。这个[示例](../plugins/blob/main.lua)位于对话消息框上方和窗格的状态栏中，并在智能体工作时活动。它的面板可在命令面板中通过**blob**找到。新文件夹默认关闭。开启插件之前，设置会显示它的显示位置和文件。

要关闭插件，可以使用它的开关、在它绘制的任意内容上右键菜单中的**关闭此插件**，或运行`gladterm plugin off blob`。命令面板中的**关闭所有插件**会停止全部插件。`gladterm --no-plugins`和`GLADTERM_NO_STARTUP=1`启动不带任何插件的桌面端。

### 文件

`plugins/ID/`包含`plugin.toml`、`main.lua`和图片。ID是文件夹名称，由1至32个ASCII字母、数字、连字符或下划线组成。

```toml
id = "blob"
name = "Blob"
version = "1.0"
api = 0
places = ["composer", "status", "dock"]
```

五个字段都是必填的，出现未知字段或位置即为错误。一个文件夹最多容纳256个文件，层级不超过四层。链接以及其他系统无法存储的名称都视为错误。

| 位置 | 显示在哪里 |
| --- | --- |
| `composer` | 对话消息框上方，高度最多96像素。窗格等待批准或回答时，它会消失。 |
| `status` | 窗格的状态栏。窄窗格不显示它。 |
| `dock` | 从命令面板或用`gladterm plugin open ID`打开的面板 |

`composer`和`status`各自最多由三个插件共用，按`enabled_plugins`中的顺序排列。

### `view(ctx)`和`on(event)`

`view(ctx)`返回要在某个位置绘制的内容，返回`nil`表示不绘制。当可见位置需要新画面时，GladTerm才会调用它，绝不会为了让图片动起来而调用。

| 字段 | 值 |
| --- | --- |
| `place` | `composer`、`status`或`dock` |
| `width`、`height` | 可用空间，以像素为单位 |
| `dark`、`language` | 窗口的外观和语言 |
| `pane`、`session` | 数字或`nil` |
| `agent` | 例如`claude`，或`nil` |
| `status` | `ready`、`working`、`approval`、`blocked`、轮次结束后持续五秒的`completed`、`failed`、`interrupted`、`running`、`exited`、`unavailable`或`unknown` |
| `certain` | 该状态是否由智能体自己报告。否则是GladTerm从屏幕读出的。 |
| `tool` | 正在运行的工具类别，为`command`、`read`、`edit`、`search`、`agent`或`other`，或`nil`。只有对话知道它，而且并非每个智能体都能提供。 |

插件永远得不到命令、路径、消息或终端内容。

`on(event)`是可选的。按下按钮时会调用它，参数为`kind = "click"`和按钮的`id`。之后所有可见位置都会重新绘制。

### 插件可以绘制什么

| `kind` | 字段 |
| --- | --- |
| `row`、`column` | `children`、`gap`、`align`（`start`、`center`、`end`） |
| `text` | `text`、`style`（`body`、`heading`、`muted`、`code`）、`color` |
| `image` | `file`、`label`、`width`、`height` |
| `icon` | `file`（SVG）、`label`、`size`、`color` |
| `button` | `id`、`text`，或带`label`的`icon` |
| `copy` | `text` |
| `progress` | `value`，从0到1 |

`color`为`text`、`muted`、`accent`、`warning`或`error`。图片需要`label`供屏幕阅读器使用。状态为`working`时，动画图片循环播放，否则只播放一次。如果系统要求减少动态效果，它会保持静止。

### 限制

- 一棵树最多有200个部件、8层和16 KiB文字。
- `view`和`on`每秒最多运行十次，只有最新状态有效。所有图片一起推进，每秒最多十次。没有可见位置时，GladTerm不会请求新内容。
- 每次调用的限制与[停靠视图](#add-a-custom-docked-view)相同。此外，一个插件在十秒内最多使用一秒的处理器时间。
- 单个图片文件最大1 MiB，一个插件解码后的全部图片最多16 MiB。单个SVG文件最大64 KiB，全部SVG合计最多256 KiB。
- 任何错误都会使插件停止。设置和面板会显示原因和**重新加载**。GladTerm绝不会自行重新启动它。

插件无法发送消息、键入、答复批准请求或运行程序。按下插件中的内容不会移动键盘焦点，只是按另一个窗格中的内容时会选中该窗格，与点击该窗格任意位置一样。即便如此，也请只安装你信任的插件，因为Lua在桌面端的进程中运行。

`native-ui/tests/run.sh native-ui/tests/plugin_packages.py`测试开关、示例，以及一个在批准请求旁占满所有位置的插件。
