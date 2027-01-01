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

### 回放Claude Code和Codex

[桌面端样本](../native-ui/tests/chat_samples/)来自在Linux上GladTerm中运行的原版Claude Code 2.1.353和Codex 0.179.0。一个回环测试服务器提供了模拟请求，要求在临时项目中写入文件。已安装的CLI显示了提示和权限选项。GladTerm记录了带样式的终端行以及它自己投射出的事件流。过程中不涉及任何已登录的会话或生产环境的模型回复。

安装[桌面端构建依赖](../native-ui/README.md)后，在仓库根目录运行离线检查。没有这两个CLI也能运行。

```bash
(cd native-ui && cargo test --release --locked recorded_cli_)
```

测试会区分空提示符和内容恰好等于Codex占位文字的真实草稿。按**Home**后两者可能看起来完全相同，这时对话会暂停发送，并把草稿留在终端中。测试还会检查权限请求是否阻止输入，以及拒绝该请求后重新打开对话时是否保持同样的中断状态。

要采集新版本的CLI，请先构建GladTerm及其桌面客户端。在`PATH`中有对应CLI的源码目录里分别运行各条命令。

```bash
native-ui/tests/run.sh native-ui/tests/chat_capture.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/chat_capture.py codex "$(command -v codex)"
```

[采集脚本](../native-ui/tests/chat_capture.py)使用全新的主目录、控制套接字和X显示。它会检查在对话中按**回车**后请求是否仍处于待处理状态，然后打开完整终端，按**Escape**，并检查没有创建任何文件。每条命令会写入或替换该版本的JSON样本。每种状态只保留三行。行号相对于这一条带，内容统一的分隔单元格会合并，事件ID会替换为本地标识符。在把样本加入[chat.rs](../native-ui/src/chat.rs)中的`CAPTURES`之前，请检查保存的数据中是否有可识别身份的细节。

#### 与真实程序比较

[agent_replay.py](../native-ui/tests/agent_replay.py)在真实窗口中与原版CLI进行一段对话。模型由一个回环服务器扮演。用它来检查新的CLI版本。

```bash
native-ui/tests/run.sh native-ui/tests/agent_replay.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/agent_replay.py codex "$(command -v codex)"
```

这六轮对话包含一个重复的问题、一次成功和一次失败的读取、一个获得批准的文件和一个被拒绝的文件。测试像屏幕阅读器那样读取对话，并在按**F5**之前和之后，将其与CLI自己的对话日志进行比较：

- 消息和调用的数量与顺序、每条消息的文字，以及每个调用的名称、目标和结果。对话不显示调用的输出，因此测试不比较它。
- 对话中状态和服务状态的每一次变化：就绪、处理中、等待批准和已中断。在模型仍欠一条回复时，两者都不得看起来处于就绪状态。
- 当CLI显示请求时对话是否能够发送，或者在没有请求时是否提供了回答。测试每秒采样数次。请求一出现在屏幕上，它还会带着草稿按**回车**，并运行`gladterm agent message`。两者都不得回答请求或发送草稿。在允许写入文件之前，测试会检查对话是否指明了该文件，并选择仅本次允许的选项。

结果会注明CLI版本。CI使用[固定版本](../tests/agents/package.json)运行该测试。

#### 录制的对话

这些[录制内容](../native-ui/tests/chat_replay/)是按照下列版本的格式手工编写的。每一步包含一个Claude Code钩子或一条Codex app-server消息，并说明对话框何时打开和关闭，以及程序何时可以接收提示。启动器把这些步骤转成日志，桌面端再把对话显示的内容与程序显示的内容进行比较。对于Claude Code，它还会读取记录文件，就像在Shell中输入`claude`时对话所做的那样。如果在对话框等待或程序工作时对话或**会话**看起来处于空闲，或者对话显示了标记为私密的文字，测试就会失败。

```bash
cargo test --release --locked replay
(cd native-ui && cargo test --release --locked replay::)
```

四个Claude Code版本发送了相同的钩子，因此它们共用一组手工编写的录制内容。通过测试并不能说明它们之间的差异。要列出每个程序比较过的事件、消息、调用和状态变化的数量，请在第二条命令后加上`-- --show-output`。

在有意修改启动器之后，为第一条命令设置`GLADTERM_UPDATE_REPLAY=1`以重新写入日志，并检查差异。

#### 到达顺序

事件和屏幕是分别到达对话的。桌面端测试会把每段录制内容与`CAPTURES`中每个CLI版本采集的屏幕一起回放，并在不使用任何随机性的情况下变换顺序：

