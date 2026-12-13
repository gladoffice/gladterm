# 从九段录制分歧定位到具体终端行为

这里把第一阶段的[三引擎回放](../engines/README.md)换成两种真正接入 GladTerm 的后端。A 为 alacritty_terminal 0.26.0 与 vte 0.15.0，G 为 libghostty-vt 1.1.0。W 只指上次测过的 zeughaus-wezterm-term 0.1.0，本轮对它做源码归因，没有重编或外推到其他 WezTerm 版本。

**实测结果**。接入真实 PTY 后，A 与 G 有 37/45 段最终可见文本和光标一致。文字分歧仍集中在第一阶段的八段，光标分歧只有三段。两段名字带 `saved_cursor` 的差异都能只改提示符中的下划线消除，两段 vttest 的文字差异都能只改起始列数消除。

更值得关注的是两个能直接影响操作的问题。G 会自行改变网格宽度，应用仍按 PTY 的原宽度绘制。A 在擦除中文字符的半个字格后曾导出重叠文字，已修正并复测。下文先列首轮结果，再标明修正后单独复测的用例。

同引擎分片对照中，45 段 × 两个后端 × 四种分片均与各自整包的完整帧、逐页历史和回写相同。线上读写、定时和内存压力仍可能改变结果，语料也偏向 Alacritty。

## 复现

在仓库根执行，使用 Linux x86_64、Rust、Python 3、C 工具链和主线 Ghostty 构建依赖。已有双引擎 release 二进制时可跳过前两步。本轮实际用 Arch Linux 打包的 1.1.0 动态库、Highway 1.4.0、simdutf 9.3.3，构建时导出 `GHOSTTY_VT_DIR=$PWD/target/vt/arch/usr` 并把该目录的 `lib` 加入 `LD_LIBRARY_PATH`。下方默认从源码构建相同版本，未比对两种分发方式的二进制。最后一项需要 Xvfb、xauth、xterm 和可用的 X 字体。

```sh
scripts/build-ghostty.sh
cargo build --locked --release --features ghostty
python3 -m research.replay.compare
ALACRITTY_REF="$(python3 -m research.replay.compare --path)" \
  cargo test --locked --release --features ghostty chunks:: -- --ignored
xvfb-run -a python3 -m research.replay.compare --xterm
```

- [compare.py](compare.py) 从 Cargo 锁定的 Alacritty 包找到 45 段共 956,209 字节录制。每段都开新会话，按 `size.json` 给定的列数和行数启动。[writer.py](writer.py) 关闭 PTY 回显、换行转换，直接写入原字节。程序正常退出后比较 `poll` 返回的完整帧，按行拼接文字并去尾空白，另列光标、模式集合、历史行数、软折行和原样 run 数组的差异。run 包含列起点、文字、前景、背景、样式与列宽，切段差异也会计入。隐藏光标只比较可见性。GladTerm 使用两个后端各自的会话配置和历史上限，没有按录制的 `config.json` 改宿主。回放不模拟原应用接收终端应答后作出的决定。
- [chunks.rs](chunks.rs) 在主线测试进程中调用相同的 `Engine::open` 和 `Screen::advance`。用完整输入和每次 1、7、128、4096 字节五种方式，比较同一引擎的最终完整帧、逐页上滚到顶的所有可访问历史帧，以及设备回写队列的字节。跨 PTY 的写调用可能合并，此处才精确控制每次解析的字节数。结束时统一释放同步输出，不测中间绘制、定时器调度、应用回读或所有可能切法。
- 缩小用例由真实 PTY 程序请求光标报告（CPR），读回 `CSI 行;列 R`，并用 `TIOCGWINSZ` 读取程序所见列数。切列实验等 250 ms 后另发 `CSI 999 G` 再取 CPR，借右边界测量解析器实际宽度。脚本的列数探针因此会改变最终光标。xterm 对照使用 407 版、Xvfb 及 Media Copy 导出文字，独立复核了 15 个短例和四段原录制。打印输出不等于字形像素，xterm 的行为也不是所有终端的统一标准。只给一条固定切列短例开启 `allowWindowOps`，不应把它套用到不可信输出。

