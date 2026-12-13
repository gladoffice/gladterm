# 网格、自由布局与可逆交互

**架构建议**　一个 PTY 只有一个权威的 VT 状态机。客户端可以同时持有格子视图和文档视图。插件可以在后者把行改成表格、在链接后插入按钮，也可以完全隐藏一段内容。要与全屏程序交互时，由原始网格接管焦点与指针。切换投影本身不应改变 PTY 尺寸。

这里有个无法靠更好的识别器解决的限制。假设源有 20 个格子，把 10 格折叠成一个图标，旁边再加一个按钮。点图标无法唯一确定原始 10 格中的哪一格，按钮则根本没有来源格。即使为每个字形记录来源，拖选、像素鼠标、跨行选择也未必有逆映射。若点击直接落入 TUI，用户可能在阅读投影中意外确认操作。因此**布局可以任意改变，可回传的交互必须另外定义**。在无法证明映射成立时，第一次点击只切换回网格，让用户重新操作。原始模式按 [xterm 鼠标协议](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)和应用开启的模式报告事件。

本目录是与主原型独立的实验。只运行了 xterm.js 解析引擎、Pango 和真实 GTK 控件。对 DomTerm、Extraterm、Warp 和 Neovim 的判断来自源码阅读及上游公开案例，没有测量这些产品的整机性能。

## 复现

在 Linux 上，需要 Node.js、npm、C 编译器、pkg-config、PangoCairo 开发包、DejaVu Sans、Noto CJK、系统 Python 3 的 PyGObject 与 GTK3、Xvfb 和 xauth。使用私有 Xvfb 以免全选影响桌面的 PRIMARY 选区。全量 GTK 压力实验中有一项消耗约 45 秒进程 CPU，可单独指定行数和策略。

```sh
cd research/layout
npm ci --ignore-scripts --no-audit --no-fund
npm test
cc -std=c17 -O2 -Wall -Wextra -Werror shape.c $(pkg-config --cflags --libs pangocairo) -o /tmp/layout-shape
/tmp/layout-shape
xvfb-run -a env GDK_BACKEND=x11 NO_AT_BRIDGE=1 /usr/bin/python3 anchors.py
# 单一条件的独立运行示例
xvfb-run -a env GTK_THEME=Adwaita GDK_BACKEND=x11 NO_AT_BRIDGE=1 /usr/bin/python3 anchors.py 300 stage30
# 以下联调会写剪贴板，始终保留 xvfb-run 并从仓库根执行
cd ../..
xvfb-run -a env GTK_THEME=Adwaita GDK_BACKEND=x11 NO_AT_BRIDGE=1 /usr/bin/python3 -m research.layout.lifecycle
```

环境为 Ubuntu 26.04、i7-12700H、Node 24.21.0、GTK 3.24.52、Pango 1.57.0。后台有其他编译和测试，未锁频。以下值用于定位量级和失败方式，不能外推到用户 GPU、GPUI 或不同字体。

## 反例一　看到相同的字，不代表拥有相同的来源

[projection.test.mjs](projection.test.mjs) 使用 npm 锁定的 `@xterm/headless 6.0.0`，启用其公开的 proposed API。八项测试直接写入真实解析器并读取缓冲区或响应，输入是定向构造的协议字节。测试通过意味着复现了下列行为，其中包含缺陷。

