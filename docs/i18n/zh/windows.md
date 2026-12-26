# Windows上的GladTerm

Windows版GladTerm是尚未签名的新预览版。1.0.0-alpha.0.dev.8之后的[发行版本](https://github.com/gladoffice/gladterm/releases)包含x64和ARM64的安装程序及便携ZIP包。真机测试极少，因此请另外准备一款终端。

GladTerm面向Windows 11。安装程序也接受Windows 10的1809版或更高版本，但尚未测试。服务、窗口和软件包的自动化测试在GitHub的x64 Windows Server及ARM64 Windows 11上运行，两者均没有显卡。服务测试使用真正的PowerShell、cmd、Git Bash，并用替代程序模拟Codex、Claude Code和ACP智能体。

## 选择安装包

| 文件 | 用途 |
| --- | --- |
| `gladterm-VERSION-windows-CPU-setup.exe` | 安装程序 |
| `gladterm-VERSION-windows-CPU.zip` | 无需安装的便携文件夹 |

对于Intel和AMD的x64处理器选择`x86_64`，对于ARM64处理器（如骁龙）选择`aarch64`。Windows的**设置→系统→关于**中的**系统类型**会显示你的系统类型。两种软件包均无需管理员权限或Visual C++运行库。

将下载文件的校验和与旁边的`.sha256`文件进行比较。

```powershell
Get-FileHash .\gladterm-*-setup.exe
```

你还可以通过[GitHub CLI](https://cli.github.com/)检查文件是否由GladTerm的发行工作流构建。请指定准确的文件名。

```powershell
gh attestation verify gladterm-VERSION-windows-x86_64-setup.exe --repo gladoffice/gladterm --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml
```

## 打开未签名的安装程序

GladTerm暂时没有代码签名证书。因此，通过浏览器下载安装程序后，Microsoft Defender SmartScreen会阻止其运行，显示**Windows protected your PC**（Windows已保护你的电脑），并提示发布者未知。

1. 先比较校验和。
2. 选择**更多信息**，再选择**仍要运行**。

SmartScreen分别统计每个未签名文件的下载次数，因此每个版本都会重新出现警告。你的组织可以移除**仍要运行**选项。Windows 11上的**智能应用控制**可能会完全阻止运行未签名的程序，且没有绕过方式。关闭它会影响整台计算机，所以不要仅仅为了使用GladTerm而关闭。

对于ZIP包，请打开下载文件的**属性**，选中**解除锁定**，再进行解压。否则，Windows可能会针对里面的每个程序发出警告。在PowerShell中，`Unblock-File`具有相同作用。

## 安装

安装程序提供英文或中文版，会将GladTerm复制到你账号下的`%LOCALAPPDATA%\Programs\GladTerm`。它会在开始菜单中添加**GladTerm**，并提供两个选项。

- **Add the gladterm command to PATH**（将gladterm命令加入PATH）默认选中。之后请重新打开一个终端。
- **Add "Open in GladTerm" to the menu of folders**（将“在GladTerm中打开”加入文件夹菜单）默认未选中。在Windows 11中，该菜单项位于**显示更多选项**下。

已安装的GladTerm可通过资源管理器中的**打开方式**打开任意文件。只有你[自行选择](guide/workspace.md#open-files-with-gladterm)时，它才会成为某种文件类型的默认程序。卸载程序会移除该选项。

要使用ZIP包，请将文件夹解压到你有写入权限的位置，并打开`gladterm-start.exe`。`gladterm.exe`是命令行工具。便携版与安装版共用相同的设置和会话。它不会自行注册到**打开方式**中。不过你可以在打开方式中自行选择`gladterm-start.exe`。

## 更新

运行新的安装程序以覆盖旧版本。如果会话服务正在运行，安装程序会询问如何处理。

- **Keep all sessions running**（保持所有会话运行）为默认选项。安装程序将正在使用的程序移走，后缀改为`.exe.old-1`，然后将新程序放到原位置。运行中的会话和已打开的窗口仍使用旧版本。要切换版本，请[重启窗口和服务](guide/README.md#restart-after-an-update)。下次更新会移除旧文件。
- **End all sessions**（结束所有会话）还会结束其中的程序。如果某个会话未能结束，就不会更改任何文件。
- **取消**不会改变任何内容。

安装程序在替换较新版本前会询问你。静默安装则会直接替换，不再询问。

如果你打算结束会话，请在GladTerm外部运行安装程序。否则安装程序本身也会被结束。

对于ZIP包，请先结束会话，运行`gladterm stop`，关闭窗口，再替换文件夹。Windows不能替换正在运行的程序，因此无法通过重启更新此副本。

## 卸载

使用**设置→应用→安装的应用**。如果有会话正在运行，卸载程序会先询问是否结束这些会话，并等待你关闭打开的窗口。之后会询问是否一并删除设置和历史记录。**否**是默认选项，会将它们保留在`%APPDATA%\gladterm`和`%LOCALAPPDATA%\gladterm`中。你自行添加到程序文件夹中的文件一律保留。

便携版没有卸载程序。请停止服务，再删除其文件夹。

## 管理员权限

GladTerm不会以管理员身份运行。设置、插件和环境属于你的账号，你的所有程序都可以更改它们。通过**以管理员身份运行**或从提升权限的终端启动时，窗口、服务及除了`--version`以外的所有`gladterm`命令都会显示消息后结束。请从开始菜单打开GladTerm，或双击ZIP包中的`gladterm-start.exe`。

如果某条命令需要管理员权限，请在标签页中使用`sudo`。Windows 11 24H2版及之后的版本具备此命令。在**设置→系统→高级**中打开**启用sudo**，并选择默认的**在新窗口中**，或选择**Input closed**（关闭输入），后者将在标签页中显示输出。避免使用**Inline**（内联），因为这样你的账号下任何可以向标签页输入内容的程序，都能向提升权限的命令输入内容。

```powershell
sudo netstat -ab
```

没有`sudo`时，可在单独的窗口中打开提升权限的PowerShell。

```powershell
Start-Process powershell -Verb RunAs
```

管理员通过SSH等网络方式登录时，可能无需询问就立即取得这些权限。GladTerm在那里同样拒绝运行。请使用没有管理员权限的账号登录。

如果关闭了用户账户控制（`EnableLUA`为0），或使用未启用管理员批准模式（`FilterAdministratorToken`）的内置Administrator账号，GladTerm可以正常运行。此时该账号下所有程序权限相同，不存在需要隔离的不同权限。GladTerm从Windows及计算机设置中读取此信息，只有管理员能更改。任何选项或环境变量都无法改变此行为。

如果以管理员身份启动安装程序，安装结束时它不会提供打开GladTerm的选项。安装程序不能结束会话，卸载程序也不能。这种情况下，两者不会作出任何更改，并会让你以普通方式启动。

## 无窗口安装

安装程序基于[Inno Setup](https://jrsoftware.org/ishelp/topic_setupcmdline.htm)，并接受其选项。以下选项便于编写脚本。

| 选项 | 效果 |
| --- | --- |
| `/VERYSILENT /SUPPRESSMSGBOXES` | 不进行任何询问。会话继续运行 |
| `/SESSIONS=end` | 结束所有会话。[以管理员身份运行](#administrator-rights)时，如果服务还在运行，则不做任何更改，并以退出码7退出 |
| `/SESSIONS=cancel` | 如果服务还在运行，则不做任何更改，并以退出码7退出 |
| `/MERGETASKS=folder` | 添加文件夹菜单项。`!folder`移除此项，`!path`不改动PATH |
| `/DIR="D:\GladTerm"` | 安装到另一个文件夹 |
| `/LOG="setup.log"` | 写入日志 |

卸载程序`unins000.exe`接受`/VERYSILENT /SUPPRESSMSGBOXES`。无窗口运行时绝不会自行结束会话。GladTerm正在运行时，它不做任何更改并报错退出。加上`/SESSIONS=end`可结束会话，但已打开的窗口仍会阻止卸载。`/DELETEDATA`会一并删除设置和历史记录。

更新会保留之前的文件夹和选项。

## 桌面

窗口的移动、调整大小和排列由Windows处理。Windows 11中，可将指针悬停在最大化按钮上选择布局。快捷键与Linux相同。AltGr用于输入字符，Ctrl+Alt加上其他按键仍然是快捷键。

编辑器和文件视图遵循Windows的以下规则：

- 文件视图将文件移入回收站。如果驱动器没有回收站，例如大多数U盘和网络文件夹，操作会被拒绝，不会作出任何更改。
- Windows保留或会改动的名称（如`CON`或以句点结尾的名称）会被拒绝。已有文件即使使用此类名称或具有很长的路径，也能正常使用。
- 保存时会保留文件的权限、属性及其他数据流。如果另一程序一直打开该文件，保存会失败，草稿会保留。
- 网络文件夹和云盘尚未下载的文件不会自行展示缩略图或详细信息。
- Windows没有Unix的模式位、所有者和组等概念，所以文件视图会隐藏这些信息。
- Windows不允许普通程序将文件拖放到以管理员身份运行的程序中，因此GladTerm也无法这样做。
- 将文件拖过无响应的程序时，GladTerm也可能暂停，直到该程序响应或退出，因为Windows正在等它的答复。

以下命令尚未提供，菜单和命令面板会省略它们：

- 区域截图和滚动截图。按Win+Shift+S截取并粘贴图片。`gladterm screenshot pane`和`window`可用。
- 桌面取色器和主选区。
- 新窗格的`--env`选项。请在Shell中设置环境变量。

GladTerm使用Windows的OpenSSH客户端连接远程主机。它不能转发到私有套接字，所以隧道使用仅本机能够访问的随机地址和端口。其他登录到同一计算机的用户的程序，在窗口打开期间可能连接此隧道。请勿在多人同时使用的计算机上使用远程主机。

## Shell

新终端会按以下顺序查找程序，并启动第一个找到的程序：PowerShell 7、Windows PowerShell、cmd。如果用户变量`SHELL`中包含程序的绝对路径，则优先使用它。GladTerm也会查找Git for Windows提供的Bash和WSL发行版。

GladTerm会为两种PowerShell的提示符添加标记，说明命令的开始、结束、退出码和当前文件夹。你的配置文件先运行，提示符保持原样。这些标记需要PSReadLine，两种PowerShell默认都会加载它。在其他Shell中，命令可以正常工作，但不提供退出码。要对新标签页禁用标记，请取消选中**设置→终端→在Shell中标记提示符和命令**。PowerShell此时仍会报告当前文件夹。

Windows没有前台进程组。GladTerm将Shell最近启动的程序视为前台程序，而具有独立窗口的程序不算在内。

## 终端结束时

终端会统一管理在其中运行的所有程序。关闭终端时，GladTerm会结束这些程序，包括没有控制台的服务器。自行显示窗口的程序及由其启动的程序保持打开，因为其中可能有未保存的工作。当你离开Codex或ACP智能体时，它们所打开的程序也遵循相同规则。如果智能体的辅助进程崩溃或被终止，由该进程启动的程序会立即结束。智能体的其他程序可以继续运行，直到关闭终端。如果Shell自行退出，不共享其控制台的程序会继续运行。

`gladterm terminal signal`支持`interrupt`、`terminate`和`kill`。其余信号在Windows上没有对应项。

## 停止服务

关闭最后一个窗口后，服务仍保留终端。安装程序可以在服务运行期间[更新GladTerm](#update)。只有在手动替换文件（例如ZIP包中的程序）之前，才需先结束会话并停止服务。

```powershell
gladterm list
gladterm stop
```

仍有会话存在时，`stop`会拒绝执行。重启或注销系统会结束服务及其终端。

## 文件位置

| 文件 | 位置 |
| --- | --- |
| 设置、快捷键、插件、`startup.lua` | `%APPDATA%\gladterm\` |
| 控制套接字和对话事件 | `%LOCALAPPDATA%\gladterm\run\` |
| 服务崩溃记录 | `%LOCALAPPDATA%\gladterm\crash.log` |
| 桌面端的崩溃、错误和警告 | 控制套接字目录中的`desktop.log` |

如果服务崩溃，`crash.log`会附加一行，包括版本、时间、源码中的位置和固定消息。它绝不会包含终端、会话或命令行的文本内容，并在达到64KB后重新开始记录。GladTerm自身代码以外发生的崩溃，由Windows记录在事件查看器的**Windows日志→应用程序**下。

桌面端的错误和警告记录在控制套接字目录下的`desktop.log`中。该文件保留在你的计算机上。里面可能包含你的文件路径，因此发送给任何人之前请先阅读。

首次通知会在`HKEY_CURRENT_USER\Software\Classes\AppUserModelId`下添加名称GladTerm。Windows需要它来显示通知。

设置绝对路径的`XDG_CONFIG_HOME`或`XDG_RUNTIME_DIR`会分别替换第一或第二个目录。此时`crash.log`位于`$XDG_RUNTIME_DIR\gladterm\`。Windows将套接字路径限制为107字节。

与其他系统一样，控制套接字采用Unix套接字。目录只允许你自己的账号访问，套接字继承该权限。GladTerm[不以管理员身份运行](#administrator-rights)。

## npm安装的程序

npm会为Claude Code和Codex等程序安装`.cmd`启动器。GladTerm读取启动器，并直接用Node运行其中的脚本。其他所有批处理文件均通过cmd执行，而cmd无法原样接收所有参数。GladTerm拒绝向其传递引号、百分号或控制字符。

## 限制

- 在运行中的Shell的终端内使用对话视图，仅支持ACP智能体。要新建带对话视图的标签页，请使用`gladterm claude`或`gladterm codex`，或在加号菜单（**+**）中选择**OpenCode**。
- 由终端以其他用户身份或更高权限打开的程序，不会随终端一同结束。
- 命令提示符和Git Bash不会告知GladTerm内置命令（例如`copy`）是否在运行。因此，只要输入过内容，GladTerm关闭这些终端时就会先询问。没有PSReadLine的PowerShell也一样。对于加载了PSReadLine的PowerShell，GladTerm只在命令运行时询问。
- GladTerm无法识别程序是否正在读取不显示的密码。[屏幕阅读器](guide/terminal.md#use-a-screen-reader)此时仍能获取终端文本，但不会得到隐藏的字符。
- 新会话使用libghostty引擎。尚未有人在Windows上实际使用它，其开发者也不测试该ARM64构建版本。**设置→终端→终端引擎**还提供Alacritty选项。

## Build and test the service

Install Rust and the Visual Studio Build Tools with the C++ workload. For the [libghostty engine](vt.md#build-for-other-targets) also install Python 3.12 or later with pip. Without it, leave out the first command and `--features ghostty`. Every session then uses Alacritty. Then build and test from the root.

```powershell
python scripts/build_ghostty.py
cargo build --release --locked --features ghostty
cargo test --release --locked --features ghostty
python tests/windows/test_service.py
```

To run the desktop from a checkout, build it and put it next to the other programs. Then start `gladterm.exe`.

```powershell
cargo build --release --locked --manifest-path native-ui/Cargo.toml
copy native-ui\target\release\gladterm-ui.exe target\release\
python scripts\fetch_7zip.py target\release
```

Videos, HEIC photos and some sounds need an `ffmpeg.exe`, either on `PATH` or the small one of GladTerm. Its build needs a Unix shell and make. Run `python3 scripts/build_ffmpeg.py --target x86_64-pc-windows-msvc` in WSL, on Linux or on macOS, with [make and nasm](../native-ui/README.md#build-and-run) installed. Use `aarch64-pc-windows-msvc` for ARM64. Copy the folder `target/ffmpeg/x86_64-pc-windows-msvc` to the same place in the checkout on Windows, and then run `python scripts\build_ffmpeg.py target\release` there.

The test copies the programs to a temporary folder and keeps all its data there. To try a build beside an installation, set absolute folders of your own for `XDG_RUNTIME_DIR` and `XDG_CONFIG_HOME`.

## Build the packages

Install Rust, Git for Windows, Python 3.12 or later with pip, [7-Zip](https://www.7-zip.org/), [Inno Setup 6.7](https://jrsoftware.org/isdl.php), and the Visual Studio Build Tools with a Windows SDK and the C++ libraries for the target CPU. An x64 computer can build for both CPUs after `rustup target add`. First build FFmpeg on another system and copy it, as described above.

```powershell
python scripts\package_windows.py x86_64
python scripts\package_windows.py --placeholder all x86_64
```

The packages appear in `target\dist`. `tests\windows_package.py` installs, updates and removes them. It changes your account and PATH, so run it only on a disposable computer.

- [resources.rs](../packaging/windows/resources.rs) gives each program its icon, version and manifest during a normal `cargo build`. The manifest selects UTF-8, per-monitor scaling and long paths. GPUI links its own manifest into the desktop, without UTF-8 and long paths. The package script replaces it.
- [gladterm.ico](../packaging/windows/gladterm.ico) comes from `assets/gladterm.svg` with the dark center of the macOS icon, in nine sizes from 16 to 256 pixels. The smallest is drawn pixel by pixel in `assets/gladterm-16.svg`. `wizard.png` is the same picture for the installer window. Run `node scripts/app-icons.mjs` after changing the logo.
- [gladterm-start](../packaging/windows/programs/src/start.rs) opens GladTerm without a console window and shows errors in a dialog. Start menu, folder menu and installer use it.
- [gladterm.iss](../packaging/windows/gladterm.iss) is the installer. Its Start menu entry has the application ID `gladterm`. The desktop sets the same ID for notifications and taskbar pins.
- [fetch_7zip.py](../scripts/fetch_7zip.py) takes `7z.exe` and `7z.dll` out of the official installer of 7-Zip and checks its SHA-256.
- [build_ffmpeg.py](../scripts/build_ffmpeg.py) builds `ffmpeg.exe`. In the workflow, [a job on Linux](../.github/workflows/ffmpeg-windows.yml) does this for both CPUs.
- The programs contain the C runtime. The script refuses a program that needs the Visual C++ runtime, has the wrong CPU or names a local folder.

### How a package is made

The [workflow](../.github/workflows/windows-package.yml) runs only on demand and for a release. A manual run builds and tests both CPUs or the one you choose. Without `--release` the filename has `test` and the commit in it, and the installer shows them. Only the release workflow passes `--release`. The x64 test of a manual run also updates the last two packages of that branch, with a window and a session open.

`--placeholder all` packages stand-ins in place of every program, `--placeholder desktop` only for the desktop. Both test the installer when a program does not build. Add any further file to `stage` in [package_windows.py](../scripts/package_windows.py). The installer copies the whole folder.

The installer relies on this behavior.

- `gladterm list` prints one session per line and starts with its number. `gladterm close ID` ends it. `gladterm stop` ends an idle service.
- `gladtermd.exe` is the service. Its helpers start from the folder where it started, even after its file was renamed.
- Every `gladterm` command except `--version` ends with code 77 if GladTerm [refuses to run](#administrator-rights). The installer then does not offer to open it or try to end sessions, and `gladterm-start` lets the desktop show the message.
- User data is only in the two [folders above](#where-files-are). An uninstallation with `/DELETEDATA` removes both.

### Publish them

The job `windows` in [preview.yml](../.github/workflows/preview.yml) builds and tests the x64 and ARM64 packages for a release and in a manual run on `main`. They need the same checksums and build provenance as the others. If they fail, nothing is published for any system.

Signing, publishing and the text on the release page follow the packages of that job. To leave out ARM64, give the job `arch: x86_64` and correct the [release notes](alpha-notes.md), the READMEs, the website and this guide.

### WinGet

[packaging/winget](../packaging/winget) has the manifest templates. `scripts/winget.py` fills in the version, checksums and links for a folder with the installers or their `.sha256` files. It leaves out ARM64 if there is no such installer. A manual run of the package workflow for both CPUs validates the result. So does a release.

```powershell
python scripts\winget.py target\dist manifests
winget validate --manifest manifests
```

Nothing is submitted. After a release with Windows installers, a maintainer can propose these files in [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) under `manifests/g/GladOffice/GladTerm/VERSION/`. WinGet compares the checksum, so publish the release first and never replace its files. Afterwards the update notice can offer `winget upgrade GladOffice.GladTerm`.

### Code signing

A signature names the publisher and lets SmartScreen carry its trust from one version to the next. It does not remove the first warnings. Since 2024 that is also true for EV certificates. The table follows [Microsoft's comparison](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options) and the [terms of SignPath Foundation](https://signpath.org/terms.html), read in December 2026.

| Option | Cost | Needs |
| --- | --- | --- |
| Azure Artifact Signing | About $10 a month | A paid Azure subscription and an identity check. Open to organizations in the USA, Canada, the EU and the UK, and to individuals in the USA and Canada. Signs from GitHub Actions |
| OV certificate | $150 to $300 a year | An identity check. The key stays on a hardware token or in a cloud HSM. Only the latter works with GitHub Actions |
| EV certificate | $400 a year or more | As above, with a stricter check and no advantage in SmartScreen |
| SignPath Foundation | Free for accepted open source projects | A public code signing policy, multi-factor authentication and an approval of each release. Windows then names SignPath Foundation as the publisher |
| Microsoft Store | Free as MSIX | A developer account and another package format. An EXE installer in the Store still needs an own certificate |

To add a signature, sign the programs in `stage` before the ZIP and installer are made. Then pass Inno Setup a `SignTool`, so that it also signs the installer and the uninstaller. Use a timestamp, or the signature ends with the certificate.
