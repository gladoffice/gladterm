# 插件边界实验

## 实验问题

「插件够不够快」需要先问每次交给插件多少数据，谁负责扫描，允许执行多久，出错后谁还持有状态。这里把 IPC、序列化、解释器、JIT 和订阅分发拆开，另外直接调用本仓库的 Python 扩展宿主。所有实现都在做同一小段可核对的计算，便于排除渲染、PTY 和模型网络的干扰。

**建议**先公开可复用的声明式匹配与布局协议，按需为可信插件启动异步工作进程。若要分发第三方不受信代码，优先在独立宿主测试无默认系统导入的 Wasm。避免为每个会话内置多种语言。

### 复现

Linux x86_64，需要 Rust stable 1.94、C 编译器、Node 24、/usr/bin/python3 和 PyGObject。首次安装依赖需网络。工作目录为本目录。

```sh
export CARGO_TARGET_DIR=/tmp/term-runtime/target
cargo test --locked --release -j2
cargo clippy --locked --release --all-targets -j2 -- -D warnings
taskset -c 0,2 ./bench.sh
```

CPU 编号按机器换成可用的两个物理核，或直接运行 ./bench.sh。脚本 stdout 即表格，可保存后与其他机器比较。没有用户数据、认证或网络依赖。测试用固定可信输入，Rust/Node 互调的同步管道仅用于计时，不能直接加载未知代码。

### 口径与对照

- [主程序](src/main.rs) 每轮是 128 行，每行固定 **120 个 UTF-8 字节**（含换行，有中文、emoji、引号、空白），从第 1 行开始，每隔 8 行出现一个 `https://`。输出所有命中的从 1 开始的字节偏移之和，逐次与 Rust 标量实现核对。这是链接识别的第一步，没有验证网址、生成组件、计算屏幕列或切分任意 PTY 数据。只有这种有明确行边界的输入，按批次切开才不会漏识别。
- 同一轮按 1、16、128 行分批，分别是 128、8、1 次调用。每个实现使用新宿主进程，按此顺序测三种粒度，每种先热身 128 轮，再取 256 轮的墙钟耗时。p50、p95 为最近秩，包含同轮全部调用、校验和等待响应。首个 120 字节调用计时包含一次扩展初始化及适用时的进程创建，排除宿主启动和 WAT 转二进制。首次耗时只采一次，不能表示生产冷启动分布。内存用 Linux smaps_rollup，hostDelta 是宿主相对初始化前的 PSS 增量，childPss 是工作进程自身的 PSS。共享库、预热、分配器和其他进程会干扰差值。
- native 缓存一个 memmem 搜索器，scalar 用 Rust 8 字节窗口。Lua 5.4 通过 mlua 创建字符串，使用 [string.find 纯文本模式](scan.lua)，内部进入 C 的 memchr/memcmp。Wasmi 解释 [scan.wat](scan.wat)，每个字节做一次非对齐 64 位比较。线性内存固定 1 页，每批拷贝一次，meter 每次额外设置 100 万 fuel 并按执行扣费。jit 将完全相同的 Wasm 交给 Node/V8，但多了进程边界和一次拷贝，不能用它直接推算嵌入式 JIT 的耗时。
- Rust 和 [Node](worker.cjs) 子进程在相同帧协议下用二进制或 JSON 字符串传输请求，都是小端 u32 长度加数据，响应固定为 u32。Rust 两组复用 native 算法，JS 两组使用 Buffer.indexOf，JSON 组额外做 UTF-8 解码和重新编码。两组差值含消息扩张、转码及分配，不能单独归因于 memcpy。数值只代表这些具体实现。
- [glib_rpc.py](glib_rpc.py) 经本仓库的 [Worker](../../ui/worker.py) 在真实 GLib 事件循环、socketpair、双向 JSON 对象、超时器和每次只处理一个请求的约束下调用 [scan.py](scan.py)。Python 正则匹配字节串。这里还包含 Python 内的请求驱动开销，没有绘制 GTK 窗口，不能把它与 Rust 宿主的差异全部归因给语言。

## 实测

