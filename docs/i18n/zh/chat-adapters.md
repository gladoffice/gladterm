# 为程序添加GladTerm对话

安装`NAME.chat.lua`文件即可使用内置的对话列表、Markdown渲染、工具卡片、草稿、引用、历史记录和[对话钩子](worker.md#add-lua-hooks-to-built-in-chat)，无需重新构建GPUI。程序仍在原PTY中运行。按**F6**在对话和终端之间切换。

| 现有条件或需求 | 从哪里开始 |
|---|---|
| 只有屏幕上的文字 | 继续使用终端，直到程序提供可靠的[事件来源](#minimal-interface)。 |
| 每个会话有独立的事件来源，并且需要现成的对话视图 | 按下文说明使用`NAME.chat.lua`。 |
| 更改现有对话中的消息或回复 | 使用[发送和显示钩子](worker.md#add-lua-hooks-to-built-in-chat)。 |

如果程序已经提供可正常运行的ACP v1服务器，无需Lua适配器即可[启动双向ACP会话](agents.md#two-way-acp)。下文的`source = "acp"`选项只读取现有文件中的通知。

## 无需模型即可试用对话

阅读[length.chat.lua](../plugins/length.chat.lua)，然后从仓库根目录运行以下命令。

```bash
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

在输入区键入`hello`并按**回车**。示例使用Bash Readline读取一行并统计其中的字符数，回复中的**5**以粗体显示。按**F6**，在终端中输入几个字符，再按**F6**。对话会暂停发送，直到你返回终端并清除该行。该示例绝不会将你的输入作为命令执行。

也可以在本地窗口按**Ctrl+Shift+X**，选中`length.chat.lua`，再点击**打开对话标签页**。使用键盘时，用方向键移动，按**空格**选中，再按**回车**启动。新标签页有自己的PTY，原标签页中的进程和草稿不受影响。用`--socket`打开的窗口不提供本地启动选项。

[OpenCode 2示例](../plugins/opencode/README.md)将原始TUI与服务器插件结合起来。可用事件因应用程序而异。在示例中，由OpenCode自身加载配套的JavaScript文件。日常使用不需要该示例，因为[OpenCode已内置对话支持](agents.md#opencode-in-chat)。

## 最简接口

此示例假设程序接受`--events FILE`，并向该文件追加UTF-8编码的JSONL记录。请根据你的CLI调整参数与事件映射。如果程序没有事件接口，请寻找另一种可靠的公开数据来源。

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

- `NAME`为不带`.chat.lua`的文件名称。请使用以ASCII字母或数字开头的唯一名称。
- `launch(ctx)`在新PTY中运行一次。它可以读取`ctx.cwd`、`ctx.args`、`ctx.events`和`ctx.plugin_dir`。返回非空参数数组`argv`，也可以返回表`env`，其内容为环境变量名称和字符串值。启动器直接根据参数数组运行程序。**它可以以你的权限运行命令。请只安装你信任的代码。**
- `handle(row)`在独立线程中运行。对每条源记录返回一个事件，或者返回`{type="skip"}`。只跳过你确定无关的记录。绝不要根据显示的文字推断批准情况或空闲状态。如果适配器控制发送，并遇到未知状态，请返回`busy`事件或调用`error("…")`。
- **F5**重新加载已安装的副本，创建全新的Lua状态，并从第一行回放文件。历史记录和实时更新必须使用相同的确定性映射机制。切换到终端会释放工作线程。更改启动命令或程序的事件观察器之后，请启动新会话。
- GladTerm将插件安装到`${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/plugins`。运行`gladterm plugin remove NAME.chat.lua`移除本地副本。打开的视图会在下次切换视图或重新加载时释放该插件。**在普通Shell中按名称启动程序不会设置事件来源。**

## 事件

返回一个扁平表。除`skip`外，每条记录的`session`和`type`均须为非空字符串。每个事件文件只对应一个会话。ID也必须是非空字符串。Rust程序可以序列化[`Record`和`Event`](../native-ui/plugin-api/src/harness.rs)，并用`function handle(row) return row end`通过Lua传递各条记录。

| `type` | 其他字段 | 作用 |
|---|---|---|
| `submitted` | 可选的`text` | 确认程序已收到一次用户提交。默认只记录标记。GladTerm会填入从此标签页发送的文字。 |
| `message.delta` | `id`、`text` | 向此ID对应的消息追加文字。 |
| `message.end` | `id` | 结束流式消息，保留已经累积的文字。 |
| `message` | `id`、`text` | 提供最终的完整消息，可以独立提供，也可以替换之前的增量片段。用`message`或`message.end`结束流式输出。 |
| `tool` | `id`、`name`、`phase` | 就地更新同一次工具调用。有效阶段为`pending`、`in_progress`、`completed`和`failed`。 |
| `permission`、`resolved` | `id` | 打开或处理完一个权限请求。GladTerm根据ID跟踪并发请求。 |
| `idle`、`busy`、`failed`、`interrupted` | 无 | 更新程序状态。发送需要明确的`idle`事件，并且不能有待处理的权限请求。 |

默认情况下，不要在事件文件中保存工具参数、凭据、推理过程或用户输入的原文。Lua处理之前，原始日志已经以明文存在。会话关闭时，服务移除临时目录。

每个Lua适配器的源日志最多为1 MiB。单个Lua返回表最大为256 KiB，映射后的数据总量最大为4 MiB。如果达到限制，请在终端中继续操作。有关单次Lua调用的限制，请参见[工作线程文档](worker.md#add-lua-hooks-to-built-in-chat)。每次处理新记录前，工作线程会检查当前批次的剩余时间。初次回放的时间为1秒，实时更新每批为350 ms。

## 输入选项

1. **仅草稿**。只设置`title`和`program`。按**回车**插入换行。复制草稿，按**F6**，检查原始提示符并粘贴。查看对话和切换视图均不会改动PTY输入。
2. **固定的单行提示符**。添加`chat.prompt`，例如`"Text> "`。仅对每次读取一行输入、启用括号粘贴且提示符固定的程序使用此选项。提示符必须为1–128字节的可打印ASCII字符，包含末尾的所有空格。每次接受输入后发出`submitted`事件，工作完成后发出`idle`事件。如果缺少确认，GladTerm会保留草稿，不会重试。再次发送之前请先检查终端。
3. **内置事件格式**。在`chat`中设置`source = "acp"`，读取单个会话的ACP通知`session/update`。这样提供的草稿只能复制，不会打开双向ACP连接。对于`source = "claude"`或`source = "codex"`，程序名称必须与来源相符，文件必须符合GladTerm的[Claude](../src/bin/gladterm-claude.rs)或[Codex](../src/bin/gladterm-codex/events.rs)观察器的格式。这三种格式均省略`prompt`，也都不需要`handle`。启动器仍必须提供事件来源，CLI也必须支持相应协议。

在你具有控制权的本地标签页中，对话可以自动打开。Lua适配器会在应用程序启用括号粘贴时尝试切换。如果视图仍停留在终端，请按**F6**。如果对话为空，请按**F6**检查登录提示、信任请求或CLI错误。只有由GladTerm自动绑定的已安装对话适配器可以请求直接发送。手动附加日志不授予输入权限。

对于固定提示符，GladTerm会检查前台程序、活动窗口、编辑和输入法状态、原始网格中的空提示行及光标位置、提示符下方的空行，以及事件文件和屏幕的版本。如果进入全屏模式、捕获鼠标、遇到换行或无法识别程序，会暂停发送。如果发送钩子改写了文字，请检查并再次确认。GladTerm将括号粘贴和**回车**合并成一次带保护检查的写入。

这些检查无法检测程序同时对屏幕和事件流隐藏的状态。PTY写入和日志更新仍可能分别发生。不要对有隐藏草稿、外观类似普通提示符的批准对话框或多种输入模式的程序进行通用提示符匹配。复杂TUI的新光标和样式检测器仍需使用Rust编写。

## 离线回放

```bash
file=$(mktemp)
printf '%s\n' '{"event":"input"}' '{"event":"length","n":1,"size":5}' '{"event":"ready"}' > "$file"
./gladterm plugin replay length "$file"
rm "$file"
```

该命令读取已安装的对话插件及当前显示钩子，然后以JSON格式输出状态、段落和分组。它跳过`launch`，不打开窗口或PTY连接，也不发送输入。测试文件的最后一行须以换行符结束。

用回放检查消息、工具更新和权限状态。在真实终端中测试前台进程识别、屏幕识别及输入。参见[GUI测试](../native-ui/tests/harness.py)。

### Replay Claude Code and Codex

The [desktop samples](../native-ui/tests/chat_samples/) come from stock Claude Code 2.1.353 and Codex 0.179.0 running under GladTerm on Linux. A loopback test server supplied a simulated request to write a file in a temporary project. The installed CLIs displayed the prompts and permission choices. GladTerm recorded the styled terminal rows and its own projected event stream. No signed-in sessions or production model responses are involved.

Run the offline checks from the repository root with the [desktop build dependencies](../native-ui/README.md) installed. They work without either CLI.

```bash
(cd native-ui && cargo test --release --locked recorded_cli_)
```

The tests distinguish an empty prompt from a real draft containing the exact Codex placeholder. Pressing **Home** can make them look identical. In this case Chat pauses sending and leaves the draft in the terminal. The tests also check that the permission request blocks input and that rejecting it leaves the same interrupted state after reopening Chat.

To capture a new CLI version, first build GladTerm and its desktop client. Run each command separately in a checkout with the indicated CLI on your path.

```bash
native-ui/tests/run.sh native-ui/tests/chat_capture.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/chat_capture.py codex "$(command -v codex)"
```

[The capture script](../native-ui/tests/chat_capture.py) uses a fresh home directory, control socket and X display. It checks that pressing **Enter** in Chat leaves the request pending. It then opens the full terminal, presses **Escape** and checks that no file was created. Each command writes or replaces the JSON sample for that version. Only three rows per state are retained. Row numbers are relative to that strip, uniform divider cells are combined, and event IDs are replaced with local identifiers. Review the saved data for identifying details before adding a sample to `CAPTURES` in [chat.rs](../native-ui/src/chat.rs).

#### Recorded conversations

The [recordings](../native-ui/tests/chat_replay/) are written by hand after the formats of the versions below. Each step holds one hook of Claude Code or one app-server message of Codex, and says when a dialog opens or closes and when the program can take a prompt. The launchers turn the steps into journals, and the desktop compares what Chat shows with what the program showed. For Claude Code it also reads the transcript, as Chat does when `claude` was typed in a shell. A test fails if Chat or **Sessions** looks free while a dialog waits or the program works, or if Chat shows text marked as private.

```bash
cargo test --release --locked replay
(cd native-ui && cargo test --release --locked replay::)
```

After a deliberate change to a launcher, set `GLADTERM_UPDATE_REPLAY=1` for the first command to write the journals again. Review the difference.

#### Orders of arrival

Events and screens reach Chat separately. The desktop tests replay each recording against the captured screens of every CLI version in `CAPTURES` and vary the order without any randomness:

- After every event, Chat meets every screen: the empty prompt, a permission request, a command to approve, a question, a plan, a draft, a draft with the cursor at its start, earlier output, a half drawn prompt, an unknown screen and an ended program. This covers all delays between the two.
- Each event is lost once and repeated once. Replies and results of Claude Code also arrive late, because it does not wait for those hooks.
- Chat reopens after each event.

A test fails if Chat can send into anything but an empty prompt, can send between a request and its dialog, offers an answer that the program did not ask for, or would send a message into another conversation. It also fails if a turn, a reply or the outcome of a call is lost, repeated or out of order. In the recorded order, the status must match the program after every step: ready, working, waiting, interrupted or failed. The checks call the same functions as the window. A failure names the CLI versions and prints the shortest list of events that still shows the problem.

Chat stops and leaves the conversation in Terminal if an event is repeated that must not be, such as a part of a reply, or if the start of a turn or a conversation is lost. The tests accept that only for these events.

To cover a new kind of dialog, add its screen to `screens` in [replay.rs](../native-ui/src/worker/replay.rs) and name it in `dialog_of`. A step can say `answered` when the dialog closed before any event reports it.

To compare versions, stock CLIs ran the same script against a loopback test server in temporary home directories on Linux. No model was paid for. Claude Code sent the same 77 hooks with the same fields in all four versions.

| Recorded behavior | Claude Code 2.1.354–2.1.357 | Codex 0.179.0 |
| --- | --- | --- |
| Replies, calls and failed calls in the order of the program | Yes, even when hooks finish out of order | Yes |
| Messages typed during a turn | Yes | Yes |
| **Esc** during a call or a reply | Yes | Yes. Chat can send again at once. A command that ends during the next turn keeps its place. |
| Approval, rejection, questions | Yes, with the question and answer | Yes. A question blocks sending. Chat shows it only as a [form](agents.md#answer-questions-and-permission-requests-in-chat) while it is open. |
| Plans | Full plan below the call | Checklist and proposed plan |
| Failed requests | Error of the program | Error of the program. Retries stay **Working**. |
| Compaction | Yes | Yes |
| Subagents and background tasks | One line for each result. Stopping a subagent also ends its request. | Start of each agent |
| Pictures and long output | Name of the call. Output stays in the program. | Same |
| Resumed conversation | New messages. Earlier ones only if `claude` was typed in a shell. | New messages |
| `/compact`, `/init` and `/review` | Yes. Local commands such as `/status` stay in the program. | Yes |
| `!` shell commands | Only if `claude` was typed in a shell | Yes |
| Journal rotation and partial records | Yes | Yes |

Claude Code 2.1.353 has only the drafts and approval sample above. Claude Code runs no hook for a call that it refuses before asking, so a managed session leaves out that call. Codex reports `sleep` and calls between agents that Chat leaves out too.

The orders of arrival leave out OpenCode, whose log has one writer, and Antigravity, which has no log. For OpenCode only the recorded order is checked. The recordings do not cover the keys that answer a dialog, a dialog that opens more than a second after its event, or a program that changes its conversation on screen before it reports the change. When `claude` was typed in a shell, only the transcript is replayed. Separate tests check prompts that wrap, or that a resized program has not drawn again. Sending waits in both cases.
