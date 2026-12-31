# 对话适配器和钩子

[扩展指南](README.md) · [启动](startup.md)

对话视图结合结构化来源的消息、本地编辑器和适配器提供的状态。原CLI保留自身的认证、工具和对话状态。**适配器**显示事件源、前台程序、发送方式、已加载的钩子及输入暂停的原因。**复制详情**不会复制草稿和消息正文。

| 起点 | GladTerm能够做什么 |
|---|---|
| 在已有Shell内启动的CLI | [Shell快捷方式与前台程序](../agents.md#bash-and-zsh-shortcuts) |
| 新的受管理Claude Code或Codex会话 | 观察原TUI有文档说明的事件，根据各应用的画面检查控制对话消息的提交 |
| 自带JSONL或事件观察器的程序 | 用[Lua](#write-an-adapter)映射记录，也可以声明固定的单行提示符 |
| 已保存的ACP通知日志 | 显示更新并复制草稿 |
| 受信任的ACP stdio服务器 | 启动新的[实时ACP](#live-acp)会话，支持消息、取消和授权请求 |

打开对话视图无法事后为已经运行的进程安装事件源。文件中的事件不能授权任何操作。请用**F6**检查原程序；在ACP模式下查看的是诊断终端。

## 无需模型的第一个适配器

先检查[length.chat.lua](../../plugins/length.chat.lua)。它启动Bash Readline，统计字符数并记录长度。任何输入的行都不会被作为命令执行。

```sh
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

输入`hello`并按回车。查看回复中是否包含粗体数字（**5**）。按**F6**，在原来的提示符下输入几个字符，再返回对话视图。发送应当暂停。在原屏幕上清除该行可恢复发送。要打开另一个本地标签页，按**Ctrl+Shift+X**，选择`length.chat.lua`，再选择**打开对话标签页**。显式指定`--socket`后，本地启动快捷方式会被隐藏。

### 离线重放

保持适配器处于已安装状态。该命令仅使用你的测试文件、已安装的映射和显示钩子。它会输出包含状态、段落和分组的JSON。它绝不会调用`launch`、连接PTY或发送输入。

```sh
file=$(mktemp)
printf '%s\n' '{"event":"input"}' '{"event":"length","n":1,"size":5}' '{"event":"ready"}' > "$file"
./gladterm plugin replay length "$file"
rm "$file"
```

请在最后一行保留换行符。测试增量片段及其后的最终快照、交错的工具事件、尚未处理的审批、被中断的轮次和混合会话ID。重放对话记录无法验证屏幕识别或提交行为。请使用[GUI测试](../../native-ui/tests/harness.py)检查这两项。完成后，可用`./gladterm plugin remove length.chat.lua`移除安装的示例。

## 编写适配器

按[插件命名规则](README.md#installation-and-recovery)为文件命名`NAME.chat.lua`。`claude`和`codex`保留给内置的对应身份。指定非空白单行的`chat.title`，长度不超过48个字符；并指定`chat.program`，即不超过128字节的可执行文件基本名称。后者也应遵循相同的命名规则。

以下示例假定**你自己的**程序已经实现`--events PATH`，并输出示例所展示的来源字段。请根据该程序的实际API修改可执行文件和映射。[length示例](../../plugins/length.chat.lua)可独立运行。

```lua
chat = {title = "My agent", program = "my-agent"}

function launch(ctx)
    return {argv = {"my-agent", "--events", ctx.events}}
end

function handle(row)
    if row.kind == "answer" then
        return {type = "message", session = row.session, id = row.id, text = row.body}
    end
    if row.kind == "heartbeat" then return {type = "skip"} end
    error("Unknown event. Check the original program and update this mapping.")
end
```

使用`./gladterm plugin install /path/to/NAME.chat.lua`安装，并运行`./gladterm run NAME`。[启动接口约定](../chat-adapters.md#minimal-interface)包括`ctx.cwd`、`ctx.args`、`ctx.events`和`ctx.plugin_dir`。映射器在自身独立的[受限Lua](README.md#lua-environment-and-trust)状态中运行，每次调用接收**一条来源记录**。按**F5**重新加载映射，并从第一行重放文件。启动方式或上游观察器发生变化时，请使用新会话。自动进入对话视图要求你拥有本地标签页的控制权；Lua TUI还可等待括号粘贴模式就绪。视图始终为空时，请在终端网格上检查启动或登录情况。

### 语义事件

每条记录返回一个扁平表。包含`type`和非空字符串`session`。每个文件仅保存一个会话。请使用非空字符串作为ID。除消息文本以外，各值都必须是非空白的单行内容，长度不超过256个字符，且不含控制字符或方向覆盖字符。唯一的例外是对于已知无关的记录可返回`{type = "skip"}`。保留事件顺序，确保ID稳定不变，并在遇到未知状态时停止处理。Rust事件生产者可以直接序列化[Record和Event](../../native-ui/plugin-api/src/harness.rs)，再使用`function handle(row) return row end`。

| `type` | 其他字段 | 含义 |
|---|---|---|
| `submitted` | 可选的`text` | 应用观察到用户提交消息。最好只发出一个标记，以便发送消息的标签页补充其本地副本。 |
| `message.delta` | `id`、`text` | 为该助手消息追加一个片段。 |
| `message.end` | `id` | 结束现有的流式消息，并保留所有已累积的文本。 |
| `message` | `id`、`text` | 完整快照，替换之前的所有增量片段。可代替`message.end`使用。 |
| `tool` | `id`、`name`、`phase` | 根据ID更新一张工具卡片。例如`pending`、`in_progress`、`completed`和`failed`。 |
| `permission` | `id` | 添加一条尚未处理的授权请求。 |
| `resolved` | `id` | 仅将对应请求标为已处理。 |
| `idle`、`busy`、`failed`、`interrupted` | 无 | 显式报告程序状态。只有处于空闲且没有待处理的授权请求时，才可允许提交消息。 |

Lua适配器的源日志最多1MiB。Lua结果最多256KiB，累计映射数据最多4MiB。除每次调用的Lua限制外，映射还会在每条记录前检查已用时间，包括被跳过的记录。首批处理可用1秒，后续每批可用350毫秒。请在事件生产端限制日志大小。只保存必要字段，不要保存用户消息、工具参数、认证数据和私有推理内容。即使映射器丢弃某个字段，源日志仍然是明文。

### 选择输入策略

1. **仅草稿**。自定义映射器的默认策略。回车插入换行。请复制草稿，按**F6**，核对目标并手动粘贴。对于全屏TUI、隐藏输入或含义不明确的提示符，建议采用此策略。
2. **精确单行提示符**。对于简单的单行编辑器，可在文件作用域中添加`chat.prompt = "Text> "`。使用1–128个可打印ASCII字节，其中至少包含一个非空格字符，并包含末尾的空格。只在实际收到消息时发出`submitted`，只在就绪时发出`idle`。主机要求单行可打印文本不超过64KiB、前台进程正确、可见的提示符为空且光标位置正确、下方各行空白、网格为最新的主屏幕、处于括号粘贴模式、没有鼠标捕获或待审批请求、输入状态稳定，以及事件和屏幕的版本一致。确认后会执行一次受保护的括号粘贴并按回车。主机绝不会因为缺少确认而重试。请先核查原程序。此策略无法检测隐藏的草稿，也无法使事件文件与PTY具备原子性。复杂的屏幕检测仍需要Rust。
3. **内置事件源**。指定`chat.source`时省略`handle`和`prompt`。`"acp"`读取一个会话已有的`session/update`通知，支持复制草稿。`"claude"`或`"codex"`需要匹配的`program`以及实际的[Claude](../../src/bin/gladterm-claude.rs)或[Codex](../../src/bin/gladterm-codex/events.rs)观察器格式。启动器仍必须提供该数据。手动绑定文件不能授予直接发送权限。

### 使用原生TUI的OpenCode

[Lua启动器和映射器](../../plugins/opencode.chat.lua)通过[OpenCode服务器插件](../../plugins/opencode/index.js)观察单个会话。请核查这两个文件。假设`config`指向桌面端的[配置根目录](README.md#installation-and-recovery)，且目标位置是新的，请运行以下命令。

```sh
./gladterm plugin install plugins/opencode.chat.lua
mkdir -p "${config:?}/plugins/opencode"
cp -i plugins/opencode/index.js "$config/plugins/opencode/"
./gladterm run opencode
```

启动器为该进程设置`OPENCODE_CONFIG_CONTENT`，并启动私有的独立会话。在OpenCode内部切换会话时，对话视图仍绑定于原会话。复制草稿并按**F6**，在OpenCode内粘贴、检查并提交。在那里处理授权请求。要删除扩展，请用插件命令移除`opencode.chat.lua`，再删除已安装的配套`index.js`。[集成示例](../../tests/opencode_live.py)

## 受管理的Claude Code和Codex

使用`./gladterm claude`或`./gladterm codex`。在本地标签页中，悬停在加号（**+**）上[选择目标位置](../guide/workspace.md#launch-a-tab-or-split)，然后点击**Claude Code**或**Codex**。快捷键**Ctrl+Shift+A**和**Ctrl+Shift+D**分别在新标签页启动这些智能体。这些启动方式会基于来源标签页的当前目录创建独立的PTY。要明确指定目录，可在命令行传入`--cd DIR`。服务必须能在自己的PATH中找到原CLI。请在原界面中完成设置、信任和登录。主机识别出已经就绪的空提示符后，对话视图可自动打开。

- **Claude Code**使用每个会话独立的临时`--settings`命令钩子。要获得助手内容，需要`MessageDisplay`以及运行钩子的权限。[观察器](../../src/bin/gladterm-claude.rs)写入选定事件，跳过子智能体记录。`UserPromptSubmit`标记表示程序已经接收消息，并不表明模型已经完成处理。对话视图会将[命令](../agents.md#native-commands-in-chat)转发给原CLI，并在需要交互式选择时显示终端。请在[对话中的表单](../agents.md#answer-questions-and-permission-requests-in-chat)或原程序中回答问题和权限请求。也可以在对话中[停止当前轮次](../agents.md#stop-a-turn-or-change-the-mode-in-chat)。
- **Codex**使用每个会话独立的私有app-server和观察器。原可执行文件必须支持`app-server --listen`和`--remote`使用的Unix套接字。[适配器](../../native-ui/src/worker/adapters.rs)追踪一段主对话。切换对话、连接断开或意外的事件次序都可能中断对话视图的同步显示。对话发生变化时，请新开一个受管理的会话。区分占位文本和实际草稿时，可能需要淡色样式信息，而旧服务可能缺少此信息。
- **提交**需要事件源已就绪、前台身份正确，并满足针对各应用实时网格、光标、样式及括号粘贴模式的检查。普通消息按**回车**或点击**发送**发送，按**Shift+Enter**换行。最多可使用64KiB。对话视图会先移除末尾换行和不可见字符，但保留表情符号和图标字体符号。主机在写入之前再次检查冲突。对话视图绝不会自行答复批准请求。请在它的表单或原TUI中决定。更改版本、主题或模式可能暂停发送。
- **草稿冲突**。如果主机能够读取一行可见文本，且光标在行尾，**终端里有草稿**会提供**添加到对话**选项。它会先在本地追加可见的文本，再请求在核实过的终端中按一次**Ctrl+U**。如果原内容仍未清除，发送前请用**在终端编辑**检查并清除。多行或折叠的文本、附件及隐藏的值可能无法重建。
- **生命周期**。使用`--detach`取得ID，再通过`./gladterm attach ID`连接。

[Claude GUI测试](../../native-ui/tests/claude_chat.py) · [Codex GUI测试](../../native-ui/tests/codex_chat.py) · [屏幕检查](../../native-ui/src/chat.rs)

## 对话钩子

将受信任、采用UTF-8编码的Lua文件直接安装到桌面端配置根目录中的`chat-hooks/`下。它们按文件名排序执行，每个活动对话视图的每个脚本拥有一个Lua状态。前一个脚本的输出会成为下一个脚本的输入。要试用示例，请检查[隐私钩子](../../plugins/chat-hooks/10-privacy.lua)和[语言钩子](../../plugins/chat-hooks/20-language.lua)，然后将它们复制过去。

```sh
case "$XDG_CONFIG_HOME" in
  /*) config="$XDG_CONFIG_HOME/gladterm" ;;
  *)  config="$HOME/.config/gladterm" ;;
esac
mkdir -p "$config/chat-hooks"
cp -i plugins/chat-hooks/10-privacy.lua plugins/chat-hooks/20-language.lua "$config/chat-hooks/"
```

在每个受管理的对话视图中按**F5**。包含`private@example.com`的待发送草稿会改为显示`[email]`。包含汉字的草稿会增加要求用中文回复的指示。请检查并确认修改后的文本。`PRIVATE:`会阻止草稿发送。这些示例仅替换一个指定地址，并采用粗略的字符识别规则。要禁用它们，请将已安装的文件移出目录并重新加载。

```lua
function handle(event)
    if event.harness ~= "length" then return {} end
    if event.kind == "before_prompt_send" and event.text:find("PRIVATE:") then
        return {block = "Remove private details and send again."}
    end
    if event.kind == "before_message_display" and event.complete then
        return {text = "**Result**\n" .. event.text}
    end
    return {}
end
```

| `event.kind` | 内容和触发时机 |
|---|---|
| `before_prompt_send` | `text`是提交的草稿。`initial = false`，`complete = true`。原生命令和请求终端建议的操作也经过这一钩子。改写不得引入新的命令前缀（`!`或`/`）。其他改写会显示新草稿供你检查。下次发送会重新运行整个处理链，因此要避免重复添加前缀。仅草稿的对话视图没有发送操作。 |
| `before_message_display` | `text`是发生更改的助手消息的累积正文，每批在Markdown排版之前调用一次。`initial`标记首次读取，`complete`标记消息已结束。重新加载会再次处理历史记录。 |

`event.harness`的值表示是哪个智能体：

- 在`claude`、`codex`、`opencode`、`agy`（Antigravity）这些程序的内置对话中，就是该名称
- 对话适配器则是去掉`.chat.lua`的文件名
- [实时ACP](#live-acp)则是启动时指定的NAME，例如`claude-agent-acp`。从**+**菜单启动时是该条目的ID，内置条目的ID即可执行文件名。

不同模式中的相同名称共用钩子：OpenCode在终端中和通过ACP时都是`opencode`。用于保护隐私文本的钩子根本不应检查`event.harness`，因为名称列表会漏掉你以后添加的每一个智能体。

返回`{}`保留文本，返回`{text = "..."}`替换文本（最多64KiB），或返回`{block = "reason"}`停止处理。未知的键会导致失败。发送错误时保留草稿。如果显示错误，请按F6检查原屏幕。钩子可以看到收到和发出的文本，但不能改变工具、权限或发送检查。屏幕内容、原始事件文件和早期流式文本片段仍可能包含隐私内容。[钩子实现](../../native-ui/src/worker/hooks.rs)

## 实时ACP

在本地标签页中，悬停在加号（**+**）上，右键点击**OpenCode**并选择**OpenCode ACP**。也可以在命令面板中查找**新建OpenCode**，或运行`gladterm cli chat opencode`。选中[状态栏](../agents.md#reading-live-acp-status)可查看报告的模型、推理强度、上下文、用量和活动情况。智能体提供的值仅供参考，不能授权工具。

本地ACP v1 stdio连接会启动一个新的智能体会话。在此模式下按**F6**会显示只读诊断终端。智能体通过标准流通信，在此会话中没有交互式TUI。请单独安装所选程序并完成登录认证。支持哪些账号、模型和计费方式由各程序决定。

| 命令 | 所需的可执行文件 |
|---|---|
| `./gladterm run opencode --acp` | `opencode acp` |
| `./gladterm run claude --acp` | `claude-agent-acp` |
| `./gladterm run codex --acp` | `codex-acp` |
| `./gladterm run my-agent --acp -- --stdio` | 接受这些参数且受信任的`my-agent` |

启动器会搜索调用方PATH中的绝对路径条目。子进程继承服务的环境。可按需使用`--cd DIR`或`--detach`。本地ACP不能通过`--socket`转发连接。请仅运行受信任、具有适当项目权限的智能体。

- 回车发送一条非空白文本消息，最多64KiB。Shift+Enter插入换行。一次只能运行一个轮次。**停止**请求取消当前轮次，同时取消尚未处理的授权请求。请等待智能体结束该轮次。
- 选择**仅允许一次**或**拒绝**之前，请核查当前完整的授权请求、命令及目录。批准需要明确的单次授权选项及清晰的详细信息。拒绝时如有单次拒绝选项便使用该选项，否则进行取消。智能体可能已拥有一些权限。重放日志无法批准任何操作。
- **F5**重新构建视图和钩子。`./gladterm attach ID`可重新连接运行中的智能体。私有辅助程序套接字信任以同一用户身份运行的进程。事件文件可能包含助手输出、工具种类、ID、状态、错误，以及每次调用的一行简短记录（例如命令或路径）。[受管理的日志](../agents.md#long-conversations-and-search)在轮次之间轮换。如果某个轮次用尽日志空间，请在启动另一会话前检查工作。
- [辅助程序](../../src/bin/gladterm-acp/main.rs)将协议行限制为8MiB，待处理授权请求限制为16条。如果显示某个授权请求需要超过44,000个字符，该请求就无法获批。启动超时为90秒。如果取消请求在12秒内未得到确认，连接就会关闭。继续前请检查项目状态。
- 如果智能体支持，可使用`--resume ID`继续[已保存的对话](../agents.md#continuing-a-saved-acp-conversation)。交互式ACP登录、图片、模型选择，以及向客户端发出的文件或终端请求不在此实现的范围内。见[协议测试](../../tests/test_acp.py)和[OpenCode集成](../../tests/opencode_acp.py)。