i7-12700H，Ubuntu 26.04.1，Linux 7.0.0-38-generic，CPU 0、2，powersave，Rust 1.94.0 release，Node 24.21.0，Python 3.14.4，GLib 2.88。有其他编译负载且未锁频，整表各行分别执行，适合比较数量级和发现反例。不要按小差值排序或把 p95 当作延迟保证。

每格为完成整轮 15,360 B 所需的微秒，列标题为每次请求的行数，展示 p50 / p95。最后一列为处理完整帧后**宿主增量 / 子进程总量**的 PSS（KiB），同一可执行文件的子进程会分摊只读页，故 Rust 宿主增量可为负。

| 路径 | 1 | 16 | 128 | 首次 µs | PSS KiB |
|---|---:|---:|---:|---:|---:|
| Rust native | 4.54 / 5.31 | 1.45 / 1.62 | 1.30 / 1.57 | 4 | 8 / 0 |
| Rust scalar | 23.24 / 27.03 | 21.38 / 24.14 | 20.58 / 24.34 | 1 | 8 / 0 |
| Lua | 100.30 / 114.40 | 13.03 / 14.25 | 5.58 / 7.81 | 189 | 532 / 0 |
| Wasmi | 188.05 / 204.93 | 166.90 / 180.30 | 162.56 / 183.71 | 287 | 1048 / 0 |
| Wasmi + fuel | 162.09 / 186.98 | 173.97 / 189.14 | 157.18 / 171.57 | 212 | 1052 / 0 |
| Rust 子进程二进制 | 1518 / 2605 | 87.69 / 138.01 | 21.52 / 27.73 | 1678 | -370 / 824 |
| Rust 子进程 JSON | 1546 / 2231 | 154.01 / 236.81 | 71.21 / 239.06 | 1640 | -353 / 845 |
| Node 二进制 | 1873 / 2244 | 123.62 / 159.17 | 23.29 / 29.93 | 47750 | 72 / 16095 |
| Node JSON | 2387 / 2738 | 319.64 / 745.33 | 210.45 / 415.37 | 46334 | 88 / 17023 |
| Node 二进制 + V8 Wasm | 1892 / 2295 | 136.63 / 173.21 | 27.48 / 42.21 | 45655 | 72 / 16651 |
| GLib + Python Worker | 24611 / 35634 | 2362 / 3422 | 669.36 / 837.05 | 41455 | 1068 / 7742 |

按行向 Python 扩展发出请求的中位数成本已经超过 60 Hz 的 16.67 ms 帧周期。一次交付整帧约降低到 1/37。Rust 子进程按行的 JSON 与二进制耗时相近，批量后差异明显。先减少调用，仍有压力再引入二进制。一次 Python 宿主实测同时保留 8 个已初始化的插件子进程，合计 PSS 53,293 KiB，调用 close 后 8 个 PID 均被回收。不要让每个后台终端默认派生一个解释器。首次调用的初始化也不能阻塞首个按键。

Wasm 的结论取决于引擎和算法。Wasmi 逐字节解释比调用本机字符串扫描更费时，分批也难消除。带 fuel 和不带 fuel 的顺序在不同粒度下变化，当前实验无法分辨计费的净开销。相同字节码在 V8 中已经能把整个跨进程往返控制到几十微秒，不能据解释器结果排除 JIT。

### 订阅数量与命中率

[fanout.rs](src/fanout.rs) 保持同一数据、同一批量，每个订阅一个 8 字节前缀，命中的订阅都匹配同一个前缀，未命中者使用各异的 tipNN://。每种先热身 64 轮，测 128 轮 p50。比较所有独立 Lua 状态均运行、逐规则 Finder、单次 Aho-Corasick 扫描直接输出同样的偏移和，以及先合并筛选再调用命中 Lua 脚本。均核对结果，计时不含建表、加载与插件变更。

| 订阅数 | 命中数 | 全部 Lua µs | 逐规则 µs | 合并 µs | 预筛再 Lua µs |
|---:|---:|---:|---:|---:|---:|
| 1 | 1 | 4.30 | 1.10 | 1.58 | 5.82 |
| 8 | 1 | 28.34 | 6.48 | 2.43 | 6.65 |
| 8 | 8 | 33.82 | 8.08 | 2.56 | 36.41 |
| 64 | 1 | 213.27 | 43.50 | 2.31 | 5.45 |
| 64 | 64 | 228.24 | 58.02 | 8.98 | 324.98 |

