# 第三阶段 · 选择客户端与输入边界

> 本页记录第三阶段的实现和基准。后续 GPUI 已改用内置 Rust 插件，并加入多标签和 XIM 交接。当前使用方式见[原生客户端](../native-ui/README.md)。

**判断**　把 Rust + GPUI 的客户端作为 Linux MVP 的主开发分支，保留 GTK 作为对照，暂不锁定产品框架。GPUI 已能在一个窗口里承载真实网格、跨行选择、列表、行内交互和本地编辑器。代价是自己负责输入法、命中测试和大量编辑行为，软件渲染也明显比 GTK 重。若目标机器主要依赖软件图形栈，应优先使用 GTK。不能承诺 GPUI 已达到日用终端的延迟、中文兼容和读屏要求。

构建见 [native-ui](../native-ui/README.md)。相关功能都用和 GTK 相同的 `gladtermd`、Lens 和 Python 工作进程协议。下列验证从项目根运行，X11 交互另需 Xvfb、xauth、xdotool、xclip、Pillow、Vim 和 Mesa 软件 Vulkan。机器没有安装 Claude Code 时只跳过相关场景。选择 ghostty 需要先[构建双引擎版](vt.md)。

```sh
./native-ui/build.sh
GLADTERM_ENGINE=ghostty GLADTERM_CLAUDE="$(command -v claude)" \
  native-ui/tests/run.sh native-ui/tests/flow.py
native-ui/tests/run.sh native-ui/tests/grid.py
native-ui/tests/run.sh native-ui/tests/editor.py
research/ime/native.sh --on-the-spot boundaries
```

## 交互与不变量

| 原版 Claude Code 2.1.346 原屏 | 按 F6 后的只读页面 |
|---|---|
| ![终端](images/native-claude-grid.png) | ![主题选择](images/native-claude-reader.png) |

| 真实 Bash 的输出、按钮和本地草稿 | 第二次点击前显示的原始提示符 |
|---|---|
| ![阅读视图](images/native-reader.png) | ![复核](images/native-review.png) |

- [端到端用例](../native-ui/tests/flow.py)通过 `./gladterm` 进入会话，驱动系统键鼠，检查屏幕像素、系统剪贴板、另一条连接取得的终端帧及 Vim 保存到磁盘的真实文件。上方四张截图在更名后用 Alacritty + GPUI 和独立 HOME 重新拍摄，显示环境为 Xvfb。Claude 用例只按方向键，在焦点与实际选项不同的时刻切换，未登录或提交。上图的代码是应用自带示例。
- Bash 中点链接后的 Copy，核对完整 URL。将 `/upper echo preview` 变换为本地文本，复核前原网格未被改写，确认后 Bash 显示草稿，未执行。关闭并重新连接同一个会话后，还能执行算术表达式。另一位控制者启动 Vim 时，Reader 让出界面，但在用户接管前拒绝按键。输入中文、组合音标并保存，退出后本地草稿仍在。
- 单独验证插件抛异常、进程退出、超时后，误键不能发送给 shell。复核中暂停 GUI，让第二个控制者改写 Bash 命令行，再送出旧点击和 Return，未执行新命令。另在[网格用例](../native-ui/tests/grid.py)暂停后台，在输入命令尚未得到接受或拒绝时按 Return，也没有把该键泄漏给 PTY。这不等于任意 TUI 可以安全代点权限按钮。
- 网格按 PTY 列号定位每个 run，非 ASCII 与组合字符单独塑形并按占用列裁剪。单行字符串的像素宽度不能用来推算终端列。鼠标在网格中对应格，在 Reader 中对应文档文字及控件。阅读时不向 PTY 发送鼠标和键盘，不按文档高度重置 PTY。回到原屏后按实际窗口处理 resize。用户切换视图不会启动另一个 shell。
- 故障恢复有明确状态。Terminal 能转发键，Reader 只编辑本地草稿，Review 等待显式确认，Sending 等待后台决定，Paused 需要用户重新选择输入目标。插件回复可能滞后，复核要求最新已投影修订且没有在途工作。客户端和服务间仍存在最后一个输出批次尚未被解析的窗口。

## 用数据决定缓存边界

