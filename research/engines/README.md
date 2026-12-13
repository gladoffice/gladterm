# 谁持有权威终端状态

这里把引擎单独编译，隔离 GUI、JSON、插件、PTY 调度和被控程序的成本。主原型只需自己的依赖。

## 复现

Linux x86_64，Rust 1.99.0、Zig 0.17.1、常规 C/C++ 工具链、CMake、Python 3。固定版本见本目录 Cargo.lock。构建脚本还要访问 Ghostty 的发行站下载源码和依赖。也可以直接设置 `ZIG` 为已有编译器的绝对路径。以下从仓库根执行，示例选逻辑 CPU 5，可按实际亲和性修改。

```bash
cd research/engines
export RUSTUP_TOOLCHAIN=1.99.0
scratch=$(mktemp -d)
python3 -m pip install --target "$scratch" ziglang==0.17.1
export ZIG="$scratch/ziglang/zig"
export CARGO_TARGET_DIR="$scratch/target"
cargo build --release --locked -j 3
bin="$CARGO_TARGET_DIR/release/compare-vt"
cargo test --release --locked -- --nocapture --test-threads=1
python3 corpus.py "$bin"
# 可选，另需 tmux 和原装 Claude Code。不登录，不发送请求给模型。
python3 -B capture.py "$bin"
for engine in alacritty ghostty wezterm; do taskset -c 5 "$bin" "$engine"; done
taskset -c 5 "$bin" bench
```

临时目录含编译器与构建缓存，实验结束可删除。实测中默认 Zig 同时构建静态库和动态库。静态产物完成后我停止多余的动态库构建，设置绑定支持的 GHOSTTY_VT_LIB_DIR 指向刚编出的 libghostty-vt.a 所在目录，GHOSTTY_VT_INCLUDE_DIR 指向发行源码的 include 目录，再完成 Rust 构建和测试。直接执行以上命令可等待两种库都构建完成。性能比较期间建议避免并行编译。实测主机 i7-12700H、Ubuntu 26.04、内核 7.0.0-38-generic。测试取直接传入引擎的字节，因此不能推出用户输入延迟或渲染帧率。

## 源码与工程边界

