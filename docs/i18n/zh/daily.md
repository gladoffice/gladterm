# Linux上的GladTerm Daily

在同一账户中重新构建、测试
`./gladterm`时，可使用**GladTerm Daily**进行日常工作。Daily是你所选构建版本的本地副本，
仅在重新安装时更新。

## 安装和启动

使用经过验证的[Linux预览压缩包](linux-release.md#install-a-preview-archive)时，在解压后的目录中运行`./scripts/install.sh --daily`，然后运行`~/.local/bin/gladterm-daily`。这会将预览版安装到Daily配置文件中。

如需从源码安装，请在同一个检出目录中构建两个部分。参见
[桌面指南](../native-ui/README.md)，了解工具链和依赖项。

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh --daily
~/.local/bin/gladterm-daily
```

打开**GladTerm Daily**恢复上一个窗口。
首次启动会打开一个终端。每份安装都有各自的[启动设置](guide/configuration.md#startup)。右键点击
启动器并选择**New terminal window**（新建终端窗口），即可打开新的Shell，而不改动已保存的布局。如果
`~/.local/bin`位于你的`PATH`中，也可以使用以下命令。

| 需求 | Daily | 开发用源码检出目录 |
|---|---|---|
| 恢复上一个窗口 | `gladterm-daily` | `./gladterm` |
| 启动Shell | `gladterm-daily open` | `./gladterm open` |
| 检查会话 | `gladterm-daily list` | `./gladterm list` |
| 在编辑器中打开文件 | `gladterm-daily edit FILE...` | `./gladterm edit FILE...` |
| 重新连接到会话1 | `gladterm-daily attach 1` | `./gladterm attach 1` |
| 查找桌面窗口 | `gladterm-daily cli list-windows` | `./gladterm cli list-windows` |

文件管理器在**Open with**（打开方式）下单独列出**GladTerm Daily**程序。使用它打开的文件会进入Daily窗口。

会话编号属于单个服务。在关闭会话前，请检查命令和会话列表。
普通的`gladterm`安装和
`./gladterm`共用开发配置文件。在帮助示例中，
如果要以Daily为目标，请将`gladterm`替换成`gladterm-daily`。

如需在桌面窗口切换器中区分Daily窗口，
在其Shell中运行`gladterm-daily cli set-window-title "Daily"`。

如需查看两者各自使用的构建版本，请比较`gladterm-daily --version`与
`./gladterm --version`。通过Git检出目录构建的版本包含提交信息，但不标记未提交的
更改。正在运行的服务可能比已安装的文件更旧。

在新的默认本地Daily Bash或Zsh Shell中，不带参数地输入`claude`或`codex`。首先显示原界面。按**F6**在同一窗格内切换至对话。再次按**F6**返回终端，正常退出智能体即可继续使用同一Shell。如果打开对话时智能体退出，输入会暂停，草稿保留在标签页中。点击终端即可继续。

如果**新建Codex**显示的是格式化回复，而输入`codex`后对话显示的是终端副本，请在新的默认Shell中运行`type codex`。[Shell快捷方式](agents.md#bash-and-zsh-shortcuts)应为函数。升级后，旧服务仍可能启动不带快捷方式的Shell。准备关闭会话时，[更新服务](#update-or-remove)。在此之前，**新建Codex**可启动独立的托管对话。

输入`opencode`会打开[支持对话的OpenCode TUI](agents.md#opencode-in-chat)。对于其他已识别的ACP程序，右键点击标签页并选择**新建ACP对话**，即可在新标签页中开启独立对话。如需直接在当前Shell中启动ACP，请运行`gladterm-daily inline opencode --acp`。空闲且草稿为空时，选择**退出ACP**。

Claude Code和Codex的现有别名及函数优先于快捷方式。受支持的Codex选项保留结构化对话功能。子命令、其他参数、管道、重定向及显式启动命令会跳过自动集成。Daily不会改动你的个人启动文件。现有Shell保留当前的定义。有关别名、直接使用CLI、手动配置及禁用的方法，参见[Bash和Zsh快捷方式](agents.md#bash-and-zsh-shortcuts)。

## 哪些内容相互独立

| Daily文件 | 默认位置 |
|---|---|
| 二进制文件和辅助程序 | `~/.local/lib/gladterm-daily/` |
| 菜单条目 | `~/.local/share/applications/gladterm-daily.desktop` |
| 设置、按键、主机、插件、`startup.lua`、`window.lua` | `~/.config/gladterm-daily/` |
| 上一个窗口的布局 | `~/.local/state/gladterm-daily/last-window.json` |
| 上一次搜索的输入 | `~/.local/state/gladterm-daily/search.json` |
| 会话和桌面控制套接字 | `$XDG_RUNTIME_DIR/gladterm-daily-<uid>/` |

菜单条目和图标遵循`XDG_DATA_HOME`。配置和状态遵循
`XDG_CONFIG_HOME`及`XDG_STATE_HOME`的绝对路径设置。未设置
`XDG_RUNTIME_DIR`时，运行时目录默认为`/tmp`。

GladTerm根据实际可执行文件所在目录选择配置文件，
请勿更改安装目录名称。Daily使用自身的默认设置启动。
如需复用自定义项，只将可信的文件复制到其配置目录。
请使用`gladterm-daily`运行[插件](worker.md)和[自动化操作](automation.md)，
包括Lua和MCP。即使在Daily Shell中，开发用源码检出目录内的`./gladterm`
仍然指向开发版本。在不同配置文件之间进行自动化操作时，
请从目标配置文件的窗口列表中取ID，并用`--window ID`明确指定窗口。

Shell和程序保留你平时使用的主目录和XDG环境。两种配置文件都以你的身份运行，
可访问相同的项目、Shell配置和CLI登录状态。
明确的[启动覆盖设置](startup.md)仍对继承这些设置的服务生效。
明确指定`--socket`时，所选服务不受桌面配置文件影响。
进行[远程访问](remote.md)时，请使用主机上的实际套接字。
如需找到Daily套接字路径，请在该主机上、服务所在的环境中运行以下命令。

```bash
printf '%s/gladterm-daily-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
```

如需临时通过局域网共享，请在Daily中按**Ctrl+Shift+H**，按照[不通过SSH进行配对](remote.md#pair-without-ssh)中的说明操作。如需重复通过SSH访问，[移动设备配套应用](../mobile/README.md)默认生成标准配置文件的受限命令。
若要将手机与Daily配对，只需要将该命令在主机上运行的
可执行文件改为`~/.local/bin/gladterm-daily`。
请保留命令中的限制、`mobile`参数和选定的权限。
检查SSH登录使用的运行时目录是否和Daily一致。

## 更新或移除

如需更新，请使用新的构建重复Daily安装步骤。保留之前的解压目录或已编译的检出目录，以便回退。现有窗口和会话
仍运行当前版本。如需同时切换服务，请完成工作，
关闭不再需要的Daily会话并退出其窗口。先查看
`gladterm-daily list`，再运行`gladterm-daily stop`。仍有会话时，服务会拒绝停止。
下次运行`gladterm-daily`时会启动已安装的构建版本。

如需移除副本，请先停止空闲服务，然后运行
`./scripts/install.sh --daily --uninstall`。这会移除已安装的文件、
命令、菜单条目及图标，但不会改动设置、插件、布局和正在运行的
进程。

如需在移除后回退，请在之前保存的目录中运行`./scripts/install.sh --daily`。创建或恢复备份时请使用上述Daily配置和状态路径。

要在不影响自己会话的情况下同时测试两种构建版本，
请在构建完成后运行`native-ui/tests/run.sh native-ui/tests/daily_install.py`。
它使用临时主目录及私有X显示。
