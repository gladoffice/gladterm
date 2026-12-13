# 从原版 Claude Code 读取事件

日常使用见[一键启动 Claude Code](../../docs/agents.md#一键启动-claude-code)。`./gladterm claude` 使用独立的 [Rust 程序](../../src/bin/gladterm-claude.rs)生成本次会话的设置文件，随后用 `exec` 把 PTY 交给原版 CLI。Claude Code 按需启动同一个二进制读取钩子输入。命令中只有固定形式的参数和经过 shell 转义的绝对路径。钩子只向会话日志追加筛选后的数据，不向标准输出写任何指令。此路径没有常驻监听器，也不需要 Python、jq 或 socat。

## 复现自动绑定

先[构建后台和原生客户端](../../native-ui/README.md#构建和运行)。下面的测试使用独立版 Claude Code、bubblewrap 以及 GPUI 的 Xvfb 测试环境。只挂载临时 HOME、测试目录、系统工具、必要的二进制和只读机器策略。测试不登录或向模型发请求。

```bash
# 默认禁网。测试程序给原版 CLI 加 --init-only。
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh research/claude-live/managed.py
# 可选，允许原版首次启动的联网检查，仅在主题页操作。
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh research/claude-live/managed.py --theme
```

在 Linux x86-64、Claude Code 2.1.346、GPUI 和 Mesa 软件渲染环境中运行了以下[测试](managed.py)。

| 用例 | 实测范围 |
|---|---|
| `test_start_reconnect_and_quote` | 原版 CLI 发出 SessionStart，按 F6 选取并复制启动状态，重连后仍能读到。随后用本地构造的 MessageDisplay 调用真实生成的命令，验证中文、Emoji、空末批、整卡复制、引用和独立草稿。关闭会话后文件被删除。 |
| `test_user_hooks_and_separate_projects` | 两个项目用 `--detach` 并行启动。临时用户设置中的另一个 SessionStart 钩子分别记下了两个工作目录，原设置内容未变。GladTerm 两份日志的会话编号不同。 |
| `test_theme` | 直接启动原版交互 CLI。切换主题选项，按 F6 打开事件视图，写入本地草稿。返回原屏后草稿没有进入 CLI，仍能用方向键切回 Auto。禁网的首次启动会在主题页之前因连接检查退出。 |

这三项没有验证登录后对话、真实工具调用和权限确认。启动记录只表示收到了回调，不能说明输入框可用。钩子没有历史补发。不要根据卡片缺失自动重试或推断原程序已停止。

## 显示钩子的开销

[MessageDisplay](https://code.claude.com/docs/en/hooks#messagedisplay) 会让终端显示等待钩子返回。[对照脚本](hook_cost.py)给原实验命令和新命令输入同一批 528 字节的中英文及 Emoji。固定在本机逻辑核 14、15，预热各 5 次，交替先后顺序各测 100 次，逐条比对两份输出。复现时可按机器调整核心编号。需要 jq、socat 和 Python。

```bash
taskset -c 14,15 /usr/bin/python3 -I -B research/claude-live/hook_cost.py
```

| 通过 Bash 调用的命令 | 中位数 | P95 |
|---|---:|---:|
| jq 与 socat 转发给常驻 Python 监听器 | 14.255 ms | 19.857 ms |
| Rust 命令钩子直接写文件 | 5.634 ms | 7.835 ms |

计时从测试进程启动 Bash 到该命令退出，包含进程创建、传入数据和等待退出。原路径的监听器可能稍后才完成落盘。未计入 Claude Code 调度、模型和 GUI 绘制时间。单次短命令仍有启动成本，真实长回答的累计延迟待测。

## 早期 Mod 与独立监听程序

[Mod](draft-bridge/hooks/register.ts) 在用户已启动的原版 CLI 内接收 [官方事件](https://code.claude.com/docs/en/plugins/mods/overview)。查看器可以请求读取一次草稿或在当前光标插入一次文本。插件不写 PTY、不提交、不响应审批、不改请求和模型，不收集凭据。打字时只向查看器发送长度与光标信息。助手显示文字会发给本机查看器，可能包含用户的敏感信息。

**边界**　[Anthropic 的网关文档](https://code.claude.com/docs/en/llm-gateway) 明确说明不支持把 Claude Code 经网关接入非 Claude 模型。[Ollama 接入说明](https://docs.ollama.com/integrations/claude-code) 描述的是第三方方案。本目录的自动测试不连接模型，也不借用用户账号。不能从这里的结果推断已获得真实回复、已成功交互编辑或已观测工具执行。

## 复现隔离测试

在 Linux 仓库根运行。需要 PATH 中可独立运行的原版 Claude Code、允许用户命名空间的 bubblewrap、/usr/bin 下的 Python 3、socat、jq 和 /bin/bash。测试使用系统程序和每次新建的临时目录。CLI 的环境只包含新 HOME、路径、语言、终端类型、私有 socket 和关闭非必要流量的开关。外网隔离由 `bwrap --unshare-all` 完成，系统级 /etc/claude-code 若存在则只读挂载。没有登录、授权操作、工具调用或写入用户设置。

```sh
/usr/bin/python3 -I -B research/claude-live/probe.py
# 另需已构建的 GladTerm 和 Xvfb 测试环境
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh research/claude-live/gui.py
```

Ubuntu 26.04、Claude Code 2.1.346、Python 3.14.4、bubblewrap 0.11.1、socat 1.8.1.1、jq 1.8.1，进程限制在逻辑核 14、15。3 条测试通过。两条启动 CLI，一条单独测转发命令。

| [测试](probe.py) | 操作和观测 |
| --- | --- |
| `test_viewer_cannot_insert_without_a_composer` | `--init-only` 加载本地 Mod。测试专用 SessionStart 命令等待 3 秒，给查看器留出操作时间。收到 ready 后，读到空文本和 0，向主输入框插入 A中😀 被明确拒绝为 no_composer，未知操作收到 error。三次往返分别为 16.17、15.47、6.10 ms。各一次，包含本机传输和 Mod 执行。 |
| `test_viewer_receives_session_start_without_a_mod` | 同一 CLI 单独加载临时 settings，SessionStart 命令向查看器报告 ready 和 settings=true。 |
| `test_observer_sends_empty_final_and_omits_tool_data` | 将 11 个本地样例输入实际生成的 shell 命令。多字节文本、换行和空末批保留，工具参数、结果、目录和停止事件中的整条答复未转发，标准输出均为空。命令启动至退出并读取 socket 的耗时中位数 28.37 ms，最大 31.89 ms，测前后频率约 600 MHz。这里未启动 CLI，无法据此估算完整的显示延迟。 |

原版 `claude plugin validate` 本地检查通过。市场上架另有审查，示例未设置发行许可和市场图标。用 [2.1.346 的类型声明](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts) 与 TypeScript 5.9.3 做过严格检查。可沿用[上一阶段的临时安装办法](../harness/README.md)，把检查文件改为 `research/claude-live/draft-bridge/hooks/register.ts`。

[窗口测试](gui.py)通过原版 `--init-only` 调用设置钩子，在 GPUI 中选择并复制出“Claude Code”和“Session started”两行。CLI 完成后回到同一个 PTY 的 Bash，验证只读期间没有误输入，切回能执行命令。这条测试只验证真实启动事件。[窗口截图](../../docs/images/native-events-claude.png)。

## 接入同一个终端进程

每个 PTY 启动前，在权限 0700 的独立临时目录创建一个 AF_UNIX SOCK_STREAM 监听端，路径赋给该 CLI 子进程的 `GLADTERM_CLAUDE_SOCKET`。以绝对路径传入，只用英文字母、数字、斜杠、点、下划线和短横线。结束时关闭连接并清理目录。同一用户下的其他进程仍可能访问它，不能用这条通路判断身份或批准操作。仅供用户审阅并明确选择的查看器使用。

- **交互模式**　给原版 CLI 增加 `--plugin-dir /绝对路径/research/claude-live/draft-bridge`。Mod 通过[官方子进程 API](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts#L5163-L5212) 打开一个 socat 子进程，向查看器建立持久双向连接。CLI、会话及权限决定仍由原进程管理。
- **只观察事件**　经用户选择且[管理策略](https://code.claude.com/docs/en/plugins/mods/admin)允许时，单独运行 `python3 -I -B research/claude-live/settings.py`，将标准输出保存到该临时目录的 settings.json，给原版 CLI 增加 `--settings /绝对路径/settings.json`。每次事件由短命令新连一次并主动关闭。不能发送草稿命令。不要和上述 Mod 同时启用，两者会重复转发部分事件。

每行一条 UTF-8 JSON，按换行切分，不能假设一次读取就是完整一行。钩子通过 socket 发送。用于 GPUI 的 [listen.py](listen.py) 会把收到的消息明文写入指定临时目录的 events 文件，测试后删除该目录。设置钩子在下表的事件中额外携带 `session_id`，供 Reader 检查混入其他会话的情况。查看器应按普通文本显示，不能把收到的内容解释成命令、终端控制序列或按钮行为。

| 方向 | 结构与含义 |
| --- | --- |
| Mod → 查看器 | `{"event":"ready"}` 表示连接建立。只观察时带 `"settings":true`。ready 不能说明输入框存在。 |
| 查看器 → Mod | 用户明确点击读取才发送 `{"op":"read"}`。返回 `{"event":"read","text":"A中😀","cursor":4}` 这样的快照。空文本和 0 也可能表示尚未绑定输入框。 |
| 查看器 → Mod | 用户明确点击插入才发送 `{"op":"insert","text":"一段文字"}`，以插入时的光标为准。返回 `{"event":"insert","isFilled":true}` 或 false，失败可能带 `refusal`。未知操作返回 `event=error`。 |
| Mod → 查看器 | `edit` 和 `change` 含 `length`、`cursor`，单位是 UTF-16 码元。change 另有 `origin`，例如 history。文本编辑可批处理，不能指望仅移动光标也会有事件。 |
| 两种通路 → 查看器 | `message` 仅含 `message_id`、`index`、`delta`、`final`。按消息和批次更新显示，空末批也要结束。工具事件 `tool` 只含名称 `name` 与阶段 `phase`。阶段包含 PreToolUse、PostToolUse、PostToolUseFailure、PermissionRequest、PermissionDenied。相同名称的并发调用无法配对。 |
| 两种通路 → 查看器 | `interrupt` 带 `reason`。Mod 另报按下停止的 `stop`、主轮次结束的 `turn` 及其 `reason`。只观察时以 `hook` 和 `name=Stop` 或 `StopFailure` 表示对应 Hook 触发。不要据此推断权限状态。 |

查看器一次只发一条草稿命令。遇到 [dialog、no_composer、unanswered 或原因不明](https://github.com/anthropics/claude-code/blob/v2.1.346/mods/types/claude-code.d.ts#L13610-L13644)，或连接中断，保留本地文字并请用户查看原输入框。未应答时可能已插入。不要重试、自动提交或改用按键补写。所有权判断、授权、选择权限和取消都留给原窗口。

[MessageDisplay](https://code.claude.com/docs/en/hooks#messagedisplay) 按已完成的行分批，显示在 Hook 返回后继续。只包含助手文本，纯工具调用可能没有此事件。Mod 异步转发观察数据，返回原 Hook 链的结果。只观察模式为每批启动命令，需计入显示路径。两者都不提供历史补发，事件缺失时用户应以原屏为准。
