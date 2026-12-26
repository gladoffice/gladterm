# <img src="assets/gladterm.svg" width="36" alt=""> GladTerm

[English](README.md) · [官网](https://gladterm.com/) · [用户指南](docs/guide/README.md) · [命令行与Lua](docs/cli.md) · [操作一览](docs/actions.md) · [MCP](docs/mcp.md) · [扩展开发](docs/extensions/README.md) · [从WezTerm迁移](docs/wezterm.md)

**Linux x64 / ARM64，macOS和Windows预览·`v1.0.0-alpha.0.dev.8`预览开发版**·[发布清单](TODO.md)·[参与贡献](CONTRIBUTING.md)·[安全政策](SECURITY.md)·[许可证](LICENSE)·[第三方声明](NOTICE.md)

GladTerm是用Rust和GPUI开发的可编程终端，以Linux为主，另有macOS和Windows的早期预览版。你可以并排查看终端、文件和Git变更，编译时也能关掉窗口，稍后再接回原来的Shell。后台服务会保留每个程序、它的伪终端（PTY）和屏幕状态。

从终端开始。运行受支持的智能体后，点击**对话**即可阅读消息、查看工具调用并撰写回复。

## 试用预览版

在[GitHub Releases](https://github.com/gladoffice/gladterm/releases)中选择Linux x64或ARM64安装包，按对应版本的说明安装。Ubuntu或Debian选**deb**，Fedora选**rpm**，Arch Linux选**pkg.tar.zst**。无须管理员权限即可运行**AppImage**，也可以用**tar.gz**安装到个人目录。安装前请按[安装指南](docs/linux-release.md#verify-the-download)验证下载文件的构建来源签名。安装包包含桌面端、命令行工具、Shell集成、字体和主题。也可以[从源码构建](#首次启动)。各代理的CLI需单独安装。升级前请先查看[预览说明和已知限制](docs/alpha-notes.md)。

要安装到个人目录，可以先[查看安装脚本](https://gladterm.com/install.sh)，再运行下面的命令。脚本会根据处理器架构下载并校验压缩包，安装到`~/.local`，无需sudo。

```sh
curl -fsSL https://gladterm.com/install.sh | sh
```

使用[Nix flakes](docs/linux-release.md#run-or-install-with-nix)时，运行`nix run github:gladoffice/gladterm`即可试用，运行`nix profile add github:gladoffice/gladterm`即可安装。两种方式都使用已经发布的Linux二进制文件。

**使用Mac？**发布页面还提供未签名的macOS早期预览版，需要macOS 11或更高版本。Intel版在macOS 11和15上测试过，Apple芯片版只在GitHub的Mac上测试过。请按[macOS指南](docs/macos.md)校验并打开。

**使用Windows 11？**新推出的预览版支持x64和ARM64，提供安装程序和便携版ZIP，几乎没有在真实电脑上试用过。安装程序未签名，SmartScreen会提示发布者未知。请按[Windows指南](docs/windows.md)校验并打开，并了解尚缺的功能。

**使用dev.3时请选择tar.gz。**该版本的deb和rpm包会导致普通用户无法启动GladTerm。详见[升级和回退指南](docs/linux-release.md#install-a-system-package)。

如遇安全问题，请[私密报告](https://github.com/gladoffice/gladterm/security/advisories/new)。反馈其他问题时，请附上`gladterm --version`的输出和使用示例数据复现问题的步骤。

## 首次启动

按[桌面端构建说明](native-ui/README.md)安装显示依赖和GPUI所需的Rust 1.100.1。以下命令在Linux上的仓库根目录执行。参考系统为Ubuntu 26.04.1 x86-64。

```sh
cargo build --release --locked
./native-ui/build.sh
./gladterm
```

1. 运行`cat tests/guide.txt`，选中一行，按**Ctrl+Shift+C**复制。
2. 悬停在**+**上，选择**向右分屏**，点击**终端**。用**Ctrl+Shift+Space**切换窗格。
3. 关闭窗口时选择**保持运行**，回到原终端运行`./gladterm list --details`查看两个会话。运行`./gladterm`恢复工作区。

### 安装到当前Linux用户

构建后运行`./scripts/install.sh`。从应用菜单点**GladTerm**或运行`~/.local/bin/gladterm`。首次启动默认只打开一个终端。以后启动时会尽可能恢复上次的布局。点击**新建窗格**可在左栏打开**文件**、**Git**和**会话**。要新开一个窗口并保留主窗口的布局，可右键点击启动图标，选择**新建终端窗口**，或运行`gladterm open`。安装时会保留原有的`PATH`和Shell配置。

要把日常工作和开发测试分开，可运行`./scripts/install.sh --daily`安装[GladTerm Daily](docs/daily.md)（参见[Linux预览版与回滚指南](docs/linux-release.md)）。从应用菜单启动**GladTerm Daily**。它有独立的命令、程序、设置、插件、窗口布局和会话。跟着[GladTerm自定义入门指南](docs/customize.md)，你可以用一个脚本打开三个Shell，或把常用命令放到面板里。

可选用[Bash或Zsh命令补全](docs/cli.md#shell-completion)，按**Tab**补全命令、选项和窗口动作名称。

## 日常操作

点左上角的Logo打开独立的**设置**窗口，可自由移动和调整大小。将鼠标悬停在放大镜上，选择**命令**，或按**Ctrl+Shift+P**打开命令面板。选择**切换全屏**即可进入或退出全屏。拖动顶栏空白处移动窗口，右侧按钮可最小化、最大化或还原、关闭窗口。拖动对话框的顶部，可以查看后面仍在刷新的窗格。搜索和命令面板在独立窗口中打开，可以移到一旁。

- 点**+**新建Shell标签页。点**新建窗格**可在左侧固定栏补齐尚未打开的**文件**、**Git**和**会话**页签。默认显示文件，跟随选中的本地会话的工作目录。没有选中终端时，文件从`/`开始浏览。点击路径或其左侧的图标，可[同时更换**文件**和**Git**的项目](docs/guide/workspace.md#change-the-project-of-files-and-git)，或[跟随任意运行中的本地会话](docs/guide/workspace.md#follow-a-terminal)，包括其他窗口的会话和没有打开标签页的后台会话。
- 将鼠标悬停在**+**上可选择程序，悬停在**新建窗格**上可选择工具。先[选择打开的位置](docs/guide/workspace.md#launch-a-tab-or-split)，再点击程序或工具。两个菜单都有四个分屏方向、**新建标签页**和**新建窗口**。再次选择同一工具会新建一个实例。工具也可固定在窗口左侧、右侧或底部，跨标签页共享。每个文件窗格都能[指定打开文件的编辑器](docs/guide/workspace.md#choose-an-editor-for-a-file-tree)，也能选择其他窗口中的编辑器。按**Esc**取消。

在Mac上，这些快捷键大多用Command代替Ctrl，例如按**Command+N**打开新窗口。**Ctrl+Tab**保持不变。不同的按键请查看[macOS键盘表](docs/macos.md#keyboard)。

| 默认快捷键 | 用法 |
|---|---|
| Ctrl+Shift+P | 打开命令面板，按名称、[操作ID](docs/actions.md)或快捷键搜索。 |
| Ctrl+Shift+X | 打开插件面板。 |
| Ctrl+Alt+K / Ctrl+Alt+H | 编辑快捷键（[一个操作可设多个按键](docs/guide/configuration.md#keyboard-shortcuts)）或打开帮助。点键盘快捷键页左下角的**重置全部快捷键**，确认后恢复所有默认快捷键。 |
| Ctrl+, | 打开[设置](docs/theme.md)。按**Ctrl+Tab**依次切换外观、字体与布局、终端、智能体、语言、主机、插件、键盘快捷键、搜索、工具与通知、CLI权限以及关于与更新。按**Ctrl+1**至**Ctrl+9**或**Ctrl+0**可直接跳转到前十页。 |
| Ctrl+Shift+T / Ctrl+Shift+W | 新建Shell标签页或关闭当前视图。选择**保持运行**可稍后重新连接。 |
| Ctrl+Shift+N | 打开新窗口，并在上次使用的终端所在的文件夹中启动Shell。在文件面板中则新建文件夹。 |
| Ctrl+Tab / Ctrl+PageUp / Ctrl+PageDown | 循环切换标签页，或切到上一个、下一个标签页。用**Ctrl+Alt+1**至**Ctrl+Alt+9**按位置直达。 |
| Ctrl+Shift+Page Up / Ctrl+Shift+Page Down | 向左或向右移动当前标签页。 |
| Ctrl+Alt+Shift+T | [重新打开上次关闭的标签页](docs/guide/workspace.md#reopen-a-closed-tab)。 |
| Ctrl+Shift+R / Ctrl+Alt+P | 重命名当前标签页，或搜索标签页标题、窗格和终端输出。 |
| Ctrl+Shift+Space | 切换到下一个窗格。也可在命令面板中搜索**切换到下一个窗格**。 |
| Ctrl+Shift+B / Ctrl+Shift+K | 浏览[文件](docs/guide/workspace.md#browse-local-folders)或打开[编辑器](docs/guide/workspace.md#edit-a-local-file)，查看文本、十六进制数据和图片。没有打开文件时，编辑器会显示一份可直接输入的空文档。 |
| Ctrl+Shift+G | 查看项目或单个文件的[Git历史和差异](docs/guide/workspace.md#inspect-git-changes)，或[按块暂存、提交、切换分支及查看逐行修改记录](docs/guide/git.md)。 |
| Ctrl+Shift+M | 打开或关闭[通知窗口](docs/guide/workspace.md#read-notifications)，查看通知并跳转到对应会话。 |
| Ctrl+Shift+O / Ctrl+Shift+H | 打开[会话面板](docs/guide/workspace.md#sessions-and-notifications)，按项目、文件夹或工作区查找智能体或终端。通过[主机面板](docs/remote.md)配对设备或管理SSH连接。 |
| Ctrl+Alt+F | 按文件名和内容[搜索文件](docs/guide/workspace.md#search-a-project)。按**Alt+1**可只搜文件名。可按需[为文件夹建立索引](docs/guide/index.md)或[跨文件替换文本](docs/guide/replace.md)。 |
| Ctrl+Alt+A | 搜索所选文件夹中[已保存的AI对话](docs/agents.md#search-saved-conversations)。按**Alt+A**可搜索本机所有项目。 |
| Ctrl+Shift+F | 在当前终端中搜索，并在终端里高亮所有匹配。按↑或↓选择，用**Ctrl+C**复制整行，按**Enter**跳转。在[对话](docs/agents.md#long-conversations-and-search)中可搜索当前对话。 |
| Ctrl+Z / Ctrl+Shift+Z | 在对话的草稿中[撤销或重做](docs/guide/editing.md)。 |

点击放大镜或按**Ctrl+Alt+P**打开**终端**搜索，默认只搜索当前终端。可输入标签页标题、PTY序号或命令输出中的文字。按**Ctrl+Tab**依次切换**终端**、**文件**、**AI对话**、**命令**和**帮助**。将鼠标悬停在放大镜上也可直接选择分区。

在同一个列表（**Alt+Down**）中[勾选要搜索的会话](docs/guide/terminal.md#choose-sessions)，或按**Alt+A**全选。本窗口以外的会话只读。按**F3**和**Shift+F3**在匹配项间前后跳转，按**F5**刷新。

把窗格标题、终端拖柄或固定栏页签拖到顶栏的**新建标签页**，可让该视图独占一个标签页。拖到**新建窗口**可[移到独立窗口](docs/guide/workspace.md#move-work-to-another-window)。拖动顶栏标签页时，其中的分屏会一起移动，拖到**新建标签页**会把整组移到末尾。Shell会继续运行，编辑器会保留未保存的内容。也可以直接拖到同一进程的另一个窗口。拖到顶栏可添加标签页，拖到窗格边缘可分屏，拖动单个视图到窗格中央可叠放。固定栏只接收工具页签。每个窗口都有独立的标签页、分屏和固定栏。在[启动设置](docs/guide/configuration.md#startup)中启用**恢复其他窗口**，关闭主窗口时也会保存仍开着的其他本地窗口布局。

用鼠标中键点击标签页，或点标签页上的**×**，可关闭其中的全部窗格。默认会询问是保持会话运行，还是结束会话。关闭最后一个标签页后，固定栏会保留。如果还有其他窗口，标签页和固定栏都关闭或移走后，空窗口会自动关闭。最后一个窗口会保留，可选择**新建终端**或**显示侧边栏**。要接回会话，按**Ctrl+Shift+O**打开**会话**列表，选中一行后按**Enter**。

右键点击标签页可重命名、设置颜色、[复制标签页](docs/guide/workspace.md#duplicate-a-tab)或关闭其他标签页。选择**关闭标签页并结束会话**并确认后，会[停止该标签页内的程序](docs/guide/workspace.md#close-panes-and-tabs)并删除对应的终端历史。此操作需要该标签页内所有终端会话的控制权。按**Esc**取消。

在设置里按**Ctrl+F**，用中文等当前界面语言或英语搜索。输入时右侧只保留各页匹配的设置，按**Enter**跳到最匹配的位置。点信息按钮查看说明，点代码按钮以[纯文本JSON](docs/theme.md#edit-the-file-by-hand)编辑同一份草稿。

用浏览器打开[配色对照页](docs/color-study.html#zh)，即可并排预览深浅配色。页面支持离线使用，不会修改设置。

| 操作 | 用法 |
|---|---|
| 选择颜色 | **设置→外观**默认使用**石墨灰**、**GladTerm**和**跟随终端**。17组主题都有深浅两种版本，切换模式会保留已选的主题组合。 |
| 统一背景 | 默认勾选**始终使用配色方案背景**。取消勾选后，终端和编辑器恢复各自的主题背景。GladTerm主题下两者的背景在深浅模式中都保持一致。 |
| 分享配色 | 通过**编辑颜色**保存、导入或导出[自定义主题](docs/theme.md#save-and-exchange-colors)。支持导入VS Code、Zed、iTerm2、Ghostty、Kitty、Alacritty、WezTerm、Windows Terminal、Sublime Text、TextMate和JetBrains的主题。 |
| 更换文件图标 | **设置→外观**中的**文件图标主题**有Material、Catppuccin、Symbols和Seti可选，也可以[导入或导出](docs/theme.md#file-icon-themes)VS Code图标扩展。 |
| 更改终端光标 | 在**设置→终端**中选择**实心方块**（默认）、**空心方块**或**竖线**。**总是闪烁**默认关闭。 |
| 右键复制或粘贴 | 在**设置→终端**中启用右键复制或粘贴。右键会复制选区，无选区时粘贴。按住**Shift**点右键可打开菜单。 |
| 复制或剪切整行 | 文本编辑器没有选区时，按**Ctrl+C**复制当前行，按**Ctrl+X**剪切当前行。 |
| 编辑图片 | 在编辑器中打开PNG、JPEG、WebP或BMP图片，点击下方的铅笔图标即可[裁剪、旋转、缩放或标注](docs/guide/workspace.md#edit-a-picture)。 |

在**设置→语言**（**Ctrl+5**）中可按本名、英文名、两字母或三字母代码搜索[42种界面语言](docs/languages.md)。首次启动时会保存系统语言，重置语言页时会重新选择系统语言。繁体中文由OpenCC使用台湾词汇表从简体中文自动转换而来。

在**设置→字体与布局**中，可分别为终端、编辑器、全局界面、工具窗格、对话、输入框、状态栏和对话状态行选择主字体和最多两个后备字体，并独立设置**字号（px）**和**连字**。编辑器的设置同时适用于文本和十六进制视图。预览中可对比多种文字和`4!=9`等运算符的显示效果。终端和编辑器的字号范围为10–32像素，其余六类为10–24像素。**重置**只影响当前分类。

点击代码按钮可编辑当前分类的[配置文件](docs/guide/configuration.md)。外观、字体与布局、终端、语言、工具与通知、CLI权限以及关于与更新共用`settings.json`。快捷键和主机分别使用`keys.json`和`hosts.json`。智能体使用`tui.json`和`acp.json`。插件页的文件夹按钮打开`plugins/`目录。

点击设置侧栏底部的**重置全部**或按**Alt+Shift+R**。确认后，所有偏好设置和键盘快捷键将恢复默认值，未保存的更改将被丢弃。主机、修改过和自定义的智能体、已安装的插件和会话都会保留。

[八类字体](docs/theme.md#fonts--layout)中，状态栏默认12像素，其余均为14像素。终端和编辑器默认使用JetBrains Mono，对话状态行默认使用Geist Mono，仅控制对话中CLI和ACP提供的信息。这三项的字体列表依次列出JetBrains Mono、Geist Mono和Cascadia Code，再列出系统等宽字体。全局界面、工具窗格、对话、输入框和状态栏默认使用Inter，前三项依次为Inter、IBM Plex Sans和Geist。状态栏控制各窗格底栏。工具窗格控制固定栏和分屏中的标题、列表和地址栏。终端默认关闭连字，其余七项默认开启。

**设置→语言**默认在CJK文字和西文字母或数字之间留出1/8个全角字符的间距，对话回复的正文中，交界处原有的单个普通空格也显示为同样的宽度。复制时保留原文。终端和代码块保留各自的间距。编辑器使用等宽字体时，可勾选**编辑器中CJK字符占两列**。

缺少的中日韩字符由思源黑体补齐。在**设置→语言**中勾选**使用中文引号和省略号**，即可在输入框中使用中文弯引号和成对省略号的间距。此选项默认关闭。选择阿拉伯语、希伯来语或波斯语时会提示从右向左排版的支持仍有限。在语言页的帮助中可查看字体查找顺序。在**设置→语言→CJK字形**中可预览“门”等字的地区字形，也可手动指定。中日韩界面显示本地化的地区名称，其他语言显示CN、TW、HK、JP、KR。简体中文界面默认使用大陆字形，繁体中文界面默认使用台湾字形。

将窗格标题或终端底栏PTY编号左侧的六点手柄拖到另一窗格的边缘可分屏，拖到中央可[叠放视图](docs/guide/workspace.md#arrange-existing-views)。将工具页签拖到固定栏内窗格的边缘，可在栏内左右或上下分屏。例如，[将文件和编辑器并排固定](docs/guide/workspace.md#split-a-pinned-dock)后，切换终端标签页时仍能看到两者。要与终端或对话叠放，请先点图钉取消固定。同一窗口内可以打开同一工具的多个实例。快捷键会切换到最近使用的实例，未打开时则在固定栏中打开。要打开[自定义Lua视图](docs/worker.md#add-a-custom-docked-view)，在命令面板中搜索视图名称。

拖动右侧滚动条即可浏览长输出。在**设置→外观→垂直滚动条**中可以将其隐藏。

可在文件的文件夹菜单中打开[已挂载的SSHFS或SFTP目录](docs/guide/remote.md#open-a-mounted-remote-folder)，按**Ctrl+Alt+F**搜索当前文件树。要同时编辑文件中的多处文本，可用[**Ctrl+D**或**Alt+单击**](docs/guide/editing.md#multiple-selections-in-the-file-editor)。

在**文件**中选择文件或文件夹即可查看权限，选择文件还会显示大小。地址栏上方的视图按钮可切换[图标、列表和详细视图](docs/guide/workspace.md#icons-list-and-details)，详细视图可按列排序。右键单击文件或文件夹，选择**重命名…**即可更名。文件未跟随终端时，右键单击文件夹，选择**设为根文件夹**即可切换文件树的根目录，Shell的工作目录保持不变。右键单击文件树空白处，可在当前根目录中新建或粘贴文件和文件夹。在PDF预览中，点击页码即可跳页。将文件或文件夹拖到高亮的文件夹上，确认后即可移动，点**撤销**可移回原处。右键单击文件夹，选择**在终端中切换到此目录**，即可在Shell提示符处切换目录。在**文件**列表中选择文件，或在**编辑器**中按**Ctrl+L**输入路径。GladTerm会自动识别文本、二进制文件和图片，支持播放GIF动画。单击预览文件，键盘焦点留在文件列表，双击或开始编辑即可保留该文档标签页。每份文档都有独立的选区和撤销记录。按**Ctrl+F4**关闭当前文档，按**Ctrl+Shift+F4**重新打开最近关闭的文件。点击行号旁的箭头可以[折叠缩进代码块](docs/guide/editing.md#fold-code-in-the-file-editor)。超过64MiB的UTF-8文本文件使用[分页编辑](docs/guide/large-files.md)。按**Alt+End**载入末页，按**Ctrl+End**跳到当前文本末尾。在**文本**模式下，双击可选中整个词，点击行号可选中整行。在支持注释的语言中，按**Ctrl+/**可为当前行或选中的多行添加或取消注释。右键选择**复制路径和行号**可复制形如`/project/main.rs#L2-L18`的路径。在状态栏可选择语法高亮语言或更改编码。按**Ctrl+G**跳转到指定行，按**Ctrl+F**查找文本。在**十六进制**模式下可覆盖字节。按**Ctrl+S**保存修改。关闭有未保存更改的文件或窗口时，可选择**保存**、**不保存**或**取消**。

在**文件**中，用上下方向键选择文件或文件夹，按**Enter**打开，按**F2**重命名。按**Ctrl+Shift+C**可复制选中项的路径，在文本编辑器中还会附带行号或行号范围。详见[文件快捷键](docs/guide/workspace.md#files-shortcuts)。

- **截图与工具**　按**Ctrl+Shift+S**，在系统对话框中框选屏幕上的任意区域并保存为PNG。将指针移到标签页旁的扳手图标上，可保存任一终端的全部回滚内容或拾取颜色。图片默认保存在本机图片目录下的`GladTerm`文件夹，可在设置中更改。
- **选择和复制**　双击选词，三击选行。单击起点，滚动后按住**Shift**单击终点即可跨屏选择，也可以在拖选时滚动。按**Ctrl+Shift+C**复制，**Ctrl+Shift+V**粘贴。在**设置→终端**中可分别开启**Ctrl+C**复制选区和**Ctrl+V**粘贴。右键点击选区可复制，在编辑区中可剪切、复制、粘贴或全选。程序接管鼠标时按住**Shift**再操作。
- **滚动和缩放**　按住**Shift**，用**PageUp**或**PageDown**翻页，用**Home**或**End**跳到历史开头或最新一屏。每个PTY在内存中最多保留4,000行回滚记录。GladTerm不创建回滚历史文件。用`Ctrl+=`、`Ctrl+-`和`Ctrl+0`放大、缩小或重置网格字号。
- **输入法**　在X11下，Fcitx5报告未激活时，快捷键会直接生效。看到黄色提示时先完成选词，再按页脚提示用**Esc**确认。使用外部输入法时，在网格中粘贴也可能需要点**粘贴一次**。详见[输入法实测与限制](research/ime/native.md)。

默认终端可显示[图片](docs/guide/terminal.md#show-pictures)，支持SIXEL、Kitty图形协议（含动画和Unicode占位符）以及iTerm2内嵌PNG。按住Ctrl点击可打开OSC 8网页链接。用Ctrl+Shift+上/下方向键在OSC 133提示符间跳转，新的Bash和Zsh标签页会[自动添加这些标记](docs/startup.md#marks-of-prompts-and-commands)。应用可请求Kitty增强键盘或xterm modifyOtherKeys。OSC 7、9、99、777和7501提供目录、进度、通知和活动提示。智能体可通过OSC 7577报告[恢复自身的方法](docs/agents.md#programs-that-report-how-to-resume-them)。当前窗格中的程序可通过OSC 52复制文字，但不能读取剪贴板。对话视图将当前终端的附件与智能体消息分开显示。

终端、对话和各个控件都能向[屏幕阅读器](docs/guide/terminal.md#use-a-screen-reader)提供内容。自动测试在Linux上检查了这一点，但还没有人在真实桌面上用Orca试过。

## 从Shell或智能体控制GladTerm

窗口里能做的事，原则上都有对应的[命令](docs/cli.md)。只打开一个窗口，试试下列命令。新标签页和窗格打开时不会抢走键盘焦点。

```sh
./gladterm window list
./gladterm tab new --title Tests -- top
./gladterm pane split right --size 40%
./gladterm terminal list
```

`./gladterm --help`列出所有命令组，[命令参考](docs/commands.md)列出全部选项。在脚本中请加`--json`。旧的`gladterm cli`命令仍可使用。

AI智能体也用同一套命令。智能体要读取其他终端、向其中输入、启动程序、更改设置或结束会话时，GladTerm会[先询问你](docs/cli.md#permissions-of-agents)。这能防止误操作，但拦不住以你的用户身份运行的恶意程序。运行`gladterm skill --install claude`或`gladterm skill --install codex`，可让智能体学会这些命令。之后也可以让它[更改GladTerm](docs/guide/configuration.md#let-an-agent-change-gladterm)，例如字体或快捷键。

[示例脚本](examples/window.lua)会新建一个名为**Development**的标签页，里面有三个Shell。用`./gladterm lua examples/window.lua "$PWD"`运行。

运行`./gladterm lua examples/project.lua "$PWD/control" "$PWD/native-ui"`，即可用[多项目脚本](docs/automation.md#open-several-projects-together)为每个目录打开一个标签页，每个标签页有两个并排的Shell。

打开了多个窗口时，运行`./gladterm window list`查看窗口编号，并在命令中加上`--window N`。运行脚本时，把它放在`lua`后面。如何用`window.lua`设置启动布局，见[启动布局](docs/cli.md#on-startup)。

[MCP服务器](docs/mcp.md)默认只提供窗口元数据。显式指定`--window ID --layout`后，还能在该窗口切换焦点、调整布局。详见[自动化范围和权限](docs/automation.md)。

## 对话与智能体工具

在项目目录中运行`gladterm run agy --acp --list-sessions "发布说明"`，即可搜索已保存的[ACP会话标题和ID](docs/agents.md#continuing-a-saved-acp-conversation)。可以把`agy`换成支持列出会话的其他代理。

请先用原版CLI登录。Google Antigravity使用`agy`命令。[Freehand](docs/acp-agents.md)使用`freehand acp`，执行命令时不会通过ACP请求批准。在新开的默认Bash或Zsh窗格中输入`claude`、`codex`或`opencode`，先显示原版TUI，点击**对话**或按**F6**即可在同一会话中切换。在Linux上，[`agy`](docs/agents.md#antigravity-in-its-terminal)发送第一条消息后也可以这样切换。对于`dsh`等已识别的ACP程序，右键点击标签页并选择**新建ACP对话**，会在前台程序的目录下新开标签页，开始独立对话。切回原标签页即可继续使用原版TUI。[Shell说明](docs/agents.md#bash-and-zsh-shortcuts)。

点击左侧的**对话**和右侧的**终端**可在同一Claude Code、Codex、[OpenCode](docs/agents.md#opencode-in-chat)或（Linux上的）Antigravity进程上切换视图。Bash和Zsh快捷函数在启动时隔离智能体和Shell的输入，切换视图时不新建PTY。未加载快捷函数时，对话会优先读取能核对到当前Claude进程的本地记录，无法核对时仅显示当前TUI的可见输出。消息仍发送给原进程。

在本地标签页中，将鼠标悬停在＋上选择程序，或用快捷键打开对话。新会话沿用终端的当前工作目录，原程序和草稿留在原窗格。

启动菜单首排依次是终端、Claude Code、Codex、Antigravity（`agy`）和OpenCode，其他已安装的智能体排在下方。对于GladTerm[能从屏幕识别的22种智能体](docs/agents.md#status-of-agents-without-events)，点击会在终端中启动原版程序。其他智能体通过[ACP](docs/acp-agents.md)在对话中打开。右键点击智能体，可选择打开方式，例如**OpenCode TUI**或**OpenCode ACP**。按**Ctrl+Shift+P**打开命令面板也能找到这两项。菜单只显示能找到可执行文件的智能体。它会检查桌面环境的PATH、`~/.local/bin`和NVM管理的默认Node.js安装目录。安装智能体后重新打开菜单即可。检测时不会运行这些程序。

[会话列表](docs/guide/workspace.md#sessions-and-notifications)会显示智能体是在工作、等你处理还是已就绪，[直接在普通终端中启动的22种智能体](docs/agents.md#status-of-agents-without-events)也能识别。脚本可以用[`gladterm wait`](docs/cli.md#wait-for-a-status)等待某个状态。

在**设置→智能体**中[选择+菜单显示的智能体](docs/agents.md#choose-and-change-agents)，修改名称、程序和参数，或添加自己的启动项，例如带`--model opus`的Claude Code。粘贴可选的SVG源码即可预览图标。在**ACP**标签页中，**检查适配器**会运行指定的程序并验证ACP握手，不创建对话。请只使用可信程序。

Claude Code或Codex需要原生操作时，对话中会显示[**原始输入**](docs/agents.md#use-the-original-prompt-inside-chat)。点**显示输入区**即可回到草稿，随时可按**F6**切回完整终端。

在Claude Code对话中，输入`/mo`后按**Tab**在本地补全`/model`，再按**Enter**打开Claude的模型选择器。点击[终端建议](docs/agents.md#native-commands-in-chat)可查看原程序的完整候选列表。在Codex对话中，按**Tab**打开原生补全。点击**添加到对话**会把终端中可识别的单行草稿追加到对话草稿末尾并清空原稿，不会发送。以`!`开头的单行命令可能立即在Shell中执行。按**F6**回到对话。

| 程序 | 新建标签页 | 新建窗口 |
|---|---|---|
| Codex | Ctrl+Shift+D | [`./gladterm codex`](docs/agents.md#launching-codex-in-one-step)或`./gladterm codex --cd ~/project` |
| Claude Code | Ctrl+Shift+A | [`./gladterm claude`](docs/agents.md#launching-claude-code-in-one-step)或`./gladterm claude --cd ~/project` |
| [OpenCode](docs/agents.md#opencode-in-chat) | 将鼠标悬停在＋上，点击**OpenCode**。按**F6**切换到对话 | `./gladterm run opencode --native` |

按**Ctrl+Shift+O**打开会话面板，按**T**并选择**智能体**，即可查找已有的智能体会话。选中会话后按**Enter**打开。

Claude Code和Codex的启动器都会接入本机会话事件，Claude Code使用会话专属的钩子。从**+**启动时，识别到空的输入框后自动进入对话。可发送时按**Enter**发送，**Shift+Enter**换行，**F6**回原版CLI操作命令或查看完整状态。大多数提问和权限请求会以[表单](docs/agents.md#answer-questions-and-permission-requests-in-chat)形式显示在对话中。重新连接由GladTerm启动的Codex会话时，也会重新接上事件流。**回复可能以明文保存在磁盘上，直到会话被移除**。两个适配器都支持[发送前和显示前的Lua钩子](docs/worker.md#add-lua-hooks-to-built-in-chat)。

- 对话输入框会随内容自动增高，长草稿可在输入框内滚动查看。在**字体与布局**中可分别调整消息和输入框的字号，也可选择**全宽**。
- **在对话中查找**（**Ctrl+Shift+F**）可搜索当前对话中[你的消息和回复](docs/agents.md#long-conversations-and-search)。按**Ctrl+Alt+P**可搜索各终端的原始屏幕和保留的回滚内容。
- **发送暂停时**　点击对话顶部的状态标签，打开适配器面板，查看事件来源、前台程序、发送方式、钩子状态和暂停原因。点**复制详情**只复制面板信息。如果发送时连接中断，重新连接后会提示**无法确认是否送达**。请先查看终端，再决定是否重新发送。
- **复制回复**　任务列表与表格显示勾选状态、列对齐、强调和行内代码。拖选表格后复制得到以制表符分隔的文字，可粘贴到电子表格。点**复制**得到完整Markdown，点复制图标可复制代码、网址或路径。[点网址](docs/agents.md#open-links-and-files)会打开浏览器，点本地文件路径会在文件窗格中定位并在编辑器中打开。超过8列或含图片、HTML的表格保留文本布局。
- Claude Code、Codex、OpenCode和Antigravity的对话用一行显示[智能体正在做什么](docs/agents.md#follow-what-the-agent-is-doing)，做完后变成一行小结，例如“执行了3条命令，读取了2个文件”。点击这一行可列出每次调用。
- 服务或电脑重启后，打开Claude Code、Codex、带对话的OpenCode和受支持的ACP智能体的标签页，即可[继续原来的对话](docs/agents.md#continuing-after-a-restart)。
- 使用[双向ACP](docs/agents.md#two-way-acp)时，运行`./gladterm run opencode --acp`直接提问、查看工具请求、批准一次或拒绝。点**停止**中断生成，按**F6**查看诊断。Claude和Codex的ACP桥为可选项。如需切回原版TUI，请在启动时加上`--native`。
- 如果代理支持[已保存的ACP会话](docs/agents.md#continuing-a-saved-acp-conversation)，在项目目录运行`./gladterm run agy --acp --list-sessions`列出会话，再用`./gladterm run agy --acp --resume ID`继续对话。请把`agy`换成已安装的代理名称。
- 按**Ctrl+Alt+A**查找[已保存的对话](docs/agents.md#search-saved-conversations)，按**Enter**从该消息处打开整个会话。复制多条消息中的文字时，会标明每条的发言者。

用`./gladterm open -- codex`或`./gladterm open -- claude`启动原版CLI，不接入会话事件。其他已安装的程序也可这样启动，例如`./gladterm open -- vim`。登录和权限确认沿用程序自身的流程。

[原版Codex和本地模型](docs/agents.md)已跑通真实问答、流式回复、阅读、中断和同一PTY内的**F6**切换。[Claude Code测试](research/claude-live/README.md)用原版CLI和本机固定回复验证了两轮对话，尚未验证云端对话。

## 扩展GladTerm

安装前请检查[对话适配器](docs/chat-adapters.md)的内容。启动器可以用你的权限运行程序。

```sh
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

参阅[扩展指南](docs/extensions/README.md)，了解对话钩子、侧栏视图和启动脚本。

### 为每个新终端运行脚本

在运行服务的主机上，将以下内容保存为`~/.config/gladterm/startup.lua`。在Windows上保存为`%APPDATA%\gladterm\startup.lua`。若已设置绝对路径`XDG_CONFIG_HOME`，用它替换前面的目录。每个新PTY执行一次，切换视图、切换标签页或重新连接时，程序会继续运行，脚本不会重复执行。文件不存在时直接启动原程序。

```lua
env.EDITOR = "vim"
print("Starting " .. argv[1])
```

也可编译[Rust启动程序](examples/startup.rs)，在服务的环境变量中将`GLADTERM_STARTUP_EXEC`设为它的绝对路径。它优先于Lua脚本。两者都以当前账户的权限运行。详见[启动配置、故障恢复和实测耗时](docs/startup.md)。

## 会话与后台服务

在[会话列表](docs/guide/workspace.md#find-and-organize-sessions)中按**Ctrl+F**搜索，按**G**按项目分组，按**F2**重命名会话。按**空格**勾选，再按**Alt+A**连接其中可用的会话。关闭带有草稿的本地对话标签页时，可选择**保留草稿并分离**，稍后在同一窗口重新连接并继续编辑。

在本机运行`gladterm`或使用`open`、`codex`、`claude`、`run`新建会话时，会按需启动服务。程序继承服务启动时的环境。本机`gladterm open`默认使用当前目录，可用`gladterm open --cd ~/project`另选目录。在Shell中执行`cd`后，新建标签页、分屏和程序窗口都会沿用切换后的目录。

在**设置→终端→启动**中，可以分别选择是否恢复上次布局、记住窗口大小和位置，以及默认显示会话和文件。**恢复默认布局**会保留一个终端，其他会话继续在后台运行。

在[设置→终端→关闭](docs/guide/configuration.md#closing)中，可分别设置关闭标签页或窗格、关闭整个窗口时的行为。**记住我的选择**只更改对应的设置。请先核对红色按钮上的会话总数。即使警告中只列出部分会话，点击**结束会话**也会立即停止所有受影响的程序并删除对应的终端历史记录。如果选择自动结束会话，检测到可能仍有程序在运行时，GladTerm默认仍会请你确认。

在关闭提示里点**显示会话**可以取消关闭并查看列表。关闭最后一个本地窗口时，还会列出没有标签页的运行中会话。取消勾选**同时结束没有标签页的会话**，就能只结束窗口中的会话。

要继续上次的工作，请保留标签页，关闭整个窗口时选择**保持运行**。运行`./gladterm`即可[恢复上次窗口](native-ui/README.md#restore-the-last-window)，包括标签页、分屏、叠放的视图、焦点所在的窗格和内置停靠栏。窗口会恢复上次的大小和最大化状态。在Wayland下，窗口位置由合成器决定。只有内置工具的标签页也能恢复。只要原服务仍在运行，就能接回原来的终端会话。服务或电脑重启后，Claude Code、Codex、带对话的OpenCode和受支持的ACP智能体会在显示其标签页时[继续原来的对话](docs/agents.md#continuing-after-a-restart)。如果原会话已全部移除，且没有可恢复的工具窗格，则新开Shell。如果关窗前已关闭所有标签页，且原服务仍在运行，重新启动时会恢复停靠栏和空白工作区。要接回其他会话，按**Ctrl+Shift+O**。

在脚本中可用`./gladterm list --json`。每个编号只在所属服务实例内有效，以下示例中的`1`请替换为实际编号。

```sh
./gladterm open -- bash --noprofile --norc -i
./gladterm open --detach -- bash --noprofile --norc -i
./gladterm list
./gladterm attach 1
```

**交接控制权**　在另一个终端运行`./gladterm attach 1 --watch`只读观察。在原窗口按**Ctrl+Shift+O**，点**交出控制权**，再到旁观窗口点**接管**。只有一条连接可以输入、调整尺寸或滚动。关闭控制窗口会交出控制权，列表显示`controlled`或`detached`。[本地和SSH交接](docs/remote.md#hand-off-control-between-machines)使用同一个服务。另见[手机访问](mobile/README.md)。

如果只需在另一台电脑或手机上[临时查看终端文字](docs/remote.md#pair-without-ssh)，按**Ctrl+Shift+H**，选择**共享这台电脑**。同一网络选**局域网**，跨网络选[Cloudflare Tunnel](docs/remote.md#use-your-own-cloudflare-tunnel)。没有域名也可以试用，在主机上运行`cloudflared tunnel --url http://127.0.0.1:7676`，填入临时的`trycloudflare.com`域名即可。建议先选只读，私下发送一次性邀请，用完停止共享并关闭隧道。

要[通过SSH使用对话](docs/remote.md#pick-up-a-running-claude-code-or-codex-session)，在主机上运行`gladterm claude --detach`或`gladterm codex --detach`。在桌面按**Ctrl+Shift+H**，连接主机并选择会话。按**F6**可在对话与原版程序之间切换。

要[结束会话](docs/guide/workspace.md#end-a-session)，打开会话列表，点该行的垃圾桶图标，停止正在运行的程序或删除已结束的会话。**两种操作都会删除该会话的终端历史记录，所有人都将无法查看**。按**Y**确认或按**Esc**取消。

**连接出错时**　若服务忙，先在命令面板中选择**分离窗格**，再重试。若`open`已发出请求却没收到回复，先用`gladterm list`查看会话是否已创建，避免重复执行。查询时带上同样的`--socket`参数。指定套接字时必须使用对应的服务或隧道，不会自动启动或改用本机服务。`attach`、`list`、`close`和插件管理命令也不会启动服务。

### 更新与卸载

GladTerm每天向GitHub查询一次是否有新版本，有则在标题栏右侧显示图标。点击图标可查看发布说明和适合你安装方式的更新步骤。GladTerm不会自行下载或安装更新，请求也不包含你的信息和当前版本。可在[设置→关于与更新](docs/guide/README.md#update-notices)中关闭检查。

在Windows上，[运行新的安装程序](docs/windows.md#update)即可更新。以下步骤适用于Linux。

请保留旧版安装器并备份设置。更换预览版本时，请按[升级与回滚说明](docs/linux-release.md#upgrade-without-interrupting-work)先移除旧版独有的辅助文件，再安装新版。

重新安装同一版本时，运行`./scripts/install.sh`。已打开的窗口和服务继续使用各自已加载的版本。要使用新版本，请[重启窗口和服务](docs/guide/README.md#restart-after-an-update)。如需自行停止服务，先用`gladterm list`检查会话，保存工作，再用`gladterm close ID`逐个移除不再需要的会话，例如`./gladterm close 1`。**关闭会话可能终止程序，并会丢弃其历史记录**。已退出的程序仍保留最后一屏。列表清空后才能执行`gladterm stop`，下次启动自动使用新版本。

卸载前，请在方便时按上述步骤停止服务。运行`./scripts/install.sh --uninstall`可移除`~/.local/lib/gladterm`中的安装文件、命令入口、图标和`${XDG_DATA_HOME:-~/.local/share}/applications/gladterm.desktop`。运行中的进程、用户配置、插件和窗口记录会保留。

### 手动运行服务

需要查看日志或设置专用环境时，在独立终端运行`./gladterm serve`。安装包内含libghostty和Alacritty两个终端引擎，可在设置的**终端引擎**中为新会话选择。直接执行`cargo build`只包含Alacritty。要加入libghostty，请先查看[环境要求](docs/vt.md#build-for-other-targets)，再执行以下命令。

```sh
scripts/build_ghostty.py
cargo build --release --locked --features ghostty
./gladterm serve
```

保持服务运行，在另一个终端执行`./gladterm`。GPUI网格随窗口缩放。可选的GTK对照客户端使用固定的初始网格，只显示一个会话。安装`python3-gi`、`python3-gi-cairo`和`gir1.2-gtk-3.0`后，可给`open`或`attach`加上`--ui gtk`。

### 权限与生命周期

- **服务权限**　能访问Unix套接字的人能以你的身份启动任意程序。请将套接字放在私有目录中，切勿暴露到网络。另开实例时，用`./gladterm --socket /absolute/path/control serve`，目录须归当前用户且权限为`0700`。客户端指定同一个套接字。[SSH连接与断线恢复](docs/remote.md)已在隔离的环回连接上测试。
- **会话保留范围**　在前台运行服务时按**Ctrl+C**会结束它的所有会话。服务崩溃、退出登录或系统重启也可能结束会话。重启服务可以清理默认私有目录中拒绝连接的旧套接字，无法恢复已丢失的会话，但受支持的智能体可以[继续原来的对话](docs/agents.md#continuing-after-a-restart)。
- 仅安装可信的[插件](docs/worker.md)。登录和敏感确认请在终端中完成。发送前检查草稿，切换视图时草稿保留在原标签页。

## 开发与研究

接手开发时先看[源码与测试索引](CONTRIBUTING.md#find-the-code-and-a-test)和[开发约定](AGENTS.md)。当前功能见[用户指南](docs/guide/README.md)，[架构说明](docs/architecture.md)介绍各进程和本地协议。[最初的项目范围](docs/conclusions.md)和[首轮架构研究](docs/architecture-study.md)记录早期设计，后续决策见[终端引擎](docs/vt.md)、[桌面客户端](docs/client.md)、[智能体接入](docs/agents.md)和[扩展接口](docs/extensions/README.md)。核心构建不依赖研究工程，各工程单列依赖和构建指令。建议依次构建，以控制内存占用和热降频。

<details>
<summary>复现自动化测试</summary>

```sh
sudo apt install xvfb xauth xdotool xclip vim-tiny python3-numpy python3-pil python3-gi python3-gi-cairo gir1.2-gtk-3.0
cargo test --release --locked
cargo clippy --locked --release --all-targets -- -D warnings
sh -n gladterm
ruff check --no-cache .
cargo build --release --locked
cargo build --release --locked --example startup
./native-ui/build.sh
tests/run.sh
```

`tests/run.sh`创建隔离的Xvfb和HOME，不向个人桌面注入事件。构建桌面端后，运行以下命令将Markdown预览的截图保存在本机的`native-ui/target/`。

```sh
GLADTERM_CAPTURE=1 native-ui/tests/run.sh native-ui/tests/markdown_preview.py
```

[GPUI测试与多标签页资源测量](native-ui/README.md#checks)包括Vim临时文件保存、Claude主题变化、Bash故障恢复和复制粘贴。运行`native-ui/tests/run.sh native-ui/tests/install.py`可在独立HOME和Xvfb中验证安装、升级和卸载。中文输入使用单独的真实输入法实验。[官网](site/README.md#check-the-static-site)有单独的Chromium测试，覆盖演示、下载和在线文档。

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
| 单窗口100个标签页、12路后台重绘 | [Linux预览版的延迟与内存](bench/desktop.md#linux-preview-with-50-and-100-terminals) · [显存与截图](research/display/README.md#100-tabs-in-one-window) |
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

GladTerm采用[Apache-2.0许可证](LICENSE)。外部依赖、工具和素材各自的许可见[第三方声明](NOTICE.md)。新建菜单、标签页和对话中使用的第三方标志见[启动器图标清单](NOTICE.md#product-names-trademarks-and-fair-use)。Daily和发行包使用相同的启动器图标。Linux安装包不含截图。

运行`./gladterm --version`查看构建版本。从Git仓库构建时，还会显示对应的提交。