[网格探针](../native-ui/README.md)将两千个不同双宽汉字反复提交给 GPUI。更换首行 50 个字并改色，其余 1,950 个仍复用上帧布局。改字号后复用为零。实测本构建每个 ShapedLine 本体 2,984 字节。给逐格换色的 100×40 画面再留一份完整对象，光本体就可能多约 11.4 MiB。因此客户端只复用未改变行的不可变数据和已解码的颜色，使用框架本身的布局缓存。画布仍会遍历可见行并提交绘制命令。**没有实现或声称每次只重画受影响的 GPU 矩形**。今后按提交命令和帧耗时剖析决定是否加入行缓存。

[可变高度列表对照](../research/layout/native.md)在 200 段、64 个按钮下，仅首段变化时，整页创建的两轮屏幕更新 p50 为 31.56 和 31.33 ms，List 为 16.74 和 16.40 ms。两边均完成跨滚动复制 45 段、缩放后复制指定链接。保留 List。滚轮耗时和 PSS 没有稳定胜者。超长单段与草稿仍整体塑形，插件也仍需读取整个可见文本。一次跨区域拖选曾意外替换既有草稿，按当前焦点区分选择所有者后补了回归。

## 显示代价

| 负载 | 实测 | 产品含义 |
|---|---|---|
| [同一 Bash，Xvfb 软件渲染](../bench/desktop.md) | 按键到实际回显像素 p95，GTK 13.61 / 24.28 ms，GPUI 40.77 / 42.18 ms。客户端 PSS 大致分别为 30–34 和 100–142 MiB | 两套完整程序的结果。运行中频繁降频，不能抽取成框架的恒定倍数 |
| [独立 Wayland 合成器，Intel Iris Xe](../research/display/README.md) | 每秒产生 120 个序号，持续 4 秒。在同一 Sway 会话获得键盘焦点后，网格采到的不同序号从 105 增至 177，Reader 从 105 增至 165。后者画面变化间隔 p50 / p95 为 16.90 / 39.49 ms | 初测误把未获焦窗口当成前台。GPUI 的非活动帧间隔会影响测试。不能从该结果承诺稳定 60 fps |
| 切到另一工作区 | Sway 的 xdg-shell v5 下 Reader 的 GUI 和插件仍用单核约 5.75% 和 4.5%。labwc v6 两者都低于时钟采样粒度。两者恢复后都显示最终编号 480 | 合成器未必报告隐藏。应用应明确管理隐藏标签的订阅与资源。完全遮挡也不保证节流 |
| 固定 4 个 Bash，单独 GUI 进程 1 → 4 → 1 | GUI 总 PSS 约 89 → 224 → 89 MiB。各进程 i915 驻留约 74 MiB，含共享分配，隐藏后仍有驻留 | 不要给每个会话一个常驻窗口进程。下个实验优先共享进程、设备与字体。不能把集显驻留和 PSS 相加 |

以上是合成画面与设备计数，不包含键盘硬件、显示面板扫描或真实桌面应用竞争。[更名前的 Wayland 实拍](images/native-wayland.png)显示两个独立的行内 Copy。真实 GPU 上另操作了复制、F5 换插件子进程、F6 返回同一 PTY 最新序号。首轮外部 X11 取消映射后 GTK 仍在刷新，改用底层 map-event 和 unmap-event 后，4 秒内 GUI 和插件均低于一个计时单位，重新映射可见第 480 帧。对真正不可见的标签，宿主仍需显式停订。

## 中文输入和焦点是发行阻断项

**MVP 更新**　GPUI 的 XIM 手动交接已改为明确请求和 Esc 确认。选词期间保持草稿焦点，网格暂停接受键入。详见[当前操作](../native-ui/README.md)与[复现](../research/ime/native.md)。下文记录首轮原型的问题和当时做法。

[真实 Fcitx5 + Rime 用例、截图与反例](../research/ime/native.md)区分了两个不同的问题。

