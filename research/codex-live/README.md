# 原版 Codex TUI 与同一轮对话的语义事件

**可行的前提是从启动时共享同一个 app-server。** 原版 Codex 在真实 PTY 接收按键，另一条官方连接订阅这个会话。切换阅读视图不需要再启动一轮推理。用户仍在原屏编辑、提交、取消和处理权限。不能据此承诺给任意已经运行的独立 TUI 补接语义事件。

## 离线验证草稿交接

[窗口测试](draft.py)需要构建后的后台、原生客户端、独立版 codex、bubblewrap 和 Xvfb 测试依赖。无需 Node、推理服务或账号。仓库根执行以下命令。

```bash
native-ui/tests/run.sh research/codex-live/draft.py "$(command -v codex)"
```

这次把整个测试后台和 Bash 放到独立命名空间，程序组与可执行文件由测试后台观察。测试启动 `codex --no-daemon`，只挂载指定可执行文件和临时配置。单独挂载一个二进制时，默认启动提示缺少完整本地包，因此使用 CLI 自己提示的前台模式。不开网络，不提交提示，不加载个人项目或凭据。测试先核实本地草稿没有进入原屏，再用鼠标复核并粘贴两行中英文，回到 TUI 追加文字，最后验证复制第二份草稿不会覆盖已编辑的原输入。首次遇到启动动画导致复核按预期取消，测试在画面稳定时再点击。应用本身不按定时器自动重试。[操作与截图](../../docs/agents.md#在原版应用里交接草稿)。

另一个窗口用例在真实的空 Codex 提示上加载本地构造的事件。收到审批请求后复核入口消失，回车只在草稿里换行。下一轮正常结束后复核入口恢复，原屏已有文字时仍只能复制。没有向真实模型申请权限。

## 在隔离环境复现

在仓库根执行。Linux x86-64，允许非特权用户创建命名空间，系统路径有 Python 3、socat 和 bubblewrap，PATH 里有独立版 Codex 二进制和 Node 24。自动探测还需要 tmux。实测 Codex CLI 0.177.4、Node 24.21.0、Python 3.14.4、tmux 3.6、bubblewrap 0.11.1、socat 1.8.1.1。

1. 先按[本机模型说明](../inference/README.md)在另一个终端启动 llama.cpp 和 Qwen3 0.6B。首次下载需要联网。下方把 38111 换成实际日志中的环回端口。仅使用本次服务生成的临时密钥。
2. 自动探测会启动独立 tmux，丢弃一个草稿、发送两条固定的无敏感内容的提示、用 Esc 中断第二轮，然后清理临时目录。脚本没有设置钩子，不处理授权提示。每次提交先做一次 bracketed paste，等原屏呈现完整草稿后另按一次 Enter。超时报错，不自动补发。

```sh
/usr/bin/python3 -I -B research/codex-live/probe.py 38111
```

手动运行可在原屏输入同样的两个问题。下例在退出后查看 JSONL。默认只记录事件、状态、类型和字节数。加上 `--include-text` 后会明文记录助手输出，模型也可能复述用户输入。只在无敏感内容的样例里使用。

```sh
(
  d=$(mktemp -d)
  trap 'rm -r "$d"' EXIT
  /usr/bin/python3 -I -B research/codex-live/run.py \
    --port 38111 --key-file "$PWD/target/inference/api-key" \
    --events "$d/events.jsonl" --include-text
  cat "$d/events.jsonl"
)
```

### 验证 GladTerm 自动启动和重连

先按[原生客户端说明](../../native-ui/README.md)构建。下面两个窗口用例使用独立 Xvfb、临时 HOME 和禁外网的 bubblewrap 环境。传入实际 Codex 可执行文件路径。第一个用例不需要模型，检查启动、原屏输入、草稿、窗口重连、两个并行会话及清理。第二个需要前面启动的推理服务和 socat，端口改为实际值。两者都使用 [Rust 启动器](../../src/bin/gladterm-codex) 和 [GPUI 适配器](../../native-ui/src/agent.rs)，不依赖 Node。

```sh
native-ui/tests/run.sh research/codex-live/managed.py --codex "$(command -v codex)"
native-ui/tests/run.sh research/codex-live/gui.py \
  --port 38111 --key-file "$PWD/target/inference/api-key" \
  --codex "$(command -v codex)"
```

每个 `gladterm codex` 启动一个独立的 `codex app-server --listen unix://PATH`，原版 `codex --remote unix://PATH` 占前台进程组。观察端在新连接上等待活动通知，只对通知里的线程调用 `thread/read`，关闭历史轮次读取。首次实测发现，同一个原版窗口会出现第二个临时线程，两个线程的来源字段相同。现按 `ephemeral` 和父线程编号排除临时线程和子线程，然后用 `thread/resume` 订阅第一个持久主对话。检测到另一个持久主对话进入活动状态时停止，不把不同对话的回答合并。只在本机验证，未覆盖真实账号审批。下文用 TCP 和 Node 的独立实验可[手动运行](../../docs/agents.md#原版-codex)。

[窗口实测](../../docs/agents.md)收到 14 个增量，最终消息与原屏、重载前后的卡片复制一致。随后打开 Draft，引用回答并输入追问，在原屏复核、粘贴，再追加文字。关闭客户端再用 `attach` 接回，未提交的文字仍在原版输入框里，按 F6 可再次复制同一条回复。该过程没有产生第二轮事件。观察端若订阅较晚，可能只收到正文后半段。测试检查消息增量与完成项的线程、轮次、项编号，并验证可见增量拼接是完整项的尾部。

[离线用例](managed.py)在 Codex 等待网络时按 Esc 中断，用 `/new` 另开对话并提交第二个问题。记录只有一次订阅成功，随后以 `observer/changed` 结束。按 F6 查看时输入暂停，点击原屏后可以继续编辑。此用例验证线程切换时的隔离，两个问题均未获得模型回答。

这次测试的 CPU 较忙。首次运行时本地服务提前结束，Codex 报轮次失败，没有完成项。随后改用三线程、单槽和 16,384 上下文。保留仓库里原有的双槽服务脚本，复现本次参数可在仓库根执行下方命令代替第 1 步。使用本机可用核心，端口取实际启动日志的值。

```bash
(
  set -e
  mkdir -p target
  d=$(mktemp -d "$PWD/target/local-model.XXXXXXXX")
  trap 'rm -r "${d:?}"' EXIT
  sed -e 's/--threads 2 --threads-batch 2/--threads 3 --threads-batch 3/' \
      -e 's/--parallel 2 --ctx-size 65536/--parallel 1 --ctx-size 16384/' \
      research/inference/serve.sh > "$d/serve.sh"
  taskset -c 0,4,8 bash "$d/serve.sh"
)
```

## 单独验证 ACP

[实验客户端](acp.py)使用独立的 `codex-acp` 进程，按 [ACP v1](https://agentclientprotocol.com/protocol/v1/prompt-turn) 初始化，创建一个新会话，提交与上述 TUI 相同的固定问题。它只保留提交后收到的文本通知。遇到要求客户端执行操作或处理授权的请求立即退出。代理运行在单独的 Linux 命名空间，仅可通过本机模型桥访问测试服务。**不要把登录凭证用作测试密钥。**

Linux x86-64 可用 npm 取得此次测试的二进制，先审阅[该项目](https://github.com/zed-industries/codex-acp)再运行。只解压到临时目录。以下命令使用已经运行的本机模型，端口改为实际值。

```bash
(
  set -e
  d=$(mktemp -d)
  trap 'rm -r "${d:?}"' EXIT
  (cd "$d" && npm pack --ignore-scripts --silent @zed-industries/codex-acp-linux-x64@0.16.0 &&
    tar -xzf ./*.tgz package/bin/codex-acp && chmod u+x package/bin/codex-acp)
  timeout 620 /usr/bin/python3 -I -B research/codex-live/acp.py \
    --port 38111 --key-file "$PWD/target/inference/api-key" \
    --agent "$d/package/bin/codex-acp" --events "$d/answer.jsonl"
  native-ui/tests/run.sh research/codex-live/acp_gui.py "$d/answer.jsonl"
)
```

第一次配置沿用了 Codex CLI 的 `agents.enabled = false`，0.16.0 加载失败，实验客户端移除了该项。第二次完成握手和创建会话，180 秒期限内只看到模型元数据警告。使用上述单槽参数和更长的截止时间后得到 `end_turn`。本机服务日志记录的这次推理约 149 秒。收到 1 段元数据警告及 14 段回答，均没有消息编号。未把警告当成模型回答。窗口测试在独立 Bash 上回放已完成的文件，[复制 15 段原文](../../docs/images/native-events-acp.png)，按 F6 返回后原屏未改变。这里只测了文本通路，未验证 ACP 实时会话控制、用户权限或恢复能力。

## 早期 tmux 实验

| 动作 | PTY 上看到的结果 | 观察程序得到的结果 |
| --- | --- | --- |
| 粘贴两行 `草稿 A中😀` 和 `line two`，110×35 缩到 55×20，删去末字母，放大后按 Ctrl+C | 两行仍可见，第二行变成 `line tw`，清空后恢复输入提示 | 0 条记录。观察通道读不到未提交的草稿 |
| `Name three colors in one short sentence. /no_think` | 一句完整回答 | 首批 0.86 秒，结束 10.38 秒。15 批增量共 64 B，拼接结果、完整消息和原屏一致 |
| `Count from one to two hundred in English, one per line. /no_think` | 流式生成时按 Esc，原屏出现 `Conversation interrupted` | 8 批增量后中断，`turn/completed` 报 `interrupted`。从按键到原屏和事件两边都确认约 251 ms |

这是单次探测，客户端绑在 CPU 16、17，本机服务在 10、11。计时从派发按键到观察到结果，包含进程调度和约 50 ms 一次的轮询。服务已启动且先前跑过同题，不能当作冷启动或推理速度基准。另一次手工输入第一题得到 14 批、57 B，TUI 显示耗时 23 秒。批次数不是模型 token 数。

手工还遇到过连续输入后很快按 Enter，内容仍停留在输入框。用 Ctrl+C 清空后，换一个问题另行提交。脚本中留出的 0.8 秒只适用于这个实验，不能据此推导产品可以用定时器自动提交。

## 提交钩子与权限反例

手动运行时可添加 `--hooks --request`。这会在临时 HOME 注册一个 [UserPromptSubmit 钩子](hook.py)，并开启 Codex 的 `request_permissions_tool` 功能。按[官方钩子说明](https://developers.openai.com/codex/hooks/)审阅源文件和 CLI 显示的完整命令，是否信任由操作者决定。不要自动确认。实测只在隔离目录内单独审阅并信任这一条钩子。它不输出提示原文，也不修改任何审批决定。

输入 `Call request_permissions for write access to /example/example.txt only, then stop. /no_think`。提交前无钩子输出，提交后收到一次 `hook/UserPromptSubmit`，长度 92 B，和实际 UTF-8 输入相符。约 67 秒后原屏出现了包含文件路径和 `<request_permissions>` 的 XML。观察到 29 批增量，最终为 137 B 的 `agentMessage`，没有 `item/permissions/requestApproval`，原屏也没有申请框。手动打开 `/permissions` 显示 `Read Only (current)`，按 Esc 离开，未改变设置。

**模型生成一段像权限请求的文字，不能触发批准或拒绝操作。** 服务日志提示跳过不支持的 `namespace` 工具定义。此版本的[权限工具实现](https://github.com/openai/codex/blob/rust-v0.177.4/codex-rs/core/src/tools/handlers/request_permissions.rs#L86-L93)使用命名空间。此次没有真实的授权申请，因而没有测到拒绝后模型如何继续。没有运行模型生成的外部命令。

## 两条官方连接的边界

- [CLI 参数](https://developers.openai.com/codex/cli/reference/)里的 `--oss` 只接受 Ollama 或 LM Studio。此实验用 llama.cpp，按[官方配置](https://developers.openai.com/codex/config-reference/)定义独立的 `local` 提供商，使用 `wire_api = "responses"`。未运行 `--oss`，没有使用个人账号或修改客户端。为小模型单独提供了简短指令并关闭 shell、浏览器、插件和子代理，因此这里只验证普通问答与中断。
- [启动脚本](run.py)用全新的环境变量表和 `bwrap --unshare-all`，只挂载系统工具、指定二进制、实验脚本、私有模型套接字和新建的事件文件。HOME、CODEX_HOME、`/example` 都随命名空间销毁。只信任新建的 `/example`。内外两个 socat 只转送字节，唯一通向宿主网络的连接目标为指定的 `127.0.0.1:端口`。没有挂载个人配置或凭据。启动时 Codex 警告嵌套 Linux 沙箱缺少用户命名空间权限，模型也没有官方元数据。没有为消除警告而放宽授权。
- [内部启动器](inside.py)在私有环回地址启动 `codex app-server --listen ws://127.0.0.1:8888` 和 `codex --remote ws://127.0.0.1:8888`。[官方 app-server 协议](https://developers.openai.com/codex/app-server/)支持这两个入口。这个监听地址仅存在于隔离环境中。退出后服务和会话一起销毁，屏幕上的重连命令不再适用。
- [观察程序](observe.js)以独立客户端身份初始化，只查找这个实验唯一的持久线程并调用一次 `thread/resume` 订阅。实测未提交时 `thread/loaded/list` 虽有 ID，但立即恢复报 `no rollout found`。因此等到 `thread/list` 已可见才订阅。首轮可能缺少 `turn/started` 或一部分增量，`observer/ready` 只说明观察者连接成功。收到完整的 `item/completed` 才能覆盖已见片段。不能从缺失事件推断提交失败。
- 其他后台工作也会改变状态。曾在原屏仍显示 Working 时收到 `idle`。现在按线程过滤通知，并用 `turn/completed` 判断本轮结束。只支持一个实验线程，不支持在同一 TUI 里切换对话。在 TUI 仍运行时，观察程序退出会记录 `observer/error`，保留原始 TUI。单次实验文件最多 1 MiB，接近上限时观察程序主动退出。手工实验后删除本次临时目录。
- 连接 app-server 的进程本身具有更高权限。`thread/resume` 会订阅事件，并非权限受限的只读接口。实验代码不创建轮次、不发按键、不响应审批，只向文件写筛选后的 JSONL。不要把此套接字交给普通插件。文件由本地受信任的实验进程共享，不能用作审批依据。正式接入仍需验证观察者加入或断开时对真实待审批请求的影响。