64 个订阅仅 1 个命中时，预筛使 Lua 调用总耗时减少约 39 倍，所有订阅都命中时则有额外工作。一般规则建议预编译，少数高命中回调直接批量运行。对相同前缀可去重索引再分发，密集匹配时更应避免把重复匹配展开成大量组件。预筛只适用于显式声明“没有这个前缀便不需要事件”的无状态处理器。若处理器依赖上一帧状态或需要撤除旧装饰，跳过一次未命中会留下过期 UI。

### 本仓库实际插件的开销

[lens_cost.py](lens_cost.py) 对同一个合成的 `screen` 事件依次执行三种调用，逐次核对返回对象、原文及每个链接的切片。每次 40 行，每行 100 个 Unicode 码点（含中文、emoji，不能当作 100 列宽）。三种密度的入站 JSON 都是 4470 B，出站大小不同。第一条只运行 [lens.py](../../plugins/lens.py) 的 handle，第二条在进程内额外对请求和响应做两端 JSON 编解码，第三条经实际 Worker 异步回调。每格为连续三个独立进程各自的结果范围，每组 128 次热身、256 个计时样本，校验和 GTK 排版均在计时之外。

| URL 数 | 出站 B | 直接 p50 µs | 加 JSON p50 µs | Worker p50 µs | Worker p95 µs |
|---:|---:|---:|---:|---:|---:|
| 0 | 6080 | 179–399 | 665–1441 | 1269–2929 | 2179–3940 |
| 5 | 6115 | 213–223 | 721–780 | 1363–1508 | 2486–2556 |
| 160 | 7560 | 574–1043 | 1421–2807 | 2065–4301 | 3045–5474 |

最初误将探针事件命名为 frame，走的仍是插件的非 draft 分支。在同为 5 个 URL 的情况下，单独测 Worker 与插入进程内对照后测得的 RPC 中位数分别为 3122 µs 和 368 µs。随后改用正式事件名 screen，保留同轮对照。三轮启动前采得两个逻辑 CPU 的瞬时频率约为 0.4–0.67 GHz，无法归因到单一因素。零链接的最慢一轮超过五链接的最快一轮，不能据此推论链接减少延迟。更稳定的信号是同一轮中进程内 JSON 路径就已明显慢于直接计算。优先减少重复下发的未变文字和返回原样文字的成本。

注意 lens.py 的索引使用 Python 字符串切片单位，本节已核对 emoji 后的链接。前面扫描微基准的数值单位为字节。若下一版 Rust 接手展示，必须公开固定一种坐标，并通过宿主的文本与单元格映射转换。不能把插件的 1 个索引默认理解成 1 字节、1 个 UTF-16 code unit 或 1 列。

## 失败实验与隔离

对应 [四个可执行测试](src/tests.rs) 的边界如下。

- `same_byte_positions_for_unicode_and_adjacent_prefixes` 让三条路径读取中文、emoji 和相邻前缀，分两次输入 `https:` 和 `//example` 时各自的结果都为空。原始字节回调不能替代协议解码后的行/视图变化事件。对流语义必须显式定义跨块状态、换行和覆盖的影响。
- `lua_hook_error_is_catchable_by_script` 在第 100 条指令上从宿主的 hook 报错。插件能用 pcall 接住，然后继续运行。它只证明「回调抛错即强制终止」假设不成立。Lua hook 适合可信脚本的诊断和软预算，长 C 函数也不受 Lua 字节码计数等比例约束。
- `lua_string_library_and_base_are_not_a_sandbox` 在 mlua 只选 STRING 库时仍见到基础库 loadfile，128 KiB 配额下分配 1 MiB 字符串会产生 MemoryError。限制 Lua 堆与限制文件、网络、外部函数或进程资源是不同的问题。
- `wasm_trap_does_not_roll_back_guest_state` 将限制设为 64 KiB，追加一页返回 -1。客体在内存写入 42 后进入循环，耗尽 fuel 触发 OutOfFuel，但宿主仍可读到 42。重新实例化才重新得到零值。若插件还持有宿主执行的副作用，重建实例同样无法撤销它们。建议让插件一次返回完整修改提案，宿主验证后再应用，禁止通过普通渲染调用执行写入、确认或联网。

