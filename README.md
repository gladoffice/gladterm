# Loom · 可编程终端架构原型

在同一个真实 PTY 上，按 **F6** 在字符网格和可重排的阅读视图之间切换。关闭窗口后进程继续运行。Rust 服务持有终端状态。GTK 和 GPUI 客户端按需启动本机插件，把可见内容变为可选择的段落、Diff 和行内按钮。应用仍由用户在原始终端操作。

**建议先读[架构结论与 MVP 范围](docs/conclusions.md)。** [首轮架构研究](docs/architecture.md)保留当时的假设，后续决策见[终端引擎](docs/vt.md)、[原生客户端](docs/client.md)、[代理接入](docs/agents.md)和[插件组合](docs/extensions.md)。

| 原版 Claude Code 2.1.346 的主题选择页 | 同一运行进程的只读投影 |
|---|---|
| [![网格](docs/images/claude-grid.png)](docs/images/claude-grid.png) | [![Reader](docs/images/claude-reader.png)](docs/images/claude-reader.png) |

按 ↓ 后焦点在 Dark mode，已选主题仍是 Auto。代码变化来自应用自带的配色示例。没有登录、请求模型或批准操作。

| Bash 读出本仓库示例文件，选中文字并引用 | 变换草稿后复核原始终端 |
|---|---|
| [![引用](docs/images/reader.png)](docs/images/reader.png) | [![复核](docs/images/review.png)](docs/images/review.png) |

[原版 Codex 和本地模型](docs/agents.md) 已跑通真实问答、流式事件、阅读与中断。可在相同 PTY 里按 F6 来回切换。[Claude Code 协作接口](research/claude-live/README.md)已完成离线启动和拒绝路径，尚未验证云端对话。

[组合插件](docs/extensions.md)可用多份 JSON 规则为现有段落改样式、添加可点击的中文和希腊文复制按钮。在下面的 GPUI 启动命令中，给 `--ui gpui` 后面加上 `--rules plugins/guide.json`。

## 每次新建终端运行自己的脚本

在运行服务的机器上，将下面的内容保存为 `~/.config/loom/startup.lua`（若设置了 XDG_CONFIG_HOME，请用它替换 `~/.config`）。每个新 PTY 执行一次，切换视图、切换标签或重连不会重复执行。文件不存在时直接启动原程序。

```lua
env.EDITOR = "vim"
print("Starting " .. argv[1])
```

脚本有本人账户的权限。可设置启动目录和参数，支持临时禁用。见[启动脚本、故障恢复和启动耗时](docs/startup.md)。

## 使用 GPUI

默认打开 GPUI，GTK 仅作为对照。先按 [原生构建说明](native-ui/README.md) 安装独立工具链和显示依赖。下方的服务启动方法对两个客户端都适用。服务已运行时，在仓库根执行以下命令。

```sh
./native-ui/build.sh
./loom open --ui gpui -- bash --noprofile --norc -i
./loom attach --ui gpui --rich 1
```

[真实原生窗口](docs/client.md)支持随窗口缩放网格、选择、草稿、变换和复核。使用 X11 外部输入法时，先完成或取消选词。按 F6 或点击切换按钮后，按页脚提示用 Esc 完成交接。网格粘贴也需点 Paste once。[输入法实测与限制](research/ime/native.md)。

## 运行

目前支持 Linux，验证环境为 Ubuntu 26.04.1 x86-64、Rust 1.94、系统 Python 3.14 和 GTK 3，GTK 对照使用 X11。核心构建不编译研究目录。需要 Rust 和系统包，以下是 Debian 系发行版的安装示例。

```sh
sudo apt install build-essential python3-gi python3-gi-cairo gir1.2-gtk-3.0 fonts-dejavu-core fonts-lato fonts-noto-cjk
cargo build --release --locked
./loom serve
```

默认引擎为 Alacritty。测试 libghostty-vt 1.1.0 时改用下列构建与启动命令，详见[环境要求](docs/vt.md)。

```sh
scripts/build-ghostty.sh
cargo build --release --locked --features ghostty
./loom serve --engine ghostty
```

保持所选服务运行。在另一个终端进入同一仓库。下面用显式 GTK 运行对照，安装并编译原生客户端后可省略 `--ui gtk`。

