# GPUI 可变行高 Reader

**决定**　保留 GPUI 0.3.0 的 `List`。200 段时，两轮逐次改写首段的测试都显示，按需排版降低了 GUI 的 CPU 时间和屏幕更新延迟。两种实现都通过了同一套交互检查。滚动延迟和内存的数据有重叠，暂时无法判断哪种更好。

## 布局和输入

[Reader](../../native-ui/src/reader.rs) 持有插件返回的完整可见文档。段落有各自的行高、间距、背景和字体。段内按 Copy 区间分割，普通文字、链接、按钮和后缀一起参与 flex 换行。链接只复制可见文字。点击和拖选使用本次排版的文字坐标。选区保存段落编号和段内 UTF-8 字节位置，跨段复制从文档取文字，绕开按钮。用户滚动时，即使原始选区起点已经卸载，仍能取回原文。

- 阅读视图不产生任何终端坐标。选择文本、复制、引用、变换和本地换行均不会写入 PTY。
- 插件的链接区间按 Unicode 码点计数。宿主[校验返回值](../../native-ui/src/worker.rs)后，在排版时转换为字节位置。预编辑和候选框回调使用 UTF-16。稿件编辑采用字素边界移动与删除。
- 文档内容变化时，旧选区失效。事件闭包用同一份文档的引用判断鼠标事件是否过期。滚动位置按段落序号和段内偏移保留，顶部插入段落后可能看到不同内容。现有接口没有稳定的语义锚点。
- 同一段落数量下更新内容会让列表重新测量高度。数量改变时重置列表并恢复逻辑位置。GPUI 在列表可用宽度改变时会使测量缓存失效。相关实现见本地 Cargo 源码 `gpui-0.3.0/src/elements/list.rs` 的 `ListState::remeasure_items` 和 `List::prepaint`。预先测量区为 100 px。测量结果仅适用于这版 GPUI 和这个窗口。
- [草稿](../../native-ui/src/editor.rs)只在用户点击 Transform 后交给插件。返回时若文字有变化或正在组词，结果失效。GPUI 的 X11 后端在组合期间收到鼠标按下时可能先调用 `unmark_text`。对此，本地编辑器撤销预编辑并恢复原先被选中的文字。[输入法对照实验](../ime/native.md)发现，默认 Fcitx5 XIM 未向应用报告的组合状态仍不可见。草稿输入 nihao、未选词就按 F6、再按空格，PTY 实际收到了“你好”。请在切换前先选定或取消候选。粘贴需单独复核，限 8 KiB 可打印单行，Unicode 格式字符也会被拒绝，包括使用 ZWJ 的部分 emoji 序列。

这版布局的换行单元是由按钮和链接边界分割的文本片段。长后缀可能整体移到下一行，无法保证像连续排版引擎那样填满上一行的剩余宽度。超长单段和超长本地草稿仍会整体塑形。复杂双向文字、连字内点击和组合光标的跨平台精度有待单独验证。列表减少可见区外的控件开销，插件仍处理完整屏幕快照。草稿切回终端时仍保留在窗口内存中，交给可信插件变换后，宿主无法阻止该插件自行保存内容。若进入日用开发，建议保留文档坐标和复核规则，另行对照成熟文本控件，优先补测大段粘贴、撤销、读屏和输入法。

## 实测

2026-12-13，Linux x86_64，Rust 1.100.1，GPUI 0.3.0 release，Xvfb 1600 × 1100，窗口 940 × 866，Mesa 软件 Vulkan，`LP_NUM_THREADS=3`。服务端使用 Alacritty。测试开始时系统 1 分钟负载为 14.65，未绑核。共享主机上的其他进程会影响时序和共享页分摊。

[实验脚本](../../bench/reader.py)用真实 PTY 的 `cat` 输出可重复生成的中英混排文件。屏幕为 100 列、200 行，插件 Lens 生成 200 段、64 个可复制链接，混合长标题、正文和增删行。两个版本共享插件、绘制和选区逻辑。A 为一次挂载所有段落的滚动容器，B 为按需挂载的 List。按 A、B、B、A 顺序分别启动窗口。每项先预热 6 次，再测 60 次，每次等待画面变化才发下一次。