1. **延迟按键**。草稿中的 Enter 经过输入法，鼠标先切到终端。恢复输入法后回车曾进入 PTY。XIM 环境下，鼠标或异步切回后先暂停，按 F6 接管。GTK 的 fcitx 模块还能让 F6 比旧回车先到。利用原始 GDK 事件时间拒绝更早的按键后，这组复现通过。GPUI 依赖同一键盘通路的事件顺序。
2. **不可见候选**。某些 Fcitx5 XIM 默认配置不向应用报告预编辑。此时在草稿输入 nihao、按 F6，再按空格，原终端仍可能收到“你好”。显示内联预编辑的配置通过了对应实验。切换前请先在当前输入框选定文字或按 Esc 取消候选。冷启动立即聚焦、失焦重连和输入法进程异常也未获得通用保证。

[XIM 协议](https://xorg.freedesktop.org/archive/current/doc/libX11/XIM/xim.html)支持异步转发与同步操作。应用层收到的 [GPUI 按键事件](https://docs.rs/crate/gpui/0.3.0/source/src/interactive.rs) 没有原始输入上下文标识。下一步应在平台层保留输入上下文并有序结束上一轮合成。不能用固定超时或吞掉下一个回车替代。若框架不能提供这样的交接、无障碍和设备恢复能力，应试系统编辑控件或另一原生前端，保留会话服务和插件契约。

## 交付边界

Rust 服务和 Rust 客户端是两个独立构建，终端和文档的数据约定不暴露 GPUI 类型。插件目前是有用户权限的独立 Python 进程，按需启动。Linux 上使用 X11 和 Wayland，未在 macOS、Windows、远程网络、屏幕阅读器、真实设备重置或休眠恢复条件下验证。可继续开发状态机、行数据、插件进程、失效规则及实机测试。窗口管理、输入法协议、跨平台打包和多视口资源模型均有后续工作。

## 交叉审查后的草稿恢复

独立审查在 GPUI 发现两种实际的丢稿方式。先全选草稿再去文档拖选并引用，会覆盖旧选区。另一次在 Bash 正常退出后，最终画面可读，草稿却因只读而永久隐藏。

现在选择文档时会收起旧草稿选区，再引用从当前光标插入。两个客户端的工具栏在草稿非空且编辑器隐藏时提供 Copy draft。复制不会请求投影、解除暂停、发按键或重启程序。只有显式操作才把内容放进系统剪贴板。关窗或客户端崩溃仍会丢失本地文字。

[GPUI 编辑实验](../native-ui/tests/editor.py)保留全选状态后拖选三个段落并引用，检查原文和引用同时存在。[GPUI 窗口](../native-ui/tests/flow.py)与 [GTK 窗口](../tests/test_window.py)在 Ctrl+D 退出 Bash 后通过实际剪贴板取回草稿，检查原屏未收到文字。GPUI 还在下一次 F5 载入异常脚本后再次取回相同内容。

## 连接中断和后台重启

[![隧道断开时安装版保留最后画面，工具栏可复制草稿或重连](images/native-disconnected.png)](images/native-disconnected.png)

```sh
native-ui/tests/run.sh native-ui/tests/crash.py
# 需要准备 OpenSSH 夹具，见远程控制说明
native-ui/tests/run.sh native-ui/tests/remote.py
```

[隔离的窗口实验](../native-ui/tests/crash.py)为这个测试自己的两个 Bash 启动专用后台，在 Reader 写入一个未发送的草稿，再强制结束后台。两个 Bash 都退出并由测试进程回收，Unix socket 文件仍在。测试在确认私有后台已经退出后，清理测试自己的路径，启动同地址的新后台和编号相同的新 Bash。旧窗口的 F5 重连被拒绝，F6 与键入都没有进入新会话，仍能点击 Copy draft 取回原文。在新连接的窗口输入运算，得到 56。

若仅断开连接，GPUI 进入 Disconnected 状态，保留最后画面和本地草稿，暂停终端键入。恢复原路径后可按 F5 或点 Reconnect。服务实例和会话都匹配才会接回。已发出的输入可能已经生效，不自动重发。后台本身崩溃时，旧 PTY 无法恢复，需打开新的会话列表。

[远程控制实验](remote.md)通过临时 SSH 隧道从原窗口接回 Bash。另用安装版查看本次 Rust 测试日志，在[搜索窗口](images/native-find.png)用鼠标选中第二条匹配，复制内容与日志整行相同。断开后重新建立本机环回隧道，点击 Reconnect，恢复输入后使用断线前设置的变量计算得到 42。上图为该次测试断开时的实际画面。
