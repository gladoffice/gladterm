# <img src="assets/gladterm.svg" width="36" alt=""> GladTerm

[English](README.md) · [用户指南](docs/guide/README.md) · [命令行与Lua](docs/cli.md) · [操作一览](docs/actions.md) · [MCP](docs/mcp.md) · [扩展开发](docs/extensions/README.md) · [从WezTerm迁移](docs/wezterm.md)

**Linux预览版·`0.1.0-alpha.1`开发中**·[发布清单](TODO.md)·[参与贡献](CONTRIBUTING.md)·[安全政策](SECURITY.md)·[许可证](LICENSE)·[第三方声明](NOTICE.md)

GladTerm是用Rust和GPUI开发的可编程Linux终端。你可以并排查看终端、文件和Git变更，编译时也能关掉窗口，稍后再接回原来的Shell。后台服务会保留每个程序、它的伪终端（PTY）和屏幕状态。

按**F6**打开阅读器，文字会随窗口宽度重新换行。选一段输出引用到本地草稿，再按一次**F6**即可回到实时终端。默认启动器和阅读器都用Rust编写。构建桌面端需要Python 3，日常使用无需Python。

[![GPUI窗口中的四个标签页、Bash输出里的行内链接按钮和独立的本地草稿](docs/images/native-tabs.png)](docs/images/native-tabs.png)

## 首次启动

按[桌面端构建说明](native-ui/README.md)安装显示依赖和GPUI所需的Rust 1.100.1。以下命令在Linux上的仓库根目录执行。构建已在Ubuntu 26.04.1 x86-64上验证。

```sh
cargo build --release --locked
./native-ui/build.sh
./gladterm open
```

