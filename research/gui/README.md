# 原生 GUI 选型与可重复实验

本目录是独立的窗口与字体实验。输入是合成的 24×80 ASCII 表格，包含真实可点击链接控件，未接 PTY。主程序的会话、输入安全与实际应用交互应另看主实验。

## 推荐

把终端网格、语义文档、输入草稿定义成三种宿主数据。优先为原生 Rust 客户端试用 GPUI，自绘网格加原生组件，自由文档以块为单位虚拟化。不要把 GPUI 的实体、视图生命周期、字体对象或 Rust trait 当作外部插件接口。Linux 先保留 GTK 方案作为输入法、无硬件加速环境与正确性对照。这个推荐取决于物理设备的帧时间、图形内存、中文输入和无障碍验证。

### 一段文字为什么要两条绘制路径

1. **实时网格**。PTY 所见的几何由列、行、像素大小和终端模式确定。每个 run 有显式起始列，连续单宽字符按相同属性批量绘制。遇到宽字符、变宽替代字体、组合簇或连字可能跨越边界时，保留终端的列跨度，必要时切开 run 或裁剪。每个后续 run 都以起始列定位，防止前面的误差累积。命中测试使用终端单元跨度，点到宽字第二格时归到起始格。不能根据字号、字符个数、UTF-16 长度或自然排版像素反算终端列。选择与光标也必须走同一几何。对于合字、RTL、图形协议没有统一的无损重排承诺。
2. **语义文档**。插件提交带来源区间、可访问名称和动作标识的块描述。宿主做文本塑形、断行、按钮排版和 hit test。按钮有独立的事件目标，复制原文不包含按钮文字。当一个投影跨多行、隐藏或重排时，位置映射可能是多对多，甚至没有逆映射。缺少明确对应关系的点击只能触发文档动作，无法当作 TUI 鼠标字节写回。滚动时保留块身份和块内偏移。切换字体、DPI 或宽度后重新测量高度，淘汰已滚出真实历史或失效的块及动作。GPUI 的 [ListState](https://docs.rs/crate/gpui/0.3.0/source/src/elements/list.rs) 有 splice、overdraw、动态高度与锚点测试，可作变高列表的实现候选。本实验没验证十万块虚拟化。
3. **输入**。草稿属于客户端。输入法的预编辑文字在本地显示，确认后才进入草稿或终端直通路径。输入法处理的 Enter、Esc、方向键不可再走全局快捷键。所有权转移、切换视图、断开和插件卸载时应取消预编辑或等待用户确认，不将旧候选写入新的前台程序。GPUI 的 [EntityInputHandler](https://docs.rs/crate/gpui/0.3.0/source/src/input.rs) 范围以 UTF-16 计，而 [TextRun](https://docs.rs/crate/gpui/0.3.0/source/src/text_system.rs) 以 UTF-8 字节计。两者需要明确转换，和终端列分开。这里的 [XIM 输入实验](src/ime.rs) 只处理整段预编辑和追加提交，未实现带选择与局部替换的编辑器。

源码中 [GPUI 的 apply_force_width_to_layout](https://docs.rs/crate/gpui/0.3.0/source/src/text_system/line_layout.rs#958) 以塑形后的 glyph 位置和半格阈值判断是否递增。函数不知道 VT 的宽格占位。仅调用一次带 force_width 的整行塑形会让随后文字位置错误。[Zed terminal_element.rs](https://github.com/zed-industries/zed/blob/main/crates/terminal_view/src/terminal_element.rs) 的元素跳过宽格占位，按列连续性、样式与行分批，并为块元素绘制矩形。它还有独立的 IME 预编辑绘制和光标定位。这些都值得参考。[terminal_view 的依赖及许可](https://github.com/zed-industries/zed/blob/main/crates/terminal_view/Cargo.toml) 包含工作区、编辑器、项目、主题和设置，声明 GPL-3.0-or-later。建议重新实现很小的绘制边界，不提取该 crate。

## 路线比较

| 路线 | 已核实的实现 | 决策与改变决策的条件 |
| --- | --- | --- |
| GPUI 0.3.0 | [gpui_platform](https://docs.rs/crate/gpui_platform/0.3.0/source/src/gpui_platform.rs) 选择平台，Linux 可独立开 X11 或 Wayland。[Linux 图形上下文](https://docs.rs/crate/gpui_renderer_wgpu/0.3.0/source/src/wgpu_context.rs) 走 wgpu，支持 Vulkan 和 GL，[文本系统](https://docs.rs/crate/gpui_renderer_wgpu/0.3.0/source/src/cosmic_text_system.rs) 管理字体、回退及塑形。支持自定义 Element 和 canvas。 | 有能力承载网格和组件。若真实设备长时间输入法失效、渲染驱动无法恢复，或低端设备达不到资源目标，改用平台工具包或独立渲染器。 |
| GPUI Kit、Component、Shell 0.13.0 | [Kit](https://docs.rs/crate/gpui-kit/0.13.0/source/Cargo.toml)、[Component](https://docs.rs/crate/gpui-component/0.13.0/source/Cargo.toml)、[Shell](https://docs.rs/crate/gpui-shell/0.13.0/source/Cargo.toml) 默认锁的是另一包 gpui-pre 0.3.16，Apache-2.0。Shell 默认包含 QuickJS、组件及 webview。 | 同名 Rust 类型不可直接混用。若将来能统一依赖，实现稳定的中文多行、选区和无障碍，可引入输入组件。当前不为终端强制引入整套脚本 UI。 |
| GTK 3 + Pango | 已实测 GtkBox、GtkLabel、GtkButton、frame clock、Pango。支持 [GtkIMContext](https://docs.gtk.org/gtk3/class.IMContext.html)，[VTE](https://gnome.pages.gitlab.gnome.org/vte/gtk3/class.Terminal.html) 还有 PTY、搜索、选择和超链接 API。 | Linux 成熟对照。把 VT 状态交给 VTE widget 会让无窗口 daemon 与多个客户端共享同一份解释结果更难。若只做单机 Linux、重视系统控件与 IME，可优先 GTK。跨平台交付还要测打包、DPI 与各系统原生交互。[GTK 许可](https://github.com/GNOME/gtk/blob/gtk-3-24/COPYING) 为 LGPL 家族，分发需另审。 |
| iced_widget 0.14.2 | MIT。[text_editor](https://docs.rs/crate/iced_widget/0.14.2/source/src/text_editor.rs) 有预编辑、光标矩形、输入法提交与编辑动作。 | 若 GPUI 版本漂移或文本输入维护成本过高，值得作为第二个 Rust 客户端对照。仍需自绘网格和验证平台输入桥。未实测。 |
| Blitz DOM 0.3.0-beta.6 | MIT 或 Apache-2.0。[依赖](https://docs.rs/crate/blitz-dom/0.3.0-beta.6/source/Cargo.toml) 有 Stylo、Taffy、Parley、可选 AccessKit 和自定义 widget。[IME 路径](https://docs.rs/crate/blitz-dom/0.3.0-beta.6/source/src/events/ime.rs) 跟随焦点节点。 | 复杂 CSS 桌面文档或 DOM 小部件需求明确时可测独立文档面板。要新承担样式、资源加载策略和焦点桥接成本。未实测。 |
| crates.io 的 hui 0.1.0-alpha.6 | [输入状态](https://docs.rs/crate/hui/0.1.0-alpha.6/source/src/input.rs) 中 text input 仍有 TODO。[清单](https://docs.rs/crate/hui/0.1.0-alpha.6/source/Cargo.toml) 为 GPL-3.0-or-later。 | 不引入。有多个叫 hui 的项目，这里只检查 griffi-gh/hui。 |

Shell 里值得复用的是设计。[SpecArena](https://docs.rs/crate/gpui-shell/0.13.0/source/src/spec.rs) 录制描述并冻结快照，重绘复用成功结果。[Policy](https://docs.rs/crate/gpui-shell/0.13.0/source/src/policy.rs) 随调用和异步续体传播。直接嵌入需谨慎，[QuickJS 看门狗](https://docs.rs/crate/gpui-shell/0.13.0/source/src/engine/quickjs/sandbox.rs#774) 给渲染与布局 2 秒，给事件 5 秒，给模块加载 10 秒。即使中断正常工作，恶意或意外的慢脚本仍可能占住很多帧。建议插件在独立执行环境中生成快照，宿主只渲染最后有效且与当前来源匹配的结果。任意可执行 Rust widget、直接系统剪贴板写入或自动发送输入，需要比提交文本块更高的信任级别。

### 版本、问题与许可

官方 [GPUI 仓库](https://github.com/zed-industries/gpui) 仍在 1.0 之前。[变更记录](https://github.com/zed-industries/gpui/blob/main/RELEASE_NOTES.md) 有平台 crate 改名、字体特性类型变更和 glyph 处理修正。不能把 Unreleased 中的修复假定为当前锁定版本的能力。[X11 中文输入问题](https://github.com/zed-industries/zed/issues/60578) 提供了一个长稳测试场景。0.3.0 的 [X11 分支](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#789) 在错误后显式移除 XIM 状态并回退键事件。测试应覆盖输入法服务中途退出、重启和焦点跳转。另有 [双向文字跟踪项](https://github.com/zed-industries/gpui/issues/262)。这些报告提示风险，无法推断本机必然复现。

Linux X11 的 `cargo tree --locked --prefix none --format '{p} {l}'` 按包名与版本去重得到 422 项，包含探针、构建依赖和宏。GPUI 本身 Apache-2.0。通过 zed-font-kit → dirs → dirs-sys 引入的 option-ext 0.2.0 是 MPL-2.0。还含 Unicode-3.0、BSD、Zlib 等声明。按 [Mozilla FAQ Q8、Q11](https://www.mozilla.org/en-US/MPL/2.0/FAQ/) 将 MPL 文件作为单独的源码可用性检查项。项目源代码可选宽松许可与二进制再分发的义务要分开核查。这里没有覆盖目标平台、系统库、嵌入字体、资源和修改版本的完整合规审查。

## 复现

Linux x86_64。需要 Rust 1.100.1、C 编译器、pkg-config、GTK 3 和 libxkbcommon-x11 开发包，字体 DejaVu Sans Mono、Noto CJK 和 Noto Color Emoji，Mesa 的 lvp_icd.json、Xvfb、xauth、dbus-run-session、xwininfo、xprop、xdotool、xclip 和 Python 3。输入实验另需 [Fcitx5 与 Rime](../ime/README.md)，截图走 ImageMagick 的 import。启动脚本在临时 HOME、私有 Xvfb 和独立会话总线上运行。

```bash
cd research/gui
cargo +1.100.1 build --release --locked -j3
cc -Wall -Wextra -Wno-unused-parameter -Werror -O2 gtk.c -o target/gtk-probe $(pkg-config --cflags --libs gtk+-3.0)
./run.sh target/gtk-probe target/release/gpui-probe
PROBE_SCREEN="$PWD/ime-local.png" ./run.sh --ime target/release/gpui-probe
```

可直接运行 `target/release/gpui-probe inline` 打开原生窗口，用 Copy 复制任意一行的链接，点击 Run 扩展按钮并使后面的文字右移。窗口完成测量后退出。另有 rows、grid 和 cells。真实 GPU 上请在目标机器的 X11 会话中直接启动程序，记录 gpu 输出、DPI、字体和驱动。自动脚本明确请求软件渲染。探针打印收到的文字，只适合输入公开测试串。

构建遇到的限制如下。

- Rust 1.99.0 编译发布包时遇到 trim_prefix_suffix 和 drop_guard 未稳定的错误。为先排查窗口问题曾在本机给受影响的调试依赖临时打开这两个编译特性，该调试结果不作为发布性能依据。推荐使用上面的工具链。
- 测试机有 libxkbcommon-x11.so.0 运行库且缺少开发包链接名。实测在私有临时库目录补同库的 .so 链接并设置 LIBRARY_PATH，未改系统目录。临时文件系统还触发过用户容量限制。建议放在普通磁盘。
- Xvfb 下 EGL 提示缺少 DRI3。设备报告须与表格一起解读。GPU 常驻资源、设备丢失、显示器刷新、真实按键到像素延迟均未由此测量。

## 测量方法

窗口 980×640，16px DejaVu Sans Mono。每帧更新所有行开头的 4 位计数，每行 80 个 ASCII 字节。两种实现都先用 10 次回调预热，再统计 60 个相邻回调间隔的最近秩分位数。GPUI 在 Render 入口计时，GTK 在 frame clock tick 入口计时。Linux 进程的 user + system ticks 计入全部线程，除以每秒 tick 数得到 CPU 时间。PSS 取自 smaps_rollup，分摊共享页，包含进程内软件渲染，未包含独立的 X server、输入法和系统服务。

| 模式 | 处理 |
| --- | --- |
| rows | 每行一个文本控件 |
| inline | 每行在第 34 字节切分，左右文本之间插入实际 Copy 按钮 |
| grid | GPUI 一个 canvas，每次绘制 24 个 ASCII run，各固定步进 10px |
| cells | GPUI 按 ASCII 字符创建 1920 个子 div，检验逐格组件开销 |

[驱动](run.py) 在 inline 模式点击第一行 Copy 并读取系统剪贴板，要求完全等于第一行 URL。每种模式均点击 Run，验证相邻文字的实际布局坐标右移。IME 场景单独切换真实输入法，键入 n i h a o 空格并校验窗口收到的提交文本。

局限包括框架默认的节拍、GPUI 每帧重建元素树而 GTK 复用 widget、GTK 静态后缀可复用而动态内容仍需更新、软件光栅化与调频。inline 和 rows 的差同时含切分、文本缓存命中与按钮交互成本。短样本不能区分小于一个刷新周期的差异，也不能用来外推硬件 GPU 下的性能排名。

## 观察

**字形宽度实测**。在后缀 x 处取塑形结果的 x 坐标。对照假设 A、B、e 加组合重音各占一列，汉字和这里的 emoji 簇各占两列。后者是实验输入的指定几何，不保证每个 CLI 与每种 Unicode 版本都采用相同宽度。首列单元宽度由各自的 A 决定，Pango 10px，GPUI 9.633px。GPUI 的 forced 使用该宽度。表中单位为像素。

| 输入 | Pango 期望 | Pango 自然 | GPUI 期望 | GPUI 自然 | GPUI forced |
| --- | ---: | ---: | ---: | ---: | ---: |
| ABx | 20 | 20 | 19.266 | 19.266 | 19.266 |
| A中x | 30 | 26 | 28.898 | 25.633 | 19.266 |
| Aéx | 20 | 20 | 19.266 | 19.266 | 19.266 |
| A🙂x | 30 | 30 | 28.898 | 29.555 | 19.266 |
| A👩‍💻x | 30 | 30 | 28.898 | 29.555 | 19.266 |

A中x 的 forced 反而提前一格。把列宽当作 glyph 步进的简化从第二个字符就开始失效。一个固定宽度的 monospace 字族也管不到所有 fallback 字体。

**中文输入的正反例**。GPUI 的调试和发布构建都曾收到 Rime 的「你好」，截图来自发布构建。该次只观察到最终文本提交，不能据此认定候选窗定位与预编辑样式正确。

![实际 GPUI 窗口，第二行显示 XIM 提交的你好，后面是带 Copy 按钮的合成工作负载](ime.png)

同时启动新 Rime 配置、GPUI 窗口并立即聚焦时，出现过拼音直接逐字写入的失败。临时启用 X11 和 zed_xim 调试日志，失败样本中 ConnectReply 到来前已发出 input_method_id 为 0 的 ResetIc 和 CreateIc，随后报告 XIMClientError 并只收到 ASCII。查看 [GPUI 的 FocusIn 和 enable_ime](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/client.rs#823) 以及 [XIM 的连接回调](https://docs.rs/crate/gpui_platform_linux/0.3.0/source/src/linux/x11/xim_handler.rs) 可以看到输入法标识在 OpenReply 后设置，而焦点路径仅看对象存在。这是强烈的时序线索，尚未通过修改上游源码验证唯一根因。

成功对照先等字典就绪、把指针移出新窗口，再让窗口得到焦点。日志显示先收到 ConnectReply，随后成功取得上下文。测试脚本中的 6 秒焦点延迟只用于区分环境。设 `PROBE_FOCUS_DELAY=0` 可尝试早聚焦，结果依赖调度。不要给正式应用添加启动等待。应将 IC 创建推迟到连接已就绪的事件点，并向用户展示 IME 不可用状态。在输入法服务重启、反复切换焦点、Wayland 和硬件 GPU 下还需要独立验证。

**发布构建的独立窗口对照**。Ubuntu 26.04、i7-12700H、Rust 1.100.1 opt-level 2、GTK 3.24.52、Pango 1.57.0、GPUI 0.3.0、Mesa 26.0.8 llvmpipe LLVM 21.1.8。给上面的首条 run.sh 加 `taskset -c 0,2,4,6` 前缀，LP_NUM_THREADS 为 3。每组单独启动进程，同一 Xvfb 上按表格顺序运行。CLK_TCK 为 100。

| 窗口 | p50 / ms | p95 / ms | 60 个间隔 CPU / s | 初始 PSS / KiB | 结束 PSS / KiB |
| --- | ---: | ---: | ---: | ---: | ---: |
| GTK rows | 16.645 | 17.380 | 0.41 | 28876 | 29026 |
| GTK inline | 16.605 | 17.346 | 0.48 | 28798 | 28998 |
| GPUI rows | 47.998 | 64.019 | 4.83 | 114626 | 145112 |
| GPUI inline | 47.998 | 63.151 | 4.94 | 99924 | 131616 |
| GPUI grid | 48.004 | 64.031 | 4.24 | 99148 | 130824 |
| GPUI cells | 95.994 | 112.027 | 6.85 | 112849 | 145397 |

两种工具包都通过剪贴板内容检查。点击 Run 后，右侧样本文字起点在 GTK 从 276 移到 406px，在 GPUI 从 277 移到 403px。24 颗按钮未在本轮显示出可分辨的中位间隔增长。1920 个子 div 的成本已经明显，尤其考虑实际终端可能有更多列与行。优先为网格使用批量绘制。GPUI 的首个窗口与后续进程 PSS 不同，运行期间 CPU 频率抽样从约 1.8GHz 降到 400MHz。样本量、框架缓存和调频都不足以断言内联按钮更省内存，也无法据此得出 GTK 在物理 GPU 上会更快。没有硬件加速时，需把软件光栅化占用纳入启动策略。

正式定型前，应在固定电源状态、相同可见内容和刷新率下，交错运行多轮，对比实际 GPU 的呈现时长、显存、空闲唤醒与按键至像素延迟。另测中文输入法重启、地址栏与 TUI 之间切焦、125% 缩放、混合宽字、RTL、局部损伤、长文档滚动锚点和读屏顺序。若 GPUI 在多个平台达不到正确性和资源要求，保留数据边界重新评估原生工具包，无需更换 PTY 或插件模型。
