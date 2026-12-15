# GladTerm 原生客户端

当前验证 Linux X11 和 Wayland。客户端用 Unix socket 连接现有 gladtermd，也可经[SSH 隧道](../docs/remote.md)连接远端。每个会话只允许一个控制端，分离后可以换 GTK 接管。所有命令从仓库根执行。

## 桌面平台边界

标签、分屏、Chat、草稿和会话协议留在 GPUI 客户端的功能模块中。依赖操作系统的操作集中在 [platform](src/platform/mod.rs)，按编译目标选择实现。桌面主程序在这个模块之外禁止使用 `unsafe`。

| 功能 | 功能模块负责 | Linux 实现负责 |
|---|---|---|
| 输入与焦点 | 决定切换目标，检查合成状态，等待确认或取消 | [识别输入法和查询 Fcitx5](src/platform/input.rs)，[还原 Wayland 窗口](src/platform/window.rs) |
| 本地与远程连接 | 管理会话、路由、消息格式，发草稿前要求核对 ACP 进程 | [连接本地套接字并校验对端 PID](src/platform/local.rs)，[管理 SSH 子进程和转发套接字](src/platform/ssh.rs) |
| Chat 事件 | 解析 JSONL，跟进新消息，发送前检查日志版本 | [跟踪打开的文件及其变更](src/platform/log.rs)，[处理文件权限和链接](src/platform/files.rs) |
| 插件与 Git | 执行插件协议和超时策略，构造 Git 查询 | [管理子进程、进程组和管道](src/platform/process.rs) |

应用快捷键通过 GPUI 的 `secondary_key` 和 `secondary` 匹配。传给 PTY 的按键由 [grid](src/grid.rs) 按实际修饰键编码。改菜单键位时要保留 Shell 和 TUI 收到的 Ctrl 组合键语义。

目前只有 Linux 实现。移植桌面时还需要检查快捷键提示、主选择区、[配置目录](../shared/plugin_paths.rs)和输入法行为。若需要在目标系统本机启动 Shell，还要单独移植后台的 PTY、进程跟踪和信号处理。可先用远端 Linux 主机验证新桌面客户端。

## 构建和运行

需要 rustup、C 编译器、pkg-config、可用的 Vulkan 或 OpenGL 设备和字体。Ubuntu 可准备 build-essential、libxkbcommon-dev、libxkbcommon-x11-dev、libwayland-dev、libfontconfig1-dev、libfreetype-dev、mesa-vulkan-drivers、fonts-dejavu-core、fonts-noto-core、fonts-noto-cjk 和 fonts-noto-color-emoji。硬件驱动依显卡选择。

```bash
cargo build --release --locked
RUSTUP_HOME="$PWD/target/toolchain" rustup toolchain install 1.100.1 \
    --profile minimal --component rustfmt,clippy --no-self-update
./native-ui/build.sh
./gladterm open
```

临时工具链放在仓库的 target/toolchain。已通过 rustup 安装 1.100.1 的机器可跳过安装。构建脚本优先使用显式 RUSTUP_HOME，然后查找仓库的临时工具链。编译锁定的 GPUI 0.3.0 时，旧版 Rust 1.99 在第一阶段实验中遇到了尚未稳定的 API。

测试机仅有 libxkbcommon-x11.so.0 运行库。优先安装开发包。在同样的 Ubuntu x86_64 环境中也可只为这次构建补上本地链接名，无需改系统目录。脚本识别此链接并设置 LIBRARY_PATH。

```bash
mkdir -p native-ui/target/lib
ln -s /usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so.0 native-ui/target/lib/libxkbcommon-x11.so
./native-ui/build.sh
```

运行 **`./gladterm`** 打开会话列表，或用 **`./gladterm open`** 直接新建 Shell。默认本机服务会按需启动。按回车接回选中的会话，点 New shell 或按 Ctrl+Shift+T 创建新会话。初始列表优先选中空闲且仍在运行的会话。直接关掉列表不会接管任何会话。指定服务器可用 `./gladterm --socket 路径`，连接失败时请先启动对应的服务或恢复隧道，再点 Retry list。

**项目目录**　在项目里执行 `./gladterm open`，或用 `./gladterm open --cd ~/项目`。从普通会话按 Ctrl+Shift+T，新标签沿用这次启动指定的目录，即使已经在 Shell 中执行过 cd。目录由后台保存，不解析提示符。全局启动脚本仍可改写工作目录。从没有选中标签的会话列表新建 Shell，或从使用专用启动器的标签新建 Shell，使用后台默认目录。指定 `--socket` 后，普通 open 默认也使用后台目录，`--cd` 必须填写主机上的绝对路径。

也可以直接打开程序，关闭窗口后用后两条命令查找和重新连接会话。将末尾的 1 替换为实际编号。

```bash
./gladterm open --ui gpui -- /bin/bash --noprofile --norc -i
./gladterm list
./gladterm attach --ui gpui 1
```

在新窗口中键入 `cat tests/guide.txt` 后回车，再按 F6。Reader 支持选中文本、复制 URL 和引用到本地草稿。F5 重载插件。F6 返回终端，Shift+F6 在终端内发送应用的 F6。Ctrl+Shift+C/V 复制和粘贴，应用接管鼠标时按 Shift 拖选。原始网格按窗口大小调整 PTY，Reader 布局变化不会改变 PTY 尺寸。插件失败后按页脚提示恢复键入。