* 更新阶段经控制连接向 raw 模式的 `cat` 发送光标归位和单个字符，首行在新增与删除样式间切换。测量从发出命令到读取对应背景色的耗时，含服务、PTY、插件和 GUI。启用独占控制后，脚本用测试专用 FIFO 给 cat 提供内容。新测量从写入 FIFO 开始，历史延迟不能直接与它比较。
* 滚动阶段用 XTest 注入鼠标滚轮，测量从采样原画面到局部像素发生变化的耗时。每轮向下、向上各五个事件交替进行。两种容器的滚轮步长基于 20 px。
* CPU 来自 GUI 进程的 `/proc/PID/stat`，含软件渲染线程，不含服务、插件、测试工具与 X 服务器。PSS 是每项结束时 GUI 进程的快照。像素采样间隔约 1 ms，p95 为第 57 个有序样本。数据不代表物理屏幕响应，也不代表持续饱和吞吐。

| 版本 | 测量 | p50 ms | p95 ms | GUI CPU ms/次 | GUI PSS KiB |
|---|---|---:|---:|---:|---:|
| A1 | 更新 | 31.56 | 36.15 | 27.17 | 112515 |
| A1 | 滚动 | 30.78 | 34.87 | 29.33 | 107296 |
| B1 | 更新 | 16.74 | 31.32 | 19.17 | 113733 |
| B1 | 滚动 | 16.03 | 18.73 | 15.67 | 113763 |
| B2 | 更新 | 16.40 | 26.30 | 12.83 | 132205 |
| B2 | 滚动 | 16.31 | 30.65 | 19.00 | 129378 |
| A2 | 更新 | 31.33 | 34.14 | 25.33 | 133510 |
| A2 | 滚动 | 15.84 | 19.89 | 13.33 | 109538 |

四次均从第一段开始拖选，滚动 24 次后复制。剪贴板得到连续 45 段，内容与原文前缀一致。缩窗至 740 × 866 后点击可见 Copy，均得到 `https://example.org/033`。两版还分别运行了[草稿交互测试](../../native-ui/tests/editor.py)，从 Bash 的真实文件输出跨三个段落和按钮选择并引用，随后在草稿内执行中文粘贴、组合重音与 ZWJ 字素删除、多行编辑和转换。多行粘贴复核被拒绝后仍可继续编辑。前后 Bash 屏幕、光标与版本相同。

**后续回归**　对照结束后发现，把拖选指针移入草稿区再松开，可能意外选中已有草稿。实测原稿 `keep` 被引用文字覆盖。现在只有获得焦点的编辑器才会接收拖选。回归测试在拖选前输入 `keep`，跨区域松开后再点 Quote，确认原稿仍在、引用紧跟其后。还增加了按实际光标坐标变化更新输入法候选框的请求。[隔离 X11 + Fcitx5/Rime 截图](../ime/native-rime.png)显示候选窗对齐到草稿插入点。这些修正后的 List 版本用正式源码和已有 release 依赖单独链接，重新通过编辑器交互测试。上表为修正前的测量，未对修正后的版本重复计时。

**判断边界**　目前适合将 List 用作这个有 200 段上限的 Reader 的默认实现。如果短文档、真实硬件或高度频繁变更的投影中，按需排版反复引起跳动、选区失效或明显增大交互尾延迟，应重新对照全量容器。需要独立的 GPU 和长会话测试才能估计目标机器上的资源收益。

## 复现

先按[原生客户端](../../native-ui/README.md)构建服务和客户端，准备其中的 X11 测试依赖以及 `python3-numpy` 和 `patch`。以下命令使用仓库内临时工具链。把同一份源码复制到构建目录，应用[全量排版补丁](eager.patch)，与主版本复用已编译依赖。研究分支不会改变主程序。

```bash
export RUSTUP_HOME="$PWD/target/toolchain"
export LIBRARY_PATH="$PWD/native-ui/target/lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
work=native-ui/target/eager-reader
mkdir -p "$work/native-ui"
cp -R native-ui/src "$work/native-ui/"
for manifest in Cargo.toml Cargo.lock; do
    sed 's/^name = "gladterm-ui"$/name = "gladterm-eager"/' "native-ui/$manifest" > "$work/native-ui/$manifest"
done
ln -sfn "$PWD/ui" "$work/ui"
ln -sfn "$PWD/plugins" "$work/plugins"
patch -d "$work" -p1 < research/layout/eager.patch
rustup run 1.100.1 cargo build --manifest-path "$work/native-ui/Cargo.toml" \
    --target-dir "$PWD/native-ui/target" -j4 --release --locked
a=native-ui/target/release/gladterm-eager
b=native-ui/target/release/gladterm-ui
native-ui/tests/run.sh native-ui/tests/editor.py "$a"
native-ui/tests/run.sh native-ui/tests/editor.py "$b"
native-ui/tests/run.sh bench/reader.py "$a" "$b" "$b" "$a"
```