[上游 ref.rs](https://docs.rs/crate/alacritty_terminal/0.26.0/source/tests/ref.rs) 按录制的历史参数构造终端，使用不响应事件的 Mock，整段解析后比较序列化网格。上游这 45 组用例是单一实现的回归基准。此处比较两个实际宿主的结果，没有把任一方的行为作为通用正确答案。下文网格坐标从零开始，CPR 的行列从一开始。

## 为什么会有分歧

第一阶段 A 与旧 G 有八段差异，A 与 W 有四段差异，取并集得到以下九段。定位依据包括本轮短例、原录制中保留的转义序列和各库实际分支。

| 录制 | 定位及应用影响 |
|---|---|
| `decaln_reset` | `ESC # 8` 填满 E。A 保留光标，G 与 xterm 回原点，W 源码也回原点。提示符令 A 和 G 分别停在 (33,4) 与 (33,1)。该序列用于屏幕校准，不能据此推断普通重绘也不可靠。 |
| `deccolm_reset` | 未启用模式 40，程序直接请求 132 列。A 仍清屏归位，G 忽略请求，最终为 (33,1) 与 (33,29)。105 列短例 `AB` 后接该请求和 `Z`，xterm 显示 `ABZ`。用户能否看到之前的内容取决于引擎的模式策略。 |
| `erase_chars_reset` | 只在 A 与 W 间分歧。录制实际字节为 `CSI 10; D` 和 `CSI 4; X`，含额外的空参数。W 的单值解析只接受无参数或一个参数，分号本身也被记录，光标左移和擦除都可能被忽略。属于对 W 的源码推断。A、G 与 xterm 的缩小例在有无尾分号时均显示 `ab  ef`。 |
| `erase_in_line` | 最后一列刚写满，尚未真正换行。A 对 EL0 直接返回，EL1 和 EL2 清格但仍保留待折行。G 和 xterm 清除此状态。三个 `b` 在 A 上各换了一行。A 最终为 (0,11)，G 为 (0,8)。 |
| `saved_cursor` | 恢复 DEC 绘图字符集后，shell 提示符中有下划线。A 映射成空格，G 和 W 对 `0x5f` 保持原字节。仅将录制中的 `_` 换为 `-` 后 A、G 文字一致。短例 `ESC ( 0 x_x` 不含任何存取光标操作，A 和 xterm 为 `│ │`，G 为 `│_│`。 |
| `saved_cursor_alt` | 先在主屏最后一列设置待折行，再用 1049 切屏，在副屏上存取光标。A、G 同为 (0,13)，仅第 12 行提示符的两个下划线不同，换为 `-` 后文字也一致。W 进入副屏先归位，可解释其 (0,3)。另有独立反例，缩小例中 A、G 把三根竖线全写在下一行，xterm 把第一根写在上一行末格。两引擎一致也可能与其他实现有差别。 |
| `selective_erasure` | 将 ABC 中的 B 设为受保护，执行 DEC 选择性擦除 `CSI ?2J` 与 `CSI ?2K`。A 的 vte 仅匹配普通 ED、EL，因此旧文本可能残留。A 留下两行 ABC，G 每行只保留 B，与 xterm 的单行短例相符。插件不能仅凭可见字符串认定旧交互仍然有效。 |
| `vttest_cursor_movement_1` | 录制为 105 列，先启用模式 40，随后请求 80 列，再用相对移动和绝对定位画框。最终只差第 23 行右边框。A 仍为 105 列，G 切至 80 列，改为两边初始均 80 列后文字一致。 |
| `vttest_insert` | 同样先请求 80 列，顶部已有 80 个 A。将 B 放到第二格再插入 78 个星号。保持 105 列的终端仍能看到 B 右侧 25 个 A，切至 80 列时它们被挤出。A 和本次默认 xterm 保留这些 A，G 不保留。统一初始宽度为 80 列后文字一致。 |

### 源码和上游测试

- [A 的 Term](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/term/mod.rs) 可直接查看 `swap_alt`、`deccolm`、`decaln`、`clear_line` 和 `write_at_cursor`。字符映射及带私有前缀的 CSI 分派在 [vte 的 ansi.rs](https://docs.rs/crate/vte/0.15.0/source/src/ansi.rs)。[W 的 csi.rs](https://docs.rs/crate/zeughaus-wezterm-escape-parser/0.1.1/source/src/csi.rs) 中 `ParseParams for u32` 与 [vtparse 的参数收集](https://docs.rs/crate/zeughaus-vtparse/0.7.0/source/src/lib.rs) 可交叉核对。W 的 [光标与切屏](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/terminalstate/mod.rs) 和 [绘图字符集及 DECALN](https://docs.rs/crate/zeughaus-wezterm-term/0.1.0/source/src/terminalstate/performer.rs) 由不同函数实现。
- G 的 [字符映射表](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/charsets.zig#L54-L92) 从 0x60 开始改写。[切屏逻辑](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/Terminal.zig#L5860-L5921) 的 `cursorCopy` 和 [保存光标](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/Terminal.zig#L2707-L2757) 的保存项不同。[上游 Zig 测试](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/Terminal.zig) 包括 `Terminal: decaln reset margins`、`Terminal: saveCursor pending wrap state`、`Terminal: eraseLine resets pending wrap`、`Terminal: eraseLine complete protected requested`、`Terminal: DECCOLM without DEC mode 40` 和 `Terminal: mode 1049 alt screen plain`。这里核读源码，没有执行上游全套测试。

## 超出文本对比的三个结果

### 切列后的三种尺寸

**实测**。从 105 列开始，给同一个短程序发送 `CSI ?40 h`、`CSI ?3 h`、`Z`。再请求光标到最右，并读回设备报告。下表后两行 xterm 未使用 GladTerm 的帧协议。

| 宿主 | 程序读到的 PTY 列数 | 右边界 CPR 的列 | 导出网格列数 |
|---|---:|---:|---:|
| A | 105 | 105 | 105 |
| G | 105 | 132 | 132 |
| xterm 407 本次环境默认设置 | 105 | 105 | — |
| xterm 407 开启 allowWindowOps | 132 | 132 | — |

把最后的模式设置换成 `CSI ?3 l` 时，G 的程序仍读到 105，CPR 与帧均为 80。五段 vttest 的最终宽度分歧中，`vttest_origin_mode_1`、`vttest_origin_mode_2` 和 `vttest_scroll` 在去尾空白后文本和光标都相同。这三段正好说明漏看窗口与模式会高估兼容性。

**源码与判断**。[xterm 控制序列](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html) 将 3 与 40 分开，[窗口策略](https://invisible-island.net/xterm/manpage/xterm.html) 另有 ColumnMode。G 的 [stream_terminal.zig](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/stream_terminal.zig#L2143-L2148) 直接调用 [deccolm](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/Terminal.zig#L4917-L4954)。即使宿主不处理 XTWINOPS 的调整窗口回调，也不能据此禁止这条路径。[上游讨论 14540](https://github.com/ghostty-org/ghostty/discussions/14540) 已提出相同的多路复用器问题。

建议固定分屏优先协商或增加引擎内部的切列策略，让清屏归位与改变宽度可分离。若允许应用控制宽度，需在会话所有者上同步更新 PTY，按新网格进行命中测试，向客户端发布新完整帧。读完一块后再改回宽度，无法挽回同块中已经按另一宽度折行、覆盖或移出右边界的字符。在这个取舍验证前，G 保留为候选后端，不保证能在任意程序中透明替换。

### 半格擦除和中文列位置

**实测及修正**。参考 [Ghostty EL 的多格用例](https://ghostty.org/docs/vt/csi/el)，在 8×4 PTY 输出 `AB橋DE` 后分别擦除宽字符的一半再写入 X。两个用例都不在 45 段录制中。

| 后续字节 | A 修正前 | A 修正后、G、xterm |
|---|---|---|
| `CSI 4 G`、`CSI 0 K`、`X` | 橋 占第 3、4 格，X 又占第 4 格 | `AB X`，光标 (4,0) |
| `CSI 3 G`、`CSI 1 K`、`X` | 第 4 格被跳过，DE 提前一列 | `  X DE`，光标 (3,0) |

[Alacritty 3726](https://github.com/alacritty/alacritty/issues/3726) 讨论了覆盖宽字符的损坏。`write_at_cursor` 有检查相邻格，但本例先由 `clear_line` 清除了一半原有标志，直接写入时已无完整的格对可供识别。主线 [screen.rs](../../src/screen.rs) 现在仅将完整的头尾组合导出为双格，残留半格按原位置保留空位。修正后只复测了受影响的两个真实 PTY 例。它解决导出重叠和丢列，未改动上游网格，也没有证明任意插入、删除、重排组合下都无残留。

### 清屏是否进入历史

**实测**。10/45 段最终历史行数不同，模式集合差异 0 段，折行标记差异 1 段。逐项指标有重叠。单独输出 `output` 和下一行的提示符，再发 `CSI H CSI 2 J`，最后滚到顶读取实际文字。

| 清屏时的上下文 | A 可回看行数 | G 可回看行数 |
|---|---:|---:|
| 无标记 | 2 | 0 |
| OSC 133 A、B 标记提示符和输入起点 | 2 | 2 |
| 再发 OSC 133 C 表示命令开始 | 2 | 0 |

A 主屏 `clear_viewport` 会把内容移入历史，G 在 [eraseDisplay](https://github.com/ghostty-org/ghostty/blob/vt-1.1.0/src/terminal/Terminal.zig#L4492-L4565) 检查提示符状态。该对照能独立触发差异，不能把十段历史的每一行都归因于清屏，另有尺寸变化与滚动区域等因素。对产品而言，清屏无法承担删除记录的隐私承诺，回看与当前输出也要区分。插件不得把历史文本或可由应用自行发出的提示符标记当作用户批准。

**首轮导出差异**。十段原样 run 数组不同。其中八段文字本身不同，另外两段 `hyperlinks` 和 `colored_underline` 发现 A 把部分同样式 ASCII 逐字拆开，例如 `foo` 分为三段，而 G 为一段。[Cell::zerowidth](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/term/cell.rs) 在链接或有色下划线占用 CellExtra 时可返回存在但为空的切片。主线改为判断切片不存在或为空。单独复测这两段，两个后端的完整 `lines` 数组均已一致，分别为 14 和 26 段。当前通用帧没有传递原始 OSC 8 目标或下划线颜色，不宜由展示文本推断隐含 URL。
