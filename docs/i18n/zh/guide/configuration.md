# 偏好设置

[指南](README.md) · [操作参考](../actions.md) · [扩展指南](../extensions/README.md)

配置保存在`~/.config/gladterm/`中。如果`XDG_CONFIG_HOME`是绝对路径，则保存到`$XDG_CONFIG_HOME/gladterm/`。Windows上的文件夹为`%APPDATA%\gladterm\`。外观、快捷键、主机配置和对话适配器保存在桌面端所在的计算机上。启动脚本则保存在运行终端服务的主机上。

| 设置页面 | 本地存储位置 |
| --- | --- |
| 外观、字体与布局、终端、语言、工具与通知、CLI权限、关于与更新 | `settings.json` |
| 自定义配色方案 | `themes/*.gladtheme.json`、`themes/custom-*.json` |
| 导入的文件图标主题 | `icons/*.gladicons` |
| 键盘快捷键 | `keys.json` |
| 主机 | `hosts.json` |
| 智能体，TUI标签页 | `tui.json` |
| 智能体，ACP标签页 | `acp.json` |
| 插件 | `plugins/` |

代码按钮可以打开当前页面对应的JSON。在键盘快捷键、主机和智能体页面，按**Ctrl+S**验证并保存文件，然后返回表单。按**Esc**放弃对JSON的编辑。切换页面或关闭设置前，请先保存或取消。插件页面的文件夹按钮会在文件管理器中打开已安装的适配器。该页面还为每个[文件夹插件](../worker.md#plugins-in-folders-experimental)提供一个开关。新插件默认关闭。`settings.json`中的`enabled_plugins`列出已开启的文件夹。`plugin_parts`保存你为[窗口的某个部分](../worker.md#replace-a-part-of-the-window)所选的插件。

上次的窗口布局单独保存在`~/.local/state/gladterm/last-window.json`或`XDG_STATE_HOME`目录下。Windows上请查看`%LOCALAPPDATA%\gladterm\`。哪些内容会重新打开，见[工作区指南](workspace.md)。搜索窗口[上次输入的内容](terminal.md#what-search-remembers)保存在同一文件夹的`search.json`中。

### 其他程序作出的更改

编辑器、智能体或脚本更改`settings.json`、`keys.json`、`tui.json`、`acp.json`或正在使用的配色主题时，所有打开的窗口都会立即应用。GladTerm每次需要主机信息时都会读取`hosts.json`。[启动](#startup)下的选项仍从下次启动起生效。服务在处理每条命令时都会从文件中读取[智能体规则](#cli-permissions)。

文件有误时，窗口会继续使用现有值，并在其中一个窗口指出出错的文件和位置。主题丢失或损坏时，会保留当前配色。GladTerm不会覆盖无法读取的`settings.json`或`keys.json`。只有**重置全部**和**重置全部快捷键**才会替换它们。从1.0.0-alpha.1起，旧版GladTerm仍能打开由较新版本写入的`settings.json`。对于不认识的条目，旧版会采用默认值，在启动时列出它们，并在保存时将这些条目保留在文件中。如果启动时根本无法读取文件，就会使用默认值打开窗口，并说明原因。直到你修正文件之前，它既不会检查更新，也不会恢复智能体对话。删除文件要等下次启动才会生效。

这些文件可以是符号链接。在Linux上，链接目标文件发生更改时也会立即生效。在macOS和Windows上，则在设置文件夹下次发生更改时生效。

已经打开的设置窗口会应用外部更改，同时保留其他未保存的编辑。如果你也在窗口中改过同一项设置，那么你的编辑仍然保留，窗口会提示文件已更改，**保存**不会覆盖文件里的外部更改。复制需要保留的内容，再重新打开设置。在“智能体”和“主机”页面上，保存另一页或关闭设置之前，请先保存或放弃你的编辑。如果磁盘上的智能体已经改变，请复制你的编辑内容，重新打开表单后再保存。

## 让智能体帮你修改GladTerm

可以在GladTerm终端中对Claude Code或Codex说，比如“把终端字号调大一些”或“帮我写个启动脚本”。只需[教智能体一次](../cli.md#teach-an-agent)如何使用命令，或让它运行`gladterm guide`即可。

- `gladterm guide TOPIC`输出已安装版本的指南，不需要打开窗口或联网。主题包括`settings`、`shortcuts`、`themes`、`lua`和`plugins`。
- `gladterm settings set font_size=16`验证设置值并保存。GladTerm会[先征求你的同意](#cli-permissions)。智能体如果使用自己的工具编辑这些文件，则遵循其自身的权限规则。
- `gladterm settings export FILE`保存当前设置，但[有一些例外](../cli.md#settings-shortcuts-and-themes)。可用`gladterm settings import FILE`或`gladterm settings reset font_size`恢复。
- `gladterm settings schema`和`gladterm shortcut schema`输出`settings.json`和`keys.json`的JSON Schema。如果你的编辑器需要这两个文件中的`"$schema"`条目，GladTerm会保留它。

GladTerm创建设置文件夹时会添加简短的`AGENTS.md`和`CLAUDE.md`，告诉智能体如何找到这些命令。你可以修改或删除这两个文件，GladTerm不会再次写入。

## 启动

打开**设置→终端→启动**（先按**Ctrl+,**，再按**Ctrl+3**）。用**Ctrl+S**保存更改。

| 选项 | 默认值 | `settings.json`中的键 |
| --- | --- | --- |
| 恢复上次布局 | 开启 | `restore_layout` |
| 继续智能体对话 | 开启 | `resume_agents` |
| 恢复其他窗口 | 关闭 | `restore_windows` |
| 记住窗口大小和位置 | 开启 | `remember_window` |
| 默认显示会话和文件 | 关闭 | `default_sidebar` |

首次启动默认打开一个终端。启用侧栏后，全新启动时还会在左侧打开文件和会话视图，并选中文件视图。[恢复的布局](workspace.md#restore-a-window)优先。窗口的大小和位置等信息也包括是否处于最大化状态。在Wayland上，窗口位置由合成器决定。

启用**恢复上次布局**后，**继续智能体对话**才有效。服务或计算机重启后，显示已保存的智能体窗格时，智能体会[继续对话](../agents.md#continuing-after-a-restart)。

如果希望每次都全新启动，可以关闭布局恢复。仍可记住窗口大小。两项恢复选项均关闭时，关闭主窗口会删除已保存的状态。如果同时开启**恢复上次布局**和**恢复其他窗口**，主窗口也会保存同一进程中仍打开的其他本地窗口。先关闭不想保存的额外窗口。通过`gladterm open`或“New terminal window”启动的独立进程会将自身窗口排除在保存的布局之外。

**恢复默认布局**会先询问确认，然后立即把当前窗口恢复为一个终端及可选的侧栏。它会尽可能保留活动终端。其他会话继续运行，可从**会话**重新打开。请先保存其他标签页中的编辑器改动和草稿。重置布局不会改变偏好设置。

## 关闭

在**设置→终端→关闭**中，分别选择**关闭标签页或窗格时**和**关闭窗口时**的处理方式。默认均为**每次询问**。在询问中，按**回车**保持会话运行，按**Esc**取消。**记住我的选择**会仅将这次决定用于今后同类型的关闭操作。

| 设置 | JSON键 | 值 |
| --- | --- | --- |
| 关闭标签页或窗格时 | `close_tab` | `"ask"`、`"keep"`、`"end"` |
| 关闭窗口时 | `close_window` | `"ask"`、`"keep"`、`"end"` |
| 自动结束会话前先确认 | `confirm_running` | `true`（默认）、`false` |

**保持会话运行**会分离相关视图，可从[会话窗格](workspace.md#reattach-and-restore)重新连接。**结束会话**会停止程序，并为所有用户删除这些终端的历史记录。关闭标签页或窗格仅影响其控制的正在运行的会话。选择**显示会话**或按会话快捷键（通常为**Ctrl+Shift+O**）可取消关闭并检查列表。

关闭最后一个本地工作区时，即使窗口为空，询问也会列出没有标签页的本地运行中会话。如果同时出现两组会话，取消选中**同时结束没有标签页的会话**可只结束当前窗口内的会话。红色按钮上的数量随之更新。已保存的**保持会话运行**会跳过询问；已保存的**结束会话**仍需确认，才会结束无标签页的会话。此选择不包括已结束的会话、只读标签页、由其他客户端控制的会话或转发套接字上已分离的会话。

采用**每次询问**时，关闭询问会列出可能仍有程序运行的会话。红色按钮会立即结束所有受影响的会话。例如，**结束5个会话**会结束全部五个会话，即使警告只列出了两个。请先保存工作。

服务会检查交互式Shell是否处于空闲状态，并查找子进程，包括后台作业。列表显示前台程序，后台作业的前台程序可能是Shell。**状态未知**表示服务无法识别程序。

如果默认设置为**结束会话**，且任何受影响的会话可能仍在忙碌，GladTerm会询问一次，默认选中**取消**。已确认空闲的Shell直接关闭，不再询问。如果没有[命令标记](../startup.md#marks-of-prompts-and-commands)，Linux或macOS上的Shell自己在等待输入时（例如在`read`中）也算作空闲。关闭**自动结束会话前先确认**后，自动关闭时会跳过此保护。

## 通知

| 设置 | JSON键 | 值 |
| --- | --- | --- |
| 弹出通知 | `popup_notifications` | `true`（默认）、`false` |
| 在桌面上显示智能体的请求 | `notification_request` | `false`（默认）、`true` |
| 声音 | `notification_sound` | `"marimba"`（默认）、`"chime"`、`"drop"`、`"glass"`、`"pluck"`、`"off"`，或WAV、MP3、OGG、FLAC、AIFF文件的绝对路径 |
| 在应用图标上显示数量 | `notification_badge` | `true`（默认）、`false`。仅在Linux上有效。 |

详见[桌面通知和声音](workspace.md#desktop-notifications-and-sound)。`python3 scripts/notification_sounds.py`用于生成内置提示音。

## CLI权限

**设置→CLI权限**决定已识别的智能体可通过[命令行](../cli.md#permissions-of-agents)执行哪些操作。你自己的命令不受影响，但任何人都不能向等待审批的智能体所在终端输入内容。

| 设置 | JSON键 | 值 |
| --- | --- | --- |
| 整理标签页和窗格 | `agent_layout` | `"allow"`（默认）、`"ask"`、`"deny"` |
| 读取其他终端 | `agent_read` | `"ask"`（默认）、`"allow"`、`"deny"` |
| 向终端输入并启动程序 | `agent_input` | `"ask"`（默认）、`"allow"`、`"deny"` |
| 更改设置并结束会话 | `agent_manage` | `"ask"`（默认）、`"allow"`、`"deny"` |
| 始终允许的权限 | `agent_permissions` | 由`{"agent": NAME, "level": LEVEL}`组成的列表 |

文件中某条规则的值不被识别时，服务会拒绝该级别的操作，保留其余规则。如果服务无法读取文件，则拒绝所有级别的操作。**始终允许的权限**列出你在询问中选择过**始终允许**的智能体。选择**移除**后保存，即可撤回权限，对正在运行的智能体同样有效。智能体本就可以无需询问而读取自己的终端。只在会话期间有效的授权不在此列表中。`gladterm permission list`会连同所属会话一起列出它们，`gladterm permission revoke`可撤回它们。这些规则可防止误操作，但以你的用户身份运行的程序可以绕过这些限制。[命令行指南](../cli.md#permissions-of-agents)介绍了询问机制和限制。

## 智能体

打开**设置→智能体**来选择加号菜单（**+**）中显示哪些智能体及其启动方式。**TUI**标签页包含在终端中打开的程序。**ACP**标签页包含用于[通过ACP打开对话视图](../acp-agents.md#custom-acp-launchers)的命令。见[选择和更改智能体](../agents.md#choose-and-change-agents)。

`tui.json`和`acp.json`都是列表，包含相同的字段。内置智能体的条目只需要`id`和与内置设置不同的部分，其他字段会随GladTerm后续版本更新。你自行添加的条目还需要`name`和`program`。

```json
[
  { "id": "claude", "args": ["--model", "opus"] },
  { "id": "gemini", "off": true },
  { "id": "my-agent", "name": "My Agent", "program": "my-agent", "args": ["--fast"], "svg": "" }
]
```

## 语言

在设置中按**Ctrl+6**打开**语言**。选择[界面语言](../languages.md)，使用**CJK字形**预览或覆盖默认的地区字形。启用**使用中文引号和省略号**后，无论所在地区如何，输入框中的中文标点都采用相应间距。用**Ctrl+S**保存。当前窗口无需重启Shell即可切换语言。

## 外观和滚动

点击标志或使用快捷键（**Ctrl+,**）打开设置。你可以独立于终端移动和调整此窗口的大小。**Ctrl+Tab**和**Ctrl+Shift+Tab**可循环切换设置页。**Ctrl+1**至**Ctrl+9**依次跳转到外观、字体与布局、终端、对话模式、智能体、语言、主机、插件和键盘快捷键。**Ctrl+0**打开搜索。工具与通知、CLI权限和关于与更新没有数字快捷键。切换页面会保留编辑内容。除键盘快捷键外，每页均可用**Tab**和**Shift+Tab**在各控件间移动，用左右方向键（**←/→**）改值，用**回车**或**空格**按动按钮。在智能体页面，按**Alt+1**和**Alt+2**可打开TUI和ACP标签页。智能体列表是一个焦点位置，在其中可用上下方向键（**↑/↓**）选择智能体，按**回车**打开。下一个焦点位置是该智能体的开关。详情参见[外观](../theme.md)。

- 在[外观](../theme.md)中分别选择**颜色模式**（Alt+4）、**配色方案**（Alt+1）、**终端主题**（Alt+7）和**编辑器主题**（Alt+6）。**始终使用配色方案背景**使终端和编辑器窗格都使用窗口背景。[离线比较配色组合](../color-study.html)。**编辑颜色**（Alt+8）可[导入和导出](../theme.md#save-and-exchange-colors)VS Code、Zed、iTerm2、Ghostty等应用的主题。**文件图标主题**可更改文件和编辑器中的图标，并[导入VS Code图标扩展](../theme.md#file-icon-themes)。**背景不透明度**和**背景模糊**（Alt+5）可以让桌面透过窗口显示。
- **搜索**（Ctrl+0）让你[管理本地文件索引](index.md)、排除文件夹和启用自动更新。**重置**（Alt+R）清除搜索窗口[上次输入的内容和筛选条件](terminal.md#what-search-remembers)。更改立即生效。
- **工具与通知**提供[弹窗、提示音和应用图标上的通知计数](workspace.md#desktop-notifications-and-sound)设置。下方可以设置[截图](terminal.md#save-a-screenshot)的保存文件夹。
- **关于与更新**显示安装的版本，并提供主页、文档和GitHub仓库的链接。选中版本号即可在浏览器中打开发行页面。**NOTICE.md**列出随附的第三方软件，**FFmpeg**打开随附FFmpeg的许可证。**检查更新**控制是否[每日检查新版本](README.md#update-notices)，点击**立即检查**可立即查询。JSON键为`check_updates`（布尔值，默认开启）。**重启窗口**和**重启服务**用于[启动已安装的版本](README.md#restart-after-an-update)。正在运行的服务与已安装的版本不同时，会显示提示。
- 在**终端**（Ctrl+3）中调整**滚轮行数**，也可以启用**右键复制或粘贴**。**Shift+right-click**可打开菜单。
- 终端页面中的**插件条高度**设置终端下方留给[插件](../worker.md#plugins-in-folders-experimental)的空间。JSON键是`plugin_strip_height`（24至96像素，默认48）。
- 在终端页面选择**光标形状**。使用**实心方块**时，光标下方的字符会以终端背景色绘制。使用**空心方块**和**竖线**时，字符本身不变。程序可以覆盖光标形状或隐藏光标。**总是闪烁**默认关闭，只影响有焦点的终端。对应的JSON键为`cursor_shape`（`solid_block`、`hollow_block`或`vertical_bar`）和`always_blink`（布尔值）。
- 终端页面中的**终端引擎**决定由libghostty还是Alacritty解释程序输出。新会话会使用新选项，运行中的会话则保留原来的引擎。程序显示异常时，可尝试另一引擎，并比较[两者的差异](../vt.md#protocol-and-platform-limits)。`gladterm terminal get`会显示会话使用的引擎。此设置也适用于`gladterm open`、`gladterm run`和`gladterm terminal new`启动的会话，以及服务重启后恢复的会话。JSON键为`terminal_engine`（`"libghostty"`为默认值，或`"alacritty"`）。
- 在**外观**中关闭**滚动条**可隐藏整个窗口的滚动条。鼠标滚轮仍可用。
- 外观页面中的**终端文字对比度**也可以调亮或调暗[难以辨认的终端文字](../theme.md#terminal-text-contrast)。JSON键为`minimum_contrast`（`"off"`、`"3"`、`"4.5"`或`"7"`，默认为`"4.5"`）。
- 在[字体与布局](../theme.md#fonts--layout)中用**Alt+1**至**Alt+8**选择字体用途，设置字体、两款备用字体、**字号（px）**、**连字**。为**终端**选择等宽字体。**文本编辑器自动换行**开关控制文本文件和设置JSON编辑器的自动换行。对话视图默认采用**全宽**。选择**阅读宽度**可使用较窄的阅读栏。你的消息在右侧，回复在左侧。**消息排在同一侧**把两者都放在左侧。JSON键是`chat_one_side`（布尔值，默认关闭）。

**重置**仅影响当前页面。在语言页会恢复系统语言和自动字形选择。**保存**或**Ctrl+S**将外观、字体与布局、终端、语言、工具与通知、CLI权限和关于与更新的共享设置应用于所有窗口。**取消**会立即放弃你的更改。如果用其他方式关闭设置，例如按**Esc**，GladTerm会询问如何处理尚未保存的更改。**保存**或**回车**会保存更改，**放弃**会丢弃更改，**取消**或**Esc**会返回表单。更改终端字体或字号会重置当前窗口各终端网格的缩放比例。

选择设置侧栏底部的**重置全部**或按**Alt+Shift+R**。确认后会恢复所有偏好设置和快捷键，丢弃未保存的编辑，但保留主机、修改过和自定义的智能体、已安装的插件及会话。[文件夹插件](../worker.md#plugins-in-folders-experimental)会被关闭，之后可以重新开启。对话框默认选中**取消**。按**Esc**取消，或按**Tab**后再按**回车**确认。

按**Ctrl+F**并在侧栏输入文字，可以按标签、描述或关键词筛选所有页面。可以使用英语或当前界面语言。按**回车**或点击放大镜即可跳到最匹配的结果。清除查询可返回分组布局。信息按钮（**Alt+I**）可显示说明。它旁边的按钮（**Alt+S**）打开当前页面的JSON文件，在**插件**页面则打开文件夹。**搜索**页面没有这个按钮。

### 编辑settings.json

在外观、字体与布局、终端、语言、工具与通知、CLI权限或关于与更新中，点击代码按钮可以用纯JSON编辑同一份草稿。再点击一次即可在表单中预览修改。按**Ctrl+S**验证并保存草稿。在文本编辑器中按**Esc**会放弃文本改动，返回表单。

要增大草稿字号并让对话视图使用全宽，请在`settings.json`中设置以下字段。

```json
{
  "chat_size": 16,
  "composer_size": 18,
  "full_width": true
}
```

未指定字段使用默认值。有关字体、字号和配色方案的设置，可参考[设置文件示例](../theme.md#edit-the-file-by-hand)。

## 键盘快捷键

按**Ctrl+Alt+K**，搜索操作，例如`pane.balance`。用方向键（**↑**、**↓**）选择操作，按**回车**，再输入包含**Ctrl**或**Alt**的组合键。更改会立即保存。一项操作可有多个快捷键。对话框列出各个快捷键，之后有一个用于添加新快捷键的加号。输入的组合键会替换高亮的快捷键。用方向键（**←**、**→**）或点击可选择其他快捷键或加号。按**Delete**清除高亮的快捷键，按**Backspace**恢复默认值，点击**取消**或按**Esc**结束录入。菜单和按钮会显示第一个快捷键。拖动对话框上边缘可查看下方列表。请先清除其他操作上冲突的快捷键。如果你使用了某项操作的默认快捷键，该操作所在的行会显示现在使用它的操作名称。避免使用Shell、编辑器或桌面已经占用的快捷键。Esc、F5、F6、Ctrl+Shift+E以及不含Shift的Alt数字键组合（1至9）均为保留快捷键。

无论主窗口中的焦点在哪里，按**Ctrl+Alt+G**都可移至[智能体的权限询问](../cli.md#permissions-of-agents)。即使你改用其他快捷键，按键也绝不会发送给程序。在通过ACP连接的对话视图中，则跳到该智能体的授权请求。键盘焦点初始位于**拒绝**。用方向键和**Tab**切换，按**PageUp**和**PageDown**滚动请求，用**回车**或**空格**按动标记的按钮，按**Esc**返回消息编辑框。

在终端或对话视图中，按下当前无法执行的快捷键时，底栏会显示原因。**Ctrl+Shift+Z**等默认快捷键不会传递给运行中的程序。如果程序本身也使用这些按键，它们就会传给程序，包括滚动、字体和折叠的快捷键、方向键和翻页键，以及大多数不含**Shift**的自定义快捷键。

要恢复全部快捷键，可点击左下角的**重置全部快捷键**或按**Alt+R**。对话框默认选中**取消**。按**Tab**后再按**回车**确认，或按**Esc**取消。确认后清除`keys.json`中的所有覆盖设置，包括被筛选掉或无效的条目。外观、字体及其他偏好设置不变。

在搜索窗口中，按**Ctrl+Tab**循环切换**终端**、**文件**、**AI对话**、**命令**和**帮助**。按**Ctrl+Shift+Tab**反向切换。

如需更改这些搜索的快捷键，请查找整个搜索窗口的`terminal.search_window`、当前终端或对话的`terminal.find`、文件的`file.search`，以及已保存AI对话的`history.search`。按**Ctrl+Shift+P**直接打开命令搜索。选中灰显的行，可在底栏查看尚未满足的条件。例如，先拆分窗格，再执行**均分窗格**。

如需手动配置，在`keys.json`中使用[操作ID](../actions.md)。自定义快捷键会替换该操作的整套默认快捷键。要指定多个快捷键，使用列表。空字符串或空列表会清除绑定。省略该条目则会恢复默认。已打开的窗口立即应用手动更改。如果某个条目无法使用，就保留当前的快捷键并指出该条目。

如果另一项操作默认使用了同一个快捷键，会优先采用你的设置。另一项操作保留其余默认快捷键。GladTerm会跳过未知操作、无效快捷键或重复使用的快捷键，在命令面板底部提示一次，并让该操作保留其他快捷键或默认快捷键。在你修改该操作之前，条目会继续保留在文件中。如果文件不是有效的JSON，所有操作都会使用默认值；你可先修正文件或选择**重置全部快捷键**，再保存新的快捷键。

```json
{
  "pane.balance": "ctrl-alt-b",
  "tab.new": ["ctrl-shift-t", "ctrl-alt-n"],
  "tab.move_left": "ctrl-alt-shift-left",
  "tab.move_right": "ctrl-alt-shift-right",
  "pane.zoom": ""
}
```

## 窗口自动化

有关与已打开的桌面端交互的脚本，见[CLI和Lua](../cli.md#trusted-lua-scripts)。[窗口启动钩子](../cli.md#on-startup)处理初始布局。使用下文每个会话的钩子设置环境和启动参数。

## 会话启动时会执行什么

主机每次启动新终端（包括分屏和分离的会话）时，都会从`startup.lua`读取一次受信任的[Lua启动脚本](../extensions/startup.md)。重新连接会话和切换视图不会影响正在运行的程序。例如，可在服务用户的`startup.lua`中保存下面这行代码。

```lua
env.EDITOR = "vim"
```

打开新Shell并运行`printenv EDITOR`。Shell启动文件可以在之后覆盖该值。无需重启服务，即可通过编辑或移走Lua文件来改变之后的启动行为。脚本拥有你账号的权限。

如果要运行编译好的启动程序，请在**服务**环境中将`GLADTERM_STARTUP_EXEC`设为该程序的绝对路径。它优先于Lua。在启动服务时使用`GLADTERM_NO_STARTUP=1`可禁用两种启动方式。要在其他终端运行期间试验，请使用[独立的服务](README.md#isolate-a-development-build)。