**顶栏**　点左上角图标打开常用菜单。点击命令，或用 ↑ ↓ 选择后按 Enter。按 Esc 或点菜单外关闭。将鼠标停在标签上可查看完整名称，点 + 旁的下拉箭头搜索标签。拖动顶栏空白处移动窗口，双击请求最大化或还原。右侧依次为最小化、进入或退出全屏、关闭窗口。终端和阅读视图之间用右侧的 Terminal 和 Reader 或 Chat 切换。窄窗口会收起搜索与分屏按钮，快捷键仍然可用。

**标签名称**　右键点击标签或按 Ctrl+Shift+R 为整个分屏组改名。名称留空时恢复默认标题。Ctrl+Shift+G 按名称或会话编号搜索本窗口的标签，用方向键和 Enter 切换。恢复窗口时一起恢复标签名称。

**鼠标**　Chat 或 Reader 里先拖选再右键，可复制可见文字，输入区打开时还可引用到草稿。输入框的右键菜单支持剪切、复制、粘贴和全选。在普通终端用右键复制或粘贴。程序接管鼠标时用 Shift+右键。右键菜单中按 ↑、↓ 或 Home、End 选择可用命令，Enter 执行，Esc 关闭。未选命令时按 Enter 不会提交草稿或触发 Shell。菜单粘贴和快捷键使用相同检查，不附加回车。

**插件**　Ctrl+Shift+P 在当前标签切换 Reader、叠加规则或停用插件。停用后 F6 交给前台应用。在 Install / update… 选择本机 Lua 或 JSON 文件，或复制绝对路径后点 Paste path。确认安装后选中脚本并点 Apply。草稿上的 [Alt+1 到 Alt+3](../docs/images/native-actions.png) 由脚本定义。[开发接口和使用方法](../docs/worker.md)。