1. 在新开的Shell里运行`cat tests/guide.txt`。按**F6**，点链接旁的**复制**。选一段文字后点**引用选中内容**。按钮随文字换行，复制时只得到正文。
2. 再按**F6**回到终端。将鼠标悬停在＋上，选择**向右分屏**，再点**终端**。用**Ctrl+Shift+Space**[切换窗格](docs/images/native-panes.png)。按**Ctrl+Shift+P**搜索`pane.balance`，再按**Enter**平分窗格。
3. 关闭整个窗口，按提示丢弃刚才的示例草稿。回到原来的终端运行`./gladterm list --details`查看两个会话。运行`./gladterm`即可[恢复分屏](docs/guide/workspace.md#restore-a-window)，继续使用原来的两个Shell。

### 安装到当前Linux用户

构建后运行`./scripts/install.sh`。从应用菜单点**GladTerm**或运行`~/.local/bin/gladterm`。首次启动会打开一个Shell，左栏依次显示**会话**和**文件**，默认选中**会话**。以后启动时会尽可能恢复上次的窗口。要新开Shell，可右键点击启动图标，选择**新建终端窗口**，或运行`gladterm open`。安装时会保留原有的`PATH`和Shell配置。

要把日常工作和开发测试分开，可运行`./scripts/install.sh --daily`安装[GladTerm Daily](docs/daily.md)（参见[Linux预览版与回滚指南](docs/linux-release.md)）。从应用菜单启动**GladTerm Daily**或运行`~/.local/bin/gladterm-daily`。它有独立的程序、设置、插件、窗口布局和会话。跟着[Daily自定义入门指南](docs/customize.md)，你可以用一个脚本打开三个Shell，或把常用命令放到面板里。

可选用[Bash或Zsh命令补全](docs/cli.md#shell-completion)，按**Tab**补全启动参数和窗口动作名称。

## 日常操作

点左上角图标打开应用菜单。拖动顶栏空白处移动窗口，右侧按钮可最小化、最大化或还原、关闭窗口。要切换全屏，请在命令面板中选择**切换全屏**。打开浮动面板时，后面的窗格会变暗，键盘和鼠标输入由面板接收。

点＋新建Shell标签页。将鼠标悬停在＋上可[选择打开的位置和内容](docs/guide/workspace.md#launch-a-tab-or-split)。底行默认选中**新建标签页**。要拆分当前窗格，先选择向左、向右、向上或向下分屏，再点上方的**终端**或本地智能体。将鼠标悬停在＋右侧的**新建窗格**按钮上，可选择**会话**、**文件**、**编辑器**或**Git**，默认向左分屏。直接点按钮会在左侧停靠栏补齐缺少的会话和文件标签。按**Esc**取消。

| 默认快捷键 | 用法 |
|---|---|
| Ctrl+Shift+P | 打开[命令面板](docs/images/native-commands.png)，按名称、[操作ID](docs/actions.md)或快捷键搜索。 |
| Ctrl+Shift+X | 打开插件面板。 |
| Ctrl+Alt+K / Ctrl+Alt+H | 编辑快捷键或打开帮助。 |
| Ctrl+, | 打开[设置](docs/theme.md)，按**Ctrl+Tab**在**外观**和[字体与布局](docs/images/native-fonts.png)之间切换。 |
| Ctrl+Shift+T / Ctrl+Shift+W | 新建Shell标签页或关闭当前视图。关闭终端只会将其分离，会话仍在后台运行。 |
| Ctrl+Tab / Ctrl+PageUp / Ctrl+PageDown | 循环切换标签页，或切到上一个、下一个标签页。用**Ctrl+Alt+1**至**Ctrl+Alt+9**按位置直达。 |
| Ctrl+Shift+Page Up / Ctrl+Shift+Page Down | 向左或向右移动当前标签页。 |
| Ctrl+Shift+R / Ctrl+Alt+P | 重命名当前标签页或[搜索本窗口的标签页](docs/images/native-tab-search.png)。 |
| Ctrl+Shift+Space | 切换到下一个窗格。也可在命令面板中搜索**切换到下一个窗格**。 |
| Ctrl+Shift+B / Ctrl+Shift+K | 浏览[文件](docs/guide/workspace.md#browse-local-folders)或打开[编辑器](docs/guide/workspace.md#edit-a-local-file)，查看文本、十六进制数据和图片。 |
| Ctrl+Shift+G | 查看项目或单个文件的[Git历史和差异](docs/guide/workspace.md#inspect-git-changes)。 |
| Ctrl+Shift+M | 打开[收件箱](docs/guide/workspace.md#read-notifications)，查看通知并跳转到对应会话。 |
| Ctrl+Shift+O / Ctrl+Shift+H | 打开[会话面板](docs/guide/workspace.md#sessions-and-inbox)，按工作区或启动目录查找智能体或终端。通过[主机面板](docs/remote.md)配对设备或管理SSH连接。 |
| Ctrl+Shift+F | [在终端中搜索](docs/images/native-find.png)。按↑或↓选择，用**Ctrl+Shift+C**复制整行，按**Enter**跳转。在[对话](docs/agents.md#long-conversations-and-search)中可搜索最近的回复，按**Enter**复制所选行。在这两个面板中，都可以按**Alt+Q**进入[快速选取](docs/guide/quick-select.md)。 |
| Ctrl+Z / Ctrl+Shift+Z | 在阅读器或对话的草稿中[撤销或重做](docs/guide/editing.md)。 |

用鼠标左键点击新建窗格旁的放大镜，打开**搜索**。按**Tab**或**Ctrl+Tab**在**搜索标签页**和**在终端中搜索**之间切换。可在当前终端（**Alt+1**）、本窗口全部终端（**Alt+2**）或指定终端（**Alt+3**）中[搜索终端输出](docs/guide/quick-select.md#choose-terminals)。按**F5**刷新。

拖动标签页可连同其中的窗格一起调整顺序。用鼠标中键点击标签页，或点标签页上的×，可关闭其中的工具并分离所有终端，会话仍在后台运行。关闭最后一个标签页后，空白工作区旁会显示**会话**列表。选中一行，按**Enter**即可接回。

右键点击标签页可重命名或关闭其他标签页。选择**关闭标签页并结束会话**并确认后，会[停止该标签页内的程序](docs/guide/workspace.md#close-panes-and-tabs)并删除对应的终端历史。此操作需要该标签页内所有终端会话的控制权。按**Esc**取消。

[42种界面语言](docs/languages.md)可跟随系统，也可在设置中按本名、英文名、两字母或三字母代码搜索。繁体中文由OpenCC使用台湾词汇表从简体中文自动转换而来。

将窗格标题拖到另一窗格的边缘可分屏，拖到中央可[叠放视图](docs/guide/workspace.md#arrange-existing-views)。也可以这样把工具从固定的停靠栏拖到窗格里。每种工具在一个窗口内只占一个位置。从新建窗格菜单选择已打开的工具，会把它移到所选位置。快捷键则切换到工具所在的位置，未打开时在停靠栏中打开。要打开[自定义Lua视图](docs/worker.md#add-a-custom-docked-view)，在命令面板中搜索视图名称。

将文件或文件夹拖到高亮的文件夹上即可移动。右键单击文件夹，选择**在终端中切换到此目录**，即可在Shell提示符处切换目录。在**文件**列表中选择文件，或在**编辑器**中按**Ctrl+L**输入路径。GladTerm会自动识别文本、二进制文件和图片，支持播放GIF动画。在**文本**模式下，双击可选中整个词，也可在状态栏选择语法高亮语言或更改编码。按**Ctrl+G**跳转到指定行，按**Ctrl+F**查找文本。在**十六进制**模式下可覆盖字节。按**Ctrl+S**保存修改。

- **选择和复制**　双击选词，三击选行。按**Ctrl+Shift+C**复制，**Ctrl+Shift+V**粘贴。右键点击选区可复制，在编辑区中可剪切、复制、粘贴或全选。程序接管鼠标时按住**Shift**再操作。
- **滚动和缩放**　按住**Shift**，用**PageUp**或**PageDown**翻页，用**Home**或**End**跳到历史开头或最新一屏。用`Ctrl+=`、`Ctrl+-`和`Ctrl+0`放大、缩小或重置网格字号。
- **输入法**　在X11下，Fcitx5报告未激活时，快捷键会直接生效。看到黄色提示时先完成选词，再按页脚提示用**Esc**确认。使用外部输入法时，在网格中粘贴也可能需要点**粘贴一次**。详见[输入法实测与限制](research/ime/native.md)。

默认终端支持Kitty直接传输的静态RGB、RGBA和PNG图片以及iTerm2内嵌PNG。按住Ctrl点击可打开OSC 8网页链接。用Ctrl+Shift+上/下方向键在OSC 133提示符间跳转。应用可请求Kitty增强键盘或xterm modifyOtherKeys。OSC 7、9、777和7501提供目录、进度、通知和活动提示。对话视图将当前终端的附件与智能体消息分开显示。

## 控制本地窗口

只打开一个本地窗口，在另一个终端进入仓库后运行下列命令。[示例脚本](examples/window.lua)会新建一个名为**Development**的标签页，里面有三个Shell。最后一条命令列出新的布局。

```sh
./gladterm cli list-windows
./gladterm lua examples/window.lua "$PWD"
./gladterm cli list
```

运行`./gladterm lua examples/project.lua "$PWD/control" "$PWD/native-ui"`，即可用[多项目脚本](docs/automation.md#open-several-projects-together)为每个目录打开一个标签页，每个标签页有两个并排的Shell。

运行`./gladterm actions`查看操作列表，运行`./gladterm cli perform pane.rotate`轮换窗格位置。有多个窗口时，在`cli`或`lua`后加`--window PID`，填入`list-windows`列出的进程号，例如`./gladterm cli --window PID list`。[命令行与Lua](docs/cli.md)介绍如何用`window.lua`设置启动布局。

[MCP服务器](docs/mcp.md)默认只提供窗口元数据。显式指定`--window PID --layout`后，还能在该窗口切换焦点、调整布局。详见[自动化范围和权限](docs/automation.md)。

## 阅读器与本地草稿

在Shell里输出带代码围栏的Markdown或运行`git diff`，按**F6**查看[代码高亮和变更行号](docs/images/native-rich-reader.png)。点标题折叠卡片，点**仅看改动**隐藏上下文。拖选后按**Ctrl+C**只复制可见文字，卡片上的**复制**和**引用**则使用整块正文。

1. 在**本地草稿**中输入`/upper hello`，点**转换**。结果只写回草稿。点**核对粘贴内容**查看原屏。
2. **确认前台程序正在编辑文字后，再点“粘贴一次”**。GladTerm不会附加回车，但单个字符也可能触发命令。在Bash中按**Ctrl+C**放弃这段测试输入。
3. 按**F5**重新加载阅读器。按**F6**回到终端，在终端中用**Shift+F6**向程序发送F6。使用备用屏或接管鼠标的程序可能需要回到网格操作。遇到插件错误时，按页脚提示恢复输入。

| 在Bash输出的示例文件中选取文字并引用 | 转换草稿后核对原终端 |
|---|---|
| [![引用](docs/images/reader.png)](docs/images/reader.png) | [![核对](docs/images/review.png)](docs/images/review.png) |

**草稿历史**　在可编辑的阅读器中按**Ctrl+S**保存草稿，用**Ctrl+R**[搜索当前标签页的草稿历史](docs/images/native-draft-history.png)。输入至少三个字符后可按**Tab**接受前缀补全。Bash示例还支持[斜杠命令](docs/images/native-slash-commands.png)。在空行输入`/br`后按**Tab**，即可在草稿中插入`git branch --show-current`。详见[历史与补全配置](docs/worker.md#draft-history-and-completion)。

**前台程序**　在Shell里运行`command codex`可跳过对话快捷方式，等原版输入框出现后，按**F6**编辑[多行草稿](docs/images/native-prompt-codex.png)。先核对原屏再粘贴，是否提交由你在Codex中决定。已有输入或无法确认输入框为空时，请改用**复制草稿**。详见[匹配限制](docs/agents.md#handing-a-draft-to-the-original-app)和[自定义Lua适配器](docs/worker.md#select-an-adapter-by-foreground-program)。

## 对话与智能体工具

先安装并登录原版CLI。在新开的Linux默认Bash或Zsh窗格中输入`claude`、`codex`或`opencode`，即可在当前终端中使用对话。按**F6**可查看Claude Code或Codex的原版TUI，或OpenCode的ACP诊断信息。退出程序后回到原Shell。如果智能体在对话打开时退出，GladTerm会暂停输入，并把草稿保留在此标签页。点击终端即可继续使用Shell。别名、其他ACP服务器和关闭方法见[Shell快捷方式](docs/agents.md#bash-and-zsh-shortcuts)。

在当前窗格的Shell中启动Claude Code或Codex时，GladTerm会为智能体分配独立的PTY。智能体退出后，未读取的消息不会进入Shell输入队列。请同时更新服务和启动器。

在本地标签页中，将鼠标悬停在＋上选择程序，或用快捷键打开对话。新会话沿用当前标签页的启动目录，原程序和草稿留在原窗格。

启动菜单只显示能找到可执行文件的Claude Code、Codex、OpenCode和其他[ACP智能体](docs/acp-agents.md)。它会检查桌面环境的PATH、`~/.local/bin`和NVM管理的默认Node.js安装目录。安装智能体后重新打开菜单即可。检测时不会运行这些程序。

在由GladTerm启动的Claude Code或Codex对话中，输入`/mo`后按**Tab**查看[原生命令候选](docs/agents.md#native-commands-in-chat)，发送`/model`打开原程序的模型选择器。以`!`开头的单行命令可能立即在Shell中执行。按**F6**回到对话。

| 程序 | 新建标签页 | 新建窗口 |
|---|---|---|
| [Codex](docs/images/native-chat-codex.png) | Ctrl+Shift+D | [`./gladterm codex`](docs/agents.md#launching-codex-in-one-step)或`./gladterm codex --cd ~/project` |
| [Claude Code](docs/images/native-chat-claude.png) | Ctrl+Shift+A | [`./gladterm claude`](docs/agents.md#launching-claude-code-in-one-step)或`./gladterm claude --cd ~/project` |
| [OpenCode](docs/agents.md#two-way-acp) | 将鼠标悬停在＋上→**新建OpenCode** | `./gladterm run opencode --acp` |

按**Ctrl+Shift+O**打开会话面板，按**T**并选择**智能体**，即可查找已有的智能体会话。选中会话后按**Enter**打开。

Claude Code和Codex的启动器都会接入本机会话事件，Claude Code使用会话专属的钩子。识别到空的输入框后自动进入对话。可发送时按**Enter**发送，**Shift+Enter**换行，**F6**回原版CLI操作命令、审批或查看完整状态。重新连接由GladTerm启动的Codex会话时，也会重新接上事件流。**回复可能以明文保存在磁盘上，直到会话被移除**。两个适配器都支持[发送前和显示前的Lua钩子](docs/worker.md#add-lua-hooks-to-built-in-chat)。

- 对话输入框会随内容自动增高，长草稿可在输入框内滚动查看。在**字体与布局**中可分别调整消息和输入框的字号，也可选择**全宽**。
- **发送暂停时**　打开[适配器面板](docs/images/native-chat-adapter.png)，查看事件来源、前台程序、发送方式、钩子状态和暂停原因。点**复制详情**只复制面板信息。如果发送时连接中断，重新连接后会提示**无法确认是否送达**。请先查看终端，再决定是否重新发送。
- **复制回复**　[任务列表与表格](docs/images/native-chat-markdown.png)显示勾选状态、列对齐、强调和行内代码。拖选表格后复制得到以制表符分隔的文字，可粘贴到电子表格。点**复制**得到完整Markdown，点**复制代码**只得到代码。超过8列或含链接、图片、HTML的表格保留文本布局。
- Codex、Claude Code和ACP事件可以显示[工具卡片](docs/agents.md#tool-call-cards)。按**Ctrl+Shift+E**打开草稿，点[追问…](docs/agents.md#asking-a-follow-up-about-a-tool-call)追加问题。Lua和Rust插件可用同一组件显示[任务进度](docs/worker.md#task-cards)，[Bash适配器](docs/worker.md#write-a-launch-adapter)演示了如何自定义问题。
- 使用[双向ACP](docs/agents.md#two-way-acp)时，运行`./gladterm run opencode --acp`直接提问、查看工具请求、批准一次或拒绝。点**停止**中断生成，按**F6**查看诊断。Claude和Codex的ACP桥为可选项。如需切回原版TUI，请在启动时加上`--native`。
- **选择本地事件文件**　在控制端运行`./gladterm attach 1 --events /absolute/path/session.jsonl`，只读取指定文件，不会自动搜索历史记录。可接入[Codex、Claude Code桥和ACP通知](docs/agents.md)，也可[用Lua读取自己的事件格式](docs/worker.md#read-your-own-event-file-with-lua)。

用`./gladterm open -- codex`或`./gladterm open -- claude`启动原版CLI，不接入会话事件。其他已安装的程序也可这样启动，例如`./gladterm open -- vim`。登录和权限确认沿用程序自身的流程。

| 原版Claude Code 2.1.346主题选择页 | 同一运行进程的只读阅读器 |
|---|---|
| [![网格](docs/images/claude-grid.png)](docs/images/claude-grid.png) | [![阅读器](docs/images/claude-reader.png)](docs/images/claude-reader.png) |

按↓后焦点移到**Dark mode**，选中的仍是**Auto**。代码来自Claude自带的配色示例。截图时没有登录、请求模型或批准操作。该视图只识别实测版本的英文初始界面。可用隔离测试重现，个人配置不受影响。

[原版Codex和本地模型](docs/agents.md)已跑通真实问答、流式回复、阅读、中断和同一PTY内的**F6**切换。[Claude Code测试](research/claude-live/README.md)用原版CLI和本机固定回复验证了两轮对话，尚未验证云端对话。

## 扩展GladTerm

先看[扩展指南](docs/extensions/README.md)和[扩展点及权限范围](docs/worker.md#extension-points)。按**Ctrl+Shift+X**打开[插件面板](docs/images/native-plugins.png)。点**安装或更新…**，选择可信的Lua或JSON文件，更新已有插件时先核对改动再确认。选中脚本后点**应用**。也可以叠加JSON规则，或点**停用**把F6交还给程序。详见[插件管理](docs/worker.md#manage-plugins-for-the-current-tab)。

| 示例 | 试用方法 |
|---|---|
| [commands.lua](plugins/commands.lua) | 按命令分组，在[宽窗口](docs/images/native-split.png)把草稿移到右侧。点**Review diff**把审查问题和变更内容一起追加到草稿。[布局接口](docs/worker.md#lay-out-the-output-and-composer) |
| [inline.lua](plugins/inline.lua) | 在工单号旁添加[复制和Ask…](docs/images/native-inline.png)。点“Ask…”并填写备注，即可起草问题。[行内操作](docs/worker.md#add-actions-next-to-text) |
| [review.lua](plugins/review.lua) | 点[摘要栏字段](docs/images/native-card-layout.png)复制行号范围，点**Test plan**生成测试问题。[Review…](docs/images/native-form.png)和“Explain…”打开不同的表单。[字段和按钮](docs/worker.md#arrange-information-fields-and-buttons) · [Lua和Rust表单](docs/worker.md#add-a-form-to-a-card-action) |
| [草稿操作](docs/images/native-actions.png) | 启用[review.lua](plugins/review.lua)后输入一段文字，用**Alt+1**添加审查请求，**Alt+3**移除前缀。[Rust接口](native-ui/plugin-api/src/lib.rs) · [添加操作](docs/worker.md#add-draft-actions) |
| [JSON规则](docs/extensions.md) | 在`open`后加`--rules plugins/guide.json`，修改段落样式，给中文和希腊文加上复制按钮。 |

### 接入自己的程序

先阅读[Bash示例](plugins/status.adapter.lua)。启动适配器可以执行本机命令。

```sh
./gladterm plugin install plugins/status.adapter.lua
./gladterm run status
```

在新窗口里运行`true`和`false`，按**F6**查看两张退出状态卡片。按**Ctrl+Shift+E**打开[带模板的草稿框](docs/images/native-adapter-input.png)，**Alt+1**插入`pwd`，**Ctrl+A**后按**Alt+2**生成`help pwd`。核对原屏后再点**粘贴一次**，准备好后自行按回车。详见[启动适配器](docs/worker.md#write-a-launch-adapter)。

编写[NAME.chat.lua适配器](docs/chat-adapters.md)即可复用消息列表、Markdown、工具卡片、独立输入框和Lua钩子。在本地插件面板选中已安装的适配器，点**打开对话标签页**。可试用[单行直发示例](plugins/length.chat.lua)和[OpenCode 2](plugins/opencode/README.md)。[OpenCode示例](docs/images/native-chat-opencode.png)在原屏发送，需要在对话中直接发送时请用ACP。

### 为每个新终端运行脚本

在运行服务的主机上，将以下内容保存为`~/.config/gladterm/startup.lua`。若已设置绝对路径`XDG_CONFIG_HOME`，用它替换`~/.config`。每个新PTY执行一次，切换视图、切换标签页或重新连接时，程序会继续运行，脚本不会重复执行。文件不存在时直接启动原程序。

```lua
env.EDITOR = "vim"
print("Starting " .. argv[1])
```

也可编译[Rust启动程序](examples/startup.rs)，在服务的环境变量中将`GLADTERM_STARTUP_EXEC`设为它的绝对路径。它优先于Lua脚本。两者都以当前账户的权限运行。详见[启动配置、故障恢复和实测耗时](docs/startup.md)。

## 会话与后台服务

在[会话列表](docs/guide/workspace.md#find-and-organize-sessions)中按**Ctrl+F**搜索，按**G**按项目分组，按**F2**重命名会话。按**空格**勾选，再按**Alt+A**连接其中可用的会话。关闭带有草稿的本地对话标签页时，可选择**保留草稿并分离**，稍后在同一窗口重新连接并继续编辑。

在本机运行`gladterm`或使用`open`、`codex`、`claude`、`run`新建会话时，会按需启动服务。程序继承服务启动时的环境。本机`gladterm open`默认使用当前目录，可用`gladterm open --cd ~/project`另选目录。新标签页沿用原标签页的启动目录，之后在Shell中执行的`cd`不影响它。

保留标签页，关闭整个窗口。运行`./gladterm`即可[恢复上次窗口](native-ui/README.md#restore-the-last-window)，包括标签页、分屏、叠放的视图、焦点所在的窗格和内置停靠栏。只有内置工具的标签页也能恢复。只要原服务仍在运行，就能接回原来的终端会话。如果原会话已全部移除，且没有可恢复的工具窗格，则新开Shell。如果关窗前已关闭所有标签页，且原服务仍在运行，重新启动时会恢复停靠栏和空白工作区。要接回其他会话，按**Ctrl+Shift+O**。

在脚本中可用`./gladterm list --json`。每个编号只在所属服务实例内有效，以下示例中的`1`请替换为实际编号。

```sh
./gladterm open -- bash --noprofile --norc -i
./gladterm open --detach -- bash --noprofile --norc -i
./gladterm list
./gladterm attach 1
./gladterm attach 1 --rich --plugin "$PWD/plugins/lens.lua"
```

**交接控制权**　在另一个终端运行`./gladterm attach 1 --watch`只读观察。在原窗口按**Ctrl+Shift+O**，点**释放**，再到旁观窗口点**接管**。只有一条连接可以输入、调整尺寸或滚动。关闭控制窗口会释放控制权，列表显示`controlled`或`detached`。[本地和SSH交接](docs/remote.md#hand-off-control-between-machines)使用同一个服务。另见[手机访问](mobile/README.md)。

要[通过SSH使用对话](docs/remote.md#pick-up-a-running-claude-code-or-codex-session)，在主机上运行`gladterm claude --detach`或`gladterm codex --detach`。在桌面按**Ctrl+Shift+H**，连接主机并选择会话。按**F6**可在对话与原版程序之间切换。

要[结束会话](docs/guide/workspace.md#end-a-session)，打开会话列表，点**结束**停止正在运行的程序，或点**移除**删除已结束的会话。**两种操作都会删除该会话的终端历史记录，所有人都将无法查看**。按**Y**确认或按**Esc**取消。

**连接出错时**　若服务忙，先用**Ctrl+Shift+W**分离暂时不用的窗格再试。若`open`已发出请求却没收到回复，先用`gladterm list`查看会话是否已创建，避免重复执行。查询时带上同样的`--socket`参数。指定套接字时必须使用对应的服务或隧道，不会自动启动或改用本机服务。`attach`、`list`、`close`和插件管理命令也不会启动服务。

### 更新与卸载

重新构建并运行`./scripts/install.sh`。已打开的窗口和服务继续使用各自已加载的版本。切换服务版本前，先用`gladterm list`检查会话，保存工作，再用`gladterm close ID`逐个移除不再需要的会话，例如`./gladterm close 1`。**关闭会话可能终止程序，并会丢弃其历史记录**。已退出的程序仍保留最后一屏。列表清空后才能执行`gladterm stop`，下次启动自动使用新版本。

卸载前，请在方便时按上述步骤停止服务。运行`./scripts/install.sh --uninstall`可移除`~/.local/lib/gladterm`中的安装文件、命令入口、图标和`${XDG_DATA_HOME:-~/.local/share}/applications/gladterm.desktop`。运行中的进程、用户配置、插件和窗口记录会保留。

### 手动运行服务

需要查看日志或设置专用环境时，在独立终端运行`./gladterm serve`。默认引擎为Alacritty。要试用libghostty-vt 1.1.0，请先查看[引擎环境要求](docs/vt.md)，再改用以下命令。

```sh
scripts/build-ghostty.sh
cargo build --release --locked --features ghostty
./gladterm serve --engine ghostty
```

保持服务运行，在另一个终端执行`./gladterm`。GPUI网格随窗口缩放。可选的GTK对照客户端使用固定的初始网格，只显示一个会话。安装`python3-gi`、`python3-gi-cairo`和`gir1.2-gtk-3.0`后，可给`open`或`attach`加上`--ui gtk`。

### 权限与生命周期

- **服务权限**　能访问Unix套接字的人能以你的身份启动任意程序。请将套接字放在私有目录中，切勿暴露到网络。另开实例时，用`./gladterm --socket /absolute/path/control serve`，目录须归当前用户且权限为`0700`。客户端指定同一个套接字。[SSH连接与断线恢复](docs/remote.md)已在隔离的环回连接上测试。
- **会话保留范围**　在前台运行服务时按**Ctrl+C**会结束它的所有会话。服务崩溃、退出登录或系统重启也可能结束会话。重启服务可以清理默认私有目录中拒绝连接的旧套接字，无法恢复已丢失的会话。
- **扩展权限**　只加载可信的[Lua和Rust插件](docs/worker.md)。插件能看到当前视口内容，也可能拥有当前账户的权限。原始终端模式不启动插件解释器。凭据、登录和敏感确认请在原屏处理。
- **本地草稿**　草稿支持多行文字和引用。从普通阅读器核对后粘贴时，只接受单行可打印文本。识别到空的Codex输入框时，也能粘贴多行。两者都要求程序启用括号粘贴（bracketed paste），上限为8 KiB。切换视图会保留草稿，编辑器隐藏、程序退出或插件报错后仍可用**复制草稿**取回。关闭窗口会丢失本地草稿。分离时也会丢失，除非在本地对话中选择**保留草稿并分离**。

## 开发与研究

建议先读[架构结论与MVP范围](docs/conclusions.md)。[首轮架构研究](docs/architecture.md)保留了早期假设，后续决策见[终端引擎](docs/vt.md)、[桌面客户端](docs/client.md)、[智能体接入](docs/agents.md)和[插件组合](docs/extensions.md)。核心构建不依赖研究工程，各工程单列依赖和构建指令。建议依次构建，以控制内存占用和热降频。

<details>
<summary>复现自动化测试</summary>

```sh
sudo apt install xvfb xauth xdotool xclip vim-tiny python3-numpy python3-pil python3-gi python3-gi-cairo gir1.2-gtk-3.0
cargo test --release --locked
cargo clippy --locked --release --all-targets -- -D warnings
sh -n gladterm
ruff check ui tests plugins bench
cargo build --release --locked --example startup
./native-ui/build.sh
tests/run.sh
```

`tests/run.sh`创建隔离的Xvfb和HOME，不向个人桌面注入事件。可选的Claude Code测试需要本机能独立执行的CLI。测试只操作方向键和本地视图，未对CLI做网络封锁。没有Claude时跳过该项。以下捕获选项会更新`docs/images`。

```sh
GLADTERM_CLAUDE="$(command -v claude)" GLADTERM_CAPTURE=1 tests/run.sh tests.test_window
```

[GPUI测试与多标签页资源测量](native-ui/README.md#checks)包括Vim临时文件保存、Claude主题变化、Bash故障恢复和复制粘贴。运行`native-ui/tests/run.sh native-ui/tests/install.py`可在独立HOME和Xvfb中验证安装、升级和卸载。中文输入使用单独的真实输入法实验。项目没有Web客户端或浏览器端到端测试。

原测试使用发行版的Xvfb包，解压到临时目录。若已有X11依赖和xauth，可在调用测试脚本前用以下命令临时加入当前Shell的搜索路径。

```sh
tools=$(mktemp -d)
(cd "$tools" && apt download xvfb && dpkg-deb -x xvfb_*.deb .)
export PATH="$tools/usr/bin:$PATH"
```

</details>

<details>
<summary>基准测试和实验</summary>

| 研究问题 | 结果与方法 |
|---|---|
| 整个窗口含1或20个Bash会话的内存占用 | [相同显示环境下的GladTerm和WezTerm](bench/window_pss.md) |
| 单窗口100个标签页、12路后台重绘 | [线程、内存与按键回显](bench/desktop.md#the-cost-of-multiple-tabs-in-one-window) · [显存与截图](research/display/README.md#100-tabs-in-one-window) |
| GPUI与GTK、Intel显卡、隐藏和多窗口 | [X11](bench/desktop.md) · [Wayland](research/display/README.md) |
| 变量行高列表和输入法 | [布局](research/layout/native.md) · [中文输入](research/ime/native.md) |
| 真实PTY双引擎、增量帧、慢读者 | [50会话对照](bench/engines.md) |
| 录制差异与xterm交叉验证 | [控制序列与双宽字](research/replay/README.md) |
| 历史压缩、放大缩小、缓存与FFI | [首次回看](research/history/README.md) · [可见行提取](research/ghostty-export/README.md) |
| 按键到窗口显示、插件重排的成本 | [X11像素采样](bench/gui.md) |
| 50个Bash、后台刷屏、慢读者及回收 | [服务基准](bench/daemon.md) · [100会话与12路重绘](bench/engines.md) · [长时间运行](bench/soak.md) |
| 应用协作与服务故障 | [本地模型](research/inference/README.md) · [原版Codex](research/codex-live/README.md) · [Claude Code](research/claude-live/README.md) · [服务崩溃](docs/client.md#disconnections-and-daemon-restarts) |
| 声明式规则与进程隔离 | [重叠匹配](research/rules/README.md) · [Python调用链](research/chain/README.md) · [Wasm资源限制](research/isolation/README.md) |
| 分片、重排、45段录制、许可证 | [三种终端引擎](research/engines/README.md) |
| tmux、WezTerm、tty7、Rex与首次滚屏的内存突增 | [多路复用](research/mux/README.md) |
| GPUI与GTK、字形、输入时序及平台选择 | [原生GUI](research/gui/README.md) |
| 中文预编辑、失焦、误发送 | [Fcitx5 Rime](research/ime/README.md) |
| 插件运行时、批处理和隔离 | [Rust、Lua、Wasm、Node、Python对照](research/runtime/README.md) |
| 直接修改PTY字节的风险 | [真实Bash控制序列反例](research/middleware/README.md) |
| 字符网格、自由布局与选择 | [xterm.js、Pango、GTK等](research/layout/README.md) |
| Claude和Codex的官方接口及可观测边界 | [原版CLI实验](research/harness/README.md) |

</details>

GladTerm采用[Apache-2.0许可证](LICENSE)。外部依赖、工具和素材各自的许可见[第三方声明](NOTICE.md)。运行`./gladterm --version`查看构建版本。从Git仓库构建时，还会显示对应的提交。
