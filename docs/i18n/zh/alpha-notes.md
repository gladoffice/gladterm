# GladTerm v1.0.0-alpha.1（alpha版）

GladTerm是一款终端，适合同时打开多个Shell和编程智能体的人。关闭窗口后，程序仍会运行；在终端旁边就能浏览文件、使用编辑器和Git，还能在对话视图中与Claude Code、Codex等智能体交谈。这是首个公开的alpha版本，优先面向Linux。请保留另一款已安装的终端。

- **Linux（x64和ARM64）**：运行`curl -fsSL https://gladterm.com/install.sh | sh`，或[选择安装包](linux-release.md#choose-a-package)。需要glibc 2.39或更高版本，例如Ubuntu 24.04提供的版本。
- **macOS 11或更高版本**：这是早期预览版，几乎未经测试。[打开适合你处理器的磁盘映像](macos.md#install)。应用未经公证，macOS会阻止首次启动，直到你[允许打开](macos.md#open-an-application-that-is-not-notarized)。
- **Windows 11（x64和ARM64）**：这是早期预览版，几乎未经测试。[运行安装程序或解压ZIP](windows.md#choose-a-package)。程序未签名，SmartScreen会[发出警告](windows.md#open-an-unsigned-installer)，智能应用控制也可能阻止运行。
- **从dev.8或更早版本升级**？请先阅读[升级之前](#before-you-upgrade)。

本版新增：

- Claude Code、Codex等智能体可以在重启后[继续之前的对话](agents.md#continuing-after-a-restart)。
- 可以用[命令](cli.md)控制窗口、终端、文件和智能体。智能体使用其中大多数命令前，GladTerm会询问你。
- 终端可以[显示图片](guide/terminal.md#show-pictures)，在tmux中也可以。
- 文件视图支持[图标和详细信息](guide/workspace.md#icons-list-and-details)，可以[解压和压缩文件](guide/workspace.md#extract-and-compress-archives)。编辑器可以[裁剪和标注图片](guide/workspace.md#edit-a-picture)，也能播放[音频](guide/workspace.md#play-a-sound-file)和[视频](guide/workspace.md#play-a-video)。
- 可以从VS Code、iTerm2、Kitty以及另外八款应用导入[主题](theme.md#save-and-exchange-colors)。

安装前请先[验证下载文件](linux-release.md#verify-the-download)。更早的版本见[预览版历史](preview-history.md)。

## 升级之前

安装新文件不会改变已打开的窗口或正在运行的服务。两者各自在重启前都会继续使用旧版本。

1. 保存工作，关闭GladTerm窗口并选择**保持运行**。
2. 将`~/.config/gladterm`和`~/.local/state/gladterm`备份到只有你能访问的位置。回退版本时会用到这些副本。
3. [安装新版本](guide/README.md#update-or-uninstall)并打开GladTerm。之前的布局和仍在运行的会话会恢复。dev.8及更早版本的窗口没有**重启窗口**功能，`gladterm restart window`也无法重启它们。
4. 等终端中的程序完成后，选择**设置→关于与更新→重启服务**。**这会结束所有终端并删除各自的历史记录**。GladTerm会列出受影响的会话，并等待你确认。随后，原布局会以新的Shell重新打开；切换到智能体的标签页时，它会接着此前保存的对话继续。

在完成第4步之前，下列功能不可用或不完整：新的图片和通知功能、普通Shell中智能体的状态、大部分终端和智能体命令，以及智能体执行操作前的授权询问。

### 哪些操作有变化

- **颜色**。默认配色方案已由经典黑改为石墨灰。如果你从未保存过设置，就会看到新方案。要换回原来的配色，请在**设置→外观**中选择**经典黑**。
- **终端引擎**。新会话改用[libghostty](vt.md)而非Alacritty来解释程序输出。我们的测试中，libghostty的内存用量约为之前的一半。如果某个程序显示异常，在**设置→终端→终端引擎**中选择**Alacritty**，再打开新会话。已运行的会话继续使用原引擎。
- **设置**。设置页重新排序后，多数页面的编号也变了。**Ctrl+2**打开字体与布局，**Ctrl+3**打开终端，**Ctrl+5**打开语言。“工具”和“通知”合并为[一页](guide/configuration.md#appearance-and-scrolling)；终端页则按主题分节。设置文件没有变化。
- **按键**。**Ctrl+Shift+N**打开窗口，**Ctrl+Alt+Shift+T**重新打开标签页，**Ctrl+Alt+Shift+N**和**Ctrl+Alt+Shift+P**分别打开加号菜单（**+**）和**新建窗格**菜单，**Ctrl+Alt+G**跳到智能体的询问，**Ctrl+Alt+J**把焦点移到按钮上。终端中的程序不再收到这些按键。可在[键盘快捷键](guide/configuration.md#keyboard-shortcuts)中修改。
- **加号菜单中的智能体**。点击Antigravity、OpenCode等已识别的智能体，现在会启动其终端程序，而不再通过ACP新建对话。OpenCode以及Linux上的Antigravity还会在对话视图中显示同一段对话。要用ACP，请右键点击。
- **移除的启动方式**。**JSON**、**SDK**、**RPC**按钮以及`gladterm run claude --headless`、`gladterm run claude --sdk`、`gladterm run codex --headless`命令均已移除。启动Claude Code或Codex后，按**F6**即可打开对话视图。
- **搜索**。搜索会在独立窗口中打开。终端搜索不区分大小写，且只搜索当前终端。原来**Alt+1**至**Alt+4**对应的四种搜索范围已移除。各分区会[记住上次的输入和筛选条件](guide/terminal.md#what-search-remembers)。按**Alt+A**搜索全部会话，按**Alt+C**区分大小写。
- **智能体自动继续对话**。重启后，打开已保存的智能体标签页，GladTerm就会重新启动该智能体，但不会发送消息。可在**设置→终端→启动**中关闭此功能。
- **为已保存的对话建立索引**。搜索**AI对话**时，GladTerm会在状态目录中保留你发出的消息和收到的回复的未加密副本。它不会离开本机，你也可以[将其删除](agents.md#the-local-index-of-conversations)。
- **每天向GitHub查询一次**，了解是否发布了新版本。可在**设置→关于与更新**中关闭。
- **文件**。单击即可预览文件，键盘焦点仍留在文件视图内。拖动以移动文件时会先询问。
- **编辑器**。新的编辑器现在在左侧停靠栏中打开，位于文件视图和终端之间，而不是右侧停靠栏。已保存的布局保持原有位置。新建的左侧停靠栏更窄：除了只放Git的情况外，各种工具的宽度均为220像素。双击它的分隔线即可应用新宽度。
- **窗口**。如果还有其他窗口开着，关掉当前窗口最后的标签页和停靠栏后，窗口也会随之关闭。
- 命令行用不同的**退出码**区分错误。截至dev.8，当时已有的命令一律用1表示错误。所有退出码见[此表](cli.md)。
  - **4**：结果未知，因为`open`、`run`、`codex`、`claude`、`close`、`stop`或`cli`的回复丢失。重试命令前请先检查。
  - **3**：目标不存在，例如找不到会话或文件夹。
  - **6**：参数有误。现在只用一行指出哪个词不对，不再显示整份帮助。
  - **1**：其他所有失败情况。`cli`、`lua`和`actions`的错误仍然返回1，只有`cli`的回复丢失时例外。
  - 更新前启动的服务还会对文件夹不存在的情况返回1，直到服务重启。

### 回退到dev.8

**如果alpha.1保存过任何设置，dev.8就无法打开窗口**。包括在设置中作过更改、在文件视图中换过显示方式，或勾选过**记住我的选择**。先停止服务并[安装旧版本](linux-release.md#remove-or-roll-back)，再恢复`~/.config/gladterm`的备份。如果没有备份，请将文件移到别处，dev.8便会使用默认设置启动：

```sh
mv ~/.config/gladterm/settings.json "$(mktemp -d ~/.config/gladterm/settings-newer.XXXXXX)/"
```

dev.8也会忽略一项操作绑定了多个快捷键的设置。Claude Code和Codex自行保存的对话不受影响。

## alpha.1有哪些更新

### 终端和窗口

- **在终端中查看图片**。GladTerm现在支持[SIXEL、Kitty协议的动画和Unicode占位符](guide/terminal.md#show-pictures)，因此在tmux中也能显示图片。每个终端可显示的图片数量和大小都有限制。
- **边框和方块不再有缝隙**。GladTerm现在[自行绘制](guide/terminal.md)圆角框、双线框、混合线框、阴影、斜线、象限符号、盲文和提示符分段。在任何字号和缩放比例下，它们都能填满单元格；保存的截图和对话视图的状态行也是如此。
- **为标签页着色、创建副本和重新打开**。右键点击标签页可以[设置颜色](guide/workspace.md#arrange-tabs-and-panes)或[创建副本](guide/workspace.md#duplicate-a-tab)。按**Ctrl+Alt+Shift+T**可[重新打开最近关闭的标签页](guide/workspace.md#reopen-a-closed-tab)，不会重新执行命令。
- **一个操作可绑定多个快捷键**。[键盘快捷键](guide/configuration.md#keyboard-shortcuts)会列出一项操作的全部按键，可逐个添加或移除。加号菜单（**+**）、**新建窗格**菜单、粘贴前检查和对话框均可不用鼠标操作。
- **用键盘操作按钮**。按**Ctrl+Alt+J**把焦点移到[窗口顶部的按钮](guide/workspace.md#press-buttons-with-the-keyboard)，再按一次移到窗格中的按钮。用Tab和方向键移动，按**回车**触发按钮，按**Esc**返回。
- **提示符标记**。新建的Bash和Zsh标签页，以及[Windows上的PowerShell](windows.md#shells)，会[标记提示符和命令](startup.md#marks-of-prompts-and-commands)。按**Ctrl+Shift+Up**可跳到上一个提示符，`gladterm terminal run`也能据此获取退出码。不会改动你的Shell配置文件。可在**设置→终端**中关闭Bash和Zsh的这个功能。
- **使用屏幕阅读器**。终端、对话、输入框和菜单现在会[向屏幕阅读器提供说明](guide/terminal.md#use-a-screen-reader)。自动化测试仅覆盖Linux，使用的是Orca所用的接口。尚未有人在实际桌面上用Orca试过。
- **程序通知**。程序可发送[OSC 99通知](guide/workspace.md#notifications-from-programs)，也可以使用[像素级鼠标坐标](vt.md#mode-1016-and-osc-99)。
- **工具标签页显示图标**。文件、编辑器、Git和会话的标签页改为显示图标，因此窄停靠栏里也能容纳更多标签页。悬停可查看名称。插件视图仍显示名称。
- **独立的搜索窗口**。终端、文件、AI对话、命令和帮助的搜索集中在一个窗口里，你可以把它移到一旁。搜索终端输出时，各终端会高亮所有匹配项。用同一个列表选择[要搜索的会话](guide/terminal.md#choose-sessions)。跳到匹配项后，搜索窗口不会关闭。
- **程序重绘画面时也能粘贴**。以前Claude Code工作时，粘贴操作经常被拒绝。现在粘贴的内容和你敲的按键都会按顺序送达。
- **用Ctrl+V粘贴图片**。打开**按Ctrl+V粘贴**后，如果剪贴板只有一张图片，GladTerm会把Ctrl+V发送给程序，Claude Code就能把图片作为附件。
- **查看新版本通知**。GladTerm每天向GitHub查询一次最新版本，有新版时会在标题栏显示图标。点击图标可查看发行说明和更新步骤。GladTerm不会下载或安装更新。请求中不包含当前版本或任何标识符，但和其他网络请求一样，GitHub能看到你的IP地址。可在**设置→关于与更新**中关闭[更新检查](guide/README.md#update-notices)。
- 自行绘制窗框的窗口现在有一圈细边框。焦点在停靠栏的文件、Git或编辑器中时，也可以用快捷键（**Ctrl+,**）打开设置。
- **按Ctrl+Shift+N打开窗口**（macOS上用Command+N）。新窗口会在上次活动终端所在的文件夹中启动Shell。在文件视图中，Ctrl+Shift+N则是新建文件夹。
- **更严格地处理不受信任的内容**。GladTerm会限制由终端输出、图片和导入文件引发的处理量和内存占用。在文件、编辑器和Git视图中，改变文字方向的不可见字符会显示为小标记。复制和保存时仍保留原始文字。
- 当程序只滚动部分屏幕时，**你回滚查看的历史输出会留在原处**。
- **高输出量的终端不再拖累其他终端**。某个终端即使不断输出大量内容，也不会让其他终端停顿。此项修复需要重启服务才生效。
- **拖入文件即可打开**。从文件管理器把文件拖到某个窗口，即可[在编辑器中打开](guide/workspace.md#browse-local-folders)。高亮区域指明放置位置，与拖动标签页时相同：拖到窗格边缘创建分屏，拖到中央加入视图栈，也可拖成新标签页或新窗口。文件夹会在文件视图中打开。不会向终端发送任何内容。
- **将文件拖到其他程序**。把单个条目或选中的多个条目拖出窗口，例如拖到[浏览器的上传框](guide/workspace.md#browse-local-folders)、聊天窗口或文件管理器。另一程序收到的是副本，原文件仍在原处。
- **截图更清晰**。在HiDPI屏幕上，终端、文件和差异视图的截图现在和窗口中的显示一样清晰。图片特别高时会采用较小的缩放比例。
- **用任意程序编辑设置文件**。改动`settings.json`、`keys.json`、`tui.json`、`acp.json`或配色主题后，所有窗口都会立即应用更改。如果文件有误，则继续使用原有值，并[指出错误的位置](guide/configuration.md#changes-from-other-programs)。
- **更新后重启**。从本版起，通过**设置→关于与更新**或运行`gladterm restart window`、`gladterm restart service`即可启动刚安装的版本。窗口会连同正在运行的会话一起恢复。服务会先列出将被结束的内容，等你确认。详情见[重启后保留的内容](guide/README.md#restart-after-an-update)。
- **所有工具都能使用窗口快捷键**。焦点在文件、编辑器或Git中时，新建标签页、命令面板、帮助等快捷键不再失效。**Ctrl+Shift+W**会关闭你当前使用的工具。
- **设置文件损坏也能打开GladTerm**。从本版起，窗口会使用默认设置打开，并告诉你哪里出了问题。保存前，设置文件保持原样。来自更高版本的设置会保留。
- **安全拔掉显示器**。在使用Wayland的GNOME上，将最大化窗口还原为原有大小时，它不再跑到已经拔掉的显示器上。
- **自动关闭空窗口**。还有其他窗口开着时，如果最后一个标签页和停靠栏已关闭或移出，空窗口就会关闭。最后一个窗口会保留。
- **其他修复**。已打开的对话视图会跟随新的界面语言。指针离开窗口后，按钮不再保持高亮。会话列表重新加载较慢时，可用**Esc**取消。

### 智能体和会话

- **重启后继续智能体对话**。服务停止或计算机重启时，终端会话仍会结束。但当你重新打开主窗口并切换到Claude Code、Codex、带对话视图的OpenCode或受支持的ACP智能体标签页时，GladTerm会在保存的文件夹内运行智能体自己的继续对话命令。从加号菜单（**+**）启动的Pi等已知智能体可以报告自己的命令。GladTerm只保存对话ID、文件夹及报告的命令，不保存消息或回复，也绝不会主动发送消息。详见[哪些内容可以恢复](agents.md#continuing-after-a-restart)。
- **查看普通Shell中启动的智能体状态**。即使不用GladTerm的启动器，会话视图和通知现在也能显示22种智能体是在工作、等待你答复，还是已就绪。状态是根据屏幕内容推断的，可能判断错误，也可能一直显示**未知**。GladTerm不会据此发送消息或批准任何请求。用`gladterm explain ID`可查看判断依据，你也可以[添加自己的规则](agents.md#status-of-agents-without-events)。脚本可用[`gladterm wait`](cli.md#wait-for-a-status)等待指定状态。
- **了解智能体何时在等你**。标题栏的新按钮**通知**显示[未读通知的数量](guide/workspace.md#read-notifications)，即使会话视图已关闭也一样。原先图标上的小圆点已移除。Codex提出问题时现在也会生成通知。列表只保留每个会话的最新一条。原来的收件箱变成了这个按钮下的列表。悬停即可查看；点击或按**Ctrl+Shift+M**可用键盘操作。点击通知或切换到其会话后，通知就会从列表中移除。选**全部清空**可清空列表。
- **做别的事时也能看到或听到提醒**。其他程序在前台时，会话中发生的事情也会显示在[桌面上](guide/workspace.md#desktop-notifications-and-sound)。没有在看相应终端时，还会听到短促的提示音。在**设置→工具与通知**中可关闭弹窗或提示音、更换声音；Linux上还可隐藏应用图标上的数字。
- **在智能体自己的界面中启动**。对于[GladTerm识别的22种智能体](agents.md#status-of-agents-without-events)，如Antigravity、OpenCode和Gemini CLI，在加号菜单（**+**）中点击智能体，现在会启动它原有的终端程序。右键点击智能体并选择**ACP**项，则在对话视图中打开一段单独的对话。没有可识别终端程序的智能体仍在对话视图中打开。
- **选择加号菜单中的智能体**。**设置→智能体**取代了原先的ACP页。这里会列出已安装的智能体，可隐藏不用的智能体，并设置[终端程序的参数](agents.md#choose-and-change-agents)，例如为Claude Code指定`--model opus`。同一程序也可添加多个条目。原有的`acp.json`仍然有效。
- **按文件夹查找会话**。会话列表在编号旁显示当前文件夹的完整路径，在下方显示状态和进程ID。通知也以类似方式显示图标、编号、时间、状态和路径。按**G**可[按项目分组](guide/workspace.md#how-groups-work)，再搜索项目。询问、菜单和通知现在都会用名称、编号和文件夹标明会话。指针停在标签页上可查看文件夹，停在图标上可查看智能体名称。服务重启前，显示的文件夹仍是会话的启动目录。
- **标签页标出智能体名称**。在Shell中启动智能体后，标签页会显示其名称和图标。活动标签页会为标题留足空间。
- **按智能体排序或分组**。[会话](guide/workspace.md#filter-and-sort)支持按**Category & Agent**（类别和智能体）排序或分组，终端排在前面。
- **对话视图随时接收新消息**。在Codex中按**Esc**或一轮交互失败后，对话视图仍会接收下一条消息。它还会显示错误、计划、审查结果，以及开始压缩上下文的提示。
- **对话视图跟随Claude Code**。运行`/resume`或`/clear`后，对话视图会显示新对话，并保留你的草稿。刚刚发出的消息不会转到新对话中。
- **减少对话中断**。Claude Code或ACP智能体返回异常文本时，对话视图不会再关闭。Codex的第一轮交互即使非常短，之后也能正常发送消息。
- **核对要批准的操作**。ACP智能体的请求会完整显示命令并保留换行。不可见字符会以编码形式显示；请求若长到无法显示，就只能拒绝。你在原程序的提示中作答后，延迟到达的按键不会修改或发送草稿。
- **保留对话的阅读位置**。切换标签页时，滚动位置和选区都会保留；点击**发送**会跳至末尾。在长对话中向上滚动，较早的消息会就地加载，最多2,000行。可点击按钮搜索其余消息，也可用**Page Up**和**Page Down**滚动查看。
- **文件夹无响应时**。无法访问的网络文件夹不再卡住其他终端。恢复的窗口也不会再误连到新服务中的无关会话。

### 人和智能体共用的命令行

- **从Shell控制GladTerm**。`gladterm GROUP COMMAND`可操作窗口、标签页、窗格、停靠栏、布局、终端、智能体、文件、搜索、截图、通知、设置、主题和主机。可以从`gladterm window list`或`gladterm --help`开始。多数命令需要有窗口打开；通过会话编号指定终端的命令通常不需要。所有命令都支持`--json`，并提供含义明确的退出码。除非加上`--focus`，否则不会移动键盘焦点。见[使用指南](cli.md)和[全部命令](commands.md)。原有的`gladterm cli`命令仍可使用。
- **运行、读取和等待**。[`gladterm terminal`](cli.md#terminals)可向任意会话输入内容、读取其历史记录，并等待特定文本出现或命令执行结束。要取得Shell中命令的退出码，需要[标记](startup.md#marks-of-prompts-and-commands)。`gladterm terminal new --wait`始终能取得退出码。
- 用[`gladterm layout`](cli.md#layouts)**按名称保存和恢复布局**，用[`gladterm events`](cli.md#events)逐行接收JSON格式的变更事件。
- **决定智能体可以做什么**。智能体可以排列标签页和窗格。如果要读取其他终端、输入内容、启动程序、修改文件或设置，或结束会话，GladTerm会先征求你的同意。询问出现在已打开的窗口中，按**Ctrl+Alt+G**可用键盘回答。没有窗口时，命令会失败。可在**设置→CLI权限**中更改这些规则。这些[规则](cli.md#permissions-of-agents)用于防止误操作，不能阻止以你的用户身份运行的恶意程序；需要这种隔离时，请使用沙箱。
- **教智能体使用这些命令**：运行`gladterm skill --install claude`或`gladterm skill --install codex`。
- **让智能体帮你修改GladTerm**。[`gladterm guide`](guide/configuration.md#let-an-agent-change-gladterm)输出已安装版本的指南，涵盖设置、快捷键、主题、Lua脚本和插件，不需要打开窗口或联网。`gladterm settings schema`可帮助编辑器检查`settings.json`。

### 对话视图和已保存的对话

- **了解智能体正在做什么**。在Claude Code、Codex、OpenCode和Antigravity的对话视图中，连续的工具调用只占一行。执行时显示当前步骤，完成后显示计数，例如*执行了3条命令，读取了2个文件*。点击这一行可[列出各次调用](agents.md#follow-what-the-agent-is-doing)。对话视图会标注失败的调用和中断的轮次，把Codex的计划显示为核对清单。对Codex而言，磁盘上的事件文件现在也会为每次调用保留一行简短记录，例如执行的命令，其中可能含有敏感文本。此文件通常会随会话一同删除。
- **在对话视图中使用OpenCode和Antigravity**。对话视图和终端现在会显示[OpenCode 2](agents.md#opencode-in-chat)中的同一段对话；Linux上的[Antigravity](agents.md#antigravity-in-its-terminal)也一样。其他可识别程序的终端不显示对话按钮，避免点击后误入不同的对话。
- **在对话视图中答复问题和权限请求**。[表单](agents.md#answer-questions-and-permission-requests-in-chat)会显示Claude Code和Codex的问题、计划和权限请求，以及Antigravity的部分此类内容。OpenCode的请求也会出现在对话视图中。表单完整显示请求，不预选任何选项，并标明哪些选项的授权不限于这一次。如果屏幕内容与程序记录不一致，就改为显示原程序的提示。
- **在对话视图中停止当前轮次或切换模式**。使用Claude Code、Codex和Antigravity时，可点击**停止**或连按两次**Esc**停止当前轮次；按**Shift+Tab**可[切换到下一模式](agents.md#stop-a-turn-or-change-the-mode-in-chat)。
- **不用鼠标使用消息中的按钮**。按两次**Ctrl+Alt+J**，用**Tab**移到消息区，然后按**Enter**。之后用[方向键和Tab](agents.md#read-and-write-in-chat)可以到达每条消息、每个按钮和链接。
- **查看ACP智能体实际执行的内容**。对话视图中的工具调用卡片现在会显示相应命令或路径。磁盘上的私有事件文件也会保留这行简短记录，其中可能含有敏感文本。
- **复制已保存对话中的任意文字**。在**AI对话**页面上拖选消息或会话信息，然后按**Ctrl+C**。
- **在对话中查找**。此功能取代**Find replies**，搜索范围也包括你自己的消息。在对话视图中按**Ctrl+Shift+F**，即可在**AI对话**中打开它。对于本机的Claude Code、Codex、OpenCode和Antigravity，可以搜索命令行程序保存的整个会话。使用其他ACP智能体或通过SSH连接的会话时，只能搜索[对话视图中仍保留的消息](agents.md#long-conversations-and-search)。
- **完整阅读已保存的对话**。在**AI对话**中打开搜索结果，会直接定位到对应会话中的那条消息。上下滚动可加载其他消息。用**Ctrl+click**或**Shift+click**选中多条消息即可一起复制。如果命令行程序有记录，页面也会显示项目、活动时间、Git分支和模型。Codex子智能体的独立会话不再出现在搜索结果中。见[搜索已保存的消息](agents.md#search-saved-conversations)。
- **筛选已保存的对话**。**AI对话**会把Claude Code、Codex、OpenCode和Antigravity的最新消息排在前面，并支持按智能体、发送方、时间和会话ID[筛选](agents.md#search-saved-conversations)。
- **更快地搜索已保存的对话**。首次搜索后，**AI对话**只读取[本机上的私有索引](agents.md#the-local-index-of-conversations)和对话记录中新增加的部分。索引包含你发出的消息和收到的回复的正文，不会离开本机。
- Claude Code以你的名义记录的消息，例如后台任务结果和上下文压缩摘要，现在会折叠成一行。早期版本会把它们显示为**你**发出的消息。
- 在对话视图中，链接会在遇到中文、日文或韩文字符时结束，因此`改TODO.md吧`中只有`TODO.md`会成为链接。如果路径或网址本身含有这类字符，请用反引号括起来，否则只有前一部分会成为链接。点击`backup.zip`等压缩包会在文件视图中选中它。
- 用**Shift+click**可选中从上次点击处到当前指针位置的内容。下方回复继续变长时，已有选区会保留。复制多条消息时，每条消息开头都会注明发言者。

### 文件和编辑器

- **用GladTerm打开文件**。在Linux和macOS上，文件管理器会为文本文件[提供GladTerm作为打开方式](guide/workspace.md#open-files-with-gladterm)；Windows使用安装程序安装后，所有文件都有这一选项。GladTerm不会自行成为默认程序。文件会在上次使用的GladTerm窗口的编辑器中打开。在Shell中可用`gladterm edit FILE...`完成同样的操作。macOS和Windows上还没有人在实际计算机上试过这项功能。
- **查看一次提交的完整信息**。在Git历史中打开提交，现在可在补丁上方看到提交ID、父提交、作者、提交者、日期和提交消息。列表中的时间精确到分钟。
- **不用鼠标操作Git列表**。用方向键、**回车**和**空格**可以[打开提交，暂存文件或差异块](guide/git.md#use-git-with-the-keyboard)。
- **保留提交消息**。关闭Git视图、所在的标签页或窗口，以及重置布局时，尚未提交的消息草稿都不会再丢失。
- **文件、Git和搜索共用一个文件夹菜单**。点击路径或前面的图标，或按**Ctrl+L**，可以跟随某个终端或转到最近使用的文件夹。在文件或Git视图中操作时，[两个视图的项目会一同切换](guide/workspace.md#change-the-project-of-files-and-git)。
- **以图标、列表或详细信息查看文件**。用地址上方的视图按钮可在带预览的大图标、树形列表和[可排序的详情列](guide/workspace.md#icons-list-and-details)之间切换。按**Ctrl+F**按名称筛选，按**Ctrl+D**创建副本，按**Alt+Enter**查看属性。
- **隐藏Git忽略的文件**。视图菜单中的**显示已忽略的文件**或**Alt+I**可以隐藏`target/`、`node_modules/`等文件夹。Git跟踪的文件[仍会显示](guide/workspace.md#icons-list-and-details)。
- **对根文件夹使用全部文件夹命令**。文件视图中地址后面的三横线是**文件夹操作**按钮，可用于[更改终端目录、复制路径、新建、重命名等操作](guide/workspace.md#browse-local-folders)。右键点击空白处也会打开同一菜单。
- **拖动以移动文件时先确认**。询问会列出名称、原文件夹和目标文件夹。移动后，提示中会提供**撤销**。拖放到地址栏或空白处即可移至根文件夹。Documents等标准文件夹有[额外保护](guide/workspace.md#browse-local-folders)。
- **单击即可预览文件，键盘焦点仍留在文件视图中**。因此**Delete**、**F2**和**Ctrl+C**作用于文件，键入的文字不会写入文档。双击或按**回车**即可切换到编辑器。
- **查找会高亮全部匹配项**。在编辑器中按**Ctrl+F**并输入文字，就会高亮所有匹配项，并特别标出当前一项。
- **从空文档开始**。没有文件时，编辑器会打开一份可直接输入的文档。点击**保存**后会询问保存路径，不会替换已有文件。
- **按图片本身的尺寸缩放**。现在每次缩放都以图片本身为基准，因此小图片也能缩回原始大小。**1:1**表示一个图片像素对应一个屏幕像素。
- **编辑图片**。点击PNG、JPEG、WebP或BMP图片下方的铅笔按钮，可[裁剪、旋转、调整大小或添加标注](guide/workspace.md#edit-a-picture)，刚截的图也可直接编辑。支持画笔、矩形、椭圆和文字。可以直接在图上输入文字，使用任意已安装的字体。保存之前，添加的对象都可继续编辑。动画、SVG和含有多张图片的JPEG不能编辑。保存时会移除相机、位置等元数据；除BMP外，会保留RGB色彩配置文件。JPEG每保存一次都会损失少量细节。
- **解压和压缩文件**。在文件视图中右键点击压缩包可[解压](guide/workspace.md#extract-and-compress-archives)，右键点击选中的文件可压缩为ZIP、7z、tar.gz或tar.xz；安装`zstd`后也可压缩为tar.zst。ZIP和7z可设置密码。在编辑器中打开压缩包时，会以表格列出文件名和大小。发行包内含7-Zip。
- **播放音频和视频**。编辑器可播放[WAV、MP3、OGG、FLAC、AIFF、Opus、M4A和AAC音频](guide/workspace.md#play-a-sound-file)及[MP4、MKV、WebM等格式的视频](guide/workspace.md#play-a-video)。只有你主动开始播放时才会播放。发行包内含精简版FFmpeg，播放常见格式无需另外安装。
- **在属性中查看更多信息**。在文件视图中按**Alt+Enter**，还能查看[文件内容信息](guide/workspace.md#find-duplicate-and-inspect-entries)，例如照片的拍摄设备、视频时长、文档作者或文字编码。点击某个值即可复制。点击**计算**可获取文件的SHA-256校验和或文件夹的总大小。图片、音频、视频、压缩包等非文本文件下方会用一行概述主要信息。
- **预览字体**。编辑器可用示例句子预览[字体文件](guide/workspace.md#preview-other-formats)，每种文字系统占一行，不需要其他程序。
- **查看HEIC照片**。编辑器和文件视图的预览可借助发行包中的FFmpeg显示[iPhone照片](guide/workspace.md#preview-other-formats)。
- **预览Office文档**。如果安装了LibreOffice和Poppler，编辑器可以显示[Word、Excel、PowerPoint和OpenDocument文件](guide/workspace.md#preview-an-office-document)的各页。GladTerm转换的是副本，不会运行宏。
- **文件视图跟随活动终端**。在终端旁新建文件窗格后，切换到其他终端标签页或分屏时，文件窗格[会随之切换](guide/workspace.md#follow-a-terminal)。
- **浏览超宽内容**。拖动放大的图片可移动查看位置。底部的滚动条可以横向查看比窗格更宽的图片、页面或代码。
- **折叠Markdown和代码**。除缩进块外，标题、围栏代码块、注释和区域都可以[折叠](guide/editing.md#fold-code-in-the-file-editor)。可使用快捷键（**Ctrl+Shift+[**、**Ctrl+Shift+]**），或在命令面板中选择**全部折叠**、**折叠到第1级**至**3**级。输入、撤销或保存时，折叠状态都会保留。
- **Git中有改动的行**会使用当前配色方案的颜色。
- **保留旧编码**。以GBK、Shift_JIS等编码保存文件时，以前可能会改变你没编辑过的字符。现在编辑器会拒绝这样保存，并提供[转换](guide/workspace.md#work-with-text)选项。
- **更安全的替换**。启用**正则表达式**后，替换文本`$1_item`以前会删除每一处匹配，因为它引用的是名为`1_item`的分组。现在GladTerm会拒绝未知分组，并建议改用`${1}_item`。
- Linux和macOS上**复制到网络驱动器**时，如果目标磁盘已满或连接中断，现在会报告错误，不再误报为复制成功。
- **按词移动**。在编辑器和所有文本框中，**Ctrl+Left**和**Ctrl+Right**可按词移动，也适用于中文和日文。**Ctrl+Backspace**和**Ctrl+Delete**可[删除一个词](guide/editing.md)。
- 在预览中，Markdown表格内的列表会留在原单元格，不会跑到外面。

### 主题和图标

- **新标志**。图案是一个提示符和一个微笑的光标。
- **调整过的颜色保存在同一主题中**。修改配色方案、终端主题或编辑器主题并保存时，现在会更新[**自定义**](theme.md#save-and-exchange-colors)主题，不再新增带编号的副本。要保留多个版本，请选**另存为**。早期版本生成的编号副本会保留，直到你将其删除。
- **使用其他应用的主题**。可从VS Code、Zed、iTerm2、Ghostty、Kitty、Alacritty、WezTerm、Windows Terminal、Sublime Text、TextMate和JetBrains[导入配色](theme.md#save-and-exchange-colors)。除最后三款外，也支持导出为其余各款应用的格式。
- **选择文件图标**。在**设置→外观**的[文件图标主题](theme.md#file-icon-themes)中可选择Material、Catppuccin、Symbols或Seti。也可导入和导出VS Code图标扩展。截至dev.8，发行包仅显示四个通用图标。现在已包含完整的Material图标集。
- **程序跟随明暗主题**。程序[查询终端颜色](theme.md#programs-follow-your-theme)时，现在会得到当前主题的颜色。以前返回的总是深色主题，因此Claude Code自动选择主题时，会在浅色背景上使用浅色文字。程序运行时也能跟随主题切换，例如Claude Code的主题：**Auto (match terminal)**。请先重启会话服务。
- **提高文字可读性**。[终端文字对比度](theme.md#terminal-text-contrast)会调暗或调亮程序中与背景色过于相近的文字。默认启用，对比度设为4.5。可在**设置→外观**中关闭。

### 首个macOS预览版

本版分别提供Intel和Apple芯片的磁盘映像，适用于macOS 11或更高版本。两者都含桌面程序、后台服务和命令行工具。安装前请阅读[macOS上的GladTerm](macos.md)。

- **没有Apple签名**。此应用未经公证，macOS会阻止首次启动，直到你[允许打开](macos.md#open-an-application-that-is-not-notarized)。
- **用Homebrew安装**。`brew install --cask gladoffice/tap/gladterm`会选择适合你处理器的版本。macOS仍会阻止首次启动。
- **测试非常有限**。自动化测试只在GitHub运行macOS 15的Mac上执行过；另有一人在macOS 11上试过Intel版。Apple芯片版尚未经过人工试用。
- **Command键由GladTerm处理，Control键交给终端中的程序**。Command+N打开窗口，Command+T打开标签页，Command+D分屏。**Ctrl+Tab**仍用于切换标签页。部分按键与Linux不同，请查阅[键盘对照表](macos.md#keyboard)。菜单和提示中的快捷键使用Mac常用符号，如⇧⌘P。
- **部分功能尚未提供**，例如**滚动截图**、窗口或标签页的截图，以及GNOME的SFTP文件夹。详见[全部限制](macos.md#limitations)。

### 首个Windows预览版

本版为Windows 11提供安装程序和便携ZIP，两种形式均有x64和ARM64版本，均含桌面程序、后台服务和命令行工具。安装前请阅读[Windows上的GladTerm](windows.md)。

- **程序未签名**。Microsoft Defender SmartScreen会提示发布者未知，直到你[选择运行](windows.md#open-an-unsigned-installer)。智能应用控制可能会彻底阻止运行。
- **这是新版本，几乎没有经过真机测试**。自动化测试仅在GitHub的x64版Windows Server和ARM64版Windows 11上运行过，均未配备显卡。
- **更新时可以保留会话**。安装程序会[询问保留还是结束会话](windows.md#update)。更新便携ZIP版本前，则应先结束会话。
- **不以管理员身份运行**。请改为[在标签页内使用`sudo`](windows.md#administrator-rights)。
- **部分功能尚未提供**，例如**滚动截图**、区域截图和取色器。在已运行的Shell中，**F6**只对ACP智能体打开对话视图。Claude Code或Codex要用`gladterm claude`或`gladterm codex`启动新标签页；OpenCode则从加号菜单（**+**）启动。另见[桌面功能差异](windows.md#desktop)及其他[限制](windows.md#limitations)。

### 速度和内存

我们[将一个测试构建与dev.8作了比较](../bench/desktop.md#dev8-and-an-alpha1-test-build-december-23-2026)，启动时间和输入延迟均未发现明显变化。打开50个标签页时，窗口比以前多用约11MiB内存，服务多用约2MiB，主要是因为程序文件变大。参与比较的构建还没有新的图片功能、提示符标记和屏幕阅读器支持；这些功能对速度的影响尚未与dev.8作过比较。

## 已知限制

- **终端只能在服务运行期间保留**。重启计算机或服务会结束所有终端，历史记录也会丢失。选择**结束会话**会立即删除历史记录。崩溃后不会恢复未保存的文档和对话草稿。
- **不要把同一个智能体对话打开两次**。两个程序同时使用它可能导致对话记录损坏。GladTerm会检查，如果无法判断，会先询问你。
- **保存图片会替换原文件**，并移除相机、位置等元数据。JPEG每保存一次都会损失少量细节。若要保留原图，请选择**另存为…**。
- **智能体的权限询问是为了防止误操作**。它不能阻止以你的用户身份运行的恶意程序。
- **尚未进行独立的安全审查**。计划在1.0.0之前进行。
- 对于不报告事件的智能体，GladTerm通过屏幕内容推断状态。这项功能仅用录制或编写的屏幕样本测试过，未经实际运行的智能体测试，判断可能有误。
- [命令行](cli.md)选项和`--json`中的名称仍可能变化。
- **滚动截图**是实验性功能。请检查拼接后的图片。
- 局域网配对只在一台Linux计算机上测试过，未测试两台设备间的配对。也没有测试过Cloudflare Tunnel。
- **macOS**：两种处理器架构均在macOS 15上做过自动化测试；另有一人在macOS 11的Intel Mac上试用过。输入法、SSH主机、配对和实际智能体均未测试。详见[限制](macos.md#limitations)。
- **Windows**：尚未测试Windows 10、屏幕阅读器、SSH主机或实际智能体。请勿在多人同时使用的计算机上使用远程主机。详见[限制](windows.md#limitations)。
- 名为`claude`或`codex`的别名或函数会优先于GladTerm的集成生效。Codex支持[部分选项](agents.md#bash-and-zsh-shortcuts)。其他参数、管道和重定向会绕过该集成；这时对话视图可能只能显示近期消息或当前屏幕。再次发送之前，请先检查原程序。
- Shell和智能体程序需要单独安装。发行包不含手机应用，也没有托管的连接服务。请参阅[远程设置](remote.md)。

反馈时，请注明操作系统、Linux上的桌面环境和显示服务器、`gladterm --version`的输出、复现步骤及预期结果。请从示例中移除私人终端内容、主机名和文件路径。[疑似漏洞请私下报告](https://github.com/gladoffice/gladterm/security/advisories/new)。具体指引见随附的SECURITY.md。
