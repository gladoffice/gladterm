# 原版 Codex TUI 与同一轮对话的语义事件

**可行的前提是从启动时共享同一个 app-server。** 原版 Codex 在真实 PTY 接收按键，另一条官方连接订阅这个会话。切换阅读视图不需要再启动一轮推理。用户仍在原屏编辑、提交、取消和处理权限。不能据此承诺给任意已经运行的独立 TUI 补接语义事件。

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

需要查看 GPUI 中的同一进程时，先按[原生客户端说明](../../native-ui/README.md)构建，再运行[窗口用例](gui.py)。该用例使用独立 Xvfb 和[只读插件](../../plugins/turns.py)。

```sh
native-ui/tests/run.sh research/codex-live/gui.py \
  --port 38111 --key-file "$PWD/target/inference/api-key" \
  --codex "$(command -v codex)" --node "$(command -v node)"
```

## 一次真实输入到可见结果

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
- 其他后台工作也会改变状态。曾在原屏仍显示 Working 时收到 `idle`。现在按线程过滤通知，并用 `turn/completed` 判断本轮结束。只支持一个实验线程，不支持在同一 TUI 里切换对话。观察程序退出时记录 `observer/error`，保留原始 TUI。
- 连接 app-server 的进程本身具有更高权限。`thread/resume` 会订阅事件，并非权限受限的只读接口。实验代码不创建轮次、不发按键、不响应审批，只向文件写筛选后的 JSONL。不要把此套接字交给普通插件。文件由本地受信任的实验进程共享，不能用作审批依据。正式接入仍需验证观察者加入或断开时对真实待审批请求的影响。
