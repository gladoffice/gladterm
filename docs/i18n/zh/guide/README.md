# GladTerm使用指南

GladTerm在Linux、macOS或Windows主机上的终端会话中运行你的Shell或程序。桌面窗口连接至该会话。你可以关闭窗口、稍后重新打开，或[切换至另一台电脑](remote.md)，程序仍会继续运行。

| 我想要…… | 从这里开始 |
|---|---|
| 打开Shell、试用构建版本或升级 | [首次启动](#first-launch)·[安装](#build-and-install)·[更新](#update-or-uninstall)·[隔离开发构建](#isolate-a-development-build) |
| 复制、粘贴、搜索、截图、使用输入法或屏幕阅读器、显示图片 | [终端和键盘](terminal.md)·[图片](terminal.md#show-pictures)·[截图](terminal.md#save-a-screenshot)·[屏幕阅读器](terminal.md#use-a-screen-reader) |
| 阅读Markdown或与智能体协作 | [对话](terminal.md#chat) |
| 排列窗口、分屏或编辑文件 | [设置标签页颜色、复制或重新打开标签页](workspace.md#arrange-tabs-and-panes)·[将标签页或窗格移至新窗口](workspace.md#move-work-to-another-window)·[拆分固定的停靠栏](workspace.md#split-a-pinned-dock)·[编辑器](workspace.md#edit-a-local-file)·[从文件管理器打开文件](workspace.md#open-files-with-gladterm)·[大文件](large-files.md)·[代码折叠](editing.md#fold-code-in-the-file-editor)·[搜索索引](index.md)·[Git](workspace.md#inspect-git-changes) |
| 编辑图片、播放声音或视频、打开压缩包 | [图片编辑器](workspace.md#edit-a-picture)·[声音](workspace.md#play-a-sound-file)·[视频](workspace.md#play-a-video)·[压缩包](workspace.md#extract-and-compress-archives)·[Office文档](workspace.md#preview-an-office-document)·[其他格式的预览](workspace.md#preview-other-formats) |
| 跟踪智能体或查找正在运行的Shell | [会话和通知](workspace.md#sessions-and-notifications)·[重新连接和恢复](workspace.md#reattach-and-restore)·[智能体状态](../agents.md#status-of-agents-without-events)·[重启后继续智能体对话](../agents.md#continuing-after-a-restart) |
| 更改颜色、字体、快捷键或启动行为 | [自定义GladTerm](../customize.md)·[偏好设置](configuration.md)·[操作参考](../actions.md) |
| 添加适配器或更改新会话的行为 | [扩展指南](../extensions/README.md) |
| 通过Shell、脚本或智能体控制窗口、终端和智能体 | [命令行和Lua](../cli.md)·[全部命令](../commands.md)·[智能体权限](../cli.md#permissions-of-agents)·[MCP](../mcp.md)·[从WezTerm迁移](../wezterm.md)·[兼容性](../compatibility.md) |
| 通过SSH连接或用手机查看任务 | [桌面和移动设备访问](remote.md) |
| 解决错误 | [故障排除](troubleshooting.md) |

## 首次启动

[安装](#build-and-install)后，在桌面应用启动器中选择**GladTerm**或运行`gladterm`。首次启动会打开一个终端。点击**新建窗格**可打开**文件**、**Git**和**会话**。如需在启动时将文件和会话面板显示在左侧，请在[启动](configuration.md#startup)中启用停靠栏。之后启动时会尽可能[恢复主窗口](workspace.md#restore-a-window)。如需新开窗口，右键点击启动器并选择**New terminal window**（新建终端窗口），或运行`gladterm open`。

快速体验时，请在项目中使用普通Shell，不要使用自定义启动脚本。

1. 在项目目录中运行`gladterm`。在Shell中输入`pwd`。请使用主窗口进行此次体验，因为`gladterm open`不会改动已保存的布局。
2. 将鼠标悬停在“**+**”上方，选择**向右分屏**，然后点击**终端**在原Shell的右侧打开第二个Shell。**Ctrl+Shift+Space**在窗格之间循环切换。按**Ctrl+Shift+P**按名称查找命令。
3. 点击右上方的“**×**”并选择**保持运行**。在原终端中运行`gladterm list --details`。列表中应该还能看到这两个会话。
4. 运行`gladterm`。两个Shell应重新并排打开。要结束某个Shell，请在其中输入`exit`。会话移除前，GladTerm会一直保留它最后一屏的内容。

服务按需启动，并继承启动环境，包括`SHELL`和`PATH`。其他终端的变量（如`TMUX`和`TERM_PROGRAM`）不会传给会话。如果确实需要设置这类变量，请使用[`startup.lua`](../startup.md)或Shell的启动文件。如果未设置`SHELL`，则退回使用`/bin/sh`。Windows[优先选择PowerShell](../windows.md#shells)。会话只有在服务持续运行时才会保留。注销可能导致用户进程停止，重启电脑则会结束这些进程。之后，受支持的智能体可以[继续原来的对话](../agents.md#continuing-after-a-restart)。

如需运行特定程序，请将其命令放在`--`之后，例如`gladterm open -- top`。要在不打开桌面窗口的情况下启动Shell，请使用`gladterm open --detach`，之后再通过会话列表连接。

## 构建和安装

要使用已发布的Linux构建版本，请选择[网站安装脚本](../linux-release.md#install-with-the-website-script)、[Nix](../linux-release.md#run-or-install-with-nix)或[发行版软件包](../linux-release.md#install-a-system-package)。在Mac上，按照[macOS上的GladTerm](../macos.md)安装早期预览版。Windows 11也有新的预览版，提供未签名的安装程序。参见[Windows上的GladTerm](../windows.md)。

要构建GladTerm，需要运行X11或Wayland的Linux桌面环境、可正常运行的Vulkan或OpenGL驱动、[rustup](https://rustup.rs)、C编译器、pkg-config及Python 3。对于[精简版FFmpeg](../../native-ui/README.md#build-and-run)（可播放视频和部分音频文件，也能显示HEIC照片），还需安装make、pip，在x64上还需安装nasm。桌面应用构建时使用Python更新译文。使用`pipx install OpenCC==1.4.1`安装上游OpenCC，并确保重新生成繁体中文时PATH中有`opencc`。在Ubuntu上，常用的构建和字体软件包如下。

```bash
sudo apt install build-essential nasm pkg-config python3 python3-pip pipx libxkbcommon-dev libxkbcommon-x11-dev \
  libwayland-dev libfontconfig1-dev libfreetype-dev fonts-dejavu-core \
  fonts-noto-core fonts-noto-cjk fonts-noto-color-emoji
```

请选择适用于你系统的图形驱动，例如对于Mesa支持的硬件，可使用`mesa-vulkan-drivers`。在仓库根目录构建两个项目。`rust-toolchain.toml`指定整个仓库使用Rust 1.100.1，第一条命令会在需要时安装该版本。

```bash
rustup toolchain install
cargo build --release --locked
./native-ui/build.sh
./gladterm
```

如需在构建目录以外保留一份副本，请以平时使用的账户运行安装程序。

```bash
./scripts/install.sh
~/.local/bin/gladterm --help
```

安装程序将副本放在`~/.local/lib/gladterm`，将启动器放在`~/.local/bin`，将桌面条目和图标放在`$XDG_DATA_HOME`（通常为`~/.local/share`）下。如有需要，请将`~/.local/bin`加入Shell的`PATH`。在本指南使用`gladterm`的地方，也可以使用仓库中的`./gladterm`。

## 更新或卸载

请按当初安装GladTerm的方式更新。[安装指南](../linux-release.md)详细介绍了每种软件包。

| 安装方式 | 更新 |
| --- | --- |
| 网站脚本 | 再次运行`curl -fsSL https://gladterm.com/install.sh \| sh` |
| tar.gz压缩包 | 解压新的压缩包并运行其中的`scripts/install.sh` |
| deb、rpm或Arch软件包 | 下载新的软件包，并使用`apt`、`dnf`、`zypper`或`pacman`[安装](../linux-release.md#install-a-system-package) |
| AppImage | 用新文件[替换原文件](../linux-release.md#run-an-appimage)，并使其具有执行权限 |
| Nix配置 | 运行`nix profile upgrade gladterm` |
| macOS应用 | 退出GladTerm，然后替换Applications（应用程序）中的副本 |
| Homebrew | 运行`brew update && brew upgrade --cask gladterm` |
| Windows安装程序 | [运行新的安装程序](../windows.md#update) |
| Windows ZIP包 | 结束会话并关闭所有窗口。在GladTerm文件夹中打开PowerShell，运行`.\gladterm.exe stop`，再关闭PowerShell。然后[替换文件夹](../windows.md#update) |
| 本地源码 | 检出新版本并按以下步骤操作 |

已打开的窗口和正在运行的服务保留已加载的版本。[重启窗口和服务](#restart-after-an-update)后即可使用新版。

### 更新后重启

**设置→关于与更新**中的**重启窗口**，或`gladterm restart window`命令，会启动已安装的桌面应用并恢复原来的窗口。会话继续运行。同一进程的所有窗口一起重启。如果其中任何一个窗口有未保存的编辑、草稿、未完成的工作（例如文件操作）、其他主机的标签页或插件视图，GladTerm会拒绝重启，不进行任何更改。如果新程序在20秒内无法启动，原有窗口保持不变。`startup.lua`和`window.lua`不会再次运行。

**重启服务**或`gladterm restart service`会替换本地服务。**这会终止所有终端会话**。GladTerm会先列出会话（包括没有标签页的会话）及其中运行的程序。确认前不会结束任何会话。之后恢复布局，Shell在各自目录中重新启动，但不保留原来的历史记录。若已启用**恢复上次布局**和**继续智能体对话**，打开相应标签页即可[继续](../agents.md#continuing-after-a-restart)已保存的智能体对话。如果在你看过列表后又有会话或其他程序启动，GladTerm不会结束任何会话，而是显示新的列表。与列表中某个程序同名的程序会直接结束，不会再次询问。请先保存你的工作，在重启完成前不要在这些终端中启动任何程序。

- 重启服务前，必须关闭其他GladTerm进程，例如使用自身`--socket`的窗口。绝不会重启其他套接字上的服务或远程主机上的服务。
- 对于命令（包括来自智能体的命令），窗口显示类似[权限询问](configuration.md#cli-permissions)的问题。它绝不会抢占键盘焦点。请点击答案，或先按**Ctrl+Alt+G**。始终允许的授权不涵盖此项操作。
- 没有打开的窗口时，`gladterm restart service`会输出列表，并输出一个值。带上`--yes VALUE`再次运行，结束的就只是列表中的这批会话。请在GladTerm之外运行此命令。
- 如果重启中途停止，新窗口会说明原因，并给出布局文件的名称。运行`gladterm layout restore --file FILE`以打开缺失的部分。
- Nix和AppImage的每个版本均保存在各自的文件夹内，因此无法直接将旧副本重启成新版本。GladTerm会拒绝重启并说明原因。请关闭其窗口并打开新版。如果新版本的关于页面显示服务版本较旧，请从该窗口重启服务。在此之前所有会话仍继续运行。
- 如果服务已经是安装的版本，询问时会说明重启不会改变版本。
- 在Windows上，安装程序需要先将新版程序安装到位。ZIP副本无法在运行时替换，参见[更新](../windows.md#update)。

如果正在运行的服务与已安装的版本不一致，关于页面会注明。可以通过同样的方式重启旧版本的服务。

### 更新通知

启动约五秒后，GladTerm向GitHub查询最新的GladTerm版本，之后每天查询一次。如果存在更新的版本，标题栏右侧会显示图标。点击图标可阅读发行说明、了解如何更新当前安装的版本，以及在浏览器中打开发布页面。**忽略此版本**隐藏图标，直到出现新的发布版本。GladTerm绝不会下载或安装更新。

关闭**设置→关于与更新**中的**检查更新**即可停止自动查询。即使关闭自动查询，同一页面的**立即检查**和**检查更新**命令仍然可用。如果自动查询失败，不会显示通知，而是等到第二天再查。

每次查询只向`api.github.com`发送一个HTTPS请求，以获取公开的[最新版本](https://api.github.com/repos/gladoffice/gladterm/releases/latest)。仅包含请求标头`Host`、`Accept: */*`及`User-Agent: GladTerm`。不携带任何标识符、账户信息或已安装的版本号。与任何请求一样，GitHub可以看到你的IP地址。GladTerm遵循`HTTPS_PROXY`、`ALL_PROXY`及`NO_PROXY`环境变量。它将上次查询的时间、最新版本及你忽略的版本保存在状态目录中的`update.json`，通常位于`~/.local/state/gladterm`，这样其他窗口和下次启动时就不必再次查询。

### 更新本地源码版本

1. 构建两个项目。在不同预览版本之间更新时，请参见[升级指南](../linux-release.md#upgrade-without-interrupting-work)。如需重新安装同一构建版本，重新运行`./scripts/install.sh`即可。已打开的窗口和正在运行的服务继续使用原先加载的版本。
2. 如需切换至新版本，请[重启窗口和服务](#restart-after-an-update)。如需手动停止服务，请先查看`gladterm list --details`。完成每个你打算移除的会话中的工作，并保存本地草稿。**运行`gladterm close ID`会移除相应的会话，并且可能终止其中正在运行的程序**。将`ID`替换成当前服务中的会话编号。已经退出的会话也要移除。
3. 列表为空后，运行`gladterm stop`。下次运行`gladterm open`时会启动更新后的本地服务。如果仍需要某些会话，可以推迟这一步。

### 卸载

在本地源码目录运行`./scripts/install.sh --uninstall`。正在运行的进程、设置、插件和已保存的窗口状态均保留不变。

## 隔离开发构建

已安装的启动器和本地源码目录通常使用同一个本地服务。要测试另一个服务而不影响日常会话，请使用私有套接字。在一个终端中进入本地源码目录，运行以下命令并让它保持运行。

```bash
dev=$(mktemp -d)
printf '%s\n' "$dev"
./gladterm --socket "$dev/control" serve
```

再打开一个终端，进入同一个源码目录，将示例中的目录替换为刚才输出的目录。此测试的**每一条**命令都保留`--socket`前缀。

```bash
dev=/tmp/REPLACE_WITH_PRINTED_DIRECTORY
./gladterm --socket "$dev/control" open --cd "$PWD" --workspace Dev
./gladterm --socket "$dev/control" list --details
```

明确指定套接字时，需要已有服务正在运行。在此模式中，那些只能在本地启动智能体的桌面快捷方式不可用。如需进一步隔离偏好设置、启动脚本及已保存的布局，请在启动服务及窗口之前，在**两个**终端中将`XDG_CONFIG_HOME`和`XDG_STATE_HOME`设置为全新的绝对目录。Shell仍使用你的账户及个人文件。结束后，请完成测试会话中的工作，并在第一个终端中按**Ctrl+C**停止前台测试服务。
