# 第四阶段 · 在原版应用旁边读同一轮对话

**结论**　把语义接入做成用户主动开启的应用插件。主程序持有 PTY、网格、输入焦点和视图切换。插件可以消费官方事件或只读当前画面。没有共享会话的官方接口时，承诺止于后者。再起一个 SDK 会话会丢失对同一原版进程的保证。

| 原版 Codex CLI 0.177.4 | 同一 PTY 的 GPUI Reader |
|---|---|
| [![Codex 原屏](images/native-codex-grid.png)](images/native-codex-grid.png) | [![Codex 回复](images/native-codex-reader.png)](images/native-codex-reader.png) |

**实测范围**　Ubuntu x86-64，双引擎构建选 Ghostty，Xvfb 软件渲染。Codex 通过本机 Responses 接口使用 Qwen3 0.6B，生成内容只用来检查显示。Claude Code 2.1.346 的真实交互到首次运行主题页，另测了无网络的插件加载、草稿接口和启动事件。未使用订阅、云推理、个人项目或真实工具授权。两张 Codex 截图来自更名前的同一次实跑，保留了当时的窗口外观。左图中的模型元数据与沙箱警告见[隔离条件](../research/codex-live/README.md)。

## 复现能操作的版本

先构建 [GPUI](../native-ui/README.md)，在两个终端分别启动 `./gladterm serve` 和 [research/inference/serve.sh](../research/inference/README.md)。按[隔离运行说明](../research/codex-live/README.md)准备 Node、Codex、socat、bubblewrap。服务随机选择端口，以下示例在第三个终端运行。只用于无敏感内容的短样例。服务端和查看器要在同一台机器。

```bash
port=38111  # 改为本地模型启动日志的实际端口
d=$(mktemp -d)
sid=$(./gladterm open --detach -- /usr/bin/python3 -I -B "$PWD/research/codex-live/run.py" \
    --codex "$(command -v codex)" --node "$(command -v node)" \
    --port "$port" --key-file "$PWD/target/inference/api-key" \
    --events "$d/events" --include-text)
GLADTERM_AGENT_EVENTS="$d/events" ./gladterm attach --ui gpui --observe --plugin "$PWD/plugins/turns.py" "$sid"
```

在原屏输入 `Name three colors in one short sentence. /no_think`，确认输入后按回车。工作时 F6 看事件，F5 重新读取，F6 回原屏继续编辑或按 Esc 中断。退出原版程序并关闭窗口后用 `./gladterm close "$sid"`，然后 `rm -r "${d:?}"` 删除本次临时明文记录，停止本地服务。仅关闭窗口会保留 PTY 与观察者。

[窗口用例](../research/codex-live/gui.py)走同一路径，额外使用独立 Xvfb、HOME 和后台。实测发送一条提示，观察到 15 批增量。窗口生成完成标记后，实际拖选、复制、F5 再次选择，结果都与原屏及完整消息相同。Reader 输入没有进入 TUI，切回后新草稿可见。最初立即按回车，文本仍在编辑器内。实验分开粘贴和回车，通过一次，不把时间间隔当成可靠的提交协议。独立 tmux 探针在第二轮第 8 批后按 Esc，约 251 ms 后原屏和事件都显示中断。**这不是 GUI 每批的呈现延迟**，也未保证每一批都绘制。

## Claude Code 接入