这些实验没有证明 Wasm 绝对安全。限制输入模块大小、实例数量、内存与表、宿主导入、输出布局树的深度和总量缺一不可。按会话关闭或插件禁用释放 Store、队列及宿主句柄。超时和 trap 后销毁实例，避免重用部分更新的状态。JIT 编译、宿主函数、IPC 和外部进程要另行计时，不能假设可由 guest fuel 控制。

## 设计参照与许可

以下为对上游源码的观察和本项目的工程判断。依赖版本以 [Cargo.lock](Cargo.lock) 为准。外部项目 main/master 分支可能更新，可按函数名复查。

| 项目 | 源码事实 | 对本项目的取舍 |
|---|---|---|
| Neovim | [executor.c](https://github.com/neovim/neovim/blob/master/src/nvim/lua/executor.c) 中 luaL_openlibs、nlua_schedule 的 multiqueue、nlua_call_ref_ctx 的 fast 上下文共存。[许可证](https://github.com/neovim/neovim/blob/master/LICENSE.txt) 说明部分代码保留 Vim 条款。 | 借鉴把可同步调用的 API 限至短且无副作用的子集。若让每字节、每单元格和绘制阶段都可任意同步回调，脚本会直接拖慢光标反馈。这种信任模型仅适合个人脚本。 |
| VS Code | [rpcProtocol.ts](https://github.com/microsoft/vscode/blob/main/src/vs/workbench/services/extensions/common/rpcProtocol.ts) 有纯 JSON 和混合参数分支、VSBuffer 引用、取消以及无响应状态检查。[源码 MIT](https://github.com/microsoft/vscode/blob/main/LICENSE.txt)。 | 可借鉴控制消息与大块字节分离，而无需沿用全部 RPC 机制。终端的视图更新可以合并，发送输入、权限决定和进程退出不能被静默覆盖。 |
| Zed | [wasm_host.rs](https://github.com/zed-industries/zed/blob/main/crates/extension_host/src/wasm_host.rs) 采用 Wasmtime Component、按插件创建 Store、授予能力、预开工作目录、Tokio 上串行执行 ExtensionCall。wasm_engine 约每 100 ms 推进 epoch，Store 设为让出执行再继续，收件队列使用 unbounded。其 [扩展 API 为 Apache-2.0](https://github.com/zed-industries/zed/blob/main/crates/extension_api/Cargo.toml)，[宿主为 GPL-3.0-or-later](https://github.com/zed-industries/zed/blob/main/crates/extension_host/Cargo.toml)。 | 不抽取宿主代码。按插件隔离状态的方式值得借鉴。epoch 让出执行并不等于请求被取消，逐帧入无界队列无法治理积压，100 ms 也不适合作为终端按键路径目标。 |
| Lua / Luau | [mlua 0.12.3 的 set_hook 与 set_memory_limit](https://docs.rs/mlua/0.12.3/src/mlua/state.rs.html)、[hook 测试](https://docs.rs/crate/mlua/0.12.3/source/tests/hooks.rs)、[Lua pcall](https://www.lua.org/manual/5.4/manual.html#pdf-pcall)、[Luau 中断讨论](https://github.com/mlua-rs/mlua/discussions/717) 说明几种运行时不能套用同一脚本预算方式。本地 vendored Lua 5.4.9 的 lstrlib.c 中 str_find_aux 纯文本分支调用 lmemfind。 | 本实验使用 Lua 5.4.9 和 mlua 0.12.3，均 MIT。Luau 的 sandbox 与 interrupt 路径未测，不外推 Lua 性能或 hook 现象。 |
| Wasmi / Wasmtime | [Wasmi 2.0 发布记录](https://github.com/wasmi-labs/wasmi/releases/tag/v2.0.0) 说明解释器与 fuel 策略的变化，[计费讨论](https://github.com/wasmi-labs/wasmi/issues/643) 和 [Store 源码](https://docs.rs/wasmi/2.0.6/src/wasmi/store/mod.rs.html) 将计费与内存限制分开。[Wasmtime 文档](https://docs.wasmtime.dev/examples-interrupting-wasm.html)区分 fuel、epoch、trap 和异步让出。 | 实测 Wasmi 2.0.6（MIT 或 Apache-2.0）默认特性，保留验证。未实测 Wasmtime。较大计算负载建议在独立宿主测它的编译时间、缓存、稳态内存和取消尾延迟，再评估引入 JIT 的价值。 |
| Node | [v24.21.0 的 IndexOfBuffer](https://github.com/nodejs/node/blob/v24.21.0/src/node_buffer.cc#L1101) 调用 nbytes::SearchString。[权限文档](https://github.com/nodejs/node/blob/v24.21.0/doc/api/permissions.md) 明示其信任运行的代码。Node 自身 MIT，捆绑分发需另看 [第三方声明](https://github.com/nodejs/node/blob/v24.21.0/LICENSE)。 | 可为需要 JS/TS 生态的可信插件按需拉起。独立进程能回收崩溃实例，默认仍可使用用户身份读文件、联网、派生子进程。 |

[aho-corasick 的 overlapping API](https://docs.rs/aho-corasick/1.1.5/aho_corasick/struct.AhoCorasick.html#method.find_overlapping_iter) 需要 Standard 模式，本实验按此分发重复注册与重叠匹配。memchr 与 aho-corasick 均可选 MIT，serde_json 可选 MIT 或 Apache-2.0，wat 可选 MIT。以上为局部清单和工程风险提示，正式分发前仍需根据实际平台、启用特性、运行时、字体和打包方式检查完整依赖及随附声明。

## 设计建议与改变判断的条件

1. **零插件**。注册表为空时，直接传递输入、更新终端、绘制网格，不构造脚本事件，不启动工作进程。注册时按程序、项目、会话和事件类别声明订阅范围。只给可见且已启用的插件构造细节。若必须后台监听，仅发送订阅事件。
2. **声明式快路径**。宿主负责可预编译的文字匹配、命中区与组件树校验，插件只提交相对当前内容的样式、布局及动作提案。需要可合并的视图更新时，让单个工作实例只持有正在计算的视图和最新待处理视图，旧结果失效后立即释放。需要全量顺序事件的观察器应有另一种契约，积压无法处理时明确报错并停用该观察器，不阻断原始终端。
3. **敏感动作**。输入变换、终端内容读取、剪贴板写入、发起子进程应该单独授权。重载或显示旧内容只能生成视图。插件提出的输入发生错误、超时或视图切换时，保留草稿并提示用户用原始终端确认。不要把失败的变换直接退回成一次自动发送。原始键盘、终端查询应答和敏感确认始终可绕开插件。
4. **可信与非可信分开**。Python Worker 适合已审查代码的实验。仅有 -I、资源限制、进程组回收、父进程退出信号和超时无法阻止同用户权限下的越权行为。未受信扩展应在没有环境密钥、网络、默认文件目录或其他会话数据的宿主中运行，由宿主逐项授予能力并限制子进程。在验证系统隔离及平台差异前不开放任意插件自动安装运行。
5. **何时重新选型**。若真实适配器中 IPC 或重复传输占主导，先测试合并、局部更新及二进制载荷。如果主要需求是本地可信自动化，且独立进程的按需启动仍妨碍交互，可试 Lua。若高成本插件主要消耗在算法且需要控制授权及 CPU，测试 Wasmtime 或 V8 与 Wasmi 的同输入对照。若插件必须共享大型 JS 生态，按信任域共享一个可回收进程并实测单插件崩溃影响面。当前结果不支持立即承诺某个永久 ABI、JIT 或多个并列 SDK。

不确定性包括长期 GC 与分配碎片、连续启停后的稳定 RSS、并发多会话下的调度公平、被恶意构造的复杂布局、macOS 与 Windows 的隔离成本，以及真实模型输出中适配逻辑与 UI 排版的比例。微基准不回答这些问题。