**Alacritty**。使用 [alacritty_terminal 0.26.0](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/term/mod.rs)，关闭默认 serde。其 [版本记录](https://docs.rs/crate/alacritty_terminal/0.26.0/source/CHANGELOG.md) 显示 0.24.1 修复 Unix PTY 文件描述符泄漏和全角字符搜索，0.25、0.26 改过退出处理接口。直接使用 `Processor + Term` 能替换宿主和 PTY 循环。代价在宿主侧，需处理查询回写、模式对应的按键编码、鼠标行为、选区和超时。网格支持前后台屏互换、历史、重排和 damage。damage 不覆盖选区与 Vi 光标，多客户端应一次采样再分发，不能由第一个客户端直接 reset 掉别人的更新。

- [vte 0.15.0 同步处理](https://docs.rs/crate/vte/0.15.0/source/src/ansi.rs) 的默认 timeout 记录截止时间，`pending_timeout` 仅检查是否存在。若宿主不调度 `stop_sync`，程序发出 DEC 2026 开始标记后卡住，会留下旧画面。测试 `interrupted_sync_becomes_visible_when_host_flushes` 验证显式释放前后用户能看到的内容。即便同步期间有新字节也不能把旧画面当作最新业务状态。读到的帧永远不能为自动批准授权。
- [OSC 存储](https://docs.rs/crate/vte/0.15.0/source/src/lib.rs) 在 std 配置下用 Vec，默认 1,024 常量只约束另一条路径。解析结束会 clear，但容量可保留。[CellExtra](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/term/cell.rs) 为单元格附加零宽字符。限制历史行数不能限制上述两类分配。
- `Handler::input` 以单个 char 的 width 判宽，用 spacer 表示宽字符。选择和引用应保留引擎给出的列区间和附加字符。GUI 重新按 Unicode 字符串长度分列会引入第二个光标模型。[VS16 争议](https://github.com/alacritty/alacritty/issues/481) 与 [ConPTY 叠加重绘报告](https://github.com/alacritty/alacritty/issues/9104) 给出了值得在目标机验证的程序，后者不是本次 Linux 验证结果。

**libghostty-vt**。基准通过第三方 [ghostty-vt 0.9.0](https://docs.rs/crate/ghostty-vt/0.9.0+ghostty-vt.1.0.1/source/src/lib.rs) 使用 [官方 vt-1.0.1](https://github.com/ghostty-org/ghostty/tree/vt-1.0.1/src/terminal)，关闭 Rust 默认功能。底层 Zig 按绑定的 [build.rs](https://docs.rs/crate/ghostty-vt-sys/0.9.0+ghostty-vt.1.0.1/source/build.rs) 使用 ReleaseFast、baseline 和 SIMD。Rust 侧默认 release。绑定不允许跨线程移动 Terminal，事件需及时 drain。保留 session 在创建它的线程上，向 GUI 发宿主定义的不可变帧。若为通用任务池强行加 Send，会绕开绑定的生命周期约束。

- [render.h](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/include/ghostty/vt/render.h) 提供行 ID、dirty 迭代、overscan。行 ID 只能判等。更新后需在宿主明确清除 dirty。单点定位可用 [tracked grid ref](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/src/terminal/c/grid_ref_tracked.zig)，其内部检查屏幕代次和 pin 是否回收，不能保证文本没被覆盖。
- [Screen](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/src/terminal/Screen.zig) 和 [PageList](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/src/terminal/PageList.zig) 提供页式历史、行与字节近似限制。空闲时有增量压缩，整段压缩会同步占用线程。[OSC 源码](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/src/terminal/osc.zig) 及其测试把固定缓冲和可分配捕获分开，后者有 8 MiB 默认限制。仍需独立限制图像、插件索引、消费者队列和终端总量。
- [1.x 稳定性承诺](https://lib.ghostty.org/vt/stability.html) 覆盖 C ABI，快照字节格式单独版本化。2026-12-10 的 [1.1.0 发行说明](https://lib.ghostty.org/vt/release-notes.html) 涵盖大量链接与字素下的重排、滚动崩溃修复，新增 ConPTY 键盘事件编码。1.0.2 已修改肤色修饰符的宽度和部分软换行行为。实验绑定版本只用于受控比较，不能按同样版本上线。
- [snapshot 解码和测试](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/src/terminal/c/snapshot.zig) 有 READY 后补充历史页的机制。[continuation](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/src/terminal/stream_continuation.zig) 单独保留尚未结束的控制序列或 UTF-8 状态。若未开启、超过容量或遇到不完整输入，不能许诺在任意时刻无损导出。可延迟到解析器回到 ground，GUI 重连通常只需要可见帧。快照也无法恢复 PTY 连接、进程、未发出的输入和用户授权。

**WezTerm**。实验选 [zeughaus-wezterm-term 0.1.0](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/terminal.rs)，该包声明取自 WezTerm 的一个源码快照。结果仅指此分支。上游 [最近标为 latest 的正式发行](https://github.com/wezterm/wezterm/releases/latest) 查询时为 2024-02-03，不能用这个日期判断后续源码停止维护。[TerminalState](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/terminalstate/mod.rs) 内含输入编码、粘贴、图片缓存、设备响应。为避免 paste 和子进程输出相互等待，内部 ThreadedWriter 为每个实例创建线程，用无界 channel 传 Vec。其写入逻辑检查 Write 错误但未循环处理短写，若继续使用，应让接入的 writer 完整接收一段数据再返回成功。给外层队列加限制不能自动限制内部队列。

- [screen.rs](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/screen.rs) 区分 visible、physical 和 stable 行号，适合滚动定位。局部重写仍需内容版本。[performer](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/terminalstate/performer.rs) 先聚合 print 再分字素，每次 advance_bytes 结束时局部 Performer 析构并 flush。前一批的末字符若和下一批开头组成同一字素，可能改变网格。
- [默认配置](https://github.com/wezterm/wezterm/blob/main/term/src/config.rs) 选择 Unicode 9 宽度策略。[应用作者反馈](https://github.com/wezterm/wezterm/issues/4223) 和 [印度文字整形争议](https://github.com/wezterm/wezterm/issues/8032) 提醒我们区分程序的列宽假设、终端状态和字体实际 advance。将引擎列宽切到更新标准依然需要与对端协商。

## 依赖和发行

按本实验锁文件，在 Linux 上使用下列方式统计各自可达的 Cargo 包版本数，包含起始包和过程宏。它衡量要维护的依赖表面积，不代表运行时载入模块数、内存或二进制大小。

```bash
for p in alacritty_terminal ghostty-vt zeughaus-wezterm-term; do
  for e in normal normal,build; do
    cargo tree --locked -p "$p" --edges "$e" --prefix none --format '{p}||{l}' \
      | sed -E 's/ \(\*\)$//' | sort -u | wc -l
  done
done
```

| Rust 包 | 普通边 | 加构建边 | 需进一步审查 |
|---|---:|---:|---|
| alacritty_terminal | 27 | 27 | Apache-2.0，当前普通边每项均有 MIT 或 Apache 许可选项 |
| ghostty-vt | 13 | 70 | Rust 包 Apache-2.0，dirs-sys 引入 [option-ext 0.2.0](https://crates.io/crates/option-ext/0.2.0) MPL-2.0，另含 Cargo 不统计的 Zig 与 C/C++ |
| zeughaus-wezterm-term | 200 | 211 | MIT，图像依赖引入 AVIF 等编码链，注意 Unicode 数据、terminfo 的 WTFPL 和 fork 维护 |

[Ghostty 核心](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/LICENSE) 为 MIT。另查 [Highway](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/pkg/highway/build.zig.zon) 与 [simdutf](https://github.com/ghostty-org/ghostty/blob/vt-1.0.1/pkg/simdutf/build.zig.zon) 的 third_party 字段，均包含 Apache-2.0 选项。分发前需逐平台核验实际打包项和 notices，分别按 [MIT](https://opensource.org/license/mit)、[Apache 第 4 节](https://www.apache.org/licenses/LICENSE-2.0) 保留声明。若发布含 MPL 覆盖代码的二进制，按 [MPL 第 3 节](https://www.mozilla.org/en-US/MPL/2.0/) 提供相关源码获取说明并保留许可。自有代码仍可采用宽松许可。这里仅做工程筛查，没有对最终发行包出具法律结论。

## 设计实验的边界

1. **真实启动输出**。复用相邻目录的 `pane` 在干净 HOME、120×40 的 tmux PTY 内启动未修改的 Claude Code，等待主题选择界面。脚本将实际 PTY 输出写入临时文件，给三个引擎传递相同字节，检查标题和代码示例。再将一次性喂入和 1、2、7、64、256、1024 字节分片后的每行可见文本、光标比较。程序的真实设备查询由 tmux 响应，这一试验只验证被动重建，不验证各引擎与 Claude 的双向协商、登录后推理或权限流程。
2. **历史录制回放**。`corpus.py` 从 [Alacritty 发布包的 ref 目录](https://github.com/alacritty/alacritty/tree/v0.17.0/alacritty_terminal/tests/ref) 定位 45 段 956,209 字节录制，读取原尺寸与历史配置。包括 tmux、htop、Vim、fish、zsh、vttest 片段。分别整段和每字节喂入，逐行比较最终文本，忽略尾空白、将制表符替换为单空格，并同时比较光标。输出 A、G、W 分别表示 Alacritty、Ghostty 和 WezTerm 分支，只打印差异。未比对颜色、链接属性、模式、持久历史、重绘过程和 PTY 回写。跨引擎分歧不能单独判定哪一端正确，语料选择也偏向 Alacritty。未将本实验等同于上游测试通过。
3. **吞吐量**。五组约 2 MiB 固定流，分别按块写入新建的 120×40 引擎，1000 行历史，Ghostty 还保留默认 10,000,000 字节上限。ASCII 持续滚动，ANSI 包含 SGR 真彩色、中文和组合字符，redraw 反复在第 20、21 行定位、清除和更新，OSC 8 每行建立和关闭链接。计时含解析和引擎状态更新，排除构造、析构、可见文本导出和图形绘制。轮流改变三者顺序，首轮预热，随后 9 次中位数及最小到最大范围。1 MiB 为 1,048,576 字节。输入可能切开 UTF-8 和 CSI，因实现差异，同样的字节量不保证相同的渲染工作量。
4. **常驻成本**。每种引擎从独立新进程开始，测 Linux `smaps_rollup` PSS 和任务数。先构造 50 个空实例，再给每个传入同一段 1600 行 ANSI，释放后等待 100 ms，再创建、填充、释放一批观察复用。Ghostty 首批释放前特加一次 Full 同步压缩。PSS 包含代码、分配器及测量用的少量缓冲。这个测试不启动 50 个 shell，和主原型测的实际 PTY 消耗分开看。

## 失败实验与解释

- 读取 WezTerm 分支可见行时，最初用 `screen.with_phys_lines(screen.phys_range(&(0..31)), …)`。在 116×31、零历史的上游 `delete_lines` 录制中 panic，第二片长度 24 却按 31 结束。[源码](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/screen.rs) 在只读路径取 VecDeque 的两个切片后，直接用全局交集索引第二片。改用 `lines_in_phys_range` 克隆行完成比较。读取不在吞吐计时内。没有对上游其他版本下相同结论。
- 宽度实验同时比较一次喂入和逐字节喂入，测光标前进列数。另对三个短字符串穷举单切点，检查文本与光标。真实启动没有触发的问题在独立字符用例里可以复现。任何插件先把每块独立解码为字符串，再拼接匹配链接，都可能丢字符。即使保证每段恰好是合法 UTF-8，字素也可能跨段。

## 实测反例

**重排与定位**。首行连续写入 90 个 ASCII 字符，120×40 缩为 60×40 后再恢复，程序无重绘。以下坐标从零开始。Alacritty 光标从 (90,0) 到 (30,0)，已有一行进入历史，可见首行余 30 个字符。恢复宽度后为 (0,0)，可见首行为空，仍有一行历史。WezTerm 分支光标先到 (30,1) 再回 (90,0)，未增加历史。仅依据先前行号和内容长度重建引用会算错。状态随当前引擎为准，变更尺寸后丢弃旧命中矩形并重新定位。即使引擎保存锚点，仍应校验当前作用区域和内容。

**实际录制差异**。A 与 W 有 41/45 段最终可见文本和光标一致。其余四段为 `decaln_reset`、`erase_chars_reset`、`saved_cursor`、`saved_cursor_alt`。最后一段的最终光标分别在 (0,13) 和 (0,3)。W 的 `colored_underline` 和 `zerowidth` 在逐字节喂入后改变，A 的这组录制没有分片差异。

**字素与列宽**。短字符串 `A個B` 在 A 和 W 各切点都保持不变。W 的 `AéB`（分解字符）在第 2 或 3 字节后切开会改变结果，`A👩‍💻B` 在第 5 至 11 字节后切开也会改变结果。A 三组短字符串均未观察到切点差异。单独写 `a` 后另写 4096 个 U+0301，在历史均为零时，A 提取的首行已有 8193 字节，W 只剩首字母的一字节。性能测试含组合字符，必须连同此语义差异解读。

### 三引擎总结

原装 Claude Code 2.1.346、tmux 3.6，启动段 2950 字节。三者均提取标题和示例代码，光标 (1,22)，各分片长度相对自身整包都没有最终文本与光标差异。

45 段录制中 36 段三者最终文本和光标一致，分歧集中在重置、光标保存、擦除与插入。G 自身逐字节与整段的结果始终一致，G 与 A 相比有 8 段分歧，具体为 `decaln_reset`、`deccolm_reset`、`erase_in_line`、`saved_cursor`、`saved_cursor_alt`、`selective_erasure`、`vttest_cursor_movement_1`、`vttest_insert`。以 `deccolm_reset` 为例，A 和 W 最终光标为 (33,1)，G 为 (33,29)。仪器只把数据写入引擎，不执行来自引擎的窗口调整请求，部分分歧需连同宿主策略一起判断。

| 光标推进列数 | 中 | e + U+0301 | ❤️ | ⚠️ | 👩‍💻 | 🇨🇳 | ☝🏻 | 开 2027 后 👩‍💻 | 开 2027 后 ☝🏻 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| A，整段和每字节 | 2 | 1 | 1 | 1 | 4 | 2 | 3 | 4 | 3 |
| G，整段和每字节 | 2 | 1 | 2 | 2 | 2 | 2 | 1 | 2 | 1 |
| W，整段 | 2 | 1 | 1 | 1 | 2 | 2 | 2 | 2 | 2 |
| W，每字节 | 2 | 1 | 1 | 1 | 4 | 2 | 3 | 4 | 3 |

表中“开 2027”表示发出 DECSET 2027，不代表引擎一定支持。G 在三组独立字符串各切点均稳定，4096 个附加字符案例仅提取 129 字节，包括首字母。若需要忠实保存原始输出，网格转文本已不足以保存这段数据。采集原始字节涉及用户输入回显、敏感输出和历史留存，不能默认开启。

G 的宽度来回变更与 W 一致。进一步运行 `a_reflowed_anchor_follows_positions_through_replacement`，让 G 跟踪第 91 列的链接首字母，重排后仍能定位至 (30,1)。在该位置写入 z 后，同一个 pin 仍有效，但读到的是 z。滚过 3000 行后 pin 失效。故引用必须区分“跟随位置”与“保留曾选中的原文”，语义操作还应检查来源及目标状态。

`restore_a_split_stream` 把带中文、前后台屏交换、颜色控制序列的 43 字节输入在全部 44 个位置切开，中途为 G 建快照，再解码并喂入后半段。未开 continuation 时 29 次拒绝编码，设 256 字节时 44 次均成功，恢复后的前台首行及光标都正确。小样本没有验证所有属性或未完成的大型 OSC。在 100,000 个重复 ASCII 字符的独立小样本中，快照 103,660 字节，21 次编码和解码的中位数为 149 和 481 微秒。计时不含构造输入、文件 I/O 或 PTY 交接。

### 吞吐实测

记录为中位数 [最小, 最大]，单位 MiB/s。逻辑 CPU 5，整轮前后采样频率约为 2.40 和 1.00 GHz，主机有其他并行编译。范围仅反映当前环境，不能把绝对速度外推到用户机器。所有引擎在同一可执行文件内运行。

| 负载与块长 | A | G | W |
|---|---:|---:|---:|
| ASCII 4096 | 76.4 [69.7,85.2] | 637.3 [537.0,704.4] | 20.0 [17.0,21.0] |
| ANSI 4096 | 71.3 [59.6,73.6] | 125.7 [120.4,133.6] | 18.9 [14.8,20.1] |
| ANSI 64 | 61.4 [57.5,64.1] | 95.8 [94.1,110.2] | 16.4 [14.8,17.5] |
| redraw 4096 | 58.9 [45.1,60.5] | 92.8 [66.5,99.7] | 5.8 [5.5,6.2] |
| OSC 8 4096 | 72.2 [63.6,75.1] | 35.4 [29.1,41.7] | 23.9 [20.2,26.6] |

ASCII 的优势在含样式与中文时明显缩小，OSC 8 的顺序甚至颠倒。更短的 ANSI 块同时改变分片位置、调用次数与批处理效率，差值不能单独算作 FFI 成本。OSC 8 只测写入，未验证不同引擎对每个目标与生命周期的解释一致。上游 1.0.2 还修改了超链接哈希，须在准备发布的版本复测。

### 50 个引擎实例的进程总 PSS

单位 KiB。先给相同输出量，后给相同保留行数。每组为独立进程，第二批使用同一进程重新创建。首次释放前仅 G 调用一次整段压缩，第二批均未调用压缩。

| 1600 行输入 | 启动 | 空实例 | 首批填充 | 每实例历史 | 首批释放 | 第二批填充 | 第二批释放 | 存活期线程 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| A | 1670 | 13638 | 161618 | 1000 | 161422 | 263818 | 263826 | 1 |
| G | 1738 | 3058 | 61710 | 795 | 4502 | 62702 | 4502 | 1 |
| W | 1734 | 4991 | 32031 | 1000 | 24732 | 32072 | 31832 | 51 |

G 设定 1000 行上限却只留 795 行，不能将这组视作等量历史。压缩前后读到的行数相同，首批压缩后为 23,770 KiB，50 个实例共花 9.15 ms。另做 800 行组，A、G、W 均留 761 行，首批填充 PSS 分别为 160,542、45,166、25,894 KiB，G 压缩后 26,229 KiB。并未验证压缩后逐行内容及首次回看长历史的耗时。[Alacritty 网格分配](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/grid/storage.rs) 按最少 1000 行扩容，少存几百行未必降低实际分配。

A 的二批差值约 100 MiB。[vte 同步缓冲](https://docs.rs/crate/vte/0.15.0/source/src/ansi.rs) 每实例创建时预留 2 MiB 容量，预留不意味着立即驻留。为区分分配器保留和对象泄漏，做两次独立对照。设置 glibc 的 mmap 阈值 131072 后首批与第二批释放后仍有 161,526 和 263,930 KiB。使用系统 jemalloc 并设置即时回收，填充时升至 173,404 KiB，两批释放后分别回落到 5292 和 5304 KiB。这支持“分配器行为显著影响峰后常驻量”，没有验证精确归因或无限期无泄漏。不要在热路径直接启用即时回收，先测吞吐量与交互尾延迟。

```bash
for engine in alacritty ghostty wezterm; do taskset -c 5 "$bin" "$engine" 800; done
MALLOC_MMAP_THRESHOLD_=131072 taskset -c 5 "$bin" alacritty
# 可选，要求本机安装系统 jemalloc，按发行版调整路径
taskset -c 5 env MALLOC_CONF=dirty_decay_ms:0,muzzy_decay_ms:0 \
  LD_PRELOAD=/usr/lib/x86_64-linux-gnu/libjemalloc.so.2 "$bin" alacritty
```

## 选型建议与推翻条件

主原型选 Rust 的 Alacritty 以缩短集成路径，适合验证本地 daemon 和 GUI 的分权。正式产品的首个可替换性实验应把相同的真实 PTY 工作负载转接到修订后的 libghostty-vt。优先比较输入编码、语义标记、重排锚点、长历史压缩和快照恢复。若其可见内容导出、输入法路径及多平台打包均过关，且跨 FFI 批量提取、真实重绘延迟和后台常驻成本合算，再将它升为首选。当前测的是受控流的解析与状态成本，没有测两套 GUI 的总账。

保留一层明确的宿主边界即可。每个会话进程或同信任域的线程独占解析器和活动网格，按顺序处理尺寸、PTY 输入、终端应答及应用输出。GUI 收到的行包含列范围、软换行、字素和样式，不暴露具体引擎的 Cell 内部布局。选中区域、悬浮提示和复制操作以源内容与版本为依据，历史记录和快照回放不能触发发送或再次回答设备查询。对多客户端增量帧，滞后的订阅者改收当前可见快照。版本号只能检出已观察的变化，不能保证程序在等待某次批准。

若产品核心改为图像、双向文字或复杂多路复用协议，值得复测直接固定 WezTerm 上游源码的路线，前提是解决分块敏感性、写入背压和依赖维护。现阶段没有理由 fork 完整终端或从头写 VT 解析器。上面的实测已表明，即使有成熟实现，真正的兼容工作也集中在具体状态转换、宽度约定和时序上。还需在真实 Windows ConPTY、macOS、不同 Unicode 版本的 shell、鼠标跟踪 TUI 及限内存长会话上验证。一次启动页、几十个回放和两次内存循环都无法替代这些验证。
