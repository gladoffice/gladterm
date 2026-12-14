# 中文输入从草稿切回终端时的边界

**结论**　实机的中英文输入、候选、局部编辑、复核和一次粘贴能在 GPUI 中连通。直接把焦点交给终端会造成误输入，GTK3 对照也复现了。尤其要区分两种情况。第一种是较早的按键还在输入法中，稍后才返回。第二种是输入法内部仍有尚未选词的拼音，控件可能完全看不见。前一种可以用有序交接降低风险，后一种需要输入法协作。

![脚本实拍，终端回显 xy你好，底部本地草稿 ab你好 后有尚未选词的下划线拼音及候选窗](native-inline.png)

本页两张截图保留了更名前的界面。上图使用 Fcitx5 XIM 的 `UseOnTheSpot=True`。输入法将合成中的文本告知控件，GPUI 负责绘制下划线。空格选词后才进入草稿。上方的 URL 与 Copy 来自运行中的 Lens 插件。

![默认 XIM，候选窗位于草稿的插入点下方，拼音只存在于输入法弹窗](native-rime.png)

第二张图为默认 XIM 配置。最初即使焦点已转到草稿，候选窗仍停在网格光标附近。草稿绘制后使用 [invalidate_character_coordinates](https://docs.rs/crate/gpui/0.3.0/source/src/window.rs#7688) 更新输入法坐标后，候选窗起点从窗口内约 (74, 131) 移到了草稿插入点下方 (88, 775)。第一张与第二张来自不同构建，第二张额外包含位置修正和取消候选的提示。定位修复使用当前源码与 release 依赖单独链接的二进制验证。位置正确也无法让应用读到输入法内部的拼音。

## MVP 的交接方式

**插件表单**　用 `./native-ui/build.sh --example rust_lens` 构建[链接格式示例](../../docs/worker.md#给卡片操作加表单)。运行 `research/ime/native.sh form` 或 `research/ime/native.sh --on-the-spot form`。两种配置下，Rime 选出的「中文」都只进入 Link text 字段。点击 Add to draft 后，原有的 `ab你好` 下面多了一行 `[中文](<https://example.org/>)`。原始 PTY 仍只有 `xy你好`。这里验证的是先完成选词再提交，未覆盖输入法仍隐藏候选时点击提交。

**键盘快捷键**　X11 下仅在 `XMODIFIERS=@im=fcitx` 且通过键盘请求切换 F6 或标签时，客户端异步调用 Fcitx5 控制器的 State 方法。不主动启动服务，不为普通打字查询输入法。实测在私有桌面上，未确认焦点时返回 0，keyboard-us 返回 1，Rime 无论是否有候选都返回 2。1 允许直接切换。2 仅在以下已验证的行内场景允许直接切换。等待最多 150 毫秒，其他输入、失焦或切换状态都会取消自动交接。控制器不可用时保留人工确认。这里依赖 Fcitx5 对当前焦点的判断，尚未验证多席位和并行切换输入法的情况。

**行内预编辑**　用 `research/ime/native.sh --on-the-spot inline-switch`。在独立 X11 窗口里，先向真实 PTY 提交「你好」，F6 切到草稿，提交「中文」，再次输入 nihao 尚未选词时 Ctrl+Shift+T 不得新建标签。提交候选后新建标签，Ctrl+PageUp 返回可复制「中文你好」，F6 回终端再输入「中文」。全程无需 Esc，PTY 只收到开头的 xy 和两次直接提交。单独的 `--on-the-spot pending` 覆盖 F6 被合成阻止后再次按 F6。

快捷键路径同时检查窗口实际收到过非空预编辑、Fcitx5 当前引擎为 rime、控制器返回 XIM 的 UseOnTheSpot 为 True，以及没有待提交的可见文字。修改配置可能要重启输入法才生效。程序不会替用户修改配置。此判断依赖当前版本的 Rime 向控件报告预编辑，无法覆盖运行时更换服务、候选行为不同的方案或并行切换引擎。隐藏候选和激活输入法时的鼠标跨焦点仍走手动确认。Fcitx5 报告英文键盘状态时，鼠标点击也可直接切换。

**会话列表**　`research/ime/native.sh sessions` 在 Rime 尚有候选时按 Ctrl+Shift+O，空格选词仍进入原草稿。按 Esc 完成交接，返回后再尝试分离。重复 Ctrl+Shift+W 和回车都不能确认丢弃。取消后复制得到 `ab你好你好`，真实 PTY 没有新增输入。

**手动交接**　其他 XIM、无法确认预编辑的输入法以及激活输入法时的鼠标切换保留以下处理，鼠标可以超过尚未返回的按键。草稿保留焦点，选词仍写入草稿。原屏请求进入 Reader 时暂停 PTY 输入。只有从输入法返回的无修饰 Esc 才完成切换，按 F6 可以撤销。失焦和切换状态时清除请求。网格粘贴需要点击确认，插件失败和粘贴后均暂停输入。没有更改全局输入法配置。没有外部 XIM 的窗口仍使用直接切换。

**实测**　在默认配置输入 `ab你好` 后合成 `nihao`，先按 F6 再按空格，原屏未新增字节，草稿实际复制为 `ab你好你好`。输入法进程暂停期间排队 F6 和空格也得到同一结果。改用 Esc 取消候选只留下 `ab你好`。点击工具栏最初丢掉了草稿焦点，阻止按钮默认抢焦后，鼠标用例同样保留了选词。失焦再聚焦后没有执行之前的切换请求，继续输入 x 得到 `ab你好x`。异常回退、粘贴后紧随的回车和延迟回车未进入原始 PTY。以上仅说明所列时序在当前实现下通过。其他输入法未必会先消费 Esc，连续按 Esc 可能把多余的按键发给应用。应用不能恢复从未收到的预编辑，特别是平台抢先重置的鼠标路径。

新建标签也使用同一交接方式。默认 XIM 下在草稿合成 `nihao`，先按 Ctrl+Shift+T 再按空格，复制得到 `ab你好你好`。按 Esc 后进入新标签，用 Ctrl+PageUp 和 Esc 切回，草稿不变，原 PTY 没有新增字节。

原先直接切换的失败记录和平台重置对照保留在下文。用当前构建运行 `control-queued` 会验证新交接。再次构建独立的 reset 探针时，新交接仍在，测试检查预编辑已丢失而原草稿不变。

## 复现

在仓库根目录构建 `target/release/gladtermd` 和 `native-ui/target/release/gladterm-ui`。安装[原实验依赖](README.md)、支持 XCB 的 `python3-pil`、`xclip`、`x11-utils` 及 Mesa 的 Vulkan 软件实现。使用 [native.sh](native.sh) 启动，所有场景都创建私有 HOME、Xvfb、D-Bus、Fcitx5 和全新的朙月拼音词库。脚本只通过 XTest 输入拉丁字母和控制键。可用 `taskset -c 14` 等限制到本机空闲核。运行期间不需要登录桌面。

```sh
research/ime/native.sh flow --screenshot /tmp/grid-to-draft.png
research/ime/native.sh --on-the-spot flow --screenshot /tmp/inline.png
research/ime/native.sh --on-the-spot boundaries
research/ime/native.sh --on-the-spot pending
research/ime/native.sh failure
research/ime/native.sh handoff
research/ime/native.sh early-handoff
research/ime/native.sh gtk-handoff
research/ime/native.sh gtk-early-handoff
research/ime/native.sh gtk-xim-early-handoff
research/ime/native.sh gtk-xim-handoff
research/ime/native.sh gtk-sync-early-handoff
```

当前主窗口还可运行下列回归。脚本会检查切换后的剪贴板内容和 PTY 文件，确保选词归属正确、新按键到达原程序。

```sh
research/ime/native.sh latin
research/ime/native.sh unavailable
research/ime/native.sh control-queued
research/ime/native.sh mouse
research/ime/native.sh cancel
research/ime/native.sh refocus
research/ime/native.sh tab
research/ime/native.sh boundaries
research/ime/native.sh pending
```

以下场景用于寻找反例。脚本按安全或可用性预期断言，重现问题时会返回非零退出码。偶发的启动时序受调度影响。

```sh
research/ime/native.sh immediate
research/ime/native.sh warm-focus
research/ime/native.sh focus
```

[驱动](native.py) 启动真正的窗口和守护进程，前台程序 `tee` 运行在 `stty raw -echo` 的 PTY 中。它把输入原样写入私有文件并回显到终端。这使脚本能独立判断不可见的回车、粘贴边界和回显光标。草稿通过窗口的 Ctrl+A、Ctrl+C 与 X11 剪贴板读取。GTK 对照直接调用 `ui.app.run`，只额外监听窗口事件并打印实际输入模块。测试环境为 Ubuntu 26.04、GPUI 0.3.0、GTK3、Fcitx 5.1.19、fcitx5-gtk 5.1.6、fcitx5-rime 5.1.13、X11 和 llvmpipe。

## 原型阶段的可见合成与隐藏合成

| 操作 | 实测结果 |
| --- | --- |
| `flow`，先键入 xy，再切 Rime，键入 nihao 并按空格 | 选词前只收到 xy，随后收到 e4bda0e5a5bd。终端回显 `raw> xy你好`，光标在第 11 列、第 2 行，均从零计数 |
| F6 进入 Reader，键入 ab 并再选一次「你好」 | 本地草稿为 `ab你好`。再键入 nihao 并按 Escape。PTY 没有新增字节 |
| 点击 Review paste，再点 Paste once | PTY 只新增 `ESC[200~ab你好ESC[201~`。实际字节为 `1b5b3230307e6162e4bda0e5a5bd1b5b3230317e`，没有回车 |
| `failure`，草稿合成中另一视图触发插件异常 | 原网格暂停。按空格、回车均未向 PTY 发送候选或回车，F6 恢复后可键入 z |
| `boundaries`，默认 XIM，合成中按 Ctrl+Shift+V | 剪贴板内容和 bracketed paste 边界已到达 PTY，控件没有阻止粘贴 |
| `pending`，默认 XIM，草稿输入 nihao，尚未选词时按 F6，再按空格 | 已切回终端。PTY 多收到「你好」，复现跨输入目标的误提交 |
| `--on-the-spot pending` 和 `--on-the-spot boundaries` | F6 未转移焦点。合成时终端剪贴板输入受到拦截。草稿全选后合成并点 Review paste，未选定的拼音取消，原选区内容保留，最终只粘贴 `ab你好` |
| `immediate`，新配置刚启动就映射并聚焦窗口 | 一次未能激活 Rime，脚本用来切换输入法的 Ctrl+Space 被当成普通按键，PTY 收到 NUL |
| `warm-focus`，先等词库生成，立即聚焦 | 本次成功选词。其他常规场景等待词库就绪，将指针移出窗口再延迟聚焦 |
| `focus`，合成时把焦点移到 X 根窗口再移回 | 失焦期间无输入，重新选择 Rime 后键入的 `nihao ` 却以原始 ASCII 到达 PTY |

Fcitx5 的 [XIM 默认配置](https://github.com/fcitx/fcitx5/blob/5.1.19/src/frontend/xim/xim.h#L27-L30) 关闭 UseOnTheSpot。[XIM 服务](https://github.com/fcitx/fcitx5/blob/5.1.19/src/frontend/xim/xim.cpp#L138-L142) 据此选择向客户端公布的输入样式，并[据样式决定是否交付预编辑](https://github.com/fcitx/fcitx5/blob/5.1.19/src/frontend/xim/xim.cpp#L250-L273)。两种配置的差异说明检查本地 mark 只能覆盖输入法通知了应用的合成。脚本的 `--on-the-spot` 仅修改测试的临时配置，产品不得替用户改设置。GPUI 在 [X11 鼠标按下时](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#1251) 会先结束已知的预编辑，再派发按钮事件。因此 [Draft](../../native-ui/src/editor.rs) 取消预编辑时要保留被覆盖的选区，单靠点击后检查 mark 无法避免拼音混入复核。

[早期窗口实验](../gui/README.md) 记录过 XIM 连接尚未就绪时申请输入上下文的失败。当前客户端冷启动与复焦案例没有记录原始 XIM 报文，无法确定与当时是同一根因。另有 [Zed 的 XIM 断线后无法恢复报告](https://github.com/zed-industries/zed/issues/60578)，使用的是另一版程序和输入法，不能把它直接当作本客户端的结果。

## 延迟回车

**测法**　在 Reader 草稿写好 `ab你好`，激活英文布局，短暂停止这个私有 shell 启动的 Fcitx5 进程。脚本用 Linux pidfd 对准同一个测试进程，在 finally 中恢复它。在输入法暂停时按 Return，再用鼠标点击 Terminal。普通 handoff 等到输入法恢复后再请求接管。`early-handoff` 在暂停期间就请求接管。结束时检查原始字节并输入 z，既能检出错误转发，也能发现误吞后续键。使用英文布局有意排除了「还看得见候选窗」这一条件。实际输入可能在完全没有拼音时延迟。

**修改前**　同一台机器的 GPUI XIM、GTK 的 fcitx 模块和 GTK 的 xim 模块都在恢复后将本该在草稿内换行的 Return 发到 PTY。原先为 `xy你好` 的文件新增单字节 `0d`。本实验未运行 shell 命令。若前台正等待确认，这一字节可能具有实际副作用。

**修改后**　手动切回网格先暂停，直到从键盘请求接管。两端都有条件地采用此策略，具体见 [GPUI](../../native-ui/src/main.rs) 和 [GTK](../../ui/app.py)。对照时 GTK 使用实际 `grid.im.get_context_id()` 记录模块。测试中 GTK 返回网格后原网格仍保留 Rime 状态，首轮把 z 当成合成，脚本改为先恢复英文布局再检查 z。

| 场景 | 暂停输入法期间网格已可见 | 恢复后的实际行为 |
| --- | --- | --- |
| GPUI `handoff` | 是 | 无旧回车，接管后 z 正常 |
| GPUI `early-handoff` | 是 | 无旧回车，接管后 z 正常 |
| GTK `gtk-handoff`，fcitx | 是 | 无旧回车，接管后 z 正常 |
| GTK `gtk-xim-handoff`，xim | 否 | 无旧回车，接管后 z 正常 |
| GTK `gtk-xim-early-handoff`，xim | 否 | 同一 Return 先到草稿，第二次到达时终端已暂停，随后 F6 接管。无旧回车，接管后 z 正常 |
| GTK `gtk-early-handoff`，fcitx | 是 | 单靠暂停未能阻止旧回车，增加时间戳检查后拦住了该回车 |
| GTK `gtk-sync-early-handoff`，fcitx | 否 | 无旧回车，接管后 z 正常。仅该测试设置 `FCITX_ENABLE_SYNC_MODE=1`，输入法暂停期间界面未完成切换 |

最初使用 `xdotool key F6` 时，私有 Xvfb 的 US 键盘布局会产生 Alt+F6。通过 xev 发现该差异，两个应用的模式切换也响应这组按键。脚本已改为物理键码 72 以请求无修饰的 F6。早期 GTK 异步样本中，观察到重新启用终端的 F6 事件时间为 313411160，之后才收到时间为 313409966 的 Return。两者相差 1194 毫秒，说明早先的按键确实在稍后才到达控件。该数值只描述注入延迟的次序，不能用来估算真实输入延迟。无修饰 F6 也出现过同一错误。

**第二次调整**　GTK 在交接时保存 F6 的 GDK 时间戳，按 32 位毫秒计数器的回绕规则丢弃更早的事件，超过半个计数周期就停止比较。实际无修饰 F6 事件时间为 313626270，迟到的 Return 为 313624911。此次旧回车未进入 PTY，恢复英文布局后 z 正常。此检查依靠服务保留原始时间戳，无法保护没有时间戳的文本提交、被重写时间的事件或仍在输入法中的候选。

### 为什么会这样

- [Fcitx5 GTK3 模块](https://github.com/fcitx/fcitx5-gtk/blob/5.1.6/gtk3/fcitximcontext.cpp#L600-L641) 在异步路径复制原始事件。若输入法没有消费，回调会通过 `gdk_event_put` 交还给 GTK。事件保有原时间，接收它的焦点可能已经变化。改成[同步路径](https://github.com/fcitx/fcitx5-gtk/blob/5.1.6/gtk3/fcitximcontext.cpp#L297-L307) 可能阻塞 UI，实验未测真实长尾开销。
- [XIM 协议](https://xorg.freedesktop.org/archive/current/doc/libX11/XIM/xim.html) 的 Filtering Events 与 Synchronizing with the IM Server 描述了异步转发、输入上下文 ID 和 `XIM_SYNC`。在相同上下文完成先前请求后才应答，可作为改进交接协议的起点。[GPUI 0.3.0 X11](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#1534) 把按键转发给输入法，鼠标在本地派发。[XIM 回调](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/xim_handler.rs#63) 未把旧的输入上下文 ID 暴露给应用控件。[zed-xim 0.3.0](https://docs.rs/crate/zed-xim/0.3.0/source/src/client.rs#214) 的 `SyncReply` 分支也未通知上层。普通按键是否有序返回与输入法、框架、焦点和错误路径相关。
- **建议**　正式前端在平台输入层为草稿与终端分配独立的输入上下文。转移焦点时终止旧合成，等待旧上下文完成未决请求或丢弃属于旧目标的回调。等待期间保留原始视图并暂停发送，明确提示如何继续。不能把固定等待、检查按键名、只看当前焦点或屏幕序号当作事件归属的证明。尤其要独立验证服务崩溃重连、输入目标切换、已经在队列内的提交文本与未暴露给应用的候选。这些方案尚未完成平台层验证。

偶发两次在单核降频负载下，词库就绪并延迟聚焦两秒仍未能激活 Rime，未进入目标交互。GPUI 常规测试的聚焦等待现为六秒，目的是区分冷启动和其他问题。这一延时没有加入产品。所有结果都是特定版本下单场景的观察。没有测出故障出现概率，没有覆盖 Wayland 输入协议、IBus、其他语言输入法、真实用户桌面、macOS 或 Windows。

## 平台层重置能否消除隐藏候选

**第六阶段的独立对照**　[构建脚本](build-reset.sh)在 native-ui/target 复制本机缓存的 Apache-2.0 版 gpui_platform_linux 0.3.0，仅在这份副本中插入两处探针，构建单独的 gladterm-xim-probe。不改原软件包、主二进制、用户输入法设置或 CLI。实验依赖上文的环境、仓库内 Rust 工具链和已完成的原生构建。

```sh
research/ime/build-reset.sh
research/ime/native.sh control-queued  # 原型曾失败，当前主窗口验证新交接
research/ime/native.sh reset
research/ime/native.sh reset-queued
```

[GPUI 的 X11 接入](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#867)会在失焦等路径调用 reset_ime。本实验在即将向 XIM 转发测试键盘 F6 的 KeyPress 前，若平台未报告正在合成，也主动请求一次 reset_ic。另在输入法回调里打印重置应答的预编辑字节数。该位置在按键送往输入法前，因而能与紧随其后的空格保持请求次序。没有等待应答，也没有给应用增加阻塞延时。

使用 Fcitx5 默认 XIM 和 Rime。原始 PTY 已收到 `xy你好`，本地草稿已确认为 `ab你好`，再在草稿内输入 `nihao`，尚未选词。排队组用 pidfd 暂停隔离的输入法，发出 F6 和空格，随后恢复。普通组在 F6 后先等终端显示再按空格。

| 窗口 | 输入时序 | 原始 PTY 文件最后的内容 |
|---|---|---|
| 主版本 | 排队组 | `xy你好你好`，复现错误 |
| 重置探针 | 普通组 | `xy你好` 后接一个普通空格 |
| 重置探针 | 排队组 | `xy你好` 后接一个普通空格 |

探针两次都收到了重置应答，预编辑长度均为零。回到草稿后实际复制出 `ab你好`。这证明已确认的文本仍在，也暴露了代价，尚未选定的拼音无法从应答中恢复。按键码是私有 Xvfb 的 72，无法表达用户意图或覆盖鼠标、程序自动切换、已经由服务器送回的提交、其他输入法和 Wayland。**主版本未采用这个改动**。下一步优先给平台层提供以输入目标区分的输入上下文，并让用户明确选择取消合成或留在原输入目标。当前切换前要先完成选词或按 Esc。