**前台程序**　默认由 Match foreground app 选择[应用适配器](../docs/worker.md#按前台程序选择适配器)。须同时构建新版本的后台和客户端。进入 Codex 后按 F6 可在[本地草稿](../docs/agents.md#在原版应用里交接草稿)编辑和引用文字。选择 Rust Lens 可固定为通用投影。切换程序后 F5 重新识别。

**应用事件**　在本地 GPUI 窗口点左上角图标，选择 **New Claude Code** 或 **New Codex**，也可以按 Ctrl+Shift+A 或 Ctrl+Shift+D。也可运行 [`./gladterm codex`](../docs/agents.md#一键启动-codex) 或 [`./gladterm claude`](../docs/agents.md#一键启动-claude-code)，用 `--cd ~/项目` 选择目录。识别到空提示时自动进入 Chat。消息、输入框和原版状态栏独立显示。Enter 发送，Shift+Enter 换行，F6 回原屏。可选用[Lua Hook](../docs/worker.md#给内置-chat-添加-lua-hook)。回复会明文暂存到会话关闭为止。直发需要配套新版后台、启动器和受支持的提示行。

**ACP 会话**　`./gladterm run opencode --acp` 打开 [ACP Chat](../docs/agents.md#双向-acp)。F6 查看诊断。Chat 的 Adapter 面板解释事件来源、输入方式和当前发送条件。

**用户启动适配器**　用 `./gladterm plugin install plugins/status.adapter.lua` 安装可信的 Bash 示例，运行 `./gladterm run status`。按 F6 查看提示符和命令退出码，Ctrl+Shift+E 打开三行草稿框。Alt+1 到 Alt+3 插入[本地模板](../docs/worker.md#输入模板和原屏复核)，匹配 Bash 空提示时可回原屏复核粘贴。从会话列表接回后，F6 仍使用已安装的同名适配器。[开发和卸载](../docs/worker.md#编写启动适配器)

**草稿历史**　在可编辑的 Reader 里按 Ctrl+S 保存，Ctrl+R 搜索，Esc 取消。点 Copy draft 或复核粘贴成功后也会自动收录。每个标签最多保留 32 条，分离或关窗就清空。草稿输入至少三个字符后会提示匹配的历史前缀。启动适配器还能定义以 `/` 开头的命令。Tab 接受补全，回车仍换行。[用法和边界](../docs/worker.md#草稿历史与补全)

**本地事件**　给 `open` 或 `attach` 加 `--events FILE`，F6 打开事件流。可用 `--rich` 直接打开。点 Draft 或按 Ctrl+Shift+E 展开本地输入区，点 Quote 引用当时的正文。卡片更新不覆盖草稿。Ctrl+Shift+P 在 Session events 和 Rust Lens 间切换。前者跟随本机追加的 JSONL，后者读取终端网格。第三方插件只有通过 `--events FILE --plugin FILE` 显式配对才会收到记录。符合条件的 Codex 可在原屏复核粘贴，其他来源可复制。发送和权限操作留在原屏。[事件来源和实测范围](../docs/agents.md) · [Lua 样例](../docs/worker.md#用-lua-接自己的事件文件)。

**行内操作**　[给匹配文字加上按钮](../docs/worker.md#在文字旁插入操作)。试用 Lua 的工单追问或独立 Rust 示例的链接引用。按钮参与 Reader 排版，原始终端的列数和光标不随按钮变化。

**插件卡片**　用 [facts 和 actions](../docs/worker.md#排列信息字段和按钮) 添加自动分栏的摘要、整行信息和按钮组。点击字段复制值。屏幕插件的每个按钮都可以有自己的表单。点带省略号的按钮填写，Enter 换行，Add to draft 交给插件生成草稿。Esc 取消。切换标签、离开 Reader 或 F5 重载会丢弃未提交字段。[Git 审查和链接格式示例](../docs/worker.md#给卡片操作加表单)

**任务卡片**　两张以上的任务卡会显示统计栏。点 Collapse finished 批量折叠已结束的任务，Expand finished 展开。进度更新保留选区，正文或状态变化后重新展开对应卡片。[插件用法](../docs/worker.md#任务卡片) · [各工具事件的含义](../docs/agents.md#工具调用卡片)

**本地追问**　在事件视图按 Ctrl+Shift+E，点任务卡片的 [Follow up…](../docs/agents.md#针对一次工具调用追问)。选择问题，决定是否引用详情，填写备注后点 Add to draft。问题和备注只追加到草稿，事件插件收不到它们。[自定义问题](../docs/worker.md#自定义追问)

**阅读布局**　[内置 Reader](../docs/images/native-rich-reader.png) 支持行内 Markdown 和 Rust、Python、JavaScript、JSON 代码高亮。Diff 标出新旧行号和单行替换里的变化。Changes only 隐藏上下文，Show context 恢复。带 Markdown 的消息卡可在 Source 和 Preview 间切换。插件可指定成组的段落，选择普通卡片、带行号的代码块或 Diff，给[每张卡片添加操作](../docs/worker.md#给一张卡片添加操作)，还能设置本地草稿的行数、字体和位置。[试用可侧排的输入区](../docs/worker.md#编排输出和输入区)。调整窗口和折叠卡片都不会向 PTY 发送鼠标事件。F6 返回网格后按实际窗口更新终端尺寸。

**Linux 选择与粘贴**　网格选中文字后松开鼠标会写入系统主选区（PRIMARY）。中键或 Shift+Insert 粘贴主选区，Ctrl+Shift+V 仍用普通剪贴板。两者都检查终端控制字符和粘贴模式。应用接管鼠标时，中键交给应用，按住 Shift 可临时选择。主选区可被其他桌面应用读取，选择私密文字时请留意。

**搜索终端输出**　在网格按 **Ctrl+Shift+F** 打开[查找](../docs/images/native-find.png)。按原文匹配，区分大小写。自动折行会拼回一行，隐藏字符不会出现在结果里。最新的匹配行排在最前。单击或用 ↑ ↓ 选择，Ctrl+Shift+C 或 Copy line 复制整行，Esc 返回。主控按 Enter 可跳到该行所在屏幕，Shift+End 回到最新输出。程序启用焦点报告时，打开查找或切换标签仍保留滚动位置。重新键入会跟回最新输出。只读窗口可以查找和复制，不能移动共享视口。

搜索按需读取当前屏幕和现存历史（默认 Alacritty 最多 1,000 行历史，文本上限 4 MiB）。每个逻辑行只列一次，标出首个匹配。新输出不会把选中的结果挤走，用 F5 拉取新的快照。若输出或视口已经变化，跳转会被拒绝，请重新查找。此功能不搜索程序未输出的内容、已被覆盖的 TUI 画面或历史日志文件。实验性的 Ghostty 后端尚不支持搜索。

**外观、字体与滚动**　按 **Ctrl+,** 打开[设置与配色](../docs/theme.md)，支持按色块修改终端、Chat 和顶栏颜色。新窗口读取控制端的 `~/.config/gladterm/ui.json`。设置过绝对路径 XDG_CONFIG_HOME 时，从其下的 `gladterm/ui.json` 读取。可只写其中一项。选择本机已安装的等宽字体，终端字号范围 10 到 32 像素，Chat 字号 12 到 24 像素，滚轮每格 1 到 20 行。格式有误时从命令行启动查看出错文件，修正后再开窗口。以下是默认值。

```json
{"font_family": "DejaVu Sans Mono", "font_size": 15, "chat_size": 16, "wheel_lines": 3}
```

Ctrl+= 和 Ctrl+- 调整当前标签，Ctrl+0 回到配置的字号。恢复窗口时保留各标签上次的字号。滚轮设置只影响普通历史滚动，应用自己的鼠标事件和备用屏按键保持原样。

**慢连接上的输入**　第一键直接发送。等待后台回复期间积压的相邻原始输入可以一起发送，不越过粘贴复核、滚动或调整窗口的请求。鼠标移动在同一个字符格内不重复发相同的坐标。如果客户端队列已满，终端会暂停键入。按页脚提示恢复后，请先检查或清除原程序里不完整的命令。若后台拒绝了部分按键，连接会断开，后续排队的回车不会重发。

**网格操作**　单击取消选择，拖选后用 Ctrl+Shift+C 或 Ctrl+Insert 复制。双击按空白和标点选择，保留路径、URL 和组合字符。三击选择可见的逻辑行，跨越自动折行。应用接管鼠标时按住 Shift 选择。选中行的内容、样式或折行变化，或滚动和调整行列数时，选区失效。

普通屏上 Shift+Home / End 到历史开头和最新一屏，Shift+PageUp / PageDown 翻页。备用屏仍接收这些组合键。Ctrl+= 或 Ctrl++ 放大当前标签的网格，Ctrl+- 缩小，Ctrl+0 重置。范围 10–32 px，默认 15 px。字号变化会更新前台程序看到的行列数，Reader 布局保持独立。

## 分屏和停靠视图

[查看双窗格和三个停靠区的组合](../docs/images/native-workspace.png)。在项目里运行 `gladterm open`。打开时只有终端，所有停靠区默认收起。点左上角图标，再选 **Layout** 或按 **Ctrl+Shift+L**，再按下表里的单个字母。Esc 退出菜单。

| 菜单键 | 操作 | 直接快捷键 |
|---|---|---|
| R / B | 在当前主窗格右侧或下方新建 Shell | Ctrl+Shift+→ / ↓ |
| N | 在当前标签的窗格和可见的 Yazi 之间轮换焦点 | Ctrl+Shift+Space |
| Y | 启动或找回 [Yazi](../docs/images/native-yazi-dock.png) | |
| F | 打开 [Files 目录树](../docs/images/native-builtin-code.png) | |
| T / X | 打开文本或 [Hex 预览](../docs/images/native-builtin-hex.png) | |
| H / D | 打开 [Git 历史或 Diff](../docs/images/native-builtin-diff.png) | |
| 1 到 9 | 打开相应的[本地 Lua 视图](../docs/worker.md#添加自己的停靠视图) | |

**分屏**　点顶栏中 Terminal 左侧的两个分屏按钮，分别在右侧或下方新建 Shell。[分屏后](../docs/images/native-panes.png)，选中一个窗格可以继续分割。每个新窗格都有独立 PTY，沿用新标签的启动规则。拖动分隔线调整大小，双击分隔线将两侧等分。点击窗格切换输入目标，亮色顶边和页脚的 PTY 编号标记当前窗格。应用接管鼠标时，可用快捷键切换以免点进应用。输入法正在合成或要求确认时，请先看当前窗格的页脚。Ctrl+Shift+W 只分离当前窗格，其余窗格补齐空位。分离后可从 Sessions 接回后台进程。

**临时放大窗格**　选中一个分屏里的主窗格，点 **Zoom** 或按 **Ctrl+Shift+Z**。停靠区仍然可见，其他窗格的程序继续运行。点 **Restore** 或再按一次快捷键可恢复原比例。切换到另一个窗格或标签也会退出放大。窗口恢复使用原来的分屏布局。

**停靠区**　Ctrl+Shift+B、K、J 分别切换左侧、右侧和底部。空白区域首次展开时分别打开 Files、Text、Diff。同一视图在窗口里只有一份。点标题栏的方块图标移到对应边缘，拖动内侧分隔线调宽度或高度，点 − 收起整个区域，点 × 关闭当前视图。切换标签保留三个区域和所选内容。

**原版 Yazi**　需在会话主机安装 `yazi`，让后台的 PATH 能找到它。Y 打开一个独立 PTY，在当前主窗格的启动目录运行，仍适用全局启动脚本。点 − 隐藏后进程继续运行，点 × 转为普通标签。按 Yazi 自己的 q 会退出程序并留下最后一屏，再从 Layout 选 Y 会回收已退出的会话并重新启动。有草稿或只读时优先保留原会话。要看清所有图标，请配置覆盖相应字符的等宽字体。

**项目文件**　视图根目录固定为启动客户端时的本地目录，本地 `gladterm open --cd 目录` 可显式指定。Shell 里的 cd 不改变它。用 SSH 或 `--socket` 连接时，Files 和 Git 读取控制端本地项目，Yazi 访问会话主机。远程终端输出不能改写本地项目路径。

- 在 Files 展开目录，点文件预览。UTF-8 文本按扩展名高亮 Rust、Python、JavaScript、JSON，含 NUL 或非 UTF-8 的文件自动打开 Hex。点一行复制，修改文件后点 Refresh。这里的文件和 Git 视图都是只读的。
- History 显示最近 200 条提交，Project 和 File 可切换仓库和选中文件。点提交看补丁，合并提交对比第一父提交。Diff 的 Working 对比 HEAD 和当前已跟踪文件，包含暂存区和工作区合并后的改动，未跟踪文件不在其中。需要本机有 Git 和至少一次提交。
- 每个目录最多列出 2,048 项，跳过 .git、符号链接和特殊文件。文本与补丁最多预览 256 KiB、4,096 行，单行最多 4,096 字节。代码高亮和 Hex 最多处理前 32 KiB。Git 命令超过 5 秒会停止。
- 请使用可信本地项目。预览禁用外部 Diff 和 textconv，发现仓库配置了 clean 或 process 过滤器时拒绝工作区比较。父目录或 Git 配置在读取中被替换仍有风险。Lua 视图也只应安装可信脚本。

## 工作区和通知

在终端窗口按 **Ctrl+Shift+M** 或点左上角图标 → **Workspaces**。侧栏跟随当前标签所连的服务，包含尚未接入本窗口的 PTY。需要配套的新版后台。若旧服务仍有任务，按[独立服务试用方法](../docs/agents.md#保留旧后台时试用新版)另开一个 socket。

- **Projects** 按服务记录的启动目录分组。可用 `./gladterm open --workspace Web --cd "$PWD"` 指定工作区名。同名可以合并不同目录，点组名折叠，悬停查看路径。点组旁的 + 从该组最早保留的会话继承启动目录和名称。Shell 里后续的 `cd` 不改变组。未声明目录的普通会话归在 Default。
- **Agents** 把待授权和出错的会话排在前面。点行可切到已有标签或分屏，接回后台会话。有其他控制者时只读查看。看板不会回答授权、代发提示或抢占控制权。
- **Inbox** 收到新提醒时，左上角图标会出现黄点。打开 Inbox 标为已读，点消息回到对应 PTY，Clear 清空本窗口的提醒。历史授权请求可能已处理，当前状态看 Agents，操作前核对原程序。

[![原版 Codex 和工作区看板，模型回复来自本机测试服务](../docs/images/native-board-codex.png)](../docs/images/native-board-codex.png)

**识别边界**　Linux 按 PTY 前台进程组的可执行文件识别程序。普通 Shell 里直接启动的 Claude Code、Codex、OpenCode 如果能认出程序名，会显示 Unknown。脚本包装器可能只显示解释器。借助 GladTerm 启动器接入的 Claude Code、Codex、ACP 才从事件推断轮次状态。Completed 表示该轮已结束，不保证工作正确。Claude 同名工具的并发授权在现有事件中无法逐条区分。自定义 Chat 适配器目前只标名称。事件缺失或格式错误时回原程序核对。

**时效和成本**　第一次打开面板建立快照，已有完成记录不会触发新通知。每轮读完后等 2 秒再更新，同一会话快速连续变化只取最近一条提醒。每个窗口最多保留 64 条，彻底关闭的会话从列表移除。收起仍跟踪，点侧栏 × 停止并清空。切换服务也重建列表。关闭应用后没有系统推送。

**脚本**　`./gladterm list --details` 给人读，`./gladterm list --json` 返回服务实例及按 ID 排序的会话。包含工作区、目录、前台程序、PID、控制状态、Agent、状态和最近一次提醒标记。保护好目录与进程信息。概览不含对话、命令参数、原屏和事件文件路径。需要跨主机时指定 `--socket`，路径由服务端解释。

## 标签与会话

**标签**　Ctrl+Shift+T 或 ＋ 使用同一后台的默认 Shell 新建 PTY，每次执行一次[全局启动脚本](../docs/startup.md)。新标签从原屏开始，默认自动匹配，不继承第一项的 `--plugin`、`--events`、`--observe` 或规则。用 Ctrl+Tab / Ctrl+Shift+Tab 或 Ctrl+PageDown / PageUp 循环切换，Ctrl+Alt+1 到 9 直达对应标签，也可以点击标签。切走会挂起后续拉帧并销毁阅读插件，后台继续解析，控制权、最后画面和本地草稿留在标签内。切回来时可短暂看到上一帧，插件状态会重新初始化。程序启用焦点报告时，从 Reader 标签切走或切回也会发送失焦或聚焦通知。草稿输入仍留在本地，只读标签不发送通知。

**接回会话**　点左上角图标，再选 **Sessions**，或在网格、Reader 按 Ctrl+Shift+O 打开[会话列表](../docs/images/native-sessions.png)。按 ↑ ↓ 或 Home / End 选择，按 Enter 打开，或直接点击一行。Switch 切到已有标签，Attach 把后台会话接到新标签，View 查看已结束程序的最后一屏。Watch 表示已有控制端，打开时只读。选择未打开的会话按 W 也可只读。主控在列表中点 Release，对端点 Take control 即可[交接](../docs/remote.md#在两端交接)。打开列表会暂停当前标签的输入和阅读插件。列表按 F5 刷新，接管时仍由服务端检查控制权。接回会话沿用原进程，不重跑启动脚本。

Ctrl+Shift+W 或活动标签内的 × 分离当前窗格。点窗口右上角的 × 会分离所有标签。若受影响的标签里有本地草稿，会出现[丢弃确认](../docs/images/native-close.png)。按 Esc 或点 Keep editing 保留，只有点红色按钮才会丢弃。草稿不写到磁盘，进程崩溃或被强制关闭时无法恢复。后台服务存活时可用 `./gladterm attach ID` 在新窗口接回会话，其他标签按需接入。结束并回收会话用 `./gladterm close ID`。在 Linux glibc 上，移除最后一个会话后持续空闲 3 秒，后台会尝试[归还空闲内存](../bench/soak.md#mvp-清空会话后的内存)。若创建后没能接管，用 `./gladterm list` 查找是否存在已分离的新会话。

**连接中断**　[恢复连接](../docs/remote.md)后，在离线标签按 F5 或点 Reconnect。仅接回同一个服务实例的同一 PTY，保留本地草稿。主控先暂停输入，按页脚提示恢复。若后台已经重启，请先用 Copy draft 取回草稿，再重新打开会话列表。

**Wayland 输入法交接**　通常单击即可进入 Terminal、Reader、Chat、Plugins 或其他标签。输入法正在组词时先完成或取消。检测到 Fcitx5 时，鼠标切换会异步检查它是否响应。超时后看页脚提示，Esc 确认或 F6 取消。确认粘贴后用 Esc 恢复输入。若输入法卡住，请等它恢复再操作。[独立 Sway 与 Fcitx5 实验](../research/display/README.md)

**X11 输入法交接**　使用 Fcitx5（`XMODIFIERS=@im=fcitx`）时，输入法未激活可直接点击或用 F6 和标签快捷键切换。Rime 开启行内预编辑（UseOnTheSpot）后，窗口实际收到过预编辑、且当前已完成选词时，也可直接切换。其他输入法、隐藏候选、激活输入法时的鼠标切换或状态不可用时，看页脚提示完成选词或取消候选，再按一次无修饰的 Esc 确认。F6 撤销待处理的切换。预编辑可见时先完成或取消合成，再发起切换。在草稿里还能用空格选词。离开终端时暂停输入，切换前请先在终端完成选词。

点 Review paste 后若提示等待，按 Esc 进入复核。网格的 Ctrl+Shift+V 直接进入复核，点击 Paste once 才会发给终端。粘贴后和插件异常后，按页脚提示用 Esc 恢复键入。输入法可能先消耗一次 Esc，看到仍在等待时再按一次。Esc 在正常交互的原屏仍会传给应用。

[真实 Fcitx5/Rime 测试](../research/ime/native.md)覆盖隐藏候选、鼠标点击和延迟回车。依赖输入法有序转发并在合成时消费 Esc。[GPUI 0.3.0 的 X11 接口](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#1534)没有把原始输入目标的身份交给控件。其他输入法、失焦重连和输入法服务崩溃仍需单独验证。

可直接执行 `native-ui/target/release/gladterm-ui SOCKET [ID [--watch] [--plugin PATH] [--rich] [--observe] [--events FILE] [--rules FILE]...]`。默认自动匹配。可显式选择可信的 Lua 脚本或预编译程序，详见[插件接口和性能对照](../docs/worker.md)。只有选择 .py 脚本时才运行 Python。安装版优先使用应用目录里的 ui/worker.py，源码构建从编译时的仓库路径读取。插件操作屏幕文本和显式提交的本地草稿，无法知道前台程序是否确实处于安全的文本编辑状态。复核粘贴前请检查实际提示内容。粘贴不会自动发送 Enter。

## 恢复上次窗口

1. 用窗口管理器关闭一个包含两个或更多 PTY 的窗口。若有未发送的草稿，先确认是否丢弃。取消关闭不会写入布局。Ctrl+Shift+W 是分离单个窗格，不会保存窗口。
2. 保持原后台服务运行。在同一控制端运行 `./gladterm`，或通过 `./gladterm --socket 路径` 连接原服务。新建 SSH 隧道后本地 socket 路径可以不同。
3. 在[启动列表](../docs/images/native-restore.png)核对可恢复数量、活动 PTY 和只读数量。按 **R** 或点 **Restore**。想单独接回一个会话仍可直接用 Enter。恢复中按 Esc 取消。

[恢复的窗口](../docs/images/native-restored.png)保留标签顺序、各标签的分屏和分割比例、活动窗格、网格字号及只读设置。若 Yazi 仍在停靠区，也会恢复其位置、尺寸和可见状态。文件、Git 和 Lua 视图保持收起。所有标签从原屏开始，隐藏标签首次选中前不会调整 PTY 大小。之前只读的标签保持只读，已被其他客户端控制的会话以观察模式打开。已移除的会话跳过，若原活动标签已移除则预览改为第一项。若从列表加载到实际恢复之间有人抢先接管，客户端释放这批连接，点 Retry list 重新查看。后台重启后即使会话编号相同也不会提供旧布局。

本机仅保留最近一次正常关闭的多 PTY 布局，单 PTY 关窗不覆盖。保存位置为 `$XDG_STATE_HOME/gladterm/last-window.json`，默认 `~/.local/state/gladterm/last-window.json`，以私有临时文件原子替换。只记录服务实例、窗格布局、Yazi 停靠信息、活动编号和各会话编号、访问模式、字号及 Reader 只读标志。不会从文件启动任何命令或插件。没有保存本地草稿、窗口尺寸、滚动内容或插件参数。它不能恢复崩溃时尚未保存的布局，也不能让进程跨后台重启存活。

交接中关窗会等后台确认权限变更，再保存布局。若保存失败，按 Esc 返回原窗口继续工作，或点 Close without saving 放弃保存。本地文件损坏时，仍可在列表里单独接回会话，修复文件后按 F5 刷新。

## 检查

用 `native-ui/tests/run.sh native-ui/tests/toolbar.py` 在 Xvfb 中启动独立的 Weston 桌面，检查菜单、面板、视图切换、原 Bash 回显、窗口拖动、全屏与恢复、缩放和最小化。需要 Weston 14、NumPy 和下列 X11 测试依赖。用 `GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/claude_chat.py --measure` 在本地固定响应的两轮对话后，测同一 CLI 的 Chat 输入框和原输入框。测量沿用[按键到像素](../bench/desktop.md)方法，另需 PyGObject 和 GDK 3。

以下命令假设使用上面的仓库内工具链。X11 交互测试另需 Xvfb、xauth、xdotool、xclip、python3-gi、gir1.2-gtk-3.0 和 python3-pil。测试脚本使用独立显示器和临时 HOME。若 Mesa 的 lvp_icd.json 路径不同，调整 [run.sh](tests/run.sh) 的 VK_DRIVER_FILES。

```bash
export RUSTUP_HOME="$PWD/target/toolchain"
export LIBRARY_PATH="$PWD/native-ui/target/lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
rustup run 1.100.1 cargo test --release --locked -j4 --manifest-path native-ui/Cargo.toml --workspace
rustup run 1.100.1 cargo clippy --release --locked -j4 --manifest-path native-ui/Cargo.toml --workspace --all-targets --no-deps -- -D warnings
native-ui/tests/run.sh native-ui/tests/daily.py
native-ui/tests/run.sh native-ui/tests/board.py
native-ui/tests/run.sh native-ui/tests/grid.py
native-ui/tests/run.sh native-ui/tests/primary.py
native-ui/tests/run.sh native-ui/tests/pressure.py
native-ui/tests/run.sh native-ui/tests/editor.py
native-ui/tests/run.sh native-ui/tests/history.py
./native-ui/build.sh --example rust_lens
native-ui/tests/run.sh native-ui/tests/flow.py
native-ui/tests/run.sh native-ui/tests/events.py
# 分别需要可独立执行的原版 CLI。模型请求使用本机固定回复
native-ui/tests/run.sh native-ui/tests/codex_chat.py "$(readlink -f "$(command -v codex)")" --hooks
native-ui/tests/run.sh native-ui/tests/codex_chat.py "$(readlink -f "$(command -v codex)")" --no-color
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/claude_chat.py
native-ui/tests/run.sh native-ui/tests/activities.py
native-ui/tests/run.sh native-ui/tests/adapters.py
native-ui/tests/run.sh native-ui/tests/harness.py
native-ui/tests/run.sh tests/opencode_live.py  # 需要 opencode 2
native-ui/tests/run.sh native-ui/tests/automatic.py
native-ui/tests/run.sh native-ui/tests/plugins.py
native-ui/tests/run.sh native-ui/tests/plugins.py --paths
native-ui/tests/run.sh native-ui/tests/actions.py
native-ui/tests/run.sh native-ui/tests/actions.py --readonly
native-ui/tests/run.sh native-ui/tests/actions.py --faults
native-ui/tests/run.sh native-ui/tests/actions.py --cards
native-ui/tests/run.sh native-ui/tests/forms.py
native-ui/tests/run.sh native-ui/tests/inline.py
native-ui/tests/run.sh native-ui/tests/rich.py
native-ui/tests/run.sh native-ui/tests/layout.py --builtin
native-ui/tests/run.sh native-ui/tests/layout.py --redraw
native-ui/tests/run.sh native-ui/tests/layout.py
# 另需 Fcitx5 和 Rime
research/ime/native.sh pane
research/ime/native.sh --on-the-spot split
research/ime/native.sh --on-the-spot history
native-ui/tests/run.sh native-ui/tests/crash.py
native-ui/tests/run.sh native-ui/tests/tabs.py
# Yazi 部分需安装原版 yazi，Git 视图需 git
native-ui/tests/run.sh native-ui/tests/panes.py
native-ui/tests/run.sh native-ui/tests/builtin_views.py
native-ui/tests/run.sh native-ui/tests/dock_plugin.py
native-ui/tests/run.sh native-ui/tests/sessions.py
native-ui/tests/run.sh native-ui/tests/launcher.py
native-ui/tests/run.sh native-ui/tests/workspace.py --failures
native-ui/tests/run.sh native-ui/tests/workspace.py --handoff
# 下两项另需按 docs/remote.md 准备独立 OpenSSH 测试环境
native-ui/tests/run.sh native-ui/tests/sharing.py
native-ui/tests/run.sh native-ui/tests/workspace.py
# 需要先按 docs/vt.md 构建带 Ghostty 的服务
GLADTERM_ENGINE=ghostty native-ui/tests/run.sh native-ui/tests/tabs.py --scale
GLADTERM_ENGINE=ghostty taskset -c 0,2,4,6 native-ui/tests/run.sh native-ui/tests/workspace.py --scale
./native-ui/build.sh --example shape_cache
native-ui/tests/run.sh -c 'import os; os.execl("native-ui/target/release/examples/shape_cache","shape_cache")'
```

[无参数启动](tests/launcher.py)在临时 HOME 里先开窗口再启动后台，点 Retry list 后从空列表创建 Shell。关窗再接回同一 PID，只执行了一次启动脚本。主动新建第二个标签后脚本才再次执行。[后台替换](tests/crash.py)在列表打开后重启测试服务，验证旧列表无法接管重用了相同编号的新会话。

[会话与草稿](tests/sessions.py)通过窗口管理器的关闭请求分离 Bash，再接回相同 PID 并用保留的变量算出 56。另一连接抢先接管时，窗口报告冲突，错误面板的按键没进入后台。后台标签有草稿时取消关窗能复制出原文，明确丢弃后两个控制权释放，四个进程仍存活。Alacritty 和 Ghostty 各验证一次。另在 Alacritty 上接回已结束的第五个会话，从最后一屏双击复制出 archived。Ghostty 的 50 标签测试还从列表末尾用 Home 回到开头，实际点击第一行后继续切换。

[多标签窗口](tests/tabs.py)在 Xvfb 和 Mesa 软件渲染下以 Alacritty 创建 5 个 Bash、执行 5 次启动脚本。通过鼠标和快捷键切换，复制出两个标签中不同的草稿，确认分离后 Shell 仍在。在慢启动时复现了两次首个 Bash 显示算式却没收到回车。追踪看到文字到达控制连接，第一枚回车未到。原先首帧尚未处理时只允许普通文本，现在窗口创建前或打开标签的后台任务内先接收首帧，再接受键盘输入。[输入法测试](../research/ime/native.md)另覆盖切页时的候选词归属。

[窗口恢复测试](tests/workspace.py)从本机关闭窗口，经新 SSH 隧道恢复 PTY 2、1、3。第 2 个 Bash 保留变量与 16 px 字号，另两个只读。换服务重用 ID 后旧布局没有出现。Ghostty、Xvfb、四个逻辑核下，100 个真实 PTY 的一次恢复用时约 80 ms，计时从按 R 到标题显示原先选中的 PTY 99，不含首次打开列表或显示器呈现。随后核对 100 个控制权，向第 99 个发送算式并从该 PTY 读到 81。

`--failures` 验证无法写入、损坏文件、取消恢复后再次点击 Restore。用 `--handoff` 在观察端打开列表时让主控把 PTY 改成 72 列 20 行。接管后运行 `stty size`，返回新窗口的 40 行 100 列。随后暂停测试服务，点 Release 并立即关闭窗口。服务恢复、关窗完成后再次打开布局，该标签仍为只读。

### 大量标签

在同一窗口中，所有标签共用 GPUI 后台执行器。每个标签有两条独立的异步连接，输入命令排队，画面按可见性拉取。隐藏后允许最后一次在途请求返回，停止继续拉取。切回时若后台已释放[增量基线](../docs/vt.md#什么进入核心)，下一份有变化的画面包含所有行。程序和滚动历史仍归 PTY 服务管理。

[100 个 Bash 实测](../bench/desktop.md#单窗口的多标签开销)中，固定四个逻辑核，GUI 线程从旧版的 32 → 130 → 230 变成 30 → 30 → 30。客户端仍然每个标签占两个描述符。大批量打开时需为 GUI、后台和 SSH 转发分别预留描述符。窗口复用同一个绘制表面，见 [Intel 显卡和真实截图](../research/display/README.md#单窗口的百个标签)及[高刷新率对照](../research/display/README.md#高刷新率下的网格更新)。

[连接阻塞测试](tests/crash.py)在两个 Bash 里设定不同变量，暂停私有服务后输入命令，分别立即分离和等待超时。两次都能切回另一个标签计算，并接回原进程。超时后窗口会显示 Disconnected。用 `./gladterm list` 检查控制权，再从新窗口接回。未发出的队列随连接销毁。已经写进套接字的输入可能生效，重新输入前先核对屏幕。

[网格测试](tests/grid.py) 通过真实 PTY 程序对照屏幕像素、系统剪贴板和程序收到的字节。测试仅暂停自行创建的 daemon，验证粘贴待确认和被拒绝时紧随的按键不会进入 PTY。[缓存实验](examples/shape_cache.rs) 在四次窗口绘制中对比 2000 个不同双宽汉字的布局对象身份，弱引用不会延长布局寿命。计时含字符串生成、塑形请求和身份比较，不包含绘制、合成与呈现。

[Reader 对照实验](../research/layout/native.md) 比较按需排版和全量容器，并给出长文档拖选、滚动与窗口变更验证方法。[完整交互测试](tests/flow.py) 另有可选的真实 Claude Code 主题选择场景，需要将 GLADTERM_CLAUDE 指向本地可执行文件。

### 为什么只缓存网格行数据

服务端没有改动的行在客户端复用同一份 `Arc<Vec<Run>>`。颜色在解码新增行时转换一次。每个 run 按服务给出的起始列和宽度单独定位、裁剪。连续单宽 ASCII 共用一个塑形请求，宽字和组合字符单独处理。选区和光标独立绘制。GPUI 的 [LineLayoutCache](https://docs.rs/crate/gpui/0.3.0/source/src/text_system/line_layout.rs#874) 按文本、字体、字号、固定步进等查找当前帧和上一帧的布局，字体库发生变化时失效。

Xvfb 单核 16 的一次实验使用同一份 release 依赖，rustc 1.100.1、优化级别 2、16 个代码生成单元。每帧都有前景色变化。

| 帧 | 额外改动 | 复用上一帧布局 | 生成输入、塑形与比较合计 |
|---|---|---:|---:|
| 0 | 冷启动 | 0 / 2000 | 98.146 ms |
| 1 | 更换首行 50 个字 | 1950 / 2000 | 7.192 ms |
| 2 | 字号 15 改 16 | 0 / 2000 | 117.758 ms |
| 3 | 无 | 2000 / 2000 | 8.342 ms |

这组数据直接验证了复用行为。邻核同时有编译任务，耗时只供观察，不能外推交互延迟。该构建的 `ShapedLine` 本体为 2984 字节。极端情况下 100 × 40 网格每个单元拥有独立样式，如果额外保留 4000 个完整对象，仅本体约占 11.38 MiB。因此现阶段依赖 GPUI 自带的布局缓存。若后续性能分析发现每帧的查找、文本分配或绘制命令构造成为主要开销，再对照更轻量的行级缓存。