```sh
./loom open --ui gtk -- bash --noprofile --norc -i
```

1. 在新窗口输入 `cat tests/guide.txt` 并回车，按 F6。点链接后的 Copy，选中一段文字后点 Quote selection。按钮参与排版，复制文本时不带按钮标签。
2. 在 Local draft 中试用 `/upper hello`，点 Transform。变换结果只写回本地草稿。点 Review paste 先查看原屏。**只在确认前台正在编辑文本时点 Paste once**。不会附加回车。在 Bash 用 Ctrl+C 放弃这段测试输入。
3. F6 停用阅读插件，F5 在 Reader 内重新加载。原屏用 Ctrl+Shift+C/V 复制粘贴，Shift+PageUp/PageDown 查看历史。F6 为宿主保留，Shift+F6 在原屏向应用发送 F6。备用屏和捕获鼠标的程序回到网格。插件异常时点击网格再继续。
4. 关闭窗口，执行 `./loom list`，用打印的编号重新连接。命令继承 **服务进程** 的目录和环境。GTK 使用 100×40 初始网格，拖动 GTK 窗口只改变显示空间。后台另有 resize 命令。

```sh
./loom attach 1 --ui gtk
./loom attach 1 --ui gtk --rich --plugin "$PWD/plugins/lens.py"
./loom open --detach -- bash --noprofile --norc -i
./loom list
# 确认该会话不再需要后关闭并释放历史
./loom close 1
```

可用 `./loom open -- claude` 或 `./loom open -- vim` 启动已安装的程序，沿用程序自身的登录和权限流程。Claude 增强仅识别实测版本的英文首次运行主题页。已有账号不一定经过该页，**无需重置个人配置**，可用下文的隔离测试重现。

### 信任与生命周期

- 限本人和可信程序。每个会话只有一条连接可以输入、调整尺寸或滚动。`./loom list` 显示 controlled 或 detached。关闭控制窗口释放写入权。[SSH 跨主机使用和断线恢复](docs/remote.md)已用隔离的环回连接测试。私有目录下的 Unix socket 可以启动任意程序，勿暴露到网络。插件有当前用户权限，勿加载来源不明的脚本。原始模式不启动插件解释器。插件 API、例子和限制见 [扩展说明](docs/worker.md)。
- 退出应用后仍保留最终画面，直到 close 或服务退出。Ctrl+C 停止服务会关闭其所有会话。服务崩溃、退出登录、系统重启不保活。意外终止留下 socket 时可另建私有目录，使用 `./loom --socket /绝对路径/目录/control serve`，客户端带同一个参数。目录须归当前用户且权限 0700。
- 本地草稿可多行、可引用。增强粘贴限定单行可打印文本，至多 8 KiB，且要求应用启用 bracketed paste。即使如此，程序也可能将字符当作命令。敏感内容、登录和权限确认只在原始终端处理。扩展可见当前视口内容，切换视图不会擦除草稿。编辑器隐藏时可用工具栏的 Copy draft 取回，程序退出或插件报错后仍可使用。关窗会丢失草稿。

## 自动测试与复现

```sh
sudo apt install xvfb xauth xdotool vim-tiny python3-numpy
cargo test --release --locked
cargo clippy --locked --release --all-targets -- -D warnings
sh -n loom
ruff check ui tests plugins bench
./native-ui/build.sh
tests/run.sh

# 可选，使用本机已安装、可独立执行的 Claude Code。捕获选项会更新 docs/images
LOOM_CLAUDE="$(command -v claude)" LOOM_CAPTURE=1 tests/run.sh tests.test_window
```

`tests/run.sh` 创建隔离的 Xvfb 和 HOME，不向个人桌面注入事件。Claude 测试只操作方向键和本地视图，未对 CLI 做网络封锁。没有 Claude 时跳过该项。双引擎版实测 9 项 Rust 单测，另显式运行 1 项录制回放。最近分别验证两个引擎各 22 项后台黑盒测试、18 项 GTK 与插件测试、15 项 GPUI 单测及单独的窗口用例。覆盖 Vim 临时文件保存、Claude 主题变化、Bash 故障恢复和复制粘贴。这里没有 Web 客户端或浏览器 E2E。中文输入使用单独的真实输入法实验。

| 想验证的问题 | 入口 |
|---|---|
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