- 在每个事件之后，对话都会遇到每一种屏幕：空提示符、权限请求、待批准的命令、问题、计划、草稿、光标位于开头的草稿、先前的输出、绘制了一半的提示符、未知屏幕和已结束的程序。这覆盖了两者之间的所有延迟情况。
- 每个事件丢失一次、重复一次。Claude Code的回复和结果还会延迟到达，因为它不等待这些钩子。
- 每个事件之后都重新打开对话。另有一项测试逐字节写入日志，并在每条记录结尾之前和之后截断。记录的一部分从不计入。

如果对话能在空提示符之外的任何情况下发送、能在请求与其对话框之间发送、在Claude Code再次显示空提示符后仍扣住消息、提供了程序没有要求的答复，或会把消息发到另一个对话中，测试就会失败。如果某一轮、某条回复或某次调用的结果丢失、重复或顺序错乱，测试同样失败。在录制的顺序下，每一步之后状态都必须与程序一致：就绪、处理中、等待中、完成、已中断或失败。这些检查调用的函数与窗口所用的相同。失败信息会指出CLI版本，并打印仍能复现问题的最短事件列表。

如果不该重复的事件（例如回复的一部分）被重复，或者某一轮或某个对话的开头丢失，对话会停止，并让对话留在终端中。测试只对这些事件接受这种结果。

要覆盖一种新的对话框，请把它的屏幕加入[replay.rs](../native-ui/src/worker/replay.rs)中的`screens`，并在`dialog_of`中为它命名。如果对话框在任何事件报告之前就已关闭，步骤中可以写`answered`。

为比较不同版本，原版CLI在Linux的临时主目录中对一个回环测试服务器运行了同一脚本。没有为任何模型付费。Claude Code在全部四个版本中发送了相同的77个钩子，字段也相同。

| 录制的行为 | Claude Code 2.1.354–2.1.357 | Codex 0.179.0 |
| --- | --- | --- |
| 回复、调用和失败的调用按程序中的顺序排列 | 是，即使钩子乱序完成 | 是 |
| 在一轮进行中输入的消息 | 是 | 是 |
| 在调用或回复期间按**Esc** | 是 | 是。对话可以立即再次发送。在下一轮期间结束的命令保持其位置。 |
| 批准、拒绝、提问 | 是，包含问题和答案 | 是。提问会阻止发送。仅在提问未结束时，对话以[表单](agents.md#answer-questions-and-permission-requests-in-chat)形式显示。 |
| 计划 | 调用下方显示完整计划 | 清单和建议的计划 |
| 失败的请求 | 程序的错误信息 | 程序的错误信息。重试期间保持**处理中**。 |
| Codex的警告 | — | 回合开始后，Codex每向对话中添加一条警告就显示一行，例如其自动审查作出的拒绝 |
| 压缩上下文 | 是 | 是 |
| 子智能体和后台任务 | 每个结果占一行。停止子智能体也会结束其请求。 | 每个智能体的启动 |
| 图片 | 程序读取或发送过的图片的小预览。你粘贴的图片仅当在Shell中输入`claude`时才显示。 | 调用的名称 |
| 长输出 | 调用的名称。输出留在程序中。 | 相同 |
| 消息和回答中的换行 | 保留，与程序中一致 | 相同 |
| 恢复的对话 | 新消息。仅当在Shell中输入`claude`时才有更早的消息。 | 新消息 |
| `/compact`、`/init`和`/review` | 是。`/context`等命令仅在Shell中输入`claude`时才显示其输出。 | 是 |
| `!`开头的Shell命令 | 仅当在Shell中输入`claude`时 | 是 |
| 日志轮换和不完整的记录 | 是 | 是 |

[长对话测试](../native-ui/tests/long_agents.py)用真实程序和本地测试模型运行。Claude Code 2.1.357和Codex 0.179.0各进行了300轮对话，每三轮中有一轮带有1,000多行输出。测试会滚动到最早的一行、复制、搜索、把一条Claude Code记录切成多段，并在有批准请求等待时重启窗口。

Claude Code 2.1.353只有上面的草稿和批准样本。Claude Code对在询问之前就拒绝的调用不运行任何钩子，因此托管会话中不包含该调用。Codex会报告`sleep`和智能体之间的调用，对话也不包含它们。

到达顺序测试不包括OpenCode（其日志只有一个写入方）和没有日志的Antigravity。对于OpenCode只检查录制的顺序。这些录制内容不涵盖用来答复对话框的按键、在事件之后一秒以上才打开的对话框，也不涵盖先在屏幕上切换对话、之后才报告该变化的程序。当在Shell中输入`claude`时，只回放记录文件。另有单独的测试检查换行的提示符，以及尺寸改变后程序尚未重绘的提示符。这两种情况下发送都会等待。
