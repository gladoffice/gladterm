# 在终端里阅读应用事件

平时从 Shell 运行原版程序，按 F6 查看当前画面和本地草稿。想读实时事件，可以通过 GladTerm 启动 Codex、Claude Code 或[自己的 Lua 适配器](worker.md#编写启动适配器)，也可以自行绑定事件文件。两种视图共用当前标签的草稿。程序识别本身不读取事件文件。

例如在 GladTerm 的 Bash 里设 `alias cc=claude`，运行 `cc` 后按 F6，默认按前台进程识别 Claude Code，显示 **Local draft**，回车换行，可以复制草稿。包装脚本或 tmux 可能只暴露外层进程。想用短命令在当前目录启动完整 Chat，可以另设 `alias gclaude='gladterm claude'`，在任意 Shell 里运行 `gclaude` 会另开 GladTerm 窗口。已经运行的 Claude 不会获得这些启动钩子。

**在同一窗口使用两种 Chat**　运行 `gladterm open`。点击左上角图标，选择 **New Claude Code** 或 **New Codex**，分别对应 **Ctrl+Shift+A** 和 **Ctrl+Shift+D**。按 **Ctrl+PageUp** 切回原来的标签。快捷入口只在本地启动，显式指定 `--socket` 时隐藏。

每次打开一个新 PTY，沿用来源标签的启动目录。Shell 中后来执行的 `cd` 不会改变该目录。已有进程、聊天记录和草稿都留在原标签，不会给已经运行的程序补装观察钩子。要精确指定目录，用下方的 `--cd`。新窗口可以接回已有托管会话。升级程序文件不会更新正在运行的后台或会话。

| [Claude Code 和两个 Lua 脚本](images/native-chat-claude.png) | [Codex 多轮对话](images/native-chat-codex.png) |
| --- | --- |
| ![中文回复要求和邮箱替换](images/native-chat-claude.png) | ![原版 Codex 的独立消息区、输入框和状态栏](images/native-chat-codex.png) |

截图使用原版 Claude Code 2.1.347、Codex 0.177.4 和本机固定流式回复。输入框接入[发送和显示 Hook](worker.md#给内置-chat-添加-lua-hook)后，改写过的文字需要再次确认。

**阅读和写作**　向上滚动看较早的回复时，点消息区顶端的 **↓ Latest** 回到最新回复，窄窗格里只显示 **↓**。在输入框用 **Shift+Enter** 换行，输入框会跟随文字折行增高，长草稿可以在框内滚动。编辑草稿不会改变原 PTY 的行列数。发送暂停时，先看输入框旁的原因，再按 **F6** 查看原程序或诊断。

### 原屏和 Chat 同时有草稿

当 Claude Code 或 Codex 的原输入框已有文字时，Chat 暂停发送。若光标位于可识别的单行输入末尾，顶栏显示 **Draft in Terminal**，输入框上方会出现原文预览。[查看导入前的界面](images/chat-conflict.png) · [查看导入后的界面](images/chat-import.png)

1. 想在 Chat 里合并两份文字，点 **Add to Chat**。它把可见原文另起一行追加在草稿末尾，保留已有文字和原输入框，不使用剪贴板。Chat 已有相同的一整行时不会重复添加。
2. 点 **Edit in Terminal** 回原屏。可以在这里继续编辑。要从 Chat 发送，先核对两份草稿，自行清空原输入框，再按 **F6** 回 Chat。
3. 确认发送按钮已亮起，检查草稿后再按 **Enter**。切换视图和导入都不会提交消息。关窗前先保存仍需要的 Chat 草稿。

光标不在末尾、内容跨行、有样式或折叠粘贴时，画面可能无法还原完整输入。此时请按 F6 在原程序中处理。预览只能反映当前可见文字，不能还原附件或隐藏的粘贴内容。

两个内置适配器都用 Rust 检查[提示行和发送条件](../native-ui/src/chat.rs)。前台进程、事件状态、光标、文字样式和粘贴模式共同决定是否允许发送。仅看到提示符不足以分辨权限页和普通消息，主题、版本和显示模式也会影响判断。Lua 适配器可以提供事件卡片、草稿和复核条件，尚不能注册整套 Chat 识别和直接发送逻辑。

### 在 GladTerm 里开发 GladTerm

用 `scripts/install.sh` 安装后，`~/.local/bin/gladterm` 指向 `~/.local/lib/gladterm/` 下的独立副本。在仓库里运行 `./gladterm` 使用开发构建。重新编译不改变已安装的文件。两者默认连接同一个服务，所以试验后台改动时请使用下方的独立 socket。测试程序和启动器都要用 `./gladterm`。

关闭窗口后原 PTY 仍在，可以用 `gladterm list` 查找，再用 `gladterm attach ID` 连接。若要在原版 Codex 进程退出后继续保存过的对话，在同一用户、同一项目目录运行 `gladterm open -- codex resume`，或在末尾带上明确的会话 ID。[Codex 自己管理对话历史](https://learn.chatgpt.com/docs/codex/cli)。这条路径是普通终端，环境、未发送的草稿和进程内状态需要单独处理。请先让原会话完成工作，避免两个客户端同时修改同一个项目。

### 保留旧后台时试用新版

若 `gladterm list` 还有需要保留的会话，可在同一台 Linux 机器另开两个 Shell。第一个 Shell 启动独立的临时服务。

```bash
d=$(mktemp -d)
echo "$d/control"
gladterm --socket "$d/control" serve
```

第二个 Shell 把下面的路径换成刚才打印的绝对路径。在需要的项目目录中运行，确认能看到本机的程序和事件文件。

```bash
gladterm --socket /tmp/实际目录/control codex --cd "$PWD"
```

可以把 `codex` 换为 `claude`。确认临时会话里的任务都已保存后，在第一个 Shell 按 Ctrl+C 退出该服务。正常使用时，等原后台所有会话都不再需要并关闭后，运行 `gladterm stop`，再运行 `gladterm open` 自动启用新版。已有 PTY 不会移到另一个后台。

## 一键启动 Codex

在 Linux 上[构建后台和 GPUI](../native-ui/README.md#构建和运行)。确保后台的 PATH 能找到原版 `codex`，并确认 `codex app-server --help` 和 `codex --help` 支持 Unix 套接字上的 `--listen` 和 `--remote`。实测版本为 0.177.4。先在一个终端运行 `./gladterm serve`，已有同版本后台时跳过。再在另一个终端运行以下命令之一。

```bash
./gladterm codex                 # 在调用端当前工作目录启动
./gladterm codex --cd ~/项目     # 指定项目目录
```

1. 在原版 Codex 完成登录和信任确认。识别到空提示后自动进入 Chat，按 **Enter** 或点 **Send** 提交普通消息，**Shift+Enter** 换行。点 **Quote** 引用回复。按 **F6** 回原屏操作命令、授权或取消。
2. 关窗后可运行 `./gladterm` 从列表接回，或用 `./gladterm attach ID`。也可在启动命令后加 `--detach`，只打印 ID。重新以控制者身份打开时，F6 仍能读到该会话的回复。原程序里还没提交的字留在原程序，本地 Draft 不随关窗保存。
3. 要清除本次事件记录，先确认程序里的工作已保存，用 `./gladterm list` 找到编号，执行 `./gladterm close ID`。这会结束整个会话。只想退出阅读视图按 F6。

**保存范围**　此启动方式为每个 PTY 创建独立的本机 app-server。控制套接字旁的私有目录（0700）内有 `app.sock` 和明文 `events.jsonl`（0600）。记录助手正文、状态、类型及关联编号，不直接记录提问正文、命令输出或审批内容。回复仍可能复述敏感信息。关闭 Reader、禁用插件或分离窗口后仍会记录。单会话达到 1 MiB 时停止跟随，原屏可继续用。关闭会话或正常停止后台会回收目录，强制杀死后台可能留下文件。Codex 本身的历史和设置由它自己管理。

**发送条件**　新版观察端报告已就绪或上一轮成功结束，且没有待处理的审批。默认 Alacritty 后台保留了淡色属性（SGR 2），用于区分灰色占位符和把相同文字输入后按 Home 的真实草稿。还会检查备用屏、单行布局、括号粘贴、前台程序、画面和事件版本。旧后台及实验性 Ghostty 路径缺少这个属性时，请在原屏操作。提交后等待原程序的轮次事件，若未收到先按 F6 查看，客户端不会重发。

**输入暂停时**　按 F6 看原版输入框。若有草稿或审批，先在原屏处理。若输入框为空且提示检查 `gladtermd`，升级后仍在运行的旧后台可能丢失了占位符样式。先用 `gladterm list` 检查会话，按[保留旧后台时试用新版](#保留旧后台时试用新版)操作。F5 只重载视图，无法替换后台。设置 `NO_COLOR=1` 时允许默认背景的空白行被压缩，仍要求占位符有淡色属性。

**范围限制**　只对这样新开的本机会话自动绑定。普通 `./gladterm open -- codex` 不启动观察端，也不能事后补接实时事件。只读 `--watch` 不自动绑定。SSH 控制端不能直接读取服务端文件。每个会话跟随一个主对话，订阅前已经发出的增量可能缺失。

[窗口测试](../native-ui/tests/codex_chat.py)在临时 HOME 通过本机固定响应验证一键启动、连续多行发送、Lua 拦截与重载、原屏草稿保护和切回 Shell。曾偶发首条消息未发出。欢迎动画在输入框出现后仍会改变画面版本，首次连接现在会等画面版本稳定至少 180 毫秒再启用 Send。若刚好在提交时重绘，后台仍会拒绝写入。检查草稿和原屏后可再次发送，客户端不会自动重试。

**切换对话**　执行 `/new` 时可能还会看到上一轮卡片。检测到另一个主对话开始活动后，读取事件会提示 Conversation changed 并暂停输入。点击原屏即可继续操作。想让新对话也有实时卡片，请另开 `./gladterm codex`。

[Rust 启动器](../src/bin/gladterm-codex)通过独立的本地连接使用 [Codex app-server 协议](https://developers.openai.com/codex/app-server/)。观察端只核验线程、订阅和筛选事件，不创建轮次或答复审批。连接本身具备更高权限。只在[隔离的本地模型](../research/codex-live/README.md)上验证过问答和窗口重连，云账号、真实工具审批及不同版本仍需验证。

## 一键启动 Claude Code

在 Linux 上[构建并启动本地后台](../native-ui/README.md#构建和运行)。确保后台的 PATH 能找到 `claude`。在另一个终端运行 `./gladterm claude`，默认使用调用端当前工作目录。也可以指定项目，或先在后台启动再接回。

```bash
./gladterm claude --cd ~/项目
# 或分离启动
sid=$(./gladterm claude --cd ~/项目 --detach)
./gladterm attach "$sid"
```

1. 在原版 CLI 里完成主题、登录和信任确认。识别到空提示行后，本地控制窗口自动进入 Chat。**F6** 在 Chat 和同一进程的原屏之间切换。直接在普通 Shell 里运行 `claude` 不会加载这些钩子。
2. 点击 **Send** 或按 **Enter** 提交普通消息，**Shift+Enter** 换行。**Quote** 引用回复或选区，**Copy code** 复制代码。**Ctrl+Shift+E** 收起或展开输入框。审批、取消、以 `/` 或 `!` 开头的命令都回原屏操作。
3. 关闭窗口后可从会话列表或用 `./gladterm attach ID` 接回。本机控制窗口自动选择 Session events。要结束会话并清理临时设置和事件文件，用 `./gladterm list` 确认编号后运行 `./gladterm close ID`。普通 `./gladterm open -- claude` 不加 GladTerm 钩子。

**显示和发送边界**　Claude Code 与 Codex 使用同一个 GPUI 消息列表、编辑器和状态区。消息来自各自的会话事件。支持标题、加粗、列表、引用、行内代码、代码高亮和简单表格，保留未识别的源码，不执行 HTML。状态区根据各自的提示行特征提取下方最多五行，过长会截断，完整内容以 F6 原屏为准。无法保证所有版本、主题和提示样式都匹配。

Claude 直接发送要求钩子处于空闲状态，前台是原版程序，实时原屏匹配空提示且开启括号粘贴。原屏有字时请按 F6 检查。发送前核对事件文件，后台再次核对画面版本和程序。使用一次括号粘贴加回车，拒绝超出 8 KiB、尾随换行或包含控制字符的草稿。收到 `UserPromptSubmit` 后才清空未改动的草稿，这仅表示程序收到提交，不能证明模型已经处理。若停在等待状态，请先按 F6 检查，避免重复发送。实时收到权限请求会暂停输入并显示原屏，点击后再由你决定。终端无法保证在写入和程序读取之间界面绝不会改变。

**数据与权限**　[Rust 启动器](../src/bin/gladterm-claude.rs)通过 [`--settings`](https://code.claude.com/docs/en/cli-reference) 加载本次会话的命令钩子。不会改写个人或项目配置。每次钩子调用只写筛选后的 JSONL，不向 Claude Code 返回内容或审批决定。记录包含提交标记、助手回复、工具名、阶段、批次和会话编号。当前标签在内存保留最近 32 条从 Chat 送出的提问用于回显。原屏提交的提问或重连前的提问只显示占位文字。长对话只展示最近一部分，完整原屏可按 F6 查看。带 `agent_id` 的子代理事件会跳过。不会复制用户提问字段、工具参数、执行结果和审批详情，助手文字本身仍可能包含这些信息。

**保存范围**　控制套接字旁的私有目录（0700）内有 `settings.json` 和明文 `events.jsonl`（0600）。关闭窗口、关闭阅读视图或禁用插件都不会停止上游钩子。每个会话的日志上限为 1 MiB，超限或记录无法解析时停止跟随，可继续操作原屏。正常停止后台也会清理，后台被强制终止可能留下文件。事件文件不会随 SSH 自动传输。若同一窗口内换了会话编号，Reader 会拒绝混合记录，请另开 `./gladterm claude`。

**验证范围**　[隔离测试](../research/claude-live/README.md)使用原版 2.1.346 验证了首次运行主题页、启动事件、用户钩子共存、并行项目和重新连接。另用[原生窗口测试](../native-ui/tests/claude_chat.py)在临时 HOME 启动原版 2.1.347，将模型请求指向本机固定响应，验证多行提交、两轮回复、选区复制和引用、原屏草稿保护和模拟权限事件。尚未用已登录账号验证云端对话或真实审批。读取正文依赖 [2.1.152 新增的 MessageDisplay](https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md#21152)，还要允许执行会话钩子。版本号本身不足以判断 Chat 是否可用。

在仓库根目录运行窗口测试，需要 Xvfb、xdotool、xclip 和可独立执行的 Claude Code。

```bash
GLADTERM_CLAUDE="$(command -v claude)" native-ui/tests/run.sh native-ui/tests/claude_chat.py
```

## 在原版应用里交接草稿

以下手动复核流程适用于普通 Shell 启动的原程序或手动绑定事件的 Reader。上面的托管 Chat 在发送条件满足时直接提交。

用同一版本的 GladTerm 后台和客户端。进入 Bash 后运行 `codex`，等原版提示出现，按 F6。也可以直接 `./gladterm open -- codex`。确认插件面板里选中了 [Match foreground app](images/native-prompt-plugins.png)。按 F5 可重新识别。

| 在独立草稿里编辑 | 回到原屏复核 | 原版 Codex 继续编辑 |
|---|---|---|
| [![本地中英文草稿](images/native-prompt-codex.png)](images/native-prompt-codex.png) | [![原屏复核](images/native-prompt-review.png)](images/native-prompt-review.png) | [![粘贴后手动补写](images/native-prompt-grid.png)](images/native-prompt-grid.png) |

1. 在本地草稿输入、引用或粘贴。这里的回车只换行。Codex 欢迎页会收起匹配到的字符画，保留目录、提示行和警告。草稿不镜像原输入框。切换标签、回到原屏和重新加载插件都保留这份本地文字。
2. **Review paste** 只在匹配到测试过的 Codex 空提示时出现。要求备用屏、括号粘贴开启、位于最新画面，光标在第 3 列且该行文本为 `› Ask Codex to do anything`。可复核 8 KiB 内含换行的文本，拒绝尾随换行、控制字符和不可见分隔符。原有通用 Reader 的单行限制保留。
3. 核对原版程序、输入框和待粘贴的完整内容。顶部预览可以滚动。点 **Paste once** 只发一次括号粘贴，不附加回车，不自动提交。画面发生变化将取消复核，F6 重回 Reader 检查。测试中有一次启动动画使复核失效。后台在接受交接时重新核对屏幕版本、前台进程组和可执行文件名。[进程替换测试](../tests/test_daemon.py)在 Python 无重绘地 exec 成 cat、PID 保持不变时拒绝了旧目标。
4. 输入框有文字、不同语言或版本、未识别的提示和普通 Shell 启动的 Claude Code 本地草稿只提供 **Copy draft**。由用户按 F6 回原屏决定是否粘贴。Claude 主题选择等明确只读界面不显示草稿。审批、取消和发送均由原程序处理。

**边界**　应用名称和可见提示只用于选择界面。终端无法验证未显示的草稿或权限弹框。遮挡、外观相同的文本、同名进程替换和后台接受后、实际读取前的状态变化都可能无法识别。不要在未核对原输入框的情况下粘贴。当前进程组名按 [Linux 前台匹配规则](worker.md#按前台程序选择适配器)获取。通过 SSH 启动的外壳、tmux 或包装器可能只匹配到外层。

[离线窗口用例](../research/codex-live/draft.py)在隔离环境中用 Bash 启动原版 Codex CLI 0.177.4，验证两行中英文进入原输入框，随后继续追加文字，再尝试第二份草稿时只能复制。没有向模型发出请求。这里没有验证登录后 Claude Code 的对话编辑，也没有实现任意 TUI 的双向草稿同步。

## 绑定只读事件文件

**使用方法**　在 Linux 控制端运行 `./gladterm attach 1 --events /绝对路径/会话.jsonl`，将 1 换成实际会话号。也可以在 `open` 时指定文件。按 F6 查看实时卡片，Copy 复制正文，F5 重读文件，F6 回到同一个 PTY 继续输入。Ctrl+Shift+P 可在 Session events、Rust Lens 和其他插件间切换。想先体验效果可以试[不依赖模型的 Lua 例子](worker.md#用-lua-接自己的事件文件)。

**先选事件来源**　显式传入 `--events` 时，Reader 只读你指定的文件。它不会扫描本机历史、自动接管正在运行的应用或启动模型。一个文件对应一个来源和会话。编号只能用于发现会话混用，无法证明文件可信或与当前 PTY 对应。即使连接远端后台，文件也由本地窗口读取，不能直接指定远端路径。

| 来源 | 需要的文件 | 这次验证到哪里 |
|---|---|---|
| Codex | `gladterm codex` 自动绑定，或手动指定[实验观察端](../research/codex-live/observe.js)启用正文的 JSONL | 原版 TUI 与观察端共用 app-server，本地真实问答、复制、重载、引用和原屏复核 |
| Claude Code | `gladterm claude` 自动绑定，或手动指定[实验监听端](../research/claude-live/listen.py)的文件 | 原版离线 [SessionStart](images/native-events-claude.png)。对话增量、空末批和权限提示用测试数据验证 |
| ACP | 每行一条 JSON-RPC `session/update` 通知 | 独立实验客户端完成真实本地问答，GPUI [回放文本通知](images/native-events-acp.png)。没有接管已有 CLI |
| 自定义 | `gladterm run NAME` 自动绑定，或每行一个 JSON 对象并传 `--events FILE --plugin FILE` | [Lua 任务卡](../plugins/tasks.lua) 实时更新，切换标签无串读。Rust 进程接口见 [Request::Events](../native-ui/plugin-api/src/lib.rs) |

| 原版 Codex CLI 0.177.4 | 同一 PTY 的 GPUI Reader |
|---|---|
| [![Codex 原屏](images/native-events-codex-grid.png)](images/native-events-codex-grid.png) | [![Codex 回复](images/native-events-codex.png)](images/native-events-codex.png) |

**实测环境**　Ubuntu x86-64，Alacritty 引擎，GPUI，独立 Xvfb 和 Mesa 软件渲染。Codex 和 ACP 用本机 Qwen3 0.6B 做固定的无敏感内容问答。未使用订阅、云推理、个人项目或真实工具授权。原屏的模型元数据及沙箱警告见[隔离条件](../research/codex-live/README.md)。

## 工具调用卡片

在事件视图中按 F6 可随时回原屏。点卡片标题可折叠详情。两张以上任务卡时，顶部显示数量，**Collapse finished** 只收起标为 Finished 的卡片。**Expand finished** 恢复已结束的详情。Failed 和 Check 计入待检查数量。所有统计都只描述收到的记录，历史记录不能证明当前仍有权限请求。

| 来源 | 卡片怎样更新 | 需要注意 |
|---|---|---|
| Codex | 同轮内按 `itemId` 更新命令、文件变更、MCP 和搜索。后接入时允许直接看到结束记录。新轮次使用新卡片 | Started 和 Finished 来自项目中观察端转发的开始与结束事件。观察端没有提供命令退出码，Finished 只表示收到结束事件 |
| Claude Code | 每条钩子独立显示。PreToolUse 显示 Pending，PostToolUse 显示 Finished，PostToolUseFailure 显示 Failed | 本项目的钩子只保留工具名称和阶段，因此同名记录不会配对。PermissionRequest 和 PermissionDenied 都标为 Check，详情保留原始阶段 |
| ACP | 按 `toolCallId` 更新标题和状态，增量没带标题时保留先前的标题 | 只展示标题和阶段，未知状态显示 Unknown 并在详情保留原值 |

展开后 Copy 复制可见的工具名称和阶段。打开本地草稿可点 Quote 引用当时的详情。卡片没有批准或执行操作，**权限决定留在原终端**。这次变更没有增加上游采集字段。

[窗口测试](../native-ui/tests/activities.py)在 Xvfb 中用本地构造的 Codex、ACP 事件和经实际 `gladterm-claude --hook` 程序筛选的样例检查并发顺序、权限提示、只读复制及跨轮次展开。未用登录账号发起云端工具调用。

### 针对一次工具调用追问

1. 在有工具调用的事件视图中点 **Draft** 或按 **Ctrl+Shift+E**。展开目标卡片，点 **Follow up…**。标为 Check 的卡片和只读窗口没有这个入口。权限请求始终回原屏处理。
2. 选 **Explain**、**Check risks** 或 **Next steps**，上方会显示完整问题。要只引用标题，关闭 **Quote details**。还可以在下面填写多行备注。[启动适配器可以预设自己的问题](worker.md#自定义追问)。
3. 点 **Add to draft**，GladTerm 会在已有草稿末尾依次追加引用、问题和备注。事件插件收不到这些文字。点 **Cancel** 或按 Esc 放弃本次填写。收起 Draft、离开 Reader、切换标签或重载也会丢弃未添加的字段。
4. 检查引用再决定是否分享。引用使用卡片原文，可能包含排版时隐藏的 Markdown 标记。内置工具卡只有名称和阶段，不包含原始调用参数或返回值。Claude Code 和 ACP 可复制草稿。Codex 满足[复核条件](#边读事件边写回复)时还可在原屏确认粘贴。

填写时可以继续接收进度。卡片消失、标题、状态或正文变化时，旧表单会留在原处供复制备注，不能再追加到草稿。Codex 进入下一轮后即使出现相同名称和状态的工具，也需要重新打开。

[离线窗口用例](../research/codex-live/draft.py)使用本地构造的工具记录和原版 Codex CLI。经过两次明确操作，带中文备注的追问进入原输入框，仍能继续编辑。没有发送问题或触发真实工具调用。

## 边读事件边写回复

下文适用于手动绑定事件文件的 Reader。用启动命令打开的 Chat 见上面的[Claude Code](#一键启动-claude-code) 和 [Codex](#一键启动-codex)。

1. 按 F6 进入事件视图，点 **Draft** 或按 **Ctrl+Shift+E**。输入框默认在下方，窗口宽度达到 1040 时移到右侧。`--observe` 和 `--watch` 不提供编辑入口。
2. 点卡片的 **Quote** 或拖选正文后点 **Quote selection**。引用保留点击时的文字。卡片后续更新不会改写引用或移动草稿光标。草稿里的回车只换行。再次切换 Draft 可以收起，F5 重载和切换标签也保留草稿。
3. **Copy draft** 将文字复制到本地剪贴板。Claude Code、ACP 和手动绑定的自定义事件插件均使用这条路径。事件插件只收到事件记录。用 `gladterm run NAME` 启动的适配器可以声明[本地输入模板和单行复核条件](worker.md#输入模板和原屏复核)。普通屏幕插件另有[用户主动触发的草稿操作](worker.md#添加草稿操作)。
4. 内置 Codex 适配器收到成功结束的轮次，且没有待处理的审批时，仍须前台是 `codex` 并满足[原屏空提示条件](#在原版应用里交接草稿)，才会出现 **Review paste**。新活动会撤下复核入口。程序在 Reader 打开后才启动时，按 F5 重新识别。只有引用时，末尾的换行需要先删除或接着写追问。
5. 复核会离开事件视图，停止跟随文件。**请核对原屏和粘贴预览**。点 **Paste once** 时，GladTerm 会检查生成这张卡片的本地日志。文件已追加、被替换或无法读取时取消粘贴，保留草稿。按 F6 读取最新事件，在原屏处理审批后再复核。正常粘贴后，仍由你决定是否提交。

**为什么画面没变也会取消粘贴**　审批事件可能先于原程序重绘到达。[离线窗口用例](../research/codex-live/draft.py)让原版 Codex 保持空提示，在打开复核之后向测试日志追加一条审批样例。旧版本点击确认会把草稿填入原输入框。现在同一操作会拒绝粘贴，回到 Reader 仍能复制本地草稿。没有向模型发出请求或处理真实审批。

检查只比对最后一次读到完整记录时的文件身份、长度和变更时间。文件可能是历史记录，也可能配错会话。事件尚未写入、确认后才到达或文件系统元数据延迟更新时，终端无法保证发现变化。请只使用可信的本机事件文件。

| 引用并编辑 | 复核原屏 | 粘贴后继续输入 |
|---|---|---|
| [![在同一窗口引用回复](images/native-events-draft.png)](images/native-events-draft.png) | [![对照原程序核实草稿](images/native-events-review.png)](images/native-events-review.png) | [![追加文字但未提交](images/native-events-unsent.png)](images/native-events-unsent.png) |

## 原版 Codex

日常使用见[一键启动 Codex](#一键启动-codex)。下面保留独立 Node 观察端的手动实验，用于比较显式绑定和自动绑定。

先构建 [GPUI 和后台](../native-ui/README.md)，在另一个终端启动 [research/inference/serve.sh](../research/inference/README.md)。按[隔离运行说明](../research/codex-live/README.md)准备 Node、Codex、socat 和 bubblewrap。下例使用新建的独立后台，服务端和查看器在同一台 Linux 机器。运行期间会把助手回复明文写入私有临时文件，限无敏感内容的短样例。

```bash
(
  set -e
  port=38111  # 改为本地模型启动日志的实际端口
  d=$(mktemp -d)
  /usr/bin/python3 -I -B research/codex-live/run.py \
    --codex "$(command -v codex)" --node "$(command -v node)" \
    --port "$port" --key-file "$PWD/target/inference/api-key" \
    --service-dir "$d/service" --events "$d/events" --include-text &
  service=$!
  cleanup() {
    kill "$service" 2>/dev/null || true
    wait "$service" || true
    rm -r "${d:?}"
  }
  trap cleanup EXIT
  socket="$d/service/control"
  for i in {1..120}; do test -S "$socket" && break; sleep .1; done
  test -S "$socket"
  ./gladterm --socket "$socket" open --events "$d/events" -- \
    /opt/codex --remote ws://127.0.0.1:8888
)
```

在原屏输入 `Name three colors in one short sentence. /no_think`，确认输入后按回车。工作时 F6 看事件，回复完成后试用 Draft 和 Quote。关窗会结束上面整个隔离示例并删除临时文件，另行停止本地推理服务。普通 GladTerm 后台中的会话在关窗后仍会保留。

[窗口用例](../research/codex-live/gui.py)使用独立 Xvfb、HOME 和后台。它逐项比较消息、卡片复制、重载后的正文与原始 TUI，最后核对追问粘贴后仍可继续编辑。收到审批请求后隐藏复核入口、原输入框非空时只允许复制的场景由[离线窗口用例](../research/codex-live/draft.py)使用原版 Codex 和构造事件验证。没有在真实审批期间尝试粘贴。

独立 tmux 探针在第二轮第 8 批后按 Esc，约 251 ms 后原屏和事件都显示中断。该时间不衡量 GUI 每批的呈现延迟，也未保证每一批都绘制。

## Claude Code 接入

日常使用见[一键启动 Claude Code](#一键启动-claude-code)。本节保留早期 Mod 和独立监听程序的对照实验。请勿在同一次启动中重复安装观察钩子。

- [真实主题页](client.md)用网格投影。无需账号、额外插件或模型。它只能识别实测语言和版本的这个界面。本次禁网首次启动会在主题页前因连接检查退出，临时 HOME 允许正常联网后单独跑通主题选择。启动钩子用例仍可完全离线。
- [Mod 和设置钩子](../research/claude-live/README.md)各自连通了隔离启动中的原版进程。Mod 通过官方 prompt 接口得到空文本和零光标，随后插入返回 `no_composer`。读取成功不能证明能够编辑。Mod 只实现读和显式插入，不开放发送。查看器不自动重试插入。
- [内置适配器](../native-ui/src/agent.rs)通过设置钩子读 [MessageDisplay](https://code.claude.com/docs/en/hooks#messagedisplay) 等事件。逐条验证同一消息的批次序号，允许最后一批为空。应用可能每批交付多行，非交互调用可能只有最终整条。同名工具事件没有可靠配对信息，原样列出名称和阶段。真实钩子命令、socket、插件的中文、空末批和错误路径用**本地构造事件**测过。尚未在登录的原版窗口验证对话、读写同一草稿、消息顺序、取消或权限流程。

以下为**用户选择使用账号时的手动复现**。先审阅脚本。在仓库目录执行下列命令，使用独立的空项目目录和专用后台。此处在 `open` 时显式指定空目录，避免使用调用者的仓库。专用后台设置 `GLADTERM_NO_STARTUP=1`，避免全局启动脚本切换目录。只读转发不接收草稿和输入命令。工具名、回复及可能被回复复述的信息会短暂存放于本地 tmpfs，可能进入交换区。

```bash
d=$(mktemp -d /dev/shm/gladterm.XXXXXXXX)
project=$(mktemp -d)
GLADTERM_NO_STARTUP=1 ./gladterm --socket "${d:?}/control" serve &
server=$!
python3 -I -B research/claude-live/settings.py > "$d/settings.json"
python3 -I -B research/claude-live/listen.py "$d" &
listener=$!
for i in {1..50}; do test -S "$d/control" && test -S "$d/viewer.sock" && break; sleep .05; done
sid=
test -S "$d/viewer.sock" && sid=$(./gladterm --socket "$d/control" open --cd "${project:?}" --detach -- /usr/bin/env \
    GLADTERM_CLAUDE_SOCKET="$d/viewer.sock" "$(command -v claude)" --settings "$d/settings.json")
./gladterm --socket "$d/control" attach "${sid:?}" --events "$d/events"
```

由操作者处理原始的信任、登录及权限界面。可自行输入一条无隐私的多行回答请求，在原屏与 F6 页面核对内容，在生成中切回按 Esc。若辅助进程或设置被禁用，回到原屏，不尝试替用户授权。结束专用测试后，退出 CLI 和窗口，执行 `./gladterm --socket "$d/control" close "$sid"`、`kill "$listener" "$server"`、`wait "$server"`、`rm -r "${d:?}"`。检查空项目目录中的文件，确认不需要时再自行清理。离线自动测试用 `/usr/bin/python3 -I -B research/claude-live/probe.py` 和 `/usr/bin/python3 -m unittest discover -s research/claude-live`，不需上述手工启动。

## 双向 ACP

Linux 上用本地 GPUI 客户端打开一个新的 [ACP v1](https://agentclientprotocol.com/protocol/v1/overview) 会话。运行前先按所选 Agent 的要求完成登录，确认它能访问的目录和工具权限。启动器不会下载软件或取用凭据。快速试用可以在项目目录运行 `gladterm run opencode --acp`。

| 想使用的程序 | GladTerm 命令 | 需要的可执行文件 |
|---|---|---|
| OpenCode | `gladterm run opencode --acp` | [opencode acp](https://opencode.ai/docs/cli/acp/) |
| Claude Agent | `gladterm run claude --acp` | [claude-agent-acp](https://github.com/agentclientprotocol/claude-agent-acp)，通过 Claude Agent SDK |
| Codex | `gladterm run codex --acp` | [codex-acp](https://github.com/agentclientprotocol/codex-acp)，通过 Codex App Server |
| 自选的可信 ACP 服务 | `gladterm run my-agent --acp -- --stdio` | 在 PATH 上的 my-agent，最后的参数按该程序说明填写 |

启动器从调用者 PATH 的绝对目录中查找程序。子进程沿用后台环境，包括 Node 等解释器的查找路径。两种桥接器按需安装，例如用 npm 安装 `@agentclientprotocol/claude-agent-acp` 或 `@agentclientprotocol/codex-acp`。登录方式、可用模型、订阅及费用由所选程序决定，不能由原版 TUI 已登录推断。需要原版终端时用 `gladterm run claude --native`、`gladterm run codex --native` 或 [OpenCode Lua 方案](../plugins/opencode/README.md)。

### 输入、停止和审批

- **Enter** 发送，**Shift+Enter** 换行。支持单条 64 KiB 以内的文本。回复按增量显示，工具卡按 ID 更新。**Stop** 请求中断，等待 Agent 结束该轮后才能再次发送。
- 收到[权限请求](https://agentclientprotocol.com/protocol/v1/tool-calls)后，先[查看命令、目录和完整请求](images/native-acp-permission.png)，再选择 **Reject** 或 **Allow once**。没有清晰的操作说明或没有唯一的单次授权选项时不能批准。拒绝优先选择单次拒绝，否则取消请求。停止时取消所有待处理审批。Agent 自己已有授权的动作可能不会询问 GladTerm。
- 点 [**Adapter**](images/native-chat-adapter.png) 查看事件来源、前台程序、发送方式、Hook 和当前暂停原因。Copy details 不包含草稿或聊天正文。**F6** 查看只读诊断，再按一次返回 Chat。ACP 服务通过标准流通信，没有原版 TUI。若登录失败，回普通终端处理后重开会话。
- [Chat Hook](worker.md#给内置-chat-添加-lua-hook) 支持提交前处理和显示前处理，`event.harness` 是启动命令里的 NAME。改写输入后必须再次提交。**F5** 重建 Chat 视图及 Hook，不会启动第二个 Agent 或重新发送消息。
- 用 `--cd DIR` 指定工作目录，`--detach` 在后台开启。关闭窗口后可用 `gladterm attach ID` 接回同一正在运行的会话。已解决的审批不会重现为可操作请求。结束会话用 `gladterm close ID`。该入口不支持 `--socket` 转发。

### 生命周期与数据

同一个本机服务管理每个 [ACP 助手进程](../src/bin/gladterm-acp/main.rs) 和它的诊断终端。每个助手只启动一个 Agent，创建一个新会话，同时最多处理一轮对话。它在私有会话目录里提供控制 socket。界面核对对端进程，助手核对轮次和当前审批编号。审批内容按需从运行中的助手获取，回放日志无法发出授权。此设计信任同一系统用户的本地程序，不能隔离恶意同用户进程。仅启动可信程序。

事件文件明文保存助手回复、提交标记、工具标识与状态、审批序号及错误。提问原文仅保留在发送标签中，最近 32 条可用于重绘。回复或错误也可能包含敏感内容。关窗后重连会看到提交占位文字。日志达到 1 MiB 时助手会停止，需新开会话，关闭后台会话会回收该目录。Agent 自身的历史与凭据由它管理。单行协议消息最大 8 MiB，待审请求最多 16 个，超过 16 KiB 的审批详情不允许批准。启动超时 45 秒，请求停止后 12 秒未确认会断开，先检查项目状态再继续。

目前支持 v1 标准流、纯文本对话、工具状态和一次性审批。没有实现交互式 ACP 登录、加载 Agent 端历史、图片、模型切换或客户端文件与终端 RPC。仅提供诊断的 PTY 不会用于发送。缺少登录或本机依赖时可用原版入口处理。

### 复现实测

在隔离 HOME、Xvfb、Mesa 软件渲染环境中，用原版 OpenCode 2.0.32、Claude Agent ACP 0.117.1 及 Codex ACP 2.15.0 验证。模型应答来自本机 HTTP 测试服务。测试未验证云端模型、订阅或真实账号。先[构建](../native-ui/README.md#构建和运行)，将相应程序和桥放入 PATH，再从仓库根执行。

```bash
native-ui/tests/run.sh tests/opencode_acp.py
native-ui/tests/run.sh tests/opencode_acp.py --reattach
native-ui/tests/run.sh tests/acp_bridges.py claude
native-ui/tests/run.sh tests/acp_bridges.py codex
python3 -m unittest tests.test_acp
```

[OpenCode 测试](../tests/opencode_acp.py)检查真实多行输入、流式复制、取消、拒绝及单次允许写入临时文件，并在审批中断开窗口后接回、加载 Hook 和重绘。[桥接测试](../tests/acp_bridges.py)检查实际提交和复制结果。[异常协议测试](../tests/test_acp.py)使用刻意构造的通信对端检查错会话、撤销、旧按钮、序号重用和版本不兼容。

## ACP 与原版程序的边界

[ACP 提示轮次](https://agentclientprotocol.com/protocol/v1/prompt-turn)的输入需要明确的会话。只想看现有会话时，把已有客户端筛选的通知交给 Reader。可以按如下格式追加记录，全文存储有隐私成本，不要把请求、凭据或整份通信日志交给插件。

```json
{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"example","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"Hello"}}}}
```

[内置实现](../native-ui/src/agent.rs)只展示文本和[工具标题、状态](https://agentclientprotocol.com/protocol/v1/tool-calls)，不展示思考内容、用户输入、工具参数或结果。工具按 toolCallId 更新。相邻文本按 [messageId](https://agentclientprotocol.com/protocol/v1/schema) 分隔，没有编号时保留连续片段。遇到用户消息或另一个工具块会自然分段。输入文件中缺少消息边界时，无法保证还原独立回复。

[单次问答实验](../research/codex-live/README.md#单独验证-acp)用 codex-acp 0.16.0 新建独立会话。第一条文本是适配器警告，后面 14 条是回答，两者都没有消息编号或分隔换行。窗口以 Agent stream 原样呈现，不能根据文字猜测哪一段属于模型。手动指定通知文件时只能阅读。要提交、取消或审批，请使用[双向 ACP](#双向-acp)。

## 约束和反例

1. **只读由宿主落实**。GPUI 的 `--observe` 仅改变 Reader。即使插件请求编辑，普通屏和备用屏都没有草稿发送路径，原始视图仍能写。用真实 Bash 和 Vim 验证。手动选择的通用插件遇到备用屏或鼠标接管仍会暂停。通过自动匹配启用的适配器可以提供独立草稿。只读视图不能限制受信 Python 脚本的系统权限。
2. **不要用画面触发授权**。本地模型真的输出过类似权限申请的 XML，协议只有 agentMessage，原生 TUI 没有审批。工作中的辅助线程也报告过 idle。状态要看线程和轮次，模型文本只当普通文本。即使收到授权事件，也只提示去原屏确认。不能从缺少事件推断失败后重发。
3. **两条通路有时差**。Codex 实验从启动时共享独立 app-server，仅支持一个线程。订阅可能晚于第一条消息。按 turnId 和 itemId 组装当前轮次，完整项替换增量，手动绑定的 Reader 只保留当前轮，Chat 保留最近几轮。交错项仅做了单元测试。真实并发任务、重连后审批和切换线程仍需验证。连接由受审阅的桥持有，不能交给普通 UI 插件。
4. **回放无副作用**。[事件读取](../native-ui/src/feed.rs)在打开 Reader 时先监听再读取，按换行交付完整记录，独立于 PTY 重绘。F5、重新进入和切回标签都会启动新实例、重读历史。关闭视图会释放监听和插件，上游采集仍在运行。内置显示不触发命令。文件限 1 MiB，文档限 200 段、65,536 码点、64 个行内复制按钮，适合短会话。只支持追加，可观测的截短、替换或解析失败会暂停输入，原地覆盖后快速增长可能无法检测。长对话需要上游快照与轮换机制。先前 [Python](../plugins/turns.py) [实验](../plugins/claude.py)依赖屏幕刷新，保留作对照。
5. **何时扩展编辑权限**。在目标版本的协作 API 上测到编辑中拒绝、光标移动、粘贴多行、弹框、断开和中断的真实行为后，再考虑开放一次性草稿插入。文件和图片附件只走目标应用明确支持的接口。如果只暴露一个可见字符串，没有原子替换条件，就保留两份独立草稿和用户可见的交接点。
