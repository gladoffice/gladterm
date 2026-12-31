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

该目录中的普通`.lua`文件按文件名顺序运行。每个脚本都接收前一个脚本的输出作为输入。它们各自在当前对话的工作线程中使用独立的Lua状态。重新加载会重建这些状态，离开视图则会释放它们。入口点为`function handle(event)`。`event.harness`的值表示是哪个智能体：

- 在`claude`、`codex`、`opencode`、`agy`（Antigravity）这些程序的内置对话中，就是该名称
- 对话适配器则是去掉`.chat.lua`的文件名
- [ACP模式](agents.md#two-way-acp)则是启动时指定的NAME，例如`claude-agent-acp`。从**+**菜单启动时是该条目的ID，内置条目的ID即可执行文件名。

同一名称可以同时代表两种模式：OpenCode在终端中和通过ACP时都是`opencode`。用于保护隐私文本的钩子根本不应检查`event.harness`，因为名称列表会漏掉你以后添加的每一个智能体。只能编辑草稿的对话没有发送操作。

| event.kind | event.text | 钩子运行的时机 |
| --- | --- | --- |
| `before_prompt_send` | 当前草稿 | 点击发送或按Enter时。如果钩子修改了草稿，对话会显示改写后的文字，并在确认时重新执行整个钩子链。对相同内容再次处理时，应保持原样。`gladterm agent message`运行同一个钩子链，即使没有打开对话也是如此；如果钩子修改或阻止了文字，则什么都不发送。 |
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

## 从脚本故障中恢复

停靠视图、对话映射器及其钩子在你替换或删除文件后仍保留已加载的代码。在停靠栏中点击**重新加载**，或在对话中按**F5**，会用磁盘上现有的文件启动新的工作线程。删除的钩子会从链中去掉。如果视图或适配器缺失，请在重新加载前恢复文件，或关闭该视图。如果提示钩子出错，请在再次发送前检查草稿。阻止原因会告诉你需要在草稿中修改什么。

[Rust事件生产者](chat-adapters.md#events)作为原始程序在其PTY中运行。桌面端在对话工作线程上读取它的事件。关闭对话会停止该工作线程，程序继续运行。要使用修改后的启动函数，请开始新会话。如果事件文件超过1 MiB，请在终端中继续，并在来源处缩短日志。

GladTerm把脚本错误或阻止原因显示在一行中，最多512个字符。

构建后，运行`python3 native-ui/tests/plugin_offline.py`可以在没有显示器或守护进程的情况下检查启动器和回放故障。运行`native-ui/tests/run.sh native-ui/tests/plugin_stress.py`可以检查十个打开的视图、更新、删除、键盘输入和工作线程清理。

## 文件夹插件（实验性）

文件夹插件带有自己的图片，可以在多个位置绘制内容。这套接口仍属实验性质，版本为`api = 0`，任何版本都可能更改它，且不提供过渡期。

```sh
gladterm plugin install plugins/blob
gladterm plugin list
```

按**Ctrl+Shift+X**打开**插件**，开启**Blob**。这个[示例](../plugins/blob/main.lua)位于对话消息框上方和窗格的状态栏中，并在智能体工作时活动。它还会出现在对话的欢迎页上。它的面板可在命令面板中通过**blob**找到。新文件夹默认关闭。开启插件之前，设置会显示它的名称、版本、ID、显示位置、[它替换的部分](#replace-a-part-of-the-window)、事件和文件。

**安装和更新**。该命令安装一个新文件夹。对于智能体，它会先读取文件，再请求许可。要自己审查某个文件夹或更新已有的副本，请复制它的绝对路径，打开**插件**并选择**粘贴路径**。检查删除和添加的行，以及二进制或大型资源的大小和校验和。**返回**会取消。**安装**或**更新**只写入审查过的字节。如果审查期间已安装的文件发生了变化，请重新开始。

GladTerm在目标旁边检查一个临时副本，然后将它重命名到位。上一版本保留在`plugins/.ID.previous`中。更新已启用的插件会在此桌面端重新加载它。其他正在运行的桌面端可以使用`gladterm plugin reload ID`。要删除该文件夹、其备份和它的[已保存状态](#saved-state)，请先关闭它，再运行`gladterm plugin remove ID`。即使文件夹已经不在，这样做也有效。ID须与**插件**中显示的完全一致，包括大小写。如果该文件夹、其备份或设置无法更改，GladTerm会将一切恢复原位。如果恢复失败，或有内容无法删除，错误信息会指出遗留了什么。请到那里检查。`plugin.toml`有错误或面向其他`api`的已安装副本同样可以更新和删除。如果某个已开启插件的文件夹不见了，**插件**仍会列出它的ID，以便你关闭它。安装、更新、删除和开启插件都会忘记它的[**始终允许**](#buttons-that-run-a-command)答复，因为同一ID下的文件可能已经不同。

要关闭插件，可以使用它的开关、在其区域（鼠标可穿透的对话角落除外）右键菜单中的**关闭此插件**，或运行`gladterm plugin off blob`。命令面板中的**关闭所有插件**会停止全部插件。`gladterm --no-plugins`和`GLADTERM_NO_STARTUP=1`启动不带任何插件的桌面端。

**编写自己的插件**。在`gladterm plugin folder`输出的目录中创建插件文件夹，然后在**插件**中开启它。每次修改插件文件后都要运行`gladterm plugin reload ID`。运行`gladterm plugin status`可查看已停止插件的错误。

### 文件

`plugins/ID/`包含`plugin.toml`、`main.lua`和图片。ID是文件夹名称，由1至32个ASCII字母、数字、连字符或下划线组成。

```toml
id = "blob"
name = "Blob"
version = "1.0"
api = 0
places = ["composer", "status", "dock"]
```

这些字段是必填的，但带有[`replaces`](#replace-a-part-of-the-window)的插件可以省略`places`。`events`可选，见[事件](#events)。出现未知的字段、位置或事件即为错误。最多使用256个文件和256个子文件夹，层级不超过四层。安装程序最多接受总计16 MiB，清单16 KiB，`main.lua` 256 KiB，其他每个文件1 MiB。请使用普通文件和可移植的名称。链接、特殊文件、反斜杠和Windows设备名都视为错误。

添加`refresh = 5`这样的一行，可以对活动窗口中每个可见位置每五秒调用一次`view`。请使用至少为1的整数秒。不写时，`view`只在有变化时运行。

添加`themes = ["colors/night.json"]`可以提供该文件夹中的主题文件。在**插件**中某个文件旁选择**导入主题**，即可在普通的主题导入器中预览。安装、更新或启用插件从不应用主题。

| 位置 | 显示在哪里 |
| --- | --- |
| `composer` | 对话消息框上方，高度最多96像素。窗格等待批准或回答时，它会消失。 |
| `status` | 窗格的状态栏。窄窗格不显示它。 |
| `dock` | 从命令面板或用`gladterm plugin open ID`打开的面板。重启后它不会恢复。选择**重启窗口**时，系统会要求你先关闭该面板。 |
| `tab` | 可见终端标签页上活动圆点的旁边。每个插件最多占24像素宽。窄标签页省略它。 |
| `toolbar` | 当窗口宽度至少为1,050像素且标签页控件之后有空间时，位于窗口状态旁。按钮加入该栏的键盘顺序。 |
| `strip` | 位于你控制的终端网格下方。选择**设置→终端→插件条高度**（24–96像素，默认48）。矮窗格省略它。 |
| `corner` | 对话消息列表的右下角。只支持`image`、`icon`和`text`，可选放在行或列中。点击和滚动会穿透到消息。有待回答的请求时它会消失。 |

停靠栏之外的每个位置最多由三个插件共用，按`enabled_plugins`中的顺序排列。只有在某个插件第一次在`strip`返回一棵树之后，插件条才会从终端占用行。之后的`nil`结果和等待中的询问会让预留的空间留白，使终端保持大小。关闭最后一个使用插件条的插件后，空间归还给网格。

### 替换窗口的某个部分

插件可以代替GladTerm绘制窗口的某些部分：

```toml
replaces = ["empty-window", "chat-welcome", "tab-content", "status-content"]
```

| 部分 | 是什么 |
| --- | --- |
| `empty-window` | 没有标签页的窗口的页面，以及停靠栏旁边的空间 |
| `chat-welcome` | 没有消息的对话页面。当窗格等待回答或空间很小时，由GladTerm绘制。 |
| `tab-content` | 可见终端标签页的标记和标题，但不包括窄标签页。只支持`image`、`icon`、`text`和`original`，可选放在行或列中。点击、拖动、工具提示、活动圆点和关闭按钮仍属于标签页本身。标签页的菜单可以关闭该插件。 |
| `status-content` | 状态栏左侧带终端编号的部分。当有消息或有内容等待回答时、在窄窗格中以及对远程终端，由GladTerm绘制。 |

在**插件**中开启插件后，它会获得`replaces`中你尚未做过选择的所有部分。多个插件针对同一部分时，由你最后开启的那个绘制。已开启插件下方的开关显示它拥有哪些部分。打开某个开关可把该部分交给这个插件，关闭则由GladTerm绘制。开启其他插件时，你的选择保持不变。它保存在`settings.json`的`plugin_parts`中，例如`{"chat-welcome": "blob"}`，空名称代表GladTerm。如果所选插件已关闭，重新按顺序决定。如果拥有该部分的插件停止，由GladTerm绘制该部分。智能体不能更改你的选择。

`view(ctx)`以`ctx.place`获得该部分的名称。该部分可以包含一次`{kind = "original"}`，即GladTerm原本在那里绘制的内容。在插件加载和启动期间、`view`返回`nil`时、发生错误后或你关闭插件时，由GladTerm绘制整个部分。如果某个视图正在等待，而插件五秒内没有任何内容返回，GladTerm会绘制它的所有部分，直到下一次回答。`empty-window`的页面可以滚动。其他部分会裁掉超出`width`和`height`的内容。

终端网格、消息框、批准请求和其他询问、粘贴前的检查以及设置不能被替换。

### `view(ctx)`和`on(event)`

`view(ctx)`返回要在某个位置绘制的内容，返回`nil`表示不绘制。当可见位置需要新画面时，GladTerm才会调用它，绝不会为了让图片动起来而调用。

| 字段 | 值 |
| --- | --- |
| `place` | 上述位置和部分的名称之一 |
| `width`、`height` | 可用空间，以像素为单位 |
| `dark`、`language` | 窗口的外观和语言 |
| `pane`、`session` | 数字或`nil` |
| `agent` | 例如`claude`，或`nil` |
| `status` | `ready`、`working`、`approval`、`blocked`、轮次结束后持续五秒的`completed`、`failed`、`interrupted`、`running`、`exited`、`unavailable`或`unknown` |
| `certain` | 该状态是否由智能体自己报告。否则是GladTerm从屏幕读出的。 |
| `tool` | 正在运行的工具类别，为`command`、`read`、`edit`、`search`、`agent`或`other`，或`nil`。只有对话知道它，而且并非每个智能体都能提供。 |
| `folder`、`branch` | 仅在`tab-content`、`status-content`和`chat-welcome`中提供，未知时为`nil`。见下文。 |
| `time`、`offset` | 自1970年起的秒数，以及换算本地时间需要加上的值。每个事件也带有它们。它们表示Lua被调用的时间。 |
| `refresh` | 如果这次调用是由清单中的`refresh`引起的，则为`true` |

`folder`是对话中智能体的文件夹，其他情况下是标签页工具提示中的文件夹。对于Shell，指针移入其标签页或会话列表列出它时，才会获取当前目录。执行`cd`后，也要等到这时才会更新。只有当某个可见的文件窗格显示同一文件夹或监视那里的仓库时，才知道`branch`，远程终端则从不知道。GladTerm不会为插件去查询这两者。两者都需要[布局](cli.md#permissions-of-agents)权限，该权限也涵盖`terminal list`和`git status`。除非该设置为**允许**（默认值），否则它们是`nil`。`text`节点拒绝控制字符，而文件夹名称可能含有控制字符，因此显示前请检查`folder`。

除此之外，插件永远得不到命令、路径、消息或终端内容。

`on(event)`是可选的。按下按钮时会调用它，参数为`kind = "click"`和按钮的`id`，但不带窗格。之后所有可见位置都会重新绘制。

所有位置和窗格共用一个Lua状态，因此请把属于某个窗格的内容存放在其`ctx.pane`之下。Lua有`math`、`string`、`table`和`utf8`。它没有文件、`require`和`pcall`，也没有模式匹配，因此`string.find`查找的是纯文本。要测量时间，请保存`time`，之后相减。`refresh`调用只在活动窗口中发生，因此不要靠它们计数。

### 事件

在`plugin.toml`中列出插件想要的其他事件，例如`events = ["agent.status", "pane.focused"]`。`click`和`result`无需列出。`event.kind`是事件名称。

| 事件 | 字段 |
| --- | --- |
| `agent.status` | `session`、`agent`、`status`、`previous`。针对每个本地会话，使用`gladterm events`的用词。一轮结束时报告`ready`，绝不会报告`completed`，此时`previous`通常为`working`。服务每秒检查一次，因此可能检测不到持续时间较短的轮次。 |
| `agent.tool` | `session`、`pane`、`agent`和`tool`，工具结束后`tool`为`nil`。仅针对插件可见位置对应的智能体，每个这样的位置发送一次 |
| `command.finished` | `session`和`exit_code`（如果已知）。需要Shell集成 |
| `pane.focused` | `pane`和`session`，对于工具或远程终端，`session`为`nil` |
| `theme.changed` | `dark` |
| `result` | `command`、按钮的`id`（如果有）、`ok`，以及`value`或`error` |

插件只在其某个位置可见时收到事件，`result`除外，它之后也会到达。空位置也算，因此`view`可以在发生事情之前返回`nil`。只有当可见插件需要时，GladTerm才向服务请求`agent.status`和`command.finished`，并且对于`agent.status`，服务每秒检查一次所有会话。对于等待较慢插件处理的同一种类、同一会话的多个事件，只有最新的一个会到达。

`pane.focused`只报告变化，因此开始时拥有焦点的窗格不会被报告。

事件只起通知作用。它们不能阻止或更改任何东西，也不包含命令、路径或文字。唯一的例外是插件自己运行的命令的`value`。

### 已保存状态

插件可以保存一个小的值，例如计数器或用户的选择：

```lua
function on(event)
    if event.id == "add" then saved.set({count = (saved.get() or {count = 0}).count + 1}) end
end
```

`saved.set(value)`接受文本、数字、布尔值或表，转成JSON后最多64 KiB、16层，传入`nil`则删除。表要么是没有空缺的列表，要么以文本为键。`saved.get()`返回最后保存的值或`nil`。两者都在`view`和`on`内部使用。每次未失败的调用之后，GladTerm都会把该值写入一个只有你能读取的文件。它是`~/.local/state/gladterm/plugins/ID.json`或`XDG_STATE_HOME`下的对应文件，在Windows上是`%LOCALAPPDATA%\gladterm\plugins\ID.json`。在文件名中，ID里的大写字母写作`+`加对应的小写字母，因此`Cat`的文件是`+cat.json`。不要在其中保存密码。

该值在更新、安装失败和关闭插件后依然保留。`gladterm plugin remove ID`会删除它。有多个桌面端时，以最后写入的为准。如果文件损坏或无法读取，插件会在使用该值时停止并给出原因，文件保持原样。请修复或删除它，然后选择**重新加载**。自行定义了全局变量`saved`的插件继续使用它自己的那个。

### 运行命令的按钮

用`run`代替`on(event)`的按钮会运行一条[GladTerm命令](commands.md)：

```lua
{kind = "button", text = "Split", run = {"pane split", side = "right"}}
{kind = "button", text = "Read", id = "read", run = {"terminal read", {pane = 3}}}
{kind = "button", text = "Notes", run = {"tab new", {focus = true}, directory = "/home/me/notes"}}
{kind = "button", text = "Review", run = {"agent draft", text = "Review the uncommitted changes."}}
{kind = "button", text = "Monitor", run = {"tab new", {focus = true}, argv = {"top"}}}
```

它的形式与`gladterm.command`相同：名称、需要时带`pane`、`session`、`tab`或`focus`的表，以及按名称传递的参数。参数名称是[参考文档](commands.md)中名称的小写形式，内部连字符写作`_`。`TEXT`是`text`，`--ignore-case`是`ignore_case`，`-- COMMAND ...`是列表`argv`，`PATH ...`是列表`paths`。少数有所不同，例如编辑器或Git命令的`PATH`用`file`。请写绝对路径，因为`~`不起作用。没有目标时，它作用于该位置所在的窗格。工具提示显示完整的命令。当窗口显示终端网格时，它只显示命令名称，其他按钮则只显示插件ID。有内容在等待回答时，插件没有工具提示。屏幕阅读器始终读出完整的命令。

- 只有你自己用鼠标、键盘或屏幕阅读器按下才会运行它。Lua、事件和`gladterm plugin press`都不能。按住的按键只算一次，在松开时计入。在命令出现或变化后0.4秒内的按下不算数，对仍属于你刚离开的窗格的视图按下也不算数。键盘可以到达`toolbar`中的按钮，见上面的位置说明。
- 调用者是插件（`plugin:ID`），而不是你。[智能体权限](cli.md#permissions-of-agents)对它适用：布局操作允许，读取、输入和管理需要询问。它不能写入GladTerm的设置文件夹。
- 即使设置中允许输入，向已有终端输入每次都会询问。询问会显示完整文字和终端。当那里的智能体正在等待批准时，输入会被拒绝。
- 在对话内部按钮中的`agent draft`会把文本放进该对话的消息框，新对话也一样。如果消息框无需滚动就能显示全部文本，它不会询问任何事，因为你在发送前就能看到。这取决于窗格大小和字体。一两个短句通常能放下。含不可见字符的文本会被拒绝。GladTerm从不发送它，也从不替换已有文本。如果文本更长、带有`replace`、针对另一个窗格、有内容在等待回答，或输入设为**拒绝**，它就和其他命令一样处理。要在询问之后发送提示词，请使用`agent message`。
- **始终允许**属于该ID，持续到你更新、删除或开启该插件为止。对早期版本的询问所做的答复不会保存。如果你自己编辑已启用插件的文件，它仍然保留。你也可以在设置中移除它。
- 按钮不能运行`events`、`permission`、`guide`等启动器命令、带密码的命令，或命令清单中未列出的任何命令。一条命令最多1024个字符。
- 如果插件停止，它尚未回答的询问会消失，GladTerm不再等待它的命令。命令已经做过的事保持不变。失败会显示在窗口中，`result`会告知插件。
- 一个插件最多同时有八条正在运行或结果尚未读取的命令。

### 插件可以绘制什么

| `kind` | 字段 |
| --- | --- |
| `row`、`column` | `children`、`gap`（最大64）、`align`（`start`、`center`、`end`） |
| `text` | `text`、`style`（`body`、`heading`、`muted`、`code`）、`color` |
| `image` | `file`、`label`、`width`、`height` |
| `icon` | `file`（SVG）、`label`、`size`（8至96，默认16）、`color` |
| `button` | `id`或`run`，以及`text`或带`label`的`icon`（SVG文件） |
| `copy` | `text` |
| `progress` | `value`，从0到1 |
| `original` | 无。仅用于[插件替换的部分](#replace-a-part-of-the-window) |

`color`为`text`、`muted`、`accent`、`warning`或`error`。图片需要`label`供屏幕阅读器使用。状态为`working`时，动画图片循环播放，否则只播放一次。如果系统要求减少动态效果，它会保持静止。

### 限制

- 一棵树最多有200个部件、8层和16 KiB文字。
- `view`和`on`每秒最多运行十次，只有最新状态有效。所有图片一起推进，每秒最多五次。每一步都会重绘整个窗口，因此动图请使用较少的帧。在非活动窗口中图片静止不动。没有可见位置时，GladTerm不会请求新内容。
- 每次调用的限制与[停靠视图](#add-a-custom-docked-view)相同。此外，一个插件在十秒内最多使用一秒的处理器时间。
- 单个图片文件最大1 MiB，一个插件解码后的全部图片最多16 MiB。单个SVG文件最大64 KiB，全部SVG合计最多256 KiB。
- 任何错误都会使插件停止。设置和面板会显示原因和**重新加载**。GladTerm绝不会自行重新启动它。

插件无法自行发送消息、键入、答复批准请求或运行程序。只有你按下[带命令的按钮](#buttons-that-run-a-command)，并经你许可，它才能这样做。按下插件中的内容不会移动键盘焦点，只是按另一个窗格中的内容时会选中该窗格，与点击该窗格任意位置一样。插件可以绘制看起来像GladTerm询问的内容，但在那里按下什么也不会放行：需要你许可的命令总是会弹出真正的询问。即便如此，也请只安装你信任的插件，因为Lua在桌面端的进程中运行。

`native-ui/tests/run.sh native-ui/tests/plugin_packages.py`测试开关、示例，以及一个在批准请求旁占满所有位置的插件。使用`--work`时，会让插件在智能体于对话中工作期间出错、更改和消失，并且也在两个窗口和两个进程中进行。同一文件夹中的`plugin_parts.py`替换每个部分、在出错后收回它，并检查已保存状态。