- [真实主题页](client.md)用网格投影。无需账号、额外插件或模型。它只能识别实测语言和版本的这个界面。
- [Mod 和设置钩子](../research/claude-live/README.md)各自连通了隔离启动中的原版进程。Mod 通过官方 prompt 接口得到空文本和零光标，随后插入返回 `no_composer`。读取成功不能证明能够编辑。Mod 只实现读和显式插入，不开放发送。查看器不自动重试插入。
- [只读投影](../plugins/claude.py)通过设置钩子读 [MessageDisplay](https://code.claude.com/docs/en/hooks#messagedisplay) 等事件。逐条验证同一消息的批次序号，允许最后一批为空。应用可能每批交付多行，非交互调用可能只有最终整条。同名工具事件没有可靠配对信息，原样列出名称和阶段。真实钩子命令、socket、插件的中文、空末批和错误路径用**本地构造事件**测过。尚未在登录的原版窗口验证对话、读写同一草稿、消息顺序、取消或权限流程。

以下为**用户选择使用账号时的手动复现**。先审阅脚本。只用于没有敏感资料的空目录。启动专用后台时在那个空目录内执行仓库中 `gladterm` 的绝对路径加 `serve`，应用继承后台的目录和环境。使用新建的私有 socket 或确保没有其他 GladTerm 后台。在仓库目录另开一个终端执行。只读转发不接收草稿和输入命令。工具名、回复及可能被回复复述的信息会短暂存放于本地 tmpfs，可能进入交换区。

```bash
d=$(mktemp -d /dev/shm/gladterm.XXXXXXXX)
python3 -I -B research/claude-live/settings.py > "$d/settings.json"
python3 -I -B research/claude-live/listen.py "$d" &
listener=$!
for i in {1..50}; do test -S "$d/viewer.sock" && break; sleep .05; done
sid=
test -S "$d/viewer.sock" && sid=$(./gladterm open --detach -- /usr/bin/env \
    GLADTERM_CLAUDE_SOCKET="$d/viewer.sock" "$(command -v claude)" --settings "$d/settings.json")
GLADTERM_AGENT_EVENTS="$d/events" ./gladterm attach --ui gpui --observe --plugin "$PWD/plugins/claude.py" "${sid:?}"
```

由操作者处理原始的信任、登录及权限界面。可自行输入一条无隐私的多行回答请求，在原屏与 F6 页面核对内容，在生成中切回按 Esc。若辅助进程或设置被禁用，回到原屏，不尝试替用户授权。结束专用测试后，退出 CLI 和窗口，执行 `./gladterm close "$sid"`、`kill "$listener"`、`rm -r "${d:?}"`。离线自动测试用 `/usr/bin/python3 -I -B research/claude-live/probe.py` 和 `/usr/bin/python3 -m unittest discover -s research/claude-live`，不需上述手工启动。

## 约束和反例

1. **只读由宿主落实**。GPUI 的 `--observe` 仅改变 Reader。即使插件请求编辑，普通屏和备用屏都没有草稿发送路径，原始视图仍能写。用真实 Bash 和 Vim 验证。默认模式进入备用屏或鼠标接管仍暂停插件。只读视图不能限制受信 Python 脚本的系统权限。
2. **不要用画面触发授权**。本地模型真的输出过类似权限申请的 XML，协议只有 agentMessage，原生 TUI 没有审批。工作中的辅助线程也报告过 idle。状态要看线程和轮次，模型文本只当普通文本。即使收到授权事件，也只提示去原屏确认。不能从缺少事件推断失败后重发。
3. **两条通路有时差**。Codex 实验从启动时共享独立 app-server，仅支持一个线程。订阅可能晚于第一条消息，最终完整项替换增量。只在短对话、串行文本项下验证。若要支持并行项、重连和多线程，需根据线程、轮次、项标识建立模型，先证实重连不会影响待审批请求。高权限连接由受审阅的桥持有，不能交给普通 UI 插件。
4. **回放无副作用**。两种实验插件每次按完整记录重建，不把历史当作新事件，不执行命令。实现用短期 JSONL 便于复查，最多读 1 MiB，受 200 段文档限制。Codex 写端只适合短测，持续对话会让文件增长。当前依赖视口更新触发重新投影。末批晚于最后一次重绘时用 F5 刷新。停用 Reader 会释放 Python 进程，启动时显式启用的上游采集仍在运行。生产版应做独立可取消的活动订阅与按需快照，避免读屏时反复扫描事件文件。断开后绝不补发输入。
5. **何时扩展编辑权限**。在目标版本的协作 API 上测到编辑中拒绝、光标移动、粘贴多行、弹框、断开和中断的真实行为后，再考虑开放一次性草稿插入。文件和图片附件只走目标应用明确支持的接口。如果只暴露一个可见字符串，没有原子替换条件，就保留两份独立草稿和用户可见的交接点。
