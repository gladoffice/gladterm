# <img src="assets/gladterm.svg" width="36" alt=""> GladTerm · 可编程终端架构原型

Linux 上的 Rust + GPUI 终端。一个窗口可以打开多个真实 PTY。按 **F6** 在字符网格和可重排的阅读视图之间切换。关闭窗口后，Rust 后台继续运行原程序并维护终端状态。默认启动器和阅读插件均使用 Rust，日常运行不需要 Python。

[构建与启动](native-ui/README.md) · [全局启动脚本](docs/startup.md) · [用 Lua 或 Rust 开发插件](docs/worker.md) · [设置与配色](docs/theme.md) · [通过 SSH 控制另一台机器](docs/remote.md) · [手机管理已有终端](mobile/README.md)

[![GPUI 的四个标签，Bash 实际输出的链接带有行内按钮，下方是独立的本地草稿](docs/images/native-tabs.png)](docs/images/native-tabs.png)

**Ctrl+Shift+M** 打开[工作区、Agent 看板和通知](native-ui/README.md#工作区和通知)。按启动目录或工作区名切换会话，点组旁的 + 新开 Shell。在命令行运行 `./gladterm list --details`，脚本可用 `./gladterm list --json`。参见[现有脚本能力和自动化计划](docs/automation.md)。

**Ctrl+Shift+L** 打开 [Layout 菜单](native-ui/README.md#分屏和停靠视图)。按 **R / B** [向右或向下分屏](docs/images/native-panes.png)，**Y** 停靠[原版 Yazi](docs/images/native-yazi-dock.png)，**F** 浏览[项目目录和源码](docs/images/native-builtin-code.png)，**X** 看 [Hex](docs/images/native-builtin-hex.png)，**H / D** 看 [Git 历史和 Diff](docs/images/native-builtin-diff.png)。左、右、底部停靠区默认收起，支持[自定义 Lua 视图](docs/worker.md#添加自己的停靠视图)。

**Ctrl+Shift+F** [查找最近输出](docs/images/native-find.png)，↑ ↓ 选择，Ctrl+Shift+C 复制整行，Enter 跳转。**Ctrl+Tab** 循环切换，**Ctrl+Alt+1～9** 直达标签。**Ctrl+,** 打开[设置](docs/theme.md)，可预览配色、选择等宽字体、分别调整终端和 Chat 字号及滚轮行数。**Ctrl+Shift+H** 管理 [SSH 主机](docs/remote.md)，同一窗口可打开本机和远程标签。点左上角图标展开常用菜单。拖动顶栏空白处移动窗口，右侧可最小化、切换全屏或关闭窗口。选中文字后右键复制，输入框里右键剪切、复制、粘贴或全选。应用接管鼠标时用 Shift+右键。

**双击选词，三击选行**，Ctrl+Shift+C 复制。Ctrl+= / Ctrl+- 调整当前网格字号，Ctrl+0 重置。Shift+Home / End 跳到历史开头或最新一屏。

**Ctrl+Shift+T** 或 **＋** 新建标签，**Ctrl+PageUp / PageDown** 或点击标签切换，**Ctrl+Shift+W** 或 **×** 只分离当前窗格。分离标签或关闭整个窗口前会检查受影响的本地草稿，按 Esc 可保留草稿并返回。

**标签改名和搜索**　右键点击要改名的标签，或按 **Ctrl+Shift+R** 重命名当前标签。按 **Ctrl+Shift+G** [搜索本窗口标签](docs/images/native-tab-search.png)。这两项也在[左上角菜单](docs/images/native-app-menu.png)里。

**Ctrl+Shift+O** 打开[会话列表](docs/images/native-sessions.png)。用方向键和 Enter 切换标签或把后台会话接回当前窗口。关掉所有窗口后，运行 **`./gladterm`** 重新打开列表。选中旧会话后才会接管，点击 New shell 才会新建。X11 下 Fcitx5 报告未激活时可直接使用切换快捷键，出现黄色提示时请先完成选词，再按 Esc 确认。

**恢复上次窗口**　正常关闭含多个 PTY 的窗口，保持后台运行。下次运行 `./gladterm` 时按 **R** 或点 [Restore](docs/images/native-restore.png)，恢复可用标签、原有顺序、当前标签和网格字号。[保存范围和故障处理](native-ui/README.md#恢复上次窗口)。

**Ctrl+Shift+P** 打开[插件面板](docs/images/native-plugins.png)。点 **Install / update…** 选择本地 Lua 或 JSON 文件。若已有同名插件，核对改动后再确认更新。选中脚本后点 Apply。还可以叠加 JSON 规则，或点 Disable 把 F6 交还给当前应用。[安装、切换和卸载](docs/worker.md#管理当前标签的插件)。

**阅读 Markdown 和 Git Diff**　在 Shell 里输出带代码围栏的 Markdown 或运行 `git diff`，按 **F6** 看[代码高亮和变更行号](docs/images/native-rich-reader.png)。点标题折叠，点 Changes only 隐藏上下文。拖选后 Ctrl+C 只复制可见文字，卡片上的 Copy 和 Quote 始终使用整块正文。用 [commands.lua](plugins/commands.lua) 还可以按命令分组，在[宽窗口](docs/images/native-split.png)把草稿移到右侧。点击 Review diff 会把审查问题和变更内容一起追加到草稿。[试用步骤和插件接口](docs/worker.md#编排输出和输入区)

**在正文里操作**　用 [inline.lua](plugins/inline.lua) 给输出里的工单号加上 [Copy 和 Ask…](docs/images/native-inline.png)。选中某个编号旁的 Ask…，填写备注后把问题追加到草稿。按钮会随窗口换行，拖选复制时只得到正文。[运行示例和接口](docs/worker.md#在文字旁插入操作)

**自定义卡片布局**　用 [review.lua](plugins/review.lua) 查看 Git 变更。点[摘要栏](docs/images/native-card-layout.png)中的字段复制行号范围，点 **Test plan** 生成测试问题，或用 [Review…](docs/images/native-form.png) 和 **Explain…** 填写不同的表单。生成的文字只追加到草稿。[信息字段和按钮组](docs/worker.md#排列信息字段和按钮) · [试用步骤和 Lua、Rust 接口](docs/worker.md#给卡片操作加表单)

**任务和工具调用**　用 GladTerm 启动的 Codex、Claude Code 和接入的 ACP 事件可以显示[工具卡片](docs/agents.md#工具调用卡片)。按 **Ctrl+Shift+E** 打开草稿，点 **Follow up…** [围绕某次调用追问](docs/agents.md#针对一次工具调用追问)。Lua 和 Rust 插件可用同一组件显示[任务进度](docs/worker.md#任务卡片)。用 [Bash 示例](docs/worker.md#编写启动适配器)可试用自定义问题。

**按前台程序切换 Reader**　用新版后台启动一个 Shell，运行 `codex`，等原始输入框出现后按 **F6**。在[独立草稿](docs/images/native-prompt-codex.png)里编辑多行中英文，点击 Review paste 回到原屏核对，再点 Paste once。是否提交由你在原程序里决定。已有输入或无法确认空提示时，只提供复制。支持[自己的 Lua 适配器](docs/worker.md#按前台程序选择适配器)。[匹配范围和限制](docs/agents.md#在原版应用里交接草稿)。

**从终端打开 Chat**　在本地窗口点左上角图标，选择 **New Claude Code** 或 **New Codex**，也可以按 **Ctrl+Shift+A** 或 **Ctrl+Shift+D**。新标签使用原标签的启动目录，原程序和草稿留在原标签。两个内置 Chat 都支持[发送前和显示前的 Lua 脚本](docs/worker.md#给内置-chat-添加-lua-hook)。[Claude 截图](docs/images/native-chat-claude.png) · [Codex 截图](docs/images/native-chat-codex.png)

**双向 ACP**　运行 `./gladterm run opencode --acp`，直接在 Chat 提问、查看工具请求、批准一次或拒绝。点 **Stop** 停止生成。F6 查看连接诊断。可选用 Claude 和 Codex 的 ACP 桥。要切回同一个原版 TUI，启动时用 `--native`。[命令、认证和限制](docs/agents.md#双向-acp)

**为什么不能发送**　打开 Chat 右上角的 [Adapter 面板](docs/images/native-chat-adapter.png)，查看事件来源、前台程序、发送方式、Hook 状态和暂停原因。Copy details 只复制面板信息。

**一键启动 Codex**　运行 `./gladterm codex`，或用 `./gladterm codex --cd ~/项目` 指定工作目录。新版默认后台识别到空提示后自动进入 Chat。**Enter** 发送，**Shift+Enter** 换行，**F6** 回原屏。重新接回这个会话时自动绑定。此模式会在本机暂存明文回复，见[保存范围和清理方法](docs/agents.md#一键启动-codex)。只想使用原屏和网格插件时用 `./gladterm open -- codex`。

**一键启动 Claude Code**　运行 `./gladterm claude` 或 `./gladterm claude --cd ~/项目`，自动为原版 CLI 配置本次会话的观察钩子。识别到空提示后自动进入 Chat。**Enter** 发送，**Shift+Enter** 换行，**F6** 回原屏操作命令、审批或查看完整状态。此模式会在本机暂存明文回复。[使用方法和数据范围](docs/agents.md#一键启动-claude-code)。

**Chat 消息**　[任务列表与表格](docs/images/native-chat-markdown.png)显示勾选状态、列对齐、强调和行内代码。拖选表格后复制得到以制表符分隔的文字，可以粘贴进电子表格。点消息上的 Copy 复制完整 Markdown，点代码块上的 Copy code 只复制代码。表格支持最多 8 列，含链接、图片或 HTML 的表格保留文本布局。

**给新程序添加 Chat**　[编写 NAME.chat.lua](docs/chat-adapters.md) 即可复用消息列表、Markdown、工具卡片、独立输入框和 Lua Hook。在本机按 Ctrl+Shift+P，选中已安装的 Chat 适配器，点 **Open Chat tab**。可试用[单行直发示例](plugins/length.chat.lua)和 [OpenCode 2](plugins/opencode/README.md)。这个 Lua 示例从原屏发送，直接发送可用上方 ACP 入口。[OpenCode 截图](docs/images/native-chat-opencode.png)

**用 Lua 接自己的程序**　先阅读 [Bash 示例](plugins/status.adapter.lua)。启动适配器可以执行本机命令。用 `./gladterm plugin install plugins/status.adapter.lua` 安装，再运行 `./gladterm run status`。在新窗口里运行 `true` 和 `false`，按 F6 查看两张退出状态卡片。按 Ctrl+Shift+E 打开[带模板的草稿框](docs/images/native-adapter-input.png)，Alt+1 插入 `pwd`，Ctrl+A 后按 Alt+2 生成 `help pwd`。用 Review paste 核对原屏，Paste once 只粘贴，回车由你决定。[编写启动适配器](docs/worker.md#编写启动适配器)

**找回草稿**　在可编辑的 Reader 中按 **Ctrl+S** 暂存，按 **Ctrl+R** [搜索当前标签的历史](docs/images/native-draft-history.png)。输入至少三个字符后可用 Tab 接受前缀补全。Bash 示例还支持[斜杠命令](docs/images/native-slash-commands.png)，在空行键入 `/br` 再按 Tab 就能得到 `git branch --show-current`。补全只改草稿。[历史范围与命令配置](docs/worker.md#草稿历史与补全)

**自选事件来源**　用 `./gladterm attach 1 --events /绝对路径/会话.jsonl` 绑定控制端文件。支持[Codex、Claude Code 桥和 ACP 通知](docs/agents.md)，也可以[用 Lua 接自己的事件格式](docs/worker.md#用-lua-接自己的事件文件)。不会自动搜索聊天记录。

[查找插件扩展点及其权限范围](docs/worker.md#扩展点一览)

**自定义草稿操作**　安装 [review.lua](plugins/review.lua) 后，选中它并点 Apply。输入一段文字，用 **Alt+1** 加上审查请求，**Alt+3** 移除前缀。[实际界面](docs/images/native-actions.png) · [Rust 插件接口](native-ui/plugin-api/src/lib.rs) · [开发说明](docs/worker.md#添加草稿操作)

在另一个窗口运行 **`./gladterm attach 1 --watch`** 只读观察。原窗口按 Ctrl+Shift+O，点 Release，观察窗口再点 Take control。[本地和 SSH 交接](docs/remote.md#在两端交接)使用同一个后台进程。

**建议先读[架构结论与 MVP 范围](docs/conclusions.md)。** [首轮架构研究](docs/architecture.md)保留当时的假设，后续决策见[终端引擎](docs/vt.md)、[原生客户端](docs/client.md)、[代理接入](docs/agents.md)和[插件组合](docs/extensions.md)。

| 原版 Claude Code 2.1.346 的主题选择页 | 同一运行进程的只读投影 |
|---|---|
| [![网格](docs/images/claude-grid.png)](docs/images/claude-grid.png) | [![Reader](docs/images/claude-reader.png)](docs/images/claude-reader.png) |

按 ↓ 后焦点在 Dark mode，已选主题仍是 Auto。代码变化来自应用自带的配色示例。没有登录、请求模型或批准操作。

| Bash 读出本仓库示例文件，选中文字并引用 | 变换草稿后复核原始终端 |
|---|---|
| [![引用](docs/images/reader.png)](docs/images/reader.png) | [![复核](docs/images/review.png)](docs/images/review.png) |

[原版 Codex 和本地模型](docs/agents.md) 已跑通真实问答、流式事件、阅读与中断。可在相同 PTY 里按 F6 来回切换。[Claude Code 协作接口](research/claude-live/README.md)已用原版 CLI 和本地固定响应验证两轮对话，尚未验证云端对话。

[组合插件](docs/extensions.md)可用多份 JSON 规则为现有段落改样式、添加可点击的中文和希腊文复制按钮。在下方的启动命令中，给 `open` 后面加上 `--rules plugins/guide.json`。

## 每次新建终端运行自己的脚本

在运行服务的机器上，将下面的内容保存为 `~/.config/gladterm/startup.lua`（若设置了 XDG_CONFIG_HOME，请用它替换 `~/.config`）。每个新 PTY 执行一次，切换视图、切换标签或重连不会重复执行。文件不存在时直接启动原程序。

```lua
env.EDITOR = "vim"
print("Starting " .. argv[1])
```

也可用 Rust 编写[启动程序](examples/startup.rs)，先编译，再用 `GLADTERM_STARTUP_EXEC` 为后台指定绝对路径，此时跳过 Lua。两者都有本人账户的权限。见[启动配置、故障恢复和实测耗时](docs/startup.md)。

## 运行

目前支持 Linux，验证环境为 Ubuntu 26.04.1 x86-64。先按[原生构建说明](native-ui/README.md)安装显示依赖和 GPUI 所需的 Rust 1.100.1。核心构建不编译研究目录。以下命令从仓库根执行。

```sh
cargo build --release --locked
./native-ui/build.sh
./gladterm
```

### 安装到当前 Linux 用户

构建完后运行 `scripts/install.sh`。从应用菜单点 **GladTerm** 新建 Shell，或右键选 **Sessions** 接回会话。命令行运行 `~/.local/bin/gladterm` 也能打开列表。已将 `~/.local/bin` 加到 PATH 时可直接输入 `gladterm`。安装脚本不要求 root，不修改 PATH 或 Shell 配置。

首次打开列表或用 `open`、`codex`、`claude`、`run` 创建本地会话时，启动器按需启动后台。关闭窗口后仍可接回。后台继承首次启动时的环境。本机 `gladterm open` 从调用它的目录启动，可用 `gladterm open --cd ~/项目` 指定。新标签沿用当前标签的起始目录，之后在 Shell 里执行的 cd 不影响它。使用 `--socket` 始终需要明确指定的服务或 SSH 隧道，连接失败时不会改用本机后台。`attach`、`list`、`close` 和插件管理也不会启动服务。

若新连接提示服务忙，可先用 Ctrl+Shift+W 分离暂时不用的标签，释放连接后再试。若 `open` 已发送请求但没有收到回复，先用 `gladterm list` 检查新会话是否已经创建，避免重复执行命令。指定了 `--socket` 时，查询也要带同一路径。

更新时重新构建、再运行安装脚本。已打开的窗口和后台继续使用各自的旧版本。需要切换后台版本时，先用 `gladterm list` 检查会话，完成工作后对每个不再需要的会话运行 `gladterm close ID`，再执行 `gladterm stop`。只要还有会话，包括已退出程序的最后一屏，后台都会拒绝停止。下次启动自动使用新版本。

卸载前建议按上面步骤结束服务。运行 `scripts/install.sh --uninstall` 移除 `~/.local/lib/gladterm` 下的安装文件、命令入口和 `${XDG_DATA_HOME:-~/.local/share}/applications/gladterm.desktop`。运行中的进程、用户配置、插件和窗口记录会保留。安装、升级和卸载在独立 HOME 和 Xvfb 中用 `native-ui/tests/run.sh native-ui/tests/install.py` 验证。

### 手动运行

从源码目录直接运行时可用 `./gladterm` 或 `./gladterm open`。若希望查看后台日志或设置专用环境，先在独立终端运行 `./gladterm serve`。

默认引擎为 Alacritty。测试 libghostty-vt 1.1.0 时改用下列构建与启动命令，详见[环境要求](docs/vt.md)。

```sh
scripts/build-ghostty.sh
cargo build --release --locked --features ghostty
./gladterm serve --engine ghostty
```

保持所选服务运行。在另一个终端进入同一仓库，运行 `./gladterm` 选择会话或新建 Shell。也可以直接打开指定程序。

```sh
./gladterm open -- bash --noprofile --norc -i
```

1. 在新窗口输入 `cat tests/guide.txt` 并回车，按 F6。点链接后的 Copy，选中一段文字后点 Quote selection。按钮参与排版，复制文本时不带按钮标签。
2. 在 Local draft 中试用 `/upper hello`，点 Transform。变换结果只写回本地草稿。点 Review paste 先查看原屏。**只在确认前台正在编辑文本时点 Paste once**。不会附加回车。在 Bash 用 Ctrl+C 放弃这段测试输入。
3. F6 停用阅读插件，F5 在 Reader 内重新加载。原屏用 Ctrl+Shift+C/V 复制粘贴，Shift+PageUp/PageDown 查看历史。F6 为宿主保留，Shift+F6 在原屏向应用发送 F6。备用屏和捕获鼠标的程序回到网格。插件异常时按页脚提示恢复键入。X11 外部输入法下，网格粘贴也需要点 Paste once。[输入法实测与限制](research/ime/native.md)。
4. 关闭窗口，执行 `./gladterm`，选中原会话并按 Enter。命令继承服务进程的环境。GPUI 网格随窗口缩放。GTK 是单会话对照客户端，使用固定的初始网格。可另装 python3-gi、python3-gi-cairo 和 gir1.2-gtk-3.0 后用 `--ui gtk` 运行。

```sh
./gladterm attach 1
# 或使用自己的插件，在 Reader 中打开该会话
./gladterm attach 1 --rich --plugin "$PWD/plugins/lens.lua"
./gladterm open --detach -- bash --noprofile --norc -i
./gladterm list
# 确认该会话不再需要后关闭并释放历史
./gladterm close 1
```

可用 `./gladterm open -- claude` 或 `./gladterm open -- vim` 启动已安装的程序，沿用程序自身的登录和权限流程。这里不会添加观察钩子。Claude 的主题页网格投影只识别实测版本的英文初始界面。已有账号不一定经过该页，**无需重置个人配置**，可用下文的隔离测试重现。

### 信任与生命周期

- 限本人和可信程序。每个会话只有一条连接可以输入、调整尺寸或滚动。`./gladterm list` 显示 controlled 或 detached。关闭控制窗口释放写入权。[SSH 跨主机使用和断线恢复](docs/remote.md)已用隔离的环回连接测试。私有目录下的 Unix socket 可以启动任意程序，勿暴露到网络。插件有当前用户权限，勿加载来源不明的脚本。原始模式不启动插件解释器。插件 API、例子和限制见 [扩展说明](docs/worker.md)。
- 退出应用后仍保留最终画面，直到 close 或服务退出。手动运行 serve 时按 Ctrl+C 会关闭所有会话。服务崩溃、退出登录、系统重启不保活。再次启动可清理默认私有目录里拒绝连接的旧 socket，无法恢复已丢失的会话。自选 socket 可另建私有目录，使用 `./gladterm --socket /绝对路径/目录/control serve`，客户端带同一个参数。目录须归当前用户且权限 0700。
- 本地草稿可多行、可引用。普通 Reader 的增强粘贴限定单行可打印文本，匹配的 Codex 空提示可接收多行。均要求应用启用 bracketed paste，至多 8 KiB。即使如此，程序也可能将字符当作命令。敏感内容、登录和权限确认只在原始终端处理。扩展可见当前视口内容，切换视图不会擦除草稿。编辑器隐藏时可用工具栏的 Copy draft 取回，程序退出或插件报错后仍可使用。关窗会丢失草稿。

## 自动测试与复现

```sh
sudo apt install xvfb xauth xdotool xclip vim-tiny python3-numpy python3-pil python3-gi python3-gi-cairo gir1.2-gtk-3.0
cargo test --release --locked
cargo clippy --locked --release --all-targets -- -D warnings
sh -n gladterm
ruff check ui tests plugins bench
cargo build --release --locked --example startup
./native-ui/build.sh
tests/run.sh

# 可选，使用本机已安装、可独立执行的 Claude Code。捕获选项会更新 docs/images
GLADTERM_CLAUDE="$(command -v claude)" GLADTERM_CAPTURE=1 tests/run.sh tests.test_window
```

`tests/run.sh` 创建隔离的 Xvfb 和 HOME，不向个人桌面注入事件。Claude 测试只操作方向键和本地视图，未对 CLI 做网络封锁。没有 Claude 时跳过该项。原生窗口另见[GPUI 测试与多标签资源测量](native-ui/README.md#检查)，包括 Vim 临时文件保存、Claude 主题变化、Bash 故障恢复和复制粘贴。这里没有 Web 客户端或浏览器 E2E。中文输入使用单独的真实输入法实验。

| 想验证的问题 | 入口 |
|---|---|
| 单窗口 100 个标签、12 路后台重绘 | [线程、内存与按键回显](bench/desktop.md#单窗口的多标签开销) · [实际显存与截图](research/display/README.md#单窗口的百个标签) |
| GPUI 对 GTK、Intel 显卡、隐藏和多窗口 | [X11](bench/desktop.md) · [Wayland](research/display/README.md) |
| 变量行高列表和输入法 | [布局](research/layout/native.md) · [中文输入](research/ime/native.md) |
| 真实 PTY 双引擎、增量帧、慢读者 | [50 会话对照](bench/engines.md) |
| 录制差异与 xterm 交叉验证 | [控制序列与双宽字](research/replay/README.md) |
| 历史压缩、放大缩小、缓存与 FFI | [首次回看](research/history/README.md) · [可见行提取](research/ghostty-export/README.md) |
| 按键到窗口显示、插件重排的成本 | [X11 像素采样](bench/gui.md) |
| 50 个 Bash、后台刷屏、慢读者及回收 | [服务基准](bench/daemon.md) · [100 会话与 12 路重绘](bench/engines.md) · [长时间运行](bench/soak.md) |
| 应用协作与后台故障 | [本地模型](research/inference/README.md) · [原版 Codex](research/codex-live/README.md) · [Claude Code](research/claude-live/README.md) · [后台崩溃](docs/client.md#后台崩溃与同编号重用) |
| 声明式规则与进程隔离 | [重叠匹配](research/rules/README.md) · [Python 调用链](research/chain/README.md) · [Wasm 资源限制](research/isolation/README.md) |
| 三引擎分片、重排、45 段录制、许可证 | [引擎实验](research/engines/README.md) |
| tmux、WezTerm、tty7、Rex 与首次滚屏的内存突增 | [多路复用](research/mux/README.md) |
| GPUI 对 GTK、字形、输入时序及平台选择 | [原生 GUI](research/gui/README.md) |
| 中文预编辑、失焦、误发送 | [Fcitx5 Rime](research/ime/README.md) |
| 插件运行时、批处理和隔离 | [Rust、Lua、Wasm、Node、Python 对照](research/runtime/README.md) |
| 直接修改 PTY 字节的风险 | [真实 Bash 控制序列反例](research/middleware/README.md) |
| 字符网格、自由布局与选择 | [xterm.js、Pango、GTK 等](research/layout/README.md) |
| Claude 和 Codex 的官方接口及可观测边界 | [原版 CLI 实验](research/harness/README.md) |

本次运行使用发行版的 xvfb 包解压到临时目录。若已有 X11 依赖和 xauth，可在调用测试脚本前使用相同方式把工具放到当前 shell 的 PATH。

```sh
tools=$(mktemp -d)
(cd "$tools" && apt download xvfb && dpkg-deb -x xvfb_*.deb .)
export PATH="$tools/usr/bin:$PATH"
```

核心不依赖上述研究工程。各工程的依赖和构建指令单列，建议依次运行以控制编译器内存和热降频。没有为本仓库选定发行许可证。
