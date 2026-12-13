# 后台会话、重连与资源成本

**建议**　把 PTY、VT 解析器、协议应答和真实尺寸交给后台服务。GUI 按需获取可见状态，插件处理只读副本。暂不 fork 多路复用器，优先把引擎的历史分配、查询超时和多客户端隔离做成准入测试。本轮最影响选择的结果来自每个终端多写一行的实验。

## 首次滚动的代价

**实测**　在 50 个 100 列 × 30 行的真实 Bash PTY 中，先重绘同一行，把光标停在第 5 行，然后每个会话写 78 个 ASCII 字符加 CRLF 的日志。每组都用全新的 release 版 gladtermd。25 行后恰好停在最后一行，26 行后首次滚入历史。

| 每会话行数 | 写日志前 daemon PSS | 写日志后 daemon PSS | 写后 50 个 Bash 合计 PSS |
|---:|---:|---:|---:|
| 25 | 9.07 MiB | 9.08 MiB | 14.62 MiB |
| 26 | 8.84 MiB | **125.62 MiB** | 14.52 MiB |

**源码解释**　[alacritty_terminal 0.26.0 Storage::initialize](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/grid/storage.rs) 在行不足时按新增行数和 1000 的较大值扩展并初始化。以每格 24 B 估算，50 × 100 × 1000 格约 114.44 MiB，接近观测增幅。把历史上限从 1000 调到较小的非零值仍可能触发首次整批分配。这个台阶不能当作持续泄漏。另一个独立成本来自 [vte 的同步缓冲](https://docs.rs/crate/vte/0.15.0/source/src/ansi.rs)，每个处理器为它预留 2 MiB 容量，预留容量不等于立即驻留。

### 尝试缩小增长粒度

**复现**　执行 `bash research/mux/history.sh`。脚本将 Cargo.toml、Cargo.lock 和源码复制到临时目录，先构建原版，再复制 Cargo 所解析的 alacritty_terminal 0.26.0，用 Cargo 的 patch.crates-io 路径覆盖只把 MAX_CACHE_SIZE 从 1000 改成 32。这是独立的候选实现实验，主项目与本机 Cargo 缓存中的依赖源码均未修改。每组单独启动临时 daemon，每个条件 50 个真实 PTY。仍保留 1000 行可读历史。

| 条件 | 原版 PSS MiB | 32 行版 PSS MiB |
|---|---:|---:|
| 每会话 26 行，首次滚动 | 126.30 | **13.28** |
| 每会话 1025 行，历史恰满 | 126.31 | 129.56 |
| 每会话 13107 行，持续滚动 | 126.27 | 129.55 |

**实测与解释**　首次滚动节约 113.02 MiB。历史完全用满时，32 行版反而多用约 3 MiB。定长批次会把 1000 行向上取整到 1024 行，还需要多次整理环形数组。持续滚动的日志阶段分别消耗服务 CPU 1.01 和 1.06 秒，机器动态调频且只有一对观察值，无法据此断言速度差异。

**专门找反例**　同一常量还参与 shrink_lines 的截断判断。脚本最后以原版、小块、小块、原版的顺序调用 churn.py。单个真实 PTY 先做 300 次清空历史并重新打印 1030 行的循环，再将终端从 30 行扩大到 80 行并缩回，共做 500 对。每组都检查 CPR、最终可见行和历史长度。耗时含本地调度，resize 还包括新建两次本地 socket 并读回响应。

| 条件 | 原版两组观测 | 32 行版两组观测 |
|---|---|---|
| 300 次清空与重填，服务 CPU 秒 | 0.02、0.02 | 0.15、0.28 |
| 每对 resize 的 p95，毫秒 | 0.353、0.423 | 0.629、0.875 |
| 500 对 resize 后增加的 PSS，KiB | 4788、4788 | 116、116 |

[Term::resize](https://docs.rs/crate/alacritty_terminal/0.26.0/source/src/term/mod.rs) 同时调整活跃与非活跃网格，两者都可能触发分配。原版保留的空闲行多，减少了清空再填满时的分配次数。小块版在回收与再次分配之间反复切换。两批结果不足以给出精确倍率，但足以要求后续引擎测试包含反复清空与调整尺寸。

**建议与可推翻条件**　向上游提议把增长粒度与回收阈值拆开，先少量分配，活跃期允许保留空闲行，超过空闲期限或总内存预算时回收，再复测以上负载。长期满历史仍需考虑对冷行按文本、属性游程和换行标志压缩，或采用原生支持紧凑页的引擎。不能在现有 1000 行历史外再建一份同等容量的全文缓存，然后声称已经节省内存。只有在宽字符、重排、选区和超链接保真测试也通过时才值得更换存储。当前未实现这项优化。

## 同负载实验

在仓库根执行。Linux 需可读同 UID 的 /proc/PID/smaps_rollup，Python 3.10+、Bash、coreutils、tmux 3.6、WezTerm CLI 与 mux-server。更改 CPU 编号时任选本机两个不同物理核心并记录，或省略 taskset。脚本清空继承环境，创建独立的临时 HOME、FIFO 和 Unix socket，结束时只关自己的服务器。单测 gladtermd 可单独指定 `--mux gladtermd`。不要用 python -O 运行，检查依赖断言。

```sh
cargo build --release --locked
python3 research/mux/compare.py --mux gladtermd --rows 25
python3 research/mux/compare.py --mux gladtermd --rows 26
taskset -c 14,15 python3 research/mux/compare.py --rows 6554 --mux gladtermd wezterm tmux
taskset -c 6,8 python3 research/mux/compare.py --latency --rows 26214
python3 -B research/mux/probes.py
```

**条件**　Ubuntu 26.04.1，Linux 7.0.0-38-generic，i7-12700H，Python 3.12.13，tmux 3.6，WezTerm 20240203-110809，gladtermd 使用 alacritty_terminal 0.26.0。50 个未连接 GUI 的 PTY，100×30，历史上限统一 1000 行，输出前的命令行启动不计入耗时。每次用独立 FIFO 触发全部 Bash，cat 相同文件，每个 shell 设置 stty raw -echo。先重复绝对定位到第 2 行再写 74 字符，随后连续打印 78 字符和 CRLF。两阶段各约 25 MiB。每阶段末尾都把光标移到第 5 行，写标记并发送 DSR 6，等待每个子进程实际读到正确的光标位置响应 CPR，再从新客户端逐一验证屏幕标记。PSS 包含按比例分摊的共享页，单独统计服务与受管 shell，不计瞬态 cat、内核缓存、测量脚本或 GUI。都是阶段结束值，非峰值。

| 服务 | 空闲线程 / FD | 单 PTY PSS | 50 PTY 空闲 PSS | 重绘后 PSS | 日志后 PSS | 日志后 Bash 合计 |
|---|---:|---:|---:|---:|---:|---:|
| gladtermd | 1 / 110 | 0.92 | 9.49 | 9.00 | 125.78 | 14.11 |
| WezTerm | 205 / 260 | 11.19 | 35.40 | 55.13 | 82.44 | 14.80 |
| tmux | 1 / 56 | 2.71 | 2.96 | 3.39 | 32.32 | 14.37 |

上表单位为 MiB。三个服务在两秒空闲观察窗都没有可分辨的进程 CPU 计时增量。重绘和日志的墙钟秒 / 服务 CPU 秒分别为 gladtermd 3.177 / 2.51、4.482 / 3.58，WezTerm 1.835 / 3.14、1.779 / 3.01，tmux 1.396 / 1.20、1.574 / 1.37。服务 CPU 取 /proc/PID/stat 的用户与系统 tick，墙钟包含调度、子进程工作、写完成标记和轮询。客户端逐屏读取发生在计时结束后。

**交互压力实测**　另起服务，49 个 PTY 各输出约 2 MiB 日志，第 50 个用 Python 重复定位并发送 DSR，收到正确 CPR 后等 5 ms 再查询。统计启动查询到读回完整字节的时间。只覆盖 PTY、解析和回复，没有键入、插件、GUI 或屏幕显示。按完成一次后再发起下一次的方式采样，卡住期间没有新探针，低估固定频率到达的排队代价。

| 服务 | 空闲样本数 / p95 ms | 忙时样本数 | 忙时 p50 / p95 / p99 / 最大 ms |
|---|---:|---:|---:|
| tmux | 149 / 2.683 | 261 | 127.546 / 182.820 / 206.109 / 235.479 |
| WezTerm | 98 / 8.924 | 1459 | 12.256 / 30.970 / 51.278 / 200.953 |
| gladtermd | 190 / 0.200 | 175 | 8.069 / 18.411 / 24.877 / 105.793 |

**限制**　每个条件一个样本批次，机器同时有编译任务，负载波动，观测到逻辑 CPU 频率低至约 400 MHz。负载机的单次时间不能给出速度排名。延迟测试中三者按上述顺序分批运行，gladtermd 使用 1000 行历史，另两者该次为 2000 行，复现脚本已统一为 1000。上面的 25 MiB 吞吐和内存对照均使用 1000。应在安静的目标机随机轮换顺序、固定电源方案、验证调度及温度后再定产品预算。这里只能据此判断饱和时存在明显尾延迟，以及按线程数或空闲 PSS 选型会漏掉满历史成本。

## 可打破设计假设的现场实验

`probes.py` 通过每次新建的 CLI 连接或 Unix socket 操作真实 Bash，程序从 PTY 读指令后输出对应字节。以下是本机观察。

* **同一画面无法恢复一个正在解析中的终端。** 三个服务都显示 sample，光标位置相同。一组已经额外收到 ESC 加左方括号。下次接入后两组都再写 2JZ，前者得到 sample2JZ，后者清屏后只在第七列显示 Z。GUI 收到的快照足够显示，但无法据此接管解析。宽字符的半个 UTF-8 序列、OSC、保存的光标及当前属性也需要独立考虑。
* **精确对齐也救不了有限字节回放。** 在 tmux 的第 1 行写 header，后续 8 MiB 都是完整的 16 字节指令，只更新第 2 行，最后第 3 行写 done。全量流保留 header，只播放这 8 MiB 和 done 时标题永久丢失。这里测试的是恢复策略，没有运行 tty7。对不响应重绘的普通程序，加大环容量只能推迟问题。
* **同步更新未结束。** 发出 DECSET 2026 再改写 base 为 next，保持静默两秒，tmux 与 gladtermd 返回 next，所测 WezTerm 返回 base。补上 DECRST 后三者均为 next。观测的是服务器快照，并未验证像素级原子呈现。缺少结束符时必须有独立刷新期限，GUI 断开也应保留协议应答能力。另见 [WezTerm 的查询延迟报告](https://github.com/wezterm/wezterm/issues/7918)。
* **慢客户端。** tmux 控制连接启用 pause-after=1，暂停读出，子进程写 128 KiB 光标重绘，等待 1.3 秒后写 fresh。另一个 capture-pane 客户端读到 fresh，恢复读取第一个连接时收到 %pause。这个实验没有证明所有负载或远端都不会卡住。恢复时需要主动取得新状态，不能直接续接残缺字节。

## 源码对照与选择

源码阅读日期为 2026-12-13。tmux 按 3.6 标签，tty7 和 WezTerm 按当日 main。main 链接会变动，WezTerm 实测版本较早，不把其数据归到开发分支。以下许可证是项目声明，分发前仍需逐个审查所选依赖、字体和平台库。

### tty7

[核心清单](https://github.com/l0ng-ai/tty7/blob/main/crates/tty7-core/Cargo.toml) 声明 Apache-2.0，分离 GPUI，仍带 SSH、Git、配置、搜索、agent hooks 等产品层依赖。直接复用整包会把许多与 PTY 无关的选择一起带入。[pane.rs](https://github.com/l0ng-ai/tty7/blob/main/crates/tty7-core/src/daemon/pane.rs) 的 ReplayRing 保留至多 8 MiB 和 64 个尺寸分段，replay_state 在内容前补充模式，redraw_nudge 对丢了首次绘制的备用屏程序短暂改变行数再恢复。detached_reply 处理部分查询。控制端 OutputGate 以 16 MiB 为高水位，每次等待最多两秒，观察者另有 16 MiB 预算，超出时通知再移除。高水位不能当作整个服务的硬内存上限。50 个写满的环单是有效载荷即可达到 400 MiB。

[协议](https://github.com/l0ng-ai/tty7/blob/main/crates/tty7-core/src/daemon/protocol.rs) 协商 resize-echo，使客户端在流内正确位置重排，尺寸租约与控制身份分开。独立权限判断仍然必要。[26.10.0 发布记录](https://github.com/l0ng-ai/tty7/blob/main/CHANGELOG.md) 已明确处理首次绘制被逐出、模式丢失及观察者额度回收。[handoff](https://github.com/l0ng-ai/tty7/blob/main/crates/tty7-core/src/daemon/handoff.rs) 利用 Unix exec 保留 PTY，另有 [跨进程测试](https://github.com/l0ng-ai/tty7/blob/main/crates/tty7-server/tests/handoff.rs)。[scrollback](https://github.com/l0ng-ai/tty7/blob/main/crates/tty7-core/src/daemon/scrollback.rs) 采用 30 秒周期和 256 KiB 快照，崩溃后恢复的是画面。没有在本机运行上游测试。建议借鉴尺寸仲裁与测试，避免把能否重绘交给任意客户端和任意 TUI。

### WezTerm

[MIT](https://github.com/wezterm/wezterm/blob/main/LICENSE.md) 项目的 [mux](https://github.com/wezterm/wezterm/blob/main/mux/src/lib.rs) 给 pane 的读取和解析分配线程，通过 socket pair 转交字节，合并短批次，解析时暂存同步输出动作。[服务端](https://github.com/wezterm/wezterm/blob/main/wezterm-mux-server-impl/src/sessionhandler.rs) 用序号查脏行，附带视口变化及光标行。[客户端](https://github.com/wezterm/wezterm/blob/main/wezterm-client/src/pane/renderable.rs) 缓存、限速补取和预测，[Line](https://github.com/wezterm/wezterm/blob/main/wezterm-surface/src/line/line.rs) 可在可编辑单元格与压缩存储间切换。可借鉴按行增量，输入预测不宜用于确认提示。

[dispatch](https://github.com/wezterm/wezterm/blob/main/wezterm-mux-server-impl/src/dispatch.rs) 创建无界 Item 通道，订阅通知后才开始读请求，写出时等待 stream。慢消费者有积压风险，但仅据代码无法推断本机峰值。[控制端失去响应的 issue](https://github.com/wezterm/wezterm/issues/7692) 是用户报告，本次未复现。[client.rs](https://github.com/wezterm/wezterm/blob/main/wezterm-client/src/client.rs) 对 Unix、SSH 和 TLS 使用不同自动重连决策，校验 [codec 版本](https://github.com/wezterm/wezterm/blob/main/codec/src/lib.rs) 是否相同。复用完整 mux 会耦合配置、主线程调度、编解码版本和 GUI 假设，预计不如限定更小的客户端协议。

### tmux

[许可按文件标头](https://github.com/tmux/tmux/blob/3.6/COPYING)，多数为宽松条款。[grid.c](https://github.com/tmux/tmux/blob/3.6/grid.c) 到历史上限时按约一成回收。传统显示客户端在 [tty.c](https://github.com/tmux/tmux/blob/3.6/tty.c) 跟不上时丢弃排队绘制并恢复重绘，[控制模式](https://github.com/tmux/tmux/wiki/Control-Mode) 在 [control.c](https://github.com/tmux/tmux/blob/3.6/control.c) 对过慢的面板暂停或让客户端退出。[ACL](https://github.com/tmux/tmux/blob/3.6/server-acl.c) 有 UID 和只读标志，[控制端尺寸回归](https://github.com/tmux/tmux/blob/3.6/regress/control-client-size.sh) 可作测试参考。适合继续支持用户已有的远端会话。直接以控制模式为本地内核需要处理 VT 二次解释、控制输出和状态捕获之间的时序、另一套输入编码与跨平台部署。[3.6 变更记录](https://github.com/tmux/tmux/blob/3.6/CHANGES) 中的 Unicode 和备用屏细节也说明随版本再验证的必要性。

### Rex

仅依据公开协议与产品文档，未取得服务源码授权，未做服务端性能测试。[控制 API](https://www.superlogical.com/rex/docs/reference/api) 的 session.attach 先订阅再取 view，以 seq 划分增量。attach_all 的事件流落后超过 8 MiB 时断开，这条限制不能外推到终端数据。data.connect 为单独的数据连接签发一次性、会过期的票据，session.own_block 处理尺寸冲突，不额外授予写权限。[共享服务](https://www.superlogical.com/rex/docs/linux/shared-server) 明确共享系统账户的权限边界。[会话恢复](https://www.superlogical.com/rex/docs/features/session-restore) 区分客户端重开、服务重启和按规则重启程序。[OSC 7501](https://www.superlogical.com/rex/docs/build/program-status) 可以表达等待授权等状态，任何能写 PTY 的程序都可能输出这类字节，不能据此自动批准或代发输入。

## 工程决策与未决风险

1. **按会话顺序处理。** 本地先单线程非阻塞读写，各会话按批让出执行权。输入与 DSR 回复共享有序写路径，处理短写，不能跨阻塞写持有状态锁。若高频重绘显著挤压交互，按会话分到少数工作线程。会话迁移时要一起转移解析器、同步定时器及半写入队列。
2. **按需观察。** 可以合并一次又一次的绘制请求，不能跳过送入引擎的字节。单客户端只保留正在写的帧及最新状态，写超时断开并释放。服务端应答不能由多个 GUI 重复发送。重连直接看当前状态，历史浏览不触发通知、粘贴、权限响应或插件副作用。自动化若要求事件完整性，应独立订阅并在跟不上时明确停止。
3. **本地实验边界。** 当前 gladtermd 的滚动偏移、尺寸和写权限共享，后台保存退出画面直到关闭会话。它不适合直接开放为远程共享服务。正式版把视口偏移、选择、放大倍率放在客户端，单独指定尺寸控制者与输入写者，先实现只读旁观。切换控制者时撤销旧输入权限，不能按最后一个网络包决定尺寸。对原始字节没有办法保证远程断连后某个按键是否已经生效，不自动重发。
4. **故障与权限。** 私有目录解决其他用户直接连接问题，无法隔离同 UID 插件。获准使用 spawn 的客户端已经有任意执行能力。第三方插件应只接收裁剪数据，不能继承控制 FD 或接触 socket 路径，生产环境还需 OS 沙箱。不要默认落盘 PTY 或把恢复指令当可信命令。服务进程崩溃、接收 SIGKILL、注销、系统重启都不承诺保活。优先让不同版本的服务并存直到旧会话退出，再评估 Unix 升级交接及 Windows ConPTY 的独立所有者进程。远程默认走已认证 SSH 转发，必须在真正授权、限流、版本协商与资源回收测试后才开放多用户。