| 操作 | 本机观察 | 接口含义 |
|---|---|---|
| 在 `中é👩‍💻 ` 后以 SGR 着色 URL | 前缀长 18 UTF-8 字节、9 UTF-16 单元，默认 Unicode 6 和 Unicode 11 插件下 URL 分别在零基第 6、8 列 | 正则下标不能直接作为列号。插件须使用引擎返回的列区间 |
| 12 列写入 `https://host/path`，另一次用 CUP 指到下一行再写路径 | 两行视觉内容逐行相同，只有自然换行带 `isWrapped` | 不得仅凭上一行写满就拼接。绝对定位的多行 URL 需要程序协作或保守漏识别。[上游同类案例](https://github.com/xtermjs/xterm.js/issues/5793) |
| 6 列写入 `hello中` 和 `hello 中` | 两者均软换行。前一行的末格分别是空单元和显式空格。转换为定宽字符串后相同，额外 trim 也会丢失区别 | 只跳过宽字的占位格，软折行保留实际空格 |
| 行标记指向 URL，执行回车、清行并改写 | 标记仍有效，文字已指向另一地址。滚出有限历史才回收 | 标记只能追踪行，挂载动作还需验证内容是否变化 |
| 相同 `docs` 标签分别写入两个 OSC 8 目标，再切入内容相同的副屏 | 可见字符串与行号保持相同 | 文本缓存无法验证隐藏 URI 或屏幕身份。测试只断言标签相同，URI 的独立存储见[源码](https://github.com/xtermjs/xterm.js/blob/6.0.0/src/common/InputHandler.ts#L3008-L3046) |
| 光标所在行写满 `https://site.edu`，16 列缩到 8 再恢复 | `reflowCursorLine=false` 只剩 `https://`，打开则保留原文 | GUI 切换时发 resize 会破坏“切回原样”的假设。[选项来源](https://github.com/xtermjs/xterm.js/issues/5213)与[后续报告](https://github.com/xtermjs/xterm.js/issues/6130) |
| 重放含 CPR 查询的字节流 | 读屏无响应，再次解析则重复发送光标报告 | 客户端重连用状态快照。历史渲染不能重发协议响应、通知或自动化动作 |
| 对 `A個B` 和 `👩‍💻` 枚举两块输入的切分位置 | `E5 80∣8B` 时丢失“個”，`E2 80∣8D` 时丢失连接符 | 第一轮误以为是列换算错误。缩小输入后定位到[该版 UTF-8 解码器](https://github.com/xtermjs/xterm.js/blob/6.0.0/src/common/input/TextDecoder.ts#L155-L167)对续字节先掩码再判零。[上游修复已合并](https://github.com/xtermjs/xterm.js/pull/6004)，本实验不代表主干 |

引擎断言应覆盖所有切包位置。只按完整字符写入，或用单个已解码字符串替代 PTY 字节，都会绕开最后一项。宽表一致也无法保证 emoji 在所有字体、TUI 和远端库中占同样的列数。

## 反例二　参与排版的对象未必需要常驻控件

[shape.c](shape.c) 以 Pango 的 shape 属性在 URL 后放入宽 64 像素的对象。尾字起点由 211 移至 275 像素，限制行宽为 275 后，尾字 y 坐标从 3 移到 24。对象中心准确命中 UTF-8 字节索引 30，框外点击被拒绝。希伯来文字的逻辑矩形宽度为 −11 像素，单调递增的 x 坐标表不成立。[Pango 命中 API](https://docs.gtk.org/Pango/method.Layout.xy_to_index.html)返回字节索引和字素内前后缘信息，越界时会给出邻近位置，必须检查返回值。

以下四种条件轮换顺序执行，预热 20 组后各采样 301 次。每次查询 30 行尺寸，脏行重新写入含帧号的中英混排文本，富文本行额外设置一个对象。使用单调时钟。没有绘制、事件回调、辅助功能、窗口合成或 GPU 操作。

| 脏行数 | 纯文本 p50 / p95 | 带对象 p50 / p95 |
|---|---|---|
| 30 | 1073 / 1672 μs | 1275 / 2036 μs |
| 1 | 37 / 67 μs | 42 / 75 μs |

**推断**　减少重复排版比去掉一个对象更有价值。单个占位对象只验证度量与命中，实际按钮仍需键盘焦点、绘制、可访问名称和动作路由。

[anchors.py](anchors.py) 使用 720 × 480 的真实 Gtk.TextView、Gtk.TextChildAnchor 和 Gtk.Button。每行附带一条链接、一段中文和一个字面 U+FFFC。每种条件一次、新启动进程，以空窗口稳定后为基线。CPU 时间含构造、插入和随后处理 GTK 事件，事件队列至少运行 100 ms 墙钟时间，空闲睡眠不计入 CPU。PSS 来自本进程 smaps_rollup，未计 X Server。全选读取文本、清空缓冲、垃圾回收及再次处理事件在 CPU 计时之外。各策略在分轮探索中测得，没有重复采样估计方差。

| 行数 | 策略 | CPU ms | 装载后 ΔPSS KiB | 清空后 ΔPSS KiB |
|---|---|---:|---:|---:|
| 30 | plain | 46.5 | 2142 | 2226 |
| 30 | buttons | 72.3 | 2659 | 2786 |
| 30 | stage | 67.3 | 2643 | 2794 |
| 300 | plain | 74.5 | 2196 | 2320 |
| 300 | buttons | 487.1 | 5174 | 5348 |
| 300 | stage | 427.3 | 5365 | 5525 |
| 300 | top30 | 324.3 | 2706 | 2421 |
| 300 | stage30 | 68.8 | 2548 | 2723 |
| 1500 | plain | 245.9 | 2539 | 2863 |
| 1500 | buttons | 44940.5 | 22165 | 22603 |
| 1500 | stage | 9923.3 | 17617 | 17973 |
| 1500 | top30 | 937.0 | 2893 | 3078 |
| 1500 | stage30 | 134.6 | 2816 | 3158 |

`plain` 逐行追加纯文本。`buttons` 逐行追加并立即挂载按钮。`stage` 先构造未连接到控件的缓冲区，再整批接入和挂载。`top30`、`stage30` 分别沿用后两者的方式，只给前 30 行挂载按钮。它们是检验常驻数量影响的近似实验，未实现滚动时的动态换入换出。`stage30` 比 `plain` 快也包含批处理差异，不能据此比较单个按钮成本。

[GTK 3.24.52 源码](https://github.com/GNOME/gtk/blob/3.24.52/gtk/gtktextview.c#L4192-L4232)在分配时遍历子控件并验证锚点布局。代码与大量锚点拖慢程序的现象一致，无法仅凭这段代码归因全部耗时。测试验证首个按钮前后迭代器的横向距离等于实际分配宽度。用 [get_text](https://docs.gtk.org/gtk3/method.TextBuffer.get_text.html) 取选区可保留原文 U+FFFC 并排除锚点，按字符删除所有 U+FFFC 会损坏原文。清空后子控件数归零且首个锚点已删除，PSS 没有随之下降。此观察无法证明或排除泄漏，需要在同一进程多轮装卸后检查存活对象及内存趋势。

**决策**　原型宜把少量原生组件放在可见内容中，历史记录只保留数据。产品优先使用文本排版引擎的行内对象、按需生成的控件和可见范围内的命中区域。若原生控件方案在目标系统连续滚动、切换会话和高频更新中达到相同延迟和常驻内存，再优先采用它以降低辅助功能实现成本。

## 跨组件复核

[lifecycle.py](lifecycle.py) 直接调用主原型的 `plugins.lens.handle` 和 `ui.document.Document.render`。在私有 Xvfb 进程中连续替换 1,000 版文本，每版 3 个新 URL，前置汉字、组合符、emoji 和字面 U+FFFC。每次活动子控件均为 3 个，清空后为 0。第 1、100、500、1,000 版全选文本与来源相同，触发一个真实按钮的 `clicked` 信号后读到的剪贴板均属于该版地址，后 3 次检查时首版按钮的 Python 弱引用已失效。

进程 PSS 各次为 41,099、41,114、47,456、38,515 KiB，清空后 38,515 KiB。总进程 CPU 6.61 秒。PSS 会随共享库的其他使用者变化，短测没有显示单调上升趋势，不能证明不存在泄漏。该复核绕过 IPC 与 PTY，事件队列可能合并绘制，没有模拟物理指针，不能作为实际帧率或端到端交互的测量。

原型链接区间是插件输出文本中的 Unicode 标量位置，限于可见屏幕。字符串开头或结尾可能只是跨屏 URL 的片段。文本视图中的选择可以准确复制所见文字，但不能以此承诺恢复原始 PTY 字节或隐藏的 OSC 8 目标。

## 源码对照

以下版本来自实际读取的源码树，分支链接会随项目变化。许可说明只针对所列仓库或文件，未作传递依赖审计。研究中没有移植这些应用的源码。

- **xterm.js 6.0.0** 的[链接提供器](https://github.com/xtermjs/xterm.js/blob/6.0.0/addons/addon-web-links/src/WebLinkProvider.ts#L104-L197)沿软折行扫描局部窗口，逐格把匹配串索引转为列，还处理宽字提前换行。[标记实现](https://github.com/xtermjs/xterm.js/blob/6.0.0/src/common/buffer/Buffer.ts#L627-L658)监听裁剪、插入和删除，[重排测试](https://github.com/xtermjs/xterm.js/blob/6.0.0/src/common/buffer/Buffer.test.ts#L385-L624)覆盖标记及宽字。适合作为浏览器客户端或协议差分参照，不能单独解决自由布局。[MIT](https://github.com/xtermjs/xterm.js/blob/6.0.0/LICENSE)。
- **DomTerm** 在 2026-11-22 的 master 中标为 3.2.0。[移动光标](https://github.com/PerBothner/DomTerm/blob/master/hlib/terminal.js#L2028-L2070)会遍历 DOM 节点，[换行计算](https://github.com/PerBothner/DomTerm/blob/master/hlib/terminal.js#L7694-L7730)区分固定列和变宽内容，[鼠标代码](https://github.com/PerBothner/DomTerm/blob/master/hlib/terminal.js#L4543-L4570)临时借用光标缓存来近似定位。它展示了统一 DOM 文档的可行性，也展示了让协议语义依赖布局的长期成本。若内容主要来自协作式 REPL，DOM 路径值得再评估。[根许可含 BSD 三条款](https://github.com/PerBothner/DomTerm/blob/master/COPYING)。
- **Extraterm** 在 2026-12-12 的 master 中标为 0.82.0。[命令边界处理](https://github.com/sedwards2009/extraterm/blob/master/main/src/terminal/Terminal.ts#L1613-L1678)与[终端帧分离](https://github.com/sedwards2009/extraterm/blob/master/main/src/terminal/Terminal.ts#L987-L1011)使历史块可以脱离当前模拟器。[扩展注册表](https://github.com/sedwards2009/extraterm/blob/master/main/src/extension/BlockRegistry.ts)匹配声明与工厂，[自动链接](https://github.com/sedwards2009/extraterm/blob/master/extensions/Autolink/src/Autolink.ts)分别订阅屏幕与历史更新，逐行重新扫描。适合借鉴分块 API，命令边界最好来自 [Shell 集成](https://wezterm.org/shell-integration.html)。单行扫描对跨行 URL 有局限。[MIT](https://github.com/sedwards2009/extraterm/blob/master/LICENSE.txt)。
- **Neovim v0.11.5** 的[行内虚拟文本](https://github.com/neovim/neovim/blob/v0.11.5/src/nvim/drawline.c#L895-L985)参与列宽、水平裁剪和优先级处理。可借鉴独立装饰范围和边界归属。编辑器能知道每次编辑的意图，终端只知道覆盖后的格子。后续版本曾有[折行高度与绘制结果不一致](https://github.com/neovim/neovim/issues/42182)导致光标及滚动错误的案例，说明命中、绘制和测高必须共享排版结果。[Apache 2.0 与 Vim 条款并存](https://github.com/neovim/neovim/blob/v0.11.5/LICENSE.txt)。
- **Warp** 的 2026-12-12 master 中，[网格缩放](https://github.com/warpdotdev/warp/blob/master/crates/warp_terminal/src/model/grid/resize.rs#L57-L82)对副屏及特定未结束的交互程序跳过重排，以免中间帧污染历史。[块布局](https://github.com/warpdotdev/warp/blob/master/app/src/terminal/block_list_element.rs#L3209-L3330)两次传入高度更新，[高度索引](https://github.com/warpdotdev/warp/blob/master/app/src/terminal/model/blocks.rs#L2341-L2448)存在从头重建的路径。与[长期运行延迟报告](https://github.com/warpdotdev/warp/issues/15262)中部分描述相符，未复现其泄漏或延迟结论。建议使用带累计高度的增量树，避免在每帧重算全部历史。[许可说明](https://github.com/warpdotdev/warp#licensing)将 MIT 限定于两个 UI crate，终端与应用逻辑属于 AGPL 范围，本项目只借鉴架构。

## 给正式插件 API 的约束

1. **来源与失效。** 主机给插件一段不可变的可见文本和从 UTF-8 区间到源格区间的映射。来源包含会话、屏幕、内容版本、行和半开列区间。不要用文本相等代替动作有效性。若引擎不能在 reflow 后保证稳定来源，丢弃旧动作并按新快照重建。原型可用整屏失效，正式版按脏区和相邻软折行失效，避免无关行更新导致选择不断中断。
2. **投影与命中。** 文字保留来源，插入对象记录左右边界，折叠块保存原始区间列表。布局引擎生成最终绘制与命中共用的几何信息。缩放、字体、宽度、折叠或插件集合变化均使几何失效。风格可以叠加，多个插件对同一区间的替换要确定顺序并显式报告冲突。控件命中在 GUI 内消费，副屏或报告鼠标的程序优先网格。
3. **选择与引用。** 可见纯文本、原始区间和链接目标分开。默认复制用户看见的文字，引用原文必须明确标识。源范围已被回收时，只允许复制已有快照。视觉排列与源顺序不一致时，禁止自动把选择转成 PTY 操作。原始程序并未公开的权限状态、焦点和输入缓冲无法从这些映射推导。
4. **生命周期。** 只对可见内容建立富布局，离开可见区可回收几何、控件与回调，历史裁剪时释放块级索引和插件私有数据。已经滚出屏幕也不等于一个已完成的业务事件。重连、插件重载和历史滚动可以重算纯投影，不能执行实时副作用。TTY 输出的 OSC 标记只提供语义提示，不能作为可信权限信号。
5. **仍待验证。** 在真实高 DPI、RTL 字素和 emoji 字体回退下做键鼠、读屏、IME 预编辑及选区回归。拖选中发生重绘、窗口重排、插件撤销和鼠标模式变化时，验证旧动作绝不落入新程序。有连续、可寻址、来自程序自身的语义模型时，可以重新评估把部分高层动作映射回原程序。
