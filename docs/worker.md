# 写一个可热重载的插件

[默认的 Lens](../plugins/lens.py) 和其他本机脚本走同一个接口。目前一个 Reader 加载一个可信脚本。GPUI 还可[叠加多份 JSON 规则](extensions.md)。服务只认识 PTY，不知道 Claude、Diff 或链接。只有用户明确打开 Reader 或传入 `--rich` 才会启动插件进程。

将下例保存为自己的 `headings.py`，运行 `./loom open --plugin "$PWD/headings.py" -- bash --noprofile --norc -i`，在新窗口输入 `cat tests/guide.txt` 后按 F6。点标题后的 Copy 可以复制标题。编辑脚本修改样式后，按 F5 重载。Transform 只改本地草稿。

```python
def handle(event):
    if event["kind"] == "draft":
        return {"text": event["text"].strip()}

    blocks = []
    for line in event["lines"]:
        if line.startswith("# ") and line[2:]:
            title = line[2:]
            blocks.append({"text": title, "style": "title", "links": [[0, len(title)]]})
        elif line.strip():
            blocks.append({"text": line, "style": "body"})
    return {"blocks": blocks, "readonly": False}
```

| 输入事件 | 宿主期待的返回值 |
|---|---|
| `{"kind":"screen","lines":["…"]}` | `{"blocks":[…],"readonly":true}`，每块是一个段落。只读时隐藏草稿区。即使为 false，宿主仍会检查当前历史偏移、程序是否退出和 bracketed paste 模式 |
| `{"kind":"draft","text":"…"}` | `{"text":"…"}`。只有点 Transform 才给插件草稿。变换期间用户新编辑的内容优先 |

屏幕输入是 VT 解析之后的可见文本，按软换行拼接，可能从历史或逻辑行中部开始。刷新允许合并。没有输出流的逐字保证，也没有对外部工具的执行授权。第一次载入和历史滚动都可能收到相同文字。不要在屏幕匹配时触发副作用。

段落样式可选 `body title label code accent added removed`。可选的 `links` 表示为该文本区间插入 Copy 按钮，不会导航。每对为按 Unicode 码点计的左闭右开区间，必须递增且不重叠。它指向该段落的显示文本，无法反算 PTY 坐标。不要把它当 UTF-8 字节、UTF-16 单元或终端列。URL 识别属于默认插件，可能只复制到视口边界，未使用 OSC 8 隐含地址。

当前每次最多 200 段、65,536 码点、64 个按钮。[Document](../ui/document.py) 在改动可见缓冲前校验数据。普通段落按行替换，锚点变化重建缓冲，停用释放旧文档和子进程。超出预算或插件错误会切回原始视图并提示原因。过载时优先退回只读短摘要或缩小匹配范围。

## 可信本地扩展的进程边界

[Worker](../ui/worker.py) 在 Linux 上用 GLib 默认主循环调度。只加载自己审过的 Python 文件。**插件继承用户权限和环境，能访问文件、网络和终端内容。** 单独解释器、`-I`、进程组和资源限制只减小误操作或故障的影响。不要让仓库、终端输出或远程会话决定要执行的代码路径。

- `Worker(path, on_error)` 在首次 `request(payload, callback)` 时启动子进程。插件实现 `handle(payload: dict) -> dict`，来回都是 UTF-8 JSON，不能直接返回 GTK 控件。模块全局状态保留到关闭。每次只能有一个未完成请求，调用方合并过时的画面。响应回调可直接发下一次请求。
- 子进程标准流接到空设备。插件打印内容不会混入 RPC。socketpair 在主线程侧非阻塞，按读写就绪收发。每条消息含换行最多 1 MiB，子进程地址空间上限 256 MiB。启动、JSON 编解码和回调本身仍占主线程时间。上限控制传输，不能阻止构造大对象时的开销。
- 首次请求含启动限时 1 秒，其后 350 毫秒。首版共用 350 毫秒，在并发编译时仅启动 Python 和导入模块就耗 227–330 毫秒，正常请求也会超时。这两个值用于故障恢复，不能用作交互延迟目标。GLib 定时器受主循环调度延迟影响。
- 超时、异常、非法返回和崩溃会关闭实例并触发 `on_error(str)`。禁用或重载时调用 `close()` 撤销事件源、丢弃未交付结果、杀掉进程组并异步等待退出。重载新建 Worker，状态从零开始。Linux 父进程死亡信号处理 GUI 异常退出且插件还卡在 handle 的情况。脱离进程组的后代、插件自己创建的后台任务和磁盘副作用仍需要可信约束。
- 生产版本应按权限拆分读屏、接触草稿、产生输入和文件访问。第三方不可信代码需要独立的能力约束。上层负责检查内容和当前会话是否匹配，不能因超时重发用户输入。

## 重现

`/usr/bin/python3 -m unittest -v tests.test_worker` 覆盖真实子进程的重载、取消、Unicode 大帧、冷启动无限打印、热调用超时、异常和崩溃。下面的微基准测从调用到 GLib 回调的往返，用原样返回区分序列化和调度成本。没有 PTY、GUI 绘制或语义分析。冷启动后每组 500 次连续请求，采用中位数和最近秩 p95。

```bash
/usr/bin/python3 - <<'PY'
from pathlib import Path
from statistics import median
from tempfile import TemporaryDirectory
from time import perf_counter_ns
from ui.worker import Worker, GLib

with TemporaryDirectory() as directory:
    plugin = Path(directory) / "echo.py"
    plugin.write_text("def handle(x): return x")
    loop = GLib.MainLoop()
    errors = []
    worker = Worker(str(plugin), lambda msg: (errors.append(msg), loop.quit()))
    for n in (4096, 65536, 524288):
        samples = []
        data = {"text": "a" * n}
        def submit():
            start = perf_counter_ns()
            def done(value):
                samples.append((perf_counter_ns() - start) / 1e6)
                if len(samples) < 501:
                    submit()
                else:
                    loop.quit()
            worker.request(data, done)
        submit()
        loop.run()
        assert not errors, errors
        print(n, "first", samples[0], "p50", median(samples[1:]), "p95", sorted(samples[1:])[474])
    print(next(row for row in Path(f"/proc/{worker._proc.pid}/smaps_rollup").read_text().splitlines() if row.startswith("Pss:")))
    worker.close()
PY
```

实测一次，Ubuntu 26.04、i7-12700H、Python 3.14.4，并发编译中，未绑核。首次启动含 4 KiB 往返 56.96 ms。末尾插件单进程 PSS 10,247 KiB，含刚处理完大帧的内存。该时刻的 PSS 不能直接外推为空闲时常驻值。

| 单向 ASCII 文本 | 热往返 p50 (ms) | 热往返 p95 (ms) |
| --- | ---: | ---: |
| 4 KiB | 0.334 | 0.638 |
| 64 KiB | 1.959 | 4.857 |
| 512 KiB | 17.893 | 32.592 |

在本次负载下，512 KiB 原样往返的中位数已超过 60 Hz 的 16.7 ms 帧间隔。若每帧都往返整段历史，插件即使没有计算也会落后。建议按需提供可见文本、变化区间或快照索引，异步更新，主网格与键盘路径独立。真实多插件竞争、结构化字段密度和 GPU 呈现成本仍需分别测量。
