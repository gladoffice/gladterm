# 一次展示增强怎样改变 Bash 收到的输入

**实测**　在真实 Bash 5.3.9、系统 Python 3.14.4 和本仓库 release 版 gladtermd 上，三次实验都用同一段交互脚本。先让 [Lens](../../plugins/lens.py) 的草稿处理函数把 `/upper alpha` 转为 `ALPHA`，以 bracketed paste 写到 Readline。观察到 `Word> ALPHA` 后才单独送回车。Bash 的 `read -e` 读到了大写字符串，未执行用户文本。脚本清屏、输出 `https://x |`、请求光标报告，读回真实响应并将其打印到第二行，再等一次按键，向第 1 行第 11 列写入 `!`。协议定义见 [XTerm 的 DSR、CPR、CUP](https://invisible-island.net/xterm/ctlseqs/ctlseqs.html)。

|处理方式|初始第一行|Bash 读到的行、列|定点重绘后|
|---|---|---|---|
|网格生成后调用 Lens| `https://x \|` |1、12| `https://x !` |
|解析前给链接追加 `[Copy]`| `https://x[Copy] \|` |1、18| `https://x[!opy] \|` |
|同样的追加逻辑，逐块处理，在 `http` 后切开| `https://x \|` |1、12| `https://x !` |

第一组 Lens 给出半开区间 `[0,9)`，处理前后逐行比较网格完全相同。第二组只改可见字符就改变了应用收到的终端应答，原先指向竖线的绝对坐标落在标签内。第三组保住了坐标，却没有增强链接。固定分块可重复暴露逐块匹配的问题。改为跨块匹配仅能解决漏匹配。

**设计推断**　保留原始字节到 VT 的唯一写入路径。在已解析屏幕上给文本范围附加组件，组件只占 GUI 布局空间。程序的光标查询、位置写入和鼠标坐标使用网格单位。呈现层的字符索引在这个 ASCII 样例里碰巧等于列偏移，不能外推到宽字符、组合符和折行。真要修改原始输出，应单列为会改变程序行为的受信过滤能力。停用过滤器也无法撤回已经被程序消费的错误应答。输入变换的成立条件是已知实验中的 Readline 正在读这条草稿，不能用 bracketed 模式判定任意应用的编辑状态。

## 复现

在仓库根执行，使用 Linux、Bash、stty、系统 Python 标准库。脚本启动临时 HOME 与私有 Unix socket，结束时关闭守护进程。不会访问示例 URL。

```sh
cargo build --release --locked
/usr/bin/python3 -m research.middleware.probe
```

[脚本](probe.py) 在 gladtermd 管理的 PTY 内用 Python `pty.spawn` 启动第二层 PTY 和 Bash。仅在受控脚本用 BEL 标记的测试记录上合并数据并指定切点。输入走真实终端，输出对照使用同一个 relay。Lens 函数直接调用，未加载 GTK 和 Worker。实验验证字符范围与终端行为，按钮操作另见[布局研究](../layout/README.md)。初版实验等待带尾随空格的提示符，而服务端剪掉了行尾默认空格，测试超时。改为等待可见的 `Word>`，并仅缓存标记内的输出，避免阻塞 Readline 实时回显。
