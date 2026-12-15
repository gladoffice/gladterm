# 给一个程序添加 GladTerm Chat

Linux 上可以安装一份 `NAME.chat.lua`，复用内置的对话列表、Markdown、工具卡片、草稿、引用、历史和 [Chat Hook](worker.md#给内置-chat-添加-lua-hook)。不需要编译 GPUI。程序仍然运行在原来的 PTY 中，按 F6 切换视图。

| 手头已有的东西 | 适合的入口 |
|---|---|
| 只有屏幕文字 | [程序名.auto.lua](worker.md#按前台程序选择适配器) 做屏幕投影 |
| 自定义卡片、草稿模板或需要复核后粘贴 | [NAME.adapter.lua](worker.md#编写启动适配器) |
| 有每个会话独立的事件来源，希望得到现成的对话界面 | 本页的 NAME.chat.lua |
| 只改现有 Chat 的提问或回复 | [发送和显示 Hook](worker.md#给内置-chat-添加-lua-hook) |

如果程序已有可运行的 ACP v1 服务，可[直接启动双向 ACP](agents.md#双向-acp)，无需编写 Lua 适配器。下文的 `source = "acp"` 只用来读取已有通知文件。

## 先试一个没有模型的例子

阅读 [length.chat.lua](../plugins/length.chat.lua) 后，从仓库根目录执行以下命令。

```bash
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

在输入框输入 `hello` 并按 Enter。这个程序用 Bash Readline 读一行，只统计长度，回答中会出现加粗的 **5**。按 F6 在原屏输入几个字，再按 F6 回来，发送会暂停。回原屏清空后再发送。此示例不会把输入当命令执行。

也可以在本机窗口按 **Ctrl+Shift+P**，选中 `length.chat.lua` 并点 **Open Chat tab**。键盘可用方向键、空格选中、回车启动。新标签使用独立 PTY，原标签的进程和草稿保留。使用 `--socket` 的窗口没有本地启动入口。

[OpenCode 2 的安装与实测](../plugins/opencode/README.md) 展示了真实的原版 TUI 与它的服务端事件插件。不同应用提供的事件不同。OpenCode 示例需要把配套的 JavaScript 文件交给 OpenCode 自己加载。

## 最小接口

下面假定程序已有 `--events 文件` 选项，向文件追加 UTF-8 JSONL。按实际 CLI 修改启动参数和映射。若程序没有事件接口，必须另找可靠的公开数据源。

```lua
chat = { title = "My Agent", program = "my-agent" }

function launch(ctx)
    return { argv = { "my-agent", "--events", ctx.events } }
end

function handle(row)
    if row.kind == "answer" then
        return { session = row.session, type = "message",
                 id = row.id, text = row.body }
    end
    return { type = "skip" }
end
```

* `NAME` 是插件文件名去除 `.chat.lua`。以 ASCII 字母或数字开头，可含点、下划线和短横线。保留 `claude` 与 `codex` 给内置 Hook 标识。避免与已安装的 `NAME.adapter.lua` 重名。
* `launch(ctx)` 在新 PTY 中执行一次。可读 `ctx.cwd`、`ctx.args`、`ctx.events` 和 `ctx.plugin_dir`。返回非空参数数组 `argv` 和可选字符串表 `env`。参数数组直接启动程序。**启动器有当前用户的执行权限，只安装可信代码。**
* `handle(row)` 在独立工作线程中运行。每个源记录返回一个事件或 `{type="skip"}`。不要依据展示文字猜测审批或空闲状态。只忽略已知的无关记录。控制发送的适配器遇到无法理解的状态要返回 `busy` 或调用 `error("…")`。
* F5 重新读取安装副本，重新创建 Lua 状态并从第一行开始回放。初始历史与实时事件使用相同的纯映射。切回原屏会释放工作线程。启动命令和程序端观察器的变化需要新开会话。安装位置是 `${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/plugins`。
* `gladterm plugin remove NAME.chat.lua` 删除本地副本，已打开的视图在切换或重载时释放它。**普通 Shell 里直接敲程序名不会自动注入事件源。**

## 事件

返回扁平表。除 `skip` 外，每条记录都要有非空字符串 `session` 和 `type`，同一事件文件不能混用会话。ID 也用非空字符串。Rust 程序可序列化 [Record 和 Event](../native-ui/plugin-api/src/harness.rs)，在 Lua 里写 `function handle(row) return row end`。

| type | 其他字段 | 效果 |
|---|---|---|
| `submitted` | 可选 `text` | 原程序确认收到一次用户输入。默认只记标记，GladTerm 用本标签已发送的文字补齐 |
| `message.delta` | `id`, `text` | 向对应消息追加一段文字 |
| `message.end` | `id` | 结束已有增量消息，保留累计正文 |
| `message` | `id`, `text` | 最终全文，可单独发送或覆盖增量。与 `message.end` 二选一 |
| `tool` | `id`, `name`, `phase` | 同一调用原位更新。状态可用 `pending`、`in_progress`、`completed`、`failed` |
| `permission`、`resolved` | `id` | 登记或解除一个待决请求。多个并发请求按 ID 分开管理 |
| `idle`、`busy`、`failed`、`interrupted` | 无 | 更新程序状态。只有明确的 `idle` 且无待决审批时才可能发送 |

不要把工具参数、认证信息、思考过程或用户输入原文默认写入事件文件。脚本处理前的原始日志仍是明文。会话关闭后后台清理临时目录。单份源日志上限为 1 MiB，单条 Lua 返回表最多 256 KiB，累计映射数据最多 4 MiB，超出后回原屏继续。Lua 的单次调用限制见 [工作线程说明](worker.md#给内置-chat-添加-lua-hook)。映射批次在开始下一条记录前检查时间预算，初次回放为 1 秒，实时追加为 350 毫秒。

## 输入能力

1. **只写草稿**。只填 `title` 和 `program` 时，Enter 换行，复制后按 F6 在原屏检查并粘贴。切换与显示均不会自行写入 PTY。
2. **固定单行提示符**。额外提供 `chat.prompt`，如 `"Text> "`。仅适用于真正按行读入、开启括号粘贴且提示符固定的程序。提示符为 1 至 128 字节可打印 ASCII，末尾空格要写全。每次提交应产生 `submitted`，完成后再发 `idle`。缺少确认时保留草稿，回原屏核对，宿主不会重试。
3. **复用内置事件格式**。在 `chat` 中给出 `source = "acp"` 可直接读取单一会话的 ACP `session/update` 通知，草稿只供复制。没有建立双向 ACP 连接。也可以用 `source = "claude"` 或 `"codex"`，程序名必须一致，文件需要符合 GladTerm [Claude](../src/bin/gladterm-claude.rs) 或 [Codex](../src/bin/gladterm-codex/events.rs) 观察器的格式。这三种模式无需 `handle`，不要指定 `prompt`。启动器仍负责事件源。这些字段不会凭空给任意 CLI 添加协议能力。

自动进入 Chat 需要受控的本地标签，Lua 适配器在应用进入括号粘贴模式后尝试切换。没有切换时按 F6。空白时也请先按 F6 检查登录、信任问题和 CLI 错误。只有安装后自动绑定的 Chat 能申请直接发送。手动绑定日志不能授权输入。

固定提示符的发送检查覆盖前台程序、活动窗口、编辑和输入法状态、原始空提示行及光标位置、下方空行、事件文件版本和屏幕版本。全屏、鼠标接管、换行或身份不明时暂停。发送前的 Hook 如改写正文，需要用户再次确认。宿主合并括号粘贴与回车为一次受保护的写入。检查无法排除程序没有在屏幕或事件里暴露的状态，也无法让 PTY 和日志成为原子事务。不要用通用提示符处理有隐藏草稿、同形审批框或会切换模式的程序。复杂 TUI 的新光标与样式检测器仍需在 Rust 中实现。

## 离线回放

```bash
file=$(mktemp)
printf '%s\n' '{"event":"input"}' '{"event":"length","n":1,"size":5}' '{"event":"ready"}' > "$file"
./gladterm plugin replay length "$file"
rm "$file"
```

命令读取已安装的 Chat 插件和当前显示 Hook，输出状态、段落及分组 JSON。它不会调用 `launch`、打开窗口、连接 PTY 或执行发送。测试文件最后一行也需要换行。回放可查验消息、工具合并与审批状态。前台进程、屏幕识别、输入和真实交互仍需在终端验证，参见 [GUI 测试](../native-ui/tests/harness.py)。
