# GladTerm命令行与Lua

GladTerm的目标是让窗口中能做的每件事都有对应的命令。你、脚本和AI智能体用的是同一套命令。安装应用后请用`gladterm`；如果是从源码构建，则在[构建好的源码目录](guide/README.md)中用`./gladterm`。在GladTerm终端中，`GLADTERM_CLI`保存着与该终端配套的可执行文件路径。

```sh
gladterm window list
gladterm tab new --title Tests -- cargo test
gladterm pane split right --size 40%
gladterm terminal read --session 3 --lines 50
```

`gladterm --help`列出命令组，`gladterm GROUP --help`列出组内命令，`gladterm GROUP COMMAND --help`列出某条命令的所有选项。[命令参考](commands.md)把这些说明和JSON字段汇总在一页。本指南补充参考页没有说明的用法。

- **窗口**。在GladTerm终端内执行命令时，目标窗口就是控制该终端的窗口。在其他地方执行，或者当前终端未显示在任何窗口中时，命令会使用唯一打开的窗口。如果打开了多个窗口，请从`window list`中取一个编号，加上`--window N`；如果一个窗口都没开，用`gladterm open`打开一个。`status`、`permission`、`agent wait`和大多数`terminal`命令直接与后台服务通信，指定`--session N`后不需要窗口。
- **目标**。不指定目标时，命令作用于发起调用的终端；如果从GladTerm外部调用，则作用于活动窗格。在窗口未显示的终端中，`pane`和`tab`命令以及`notification mute`、`unmute`都必须指定目标。用`--pane N`、`--session N`或`--tab N`可改选目标。
- **编号**。**会话**是一个程序及其终端，属于后台服务，即使没有窗口也能存在。服务重启前，会话编号不会被重用。一个**窗格**显示一个会话或工具，在同一窗口内编号不变。**标签页**按位置从1开始编号，移动后编号会变。在脚本中应记下窗格或会话编号。
- **焦点**。命令不会改变键盘焦点或当前显示的标签页。加上`--focus`可以切换到操作结果。像`tab focus`这样本就用于切换焦点的命令不需要额外选项。
- **输出**。对于[目录](commands.md)中的命令，`--json`向标准输出打印一个JSON值；对于流式输出，每行一个值。没有结果的命令打印`null`。使用`--json`时，错误以`{"error":TEXT,"code":NAME}`的形式写入标准错误。

## 退出码

| 退出码 | JSON错误代码 | 含义 |
|---|---|---|
| 0 |  | 已完成 |
| 1 | `failed` | 失败 |
| 2 | `timeout` | 超时 |
| 3 | `missing` | 目标不存在或已经关闭 |
| 4 | `unknown` | 结果未知。命令可能已经执行，请先核对，再决定是否重试。 |
| 5 | `denied` | 不允许执行，或终端正在等待人工操作 |
| 6 | `usage` | 参数错误 |
| 77 |  | 仅限Windows：GladTerm[不以管理员身份运行](windows.md#administrator-rights)。 |

如果窗口或服务没有响应，退出码取决于命令是否已经发出。发送前，尚未执行任何操作，退出码为1；发送后，退出码为4。`agent start --message`是个例外：即使消息没发出去，智能体也可能已在运行，输出会说明这一点。`gladterm wait`、`cli`、`lua`和`actions`是较早的命令。`wait`有[自己的退出码](#wait-for-a-status)；其余几个命令遇错均返回1，只有`cli`未收到回复时才返回4。版本之间哪些内容可能变化，见[兼容性](compatibility.md)。

含空格的文本，以及会被Shell展开的文本，都要用引号括起。如果位置参数以短横线开头，请先写选项，再写`--`，例如`gladterm window rename --window 2 -- "--计划 甲"`。选项的值可以写成`--title=--json`。在启动程序的命令中，`--`之后的所有内容都属于该程序，`--json`等GladTerm选项要写在它之前。一条命令只接受一个目标；同一选项给出两个不同的数字属于错误。

参数必须采用UTF-8。不要在参数中写入秘密信息，因为其他程序和Shell历史记录可能会显示这些信息。如果打开的对话框、正在进行的拖动或未完成的输入挡住了操作，改变标签页或视图的命令不会等你处理，而是直接失败并说明原因。

更新后，原先就在运行的窗口或服务不认识新命令，请[重启窗口或服务](guide/README.md#restart-after-an-update)。即使服务的版本早于`gladterm restart service`这条命令，也可以用它重启服务。

## 智能体权限

你自己执行命令时无需授权。如果GladTerm识别出命令来自Claude Code或Codex等智能体，就会按以下四个权限级别之一处理：

| 级别 | 适用操作 | 默认处理方式 |
|---|---|---|
| 布局 | 列出布局内容、切换焦点、分屏、移动、调整大小和重命名。打开空Shell或工具。 | 允许 |
| 读取 | 读取其他终端的文本、搜索到的内容和对话，以及大多数截图。 | 询问 |
| 输入 | 向终端发送文本、按键或消息。启动程序或智能体。修改文件。 | 询问 |
| 管理 | 结束会话、清除历史、执行会丢失未保存内容的操作、将文件移入回收站、更改设置和插件、使用SSH主机。 | 询问 |

`--help`会显示每条命令的级别。某些选项需要更高权限，例如`--end`或在`--`之后指定程序。智能体始终可以读取自己的终端。

若规则为**询问**，窗口会列出智能体、终端和命令，请你决定。阅读命令后点击一个答案：

- **仅允许一次**只放行这一条命令。
- **在此会话中允许**和**始终允许**适用于该智能体同一级别的所有命令。**始终允许**保存在设置中，直到你在那里移除为止。如果GladTerm无法保存，会显示提示信息，这次回答只对这条命令和已在排队的同类命令有效。
- **拒绝**拒绝该命令。

管理级别只提供**仅允许一次**和**拒绝**。这一询问不会抢走键盘焦点，因此原先的键盘输入不会意外答复它。要用键盘处理，按**Ctrl+Alt+G**切换过去，默认选中**拒绝**：

- 用**←**、**→**或**Tab**选择答案。从**拒绝**出发，这三个键都会先选中**仅允许一次**。
- 按**回车**确认。一直按住某个键不会触发答复；刚切过去的短暂时间内，**回车**只能用于拒绝。
- 用**Page Up**和**Page Down**滚动查看长命令，用**Home**和**End**跳到开头和末尾。
- 按**Esc**、**Ctrl+Alt+G**或任何其他键会返回原处，不作答。

以下情况下，命令无需你回答就会失败：

- 一分钟内无人回答，或没有打开的窗口。后一种情况会立即失败。两种情况的退出码都是5。
- 窗口中已有16个询问在排队。询问逐条显示，一分钟的回答时限从询问出现时开始计算。
- 命令超过20,000个字符。这种命令无人能够核查，GladTerm会直接拒绝，不再询问。

你能允许什么，还取决于你看到的内容和正在运行的程序：

- 长命令必须滚动到末尾后才能允许。窗口大小改变后，需要重新查看末尾。不可见字符和长段空白会以转义形式显示。
- 如果窗口太小、无法显示命令，只有**拒绝**可用。**在此会话中允许**和**始终允许**还需要足够空间显示说明，告诉你授权范围。
- 对终端的**仅允许一次**只在该终端中运行的仍是询问时的那个程序时有效；GladTerm无法判断时会拒绝。只有没有[标记](startup.md#marks-of-prompts-and-commands)的Shell自行运行的命令可能不被察觉。
- 对于[插件的按钮](worker.md#buttons-that-run-a-command)，询问中会写明插件名称。此时没有**在此会话中允许**，而向已打开的终端输入只提供**仅允许一次**和**拒绝**。

在[设置→CLI权限](guide/configuration.md#cli-permissions)中可以修改规则，也可以撤销**始终允许**。要查看或撤销仅在会话期间有效的授权，请使用命令行。在规则下方，`permission list`会列出每个有此类授权的会话、其智能体和级别：

```sh
gladterm permission list
gladterm permission revoke --session 4
gladterm permission revoke            # for all sessions
```

这些级别用于防止误操作和简单的提示词注入。如果智能体被指使绕过它们，它们挡不住，因为它以你的用户身份运行，不经过这条命令也能访问服务。要防范这种情况，请使用沙箱。

以下规则对智能体没有例外：

- 智能体等待审批时，谁都不能向它的终端输入内容，连你自己的命令也不行。请在窗口中作答。
- 智能体不能通过这些命令更改自己的权限、回答授权问题或写入GladTerm的设置文件夹。
- 智能体向某个终端输入过内容，或在终端里启动过程序，该终端在关闭前都视为属于这个智能体。这也适用于你自己在该终端里键入的命令。

这些规则也适用于`gladterm cli`、`gladterm lua`、[`gladterm mcp`](mcp.md)，以及`gladterm open`和`gladterm close`等旧命令。

**这不是安全边界**。这些规则可防止误操作和简单的提示注入，但以你的用户身份运行的恶意程序可以修改`settings.json`、通过桌面点击按钮，或不经这些命令直接访问终端。GladTerm也无法就未被识别为智能体的程序询问你。智能体如果在自己控制的服务所属终端之外运行，例如运行在其他终端应用或另一个GladTerm服务中，就会被视为你本人。旧的启动命令只会针对默认服务询问；通过`--socket`指定的其他服务不在此列。要限制智能体的活动范围，请让它在独立的沙箱中运行。

### 让智能体学会使用命令

`gladterm skill`输出一段简短的说明，告诉智能体如何使用这些命令，并遵守你的授权决定。要把说明保存为一项技能，请亲自运行以下命令之一；智能体不能代你安装。

```sh
gladterm skill --install claude
gladterm skill --install codex
```

更新GladTerm后，请再次运行该命令，安装新版的说明。它只会替换由GladTerm安装且无人改动过的文件。如果你编辑过自己的文件，请把智能体文件夹（通常是`~/.claude`或`~/.codex`）中的`skills/gladterm/SKILL.md`移到别处，然后重新安装，再把你的改动加到新文件里。

## 窗口与标签页

```sh
gladterm window new --directory ~/work
gladterm window rename "My project"
gladterm tab new --title Logs -- tail -f app.log
gladterm tab new --agent claude --focus
gladterm tab move --tab 2 --new-window
gladterm tab close --tab 2 --keep
gladterm tab new --attach 7
```

- 新标签页在后台打开。即使有对话框开着，也可以同时执行多条`tab new`命令。新窗口是否显示在最前面，由桌面环境决定。
- 通过命令关闭时，不会在窗口中再次询问。选择`--keep`让会话在后台继续运行，或选择`--end`结束会话并删除滚动历史。如果设置已经指定保留会话，这两个选项都可以省略。未保存的文件和草稿会使命令停止，除非加上`--discard`。
- 标签页和窗格只能在同一GladTerm进程的窗口之间移动。窗格进入其他窗口后会获得新编号。

## 窗格

```sh
gladterm pane split down --size 12 --env LANG=C -- ./watch.sh
gladterm pane split down --whole-tab --size 25%
gladterm pane resize --pane 3 --cols +5
gladterm pane move --pane 3 --beside 1 --side down
gladterm pane swap --pane 3 --with 5
gladterm pane close --pane 3 --end
```

- `split`的`--size`可以是列数、行数，或占被拆分窗格的百分比。`--whole-tab`把新窗格放在标签页的边缘，与其他所有窗格并列。停靠栏只能放工具，因此要在底部放一个横贯整个标签页的终端，就用这个选项。对于`resize`，百分比则以整个标签页为基准。如果窗格会因此变得太小，程序启动前就会拒绝操作。
- 如果移动有键盘焦点的窗格会导致输入被发到其他窗格，`pane move`、`pane swap`、`dock move`和跨窗口的`tab move`都会拒绝执行。使用`--focus`时，键盘焦点随窗格移动。
- `pane close`遵循关闭设置。如果设置为“询问”，请选择`--keep`或`--end`。有正在运行的程序或后台作业时，单用`--end`不会停止它，还需要`--force`。有改动的文件需要`--save`或`--discard`；消息草稿需要`--discard`，或用`--keep --save`保留供下次继续。Git中的提交消息需要`--discard`。

## 停靠栏

`gladterm dock list`列出各个文件、编辑器、Git、会话和插件视图的名称，例如`files:5`。视图在同一窗口内移动时名称不变。其中的数字也可用作文件命令的`--view N`。窗口中只有一个文件视图时，单写`files`即可。

```sh
gladterm dock show files
gladterm dock move files:5 left --split down
gladterm dock move editor tab --beside 3 --split right   # 3 is a pane here
gladterm dock resize left --size 320
gladterm dock hide left
```

如果不加`--focus`，加入所选窗格视图栈的新视图仍在原视图后面，回复会显示`not visible`。有未保存更改的视图不会关闭。

## 布局

```sh
gladterm layout save work
gladterm layout restore work --dry-run
gladterm layout restore work
gladterm layout save > work.json
gladterm layout restore --file work.json --here
```

布局保存标签页、分屏、停靠栏、标签页名称、文件夹、打开的文件和智能体对话ID，绝不保存终端文本、草稿、命令或参数。插件视图和其他主机的终端不会包含在内；JSON的`omitted`字段给出省略的数量。使用`--json`时，布局本身位于`layout`字段中。`restore --file`接收普通输出，或单独取出的该字段内容。文件最大为4MiB。

- `restore`会打开新窗口，不动其他窗口。它会连接仍在运行但未在任何地方打开的会话。其余终端在各自的文件夹里启动Shell。编辑器、服务器和其他程序不会重新启动。若设置允许，智能体会[继续原来的对话](agents.md#continuing-after-a-restart)。
- `--here`把标签页加入当前窗口，保留其停靠栏。`--replace`会替换当前窗口的标签页和停靠栏。离开窗口的终端仍会运行。如果有草稿或文件尚未保存，操作会被拒绝。
- 恢复布局时，系统只就智能体的整个布局请求询问一次。

## 终端

```sh
gladterm terminal list
gladterm terminal read --session 3 --command          # output of the last command
gladterm terminal run "make test" --session 3 --timeout 600 --json
gladterm terminal new --wait --close -- make test     # its own session, needs no marks for the exit code
gladterm terminal key ctrl-c --session 3
```

`--close`会删除会话及其历史记录，即使返回结果只包含长输出的最后几行。如果需要全部输出，请不要使用它。

要输入一段文字并等待程序响应，请把上一条命令返回的`position`传给下一条，这样就不会漏掉两条命令之间的输出。光标所在的行不计入匹配，因为输入的文字就显示在那里。在`wait --text`和`--regex`之后，位置在匹配行之后，因此同一匹配不会再次计入。如果程序会在这样的行里继续输出，请传入位置减1。

```sh
position=$(gladterm terminal send "npm run dev" --enter --session 3 --json | jq .position)
gladterm terminal wait --text "ready in" --after "$position" --timeout 60 --session 3
```

- **命令与退出码**。`run`会在空的Shell提示符下输入命令。要取得上条命令的输出以及`run`的退出码，Shell必须用OSC 133标记命令。新建的Bash和Zsh标签页[会自动添加标记](startup.md#marks-of-prompts-and-commands)。没有标记时，`run`仍会等待命令结束，但`exit_code`为null。这时，如果Shell自行执行的命令约两秒钟没有任何输出，就可能被过早判定为已结束，而接下来输入的内容会成为该命令的输入。在没有行编辑的Shell（例如Dash）中读取输入的命令也是如此。
- **单个程序**。如果程序被信号终止，或它最后的输出耗时过长，`new --wait`的`exit_code`为null。
- **位置**。行号在滚动时始终跟随相应文本。如果部分历史已经被丢弃，`gap`为true。改变终端宽度会改变行号，但近期回复中的位置仍然有效。这时`read --wrapped`会重复上次回复结束处的那一行。全屏程序的画面始终算作新内容。
- **限制**。除非另设行数，一次回复最多1,000行或256KiB，`find`最多100行。单独一行更长时会完整返回。`read --wrapped`会让它的各屏幕行分开。`earlier`和`more`指出未返回的部分。一次`send`最多接受128KiB。发送多行文本需要程序支持括号粘贴。
- **拒绝执行的情况**。如果终端由另一台设备上的客户端控制，不加`--shared`就不会输入任何内容。指定`--program NAME`后，仅在该程序位于前台时才输入。如果带标记的提示符处有未完成的输入，或Shell仍在处理另一个`run`的命令，`run`将拒绝执行。如果有程序正在运行，`close`需要`--force`。

## 智能体

```sh
gladterm agent start claude --cwd ~/project --message "Run the tests and fix what fails"
gladterm agent start codex --split right
gladterm agent message --session 4 "Summarize the changes" --wait --timeout 600
gladterm agent read --session 4 --last 6
gladterm agent wait --session 4 --until ready --until failed --timeout 900
gladterm agent interrupt --session 4
gladterm agent view chat --session 4
gladterm agent draft "Also update the docs" --session 4
```

- **发送方式与对话视图相同**。如果智能体正在等待审批、有未发送的草稿或显示着对话框，就不会输入任何内容。Claude Code在工作时仍接受消息，其他智能体会拒绝。使用`--wait`时，智能体不能处于工作中。没有任何命令能代你回答授权请求。
- **对话还是原版程序**。`agent view`切换窗格显示的内容，效果与F6相同。它不会向程序输入任何内容，草稿也会保留。如果窗格有键盘焦点，请添加`--focus`。如果必须先结束输入法的输入，`pending`为true，窗格会提示该按什么。
- **草稿留给用户处理**。`agent draft`只填写对话的输入框，不发送任何内容。不加`--replace`时，它不会替换已有草稿。当输入框拥有键盘焦点时，它拒绝任何草稿（即使输入框为空），因为下一次回车可能发出你还没读过的文字。唯一的例外是你自己按下[插件的按钮](worker.md#buttons-that-run-a-command)，且输入框能显示全部文字，或你在询问中允许。发送之前，可在对话中使用撤销恢复原来的草稿。如果这次编辑超过1 MiB的撤销上限，GladTerm会拒绝替换。
- **退出码4**表示消息可能已送达。阅读终端内容，不要重发。如果`--wait`超时，消息仍然已经发出。如果`agent start`的首条消息未能发出，智能体会继续运行，错误信息会标出其会话。
- **状态不等于结果**。只有智能体自己报告状态时，JSON中的`certain`才为true。在`agent list`中，从屏幕推断出的状态带有问号；这样的`ready`不能证明一轮交互已结束。请参阅[GladTerm如何判断状态](agents.md#status-of-agents-without-events)和[等待状态时的退出码](#wait-for-a-status)。

Claude Code、Codex、OpenCode和Antigravity保存的对话：

```sh
gladterm agent conversations --directory ~/project
gladterm search conversations "cursor offset"
gladterm agent show ID --find "cursor offset"
gladterm agent resume ID
```

`--directory`指定的文件夹和`search edits`指定的文件可以是链接，也可以包含`..`。GladTerm会同时按给出的路径和不含链接的路径查找。网络文件夹有一秒钟时间告知其中的链接指向哪里。

`agent resume`会拒绝在其他程序中仍然打开的对话，因为两个程序可能会损坏同一对话。如果GladTerm无法判断，请先关闭另一程序，再加上`--closed-elsewhere`。OpenCode或Antigravity的对话会通过ACP在对话视图中继续。

## 文件、编辑器和Git

```sh
gladterm edit README.md src/main.rs
gladterm file open src/main.rs --line 42
gladterm file set --mode details --sort modified --order descending
gladterm file move notes.txt --to archive
gladterm file compress notes docs --name backup --format tar.gz
gladterm file extract backup.tar.gz --to /tmp
gladterm file extract private.7z --password-stdin < password.txt
gladterm file checksum dist --save dist/SHA256SUMS
gladterm file verify-checksums dist/SHA256SUMS dist
gladterm editor replace colour color --all --word --file notes.md
gladterm editor insert "Done" --end --file notes.md
gladterm editor save notes.md
gladterm git diff --from v1.0 --to HEAD
gladterm git history src/main.rs
```

- **视图**。每条命令都使用你上次用过的同类视图。如果还没有，打开文件等内容的命令会新建一个。用`--view N`可从`file views`、`editor list`或`git views`列出的视图中指定一个。你在编辑器中工作时，新打开的文件会留在当前文档后面的标签页里。隐藏的文件视图要等到显示时才会读取文件夹，`file entries`会说明这一点。
- **像文件管理器那样打开文件**。`gladterm edit PATH...`在编辑器中打开文件，或在文件视图中打开文件夹，并将键盘焦点移过去。它使用上次活动的窗口；如果没有，就[启动一个](guide/workspace.md#open-files-with-gladterm)。`gladterm /absolute/path`和`gladterm file:///path`也一样。`gladterm open`则是运行程序。脚本应使用不会移动键盘焦点的`file open`。
- **更改文件**。`file rename`、`move`、`copy`、`duplicate`和`trash`绝不会覆盖已有文件。重命名或移动时，已打开的文档会随之更新。文件有未保存的更改时，不能移动或移入回收站；复制只包含已保存的内容。移动后，可在可见的文件视图中选择**撤销**。要操作`Documents`、`.config`等标准文件夹或其上级文件夹，需加上`--standard-folders`。
- **压缩包**。`file extract`和`file compress`与[文件视图中的菜单](guide/workspace.md#extract-and-compress-archives)作用相同。命令会一直等到操作完成，列出生成的内容，不会覆盖已有文件。结束命令就会取消操作。密码缺失或错误时，命令会报错，不会弹出对话框。其他程序可能看到命令行，因此可用`--password-stdin`从文件或管道的第一行读取密码。`--level fast`或`--level smallest`可调整`file compress`的压缩强度。智能体需要的权限与`file copy`相同。
- **属性**。`file properties PATH`输出[文件视图中的**属性**](guide/workspace.md#find-duplicate-and-inspect-entries)所显示的信息。`--total`统计文件夹的总大小，`--checksum`计算文件的SHA-256校验和。
- **校验和**。`file checksum PATH...`输出文件及文件夹中所有内容的SHA-256校验和列表。`--algorithm md5`可选择其他算法，该选项可重复使用。输出的路径相对于各输入的共同文件夹；如果只指定一个文件夹，则相对于该文件夹本身。使用`--save SHA256SUMS`时，如果列表所在的文件夹包含所有文件，路径就相对于该文件夹；否则GladTerm采用与直接输出相同的起点，并告诉你验证前应把列表移到哪里。替换已有文件需要`--replace`。符号链接不能作为目标。智能体保存需要输入权限。`file verify-checksums SHA256SUMS`将文件与列表比对，并输出每个问题及其原因。加上路径还可找出列表中没有的文件，加上`--all`可查看相符的文件。如果有文件不相符、缺失、无法读取或位于列表所在文件夹之外，命令仍会输出结果，并以退出码1结束。`file checksum`无法读取某个文件时也是如此。MD5、SHA-1以及其他陈旧或较短的校验和能发现损坏，但任何人都能制作出值相同的另一个文件。它们只应用于与公布的值比对。
- **编辑器**。这些命令对已打开的文档生效，不会输出文档正文。修改文本时，必须指定路径或`--untitled`。`editor insert`可在光标处、`--line`指定的行或用`--end`在末尾插入文本。编辑内容留在编辑器中，直到运行`editor save`；如果其他程序改动过文件，保存会失败。有未保存的更改时，`editor close`会拒绝关闭，`editor revert`需要加`--discard`才能放弃更改。如果编辑器已有键盘焦点，不加`--focus`的命令不会移动其中的光标。后台标签页里的文档可能要先加载，例如用`editor show PATH --focus`。`editor play`和`editor pause`可控制已打开的[音频](guide/workspace.md#play-a-sound-file)或[视频](guide/workspace.md#play-a-video)，`editor show`可查看播放位置和时长。
- **Git**。这些命令只用于查看，不会暂存、提交或推送。返回的结果会列出有改动的文件。要看差异的正文，请直接用Git。用命令切换视图所显示的仓库后，视图会停留在该仓库，直到运行`git follow auto`。

## 搜索

```sh
gladterm search terminals "error" --all --context 2
gladterm search go 1204 --pane 3 --text "error: missing file"
gladterm search files "TODO" --contents --glob "*.rs" --directory ~/project
gladterm search conversations "release notes" --directory ~/project
gladterm search edits src/main.rs
gladterm search window "error" --focus
```

这里使用的是搜索窗口的搜索功能，因此必须有GladTerm窗口打开。默认不区分大小写，可加`--case`区分；输出会说明是否还有更多结果。运行`search window --focus`而不提供搜索文本或其他选项，会显示[上次输入的内容](guide/terminal.md#what-search-remembers)。终端丢弃旧输出时，后面的行会向上移动，因此使用`--text`时，如果该行已不再包含那段文字，`search go`就会拒绝跳转。

一条命令最多返回10,000项结果，输出不超过8MiB。每行最多保留2,000字节，文件超过16MiB时不显示匹配项的上下文。智能体搜索自己的终端无需授权。

## 截图

```sh
gladterm screenshot pane --pane 3 --all     # the whole history, file or diff
gladterm screenshot tab --tab 2 --focus
gladterm screenshot window shot.png
gladterm screenshot screen                  # you choose in the dialog of the desktop
```

命令将截图保存为PNG文件，并输出路径。终端可以在后台标签页中。其他目标必须可见，除非使用`--all`；窗口不能最小化。若文件已存在，需加`--replace`；只有`--copy`会更改剪贴板。`screen`、`scroll`和`pick`会等待你操作，如果你取消，命令将失败。

智能体可把自己窗格的截图保存到设置中指定的文件夹。其他截图需要读取权限，自选保存文件需要输入权限。

## 通知

```sh
gladterm notification show "Tests failed" "2 of 40"
gladterm notification show "Deploy finished" --pane 3 --urgency critical
gladterm notification list
gladterm notification mute --session 4
gladterm notification open --focus   # The list under the bell
```

| 紧急程度 | 桌面环境 | 窗口内 |
|---|---|---|
| `low` | 从不显示 | 10秒 |
| `normal` | 窗口处于后台时显示 | 10秒 |
| `critical` | 始终显示 | 直到你关闭为止 |

你可以在**设置→工具与通知**中关闭桌面通知或窗口内通知。通知列表仍会收录全部通知。紧急程度为`normal`或`critical`的通知会播放你在那里选择的声音。

点击通知会选中相应窗格。第一行始终是发送方的名称，不能更改。通知不会替你答复或批准任何请求。打开、阅读或清除通知，切换到对应终端，或关闭窗口后，它就不再显示在桌面上。但终端里不一定能看到通知的内容，所以铃铛下的列表会保留通知，直到你在列表里点击它或将它标为已读。仅打开列表不会将通知标为已读。`gladterm notification mark-read`和`clear`都会移除条目，不指定编号时移除全部条目。不加`--focus`时，`gladterm notification open`不会移动键盘焦点。如果窗口已在显示其他内容，例如截图结果，新通知只会进入列表。

标题最多80个字符，正文最多500个字符，各占一行。每个会话每分钟最多发送10条，所有会话合计最多30条。列表保留最近64条。静音会话的通知视为已读，在你取消静音或关闭GladTerm之前，所有窗口的列表都不显示它们，但[事件](#events)仍会报告这些通知。没有管理权限的智能体只能将自己发出的通知标为已读或清除。

程序也可以通过OSC 9、OSC 777和[OSC 99](guide/workspace.md#notifications-from-programs)发送通知。与`gladterm notification show`不同，进入对应终端后，这些通知就视为已读，但OSC 99的紧急通知除外。

## 事件

`gladterm events`报告窗口及其后台服务各会话中的变化。无论变化由什么引起，每个事件都输出为一行JSON。

```sh
gladterm events tab pane.closed
gladterm events command.finished --session 4 --once --timeout 600
gladterm events agent.status | jq -r 'select(.status == "approval") | .session'
```

- 第一行是`events.started`。请等它出现后再执行想监听的操作。
- 读取端再慢也不会拖慢窗口。约有1,000个事件等待读取后，后续事件会被丢弃；`events.dropped`会报告丢弃的数量。服务每秒最多发送1,000个事件。
- `--all-windows`可将同一GladTerm进程的其他窗口也纳入监听。要监听另一进程，请用`--window`启动第二个监听器。
- `command.started`和`command.finished`需要Shell提供OSC 133标记，例如[新建的Bash、Zsh或PowerShell标签页](startup.md#marks-of-prompts-and-commands)。
- 智能体状态每秒检查一次。如果一轮交互在两次检查之间结束、下一轮又随即开始，`notice`仍会报告`completed`。
- 只有加上`--text`才会输出程序写入通知的文本。窗口或服务关闭时，事件流也会结束。

## 设置、快捷键和主题

```sh
gladterm settings list font --changed
gladterm settings set font_size=16 editor_wrap=false
gladterm settings reset --page terminal
gladterm shortcut set pane.split_right ctrl-shift-l
gladterm shortcut add tab.new ctrl-alt-n
gladterm shortcut remove tab.new ctrl-alt-n
gladterm shortcut conflicts
gladterm theme use catppuccin --for editor
gladterm theme set --for terminal ansi_1=#ff5f5f cursor=#38bdf8 --name "My colors"
gladterm theme import ~/Downloads/dracula.itermcolors --for terminal
gladterm icons import icons.vsix --theme "Magenta"
```

- **设置**。这些命令像设置窗口一样检查设置值，并将它们保存到同一个文件中。只要有一个值不对，就不会更改任何设置。大部分更改会立即应用到该进程的所有窗口；对于其余更改，JSON中的`applies`为`next_start`。`settings import`不会更改导入文件中没有的设置。`settings reset --all`还会重置快捷键和文件的视图，清除已保存的智能体授权，并关闭文件夹插件。`settings export`不包含这些内容，因此无法通过导入恢复。请用`shortcut export`保存快捷键。
- **指南与模式定义**。`gladterm guide settings`输出已安装版本的指南，`gladterm guide`则列出其他主题。`settings schema`和`shortcut schema`会输出可供编辑器使用的JSON Schema。这些命令都不需要打开窗口。
- **设置窗口打开时**。窗口会保留未保存的更改。如果你正在窗口中编辑某项设置，命令就不能修改它。运行`settings reset --all`前请先关闭设置窗口。如果设置窗口中有尚未保存的主题更改，主题和图标命令会以退出码5结束。
- **智能体**。`settings agents`和`settings set-agent`管理[从对话视图启动的智能体](acp-agents.md#custom-acp-launchers)。加上`--tui`则管理[从终端启动的程序](agents.md#choose-and-change-agents)。`--off`可从加号菜单（**+**）中隐藏智能体。参数看起来像密码等机密信息时，列表会用`***`代替它。
- **快捷键**。快捷键可写成`ctrl-shift-t`，也可以照界面写成`Ctrl+Shift+T`。加号键的写法是`ctrl-+`或`ctrl++`。快捷键必须包含Ctrl或Alt。`shortcut set`会替换某项操作的全部快捷键，可一次指定多个。`shortcut add`保留已有快捷键。`shortcut remove`不指定快捷键时会移除全部快捷键。如果快捷键已用于另一项操作，请先修改那一项。`shortcut conflicts`列出已被你分配给其他操作的默认快捷键。`shortcut import`会替换你的全部快捷键。
- **主题**。`theme set`将配色保存为相应部分的[自定义主题](theme.md#save-and-exchange-colors)，替换此前的自定义主题。加上`--name`则另存为新主题。`theme list`分别以`custom:interface`、`custom:terminal`和`custom:editor`显示自定义主题。如果选中了**始终使用配色方案背景**，终端和编辑器都会采用界面主题的背景色。如果文件内含多个主题，错误消息会列出可用`--theme`指定的主题。文件格式见[主题指南](theme.md)。

## 插件、SSH主机和更新

```sh
gladterm plugin status
gladterm plugin open snippets
gladterm plugin press snippets rust
gladterm host connect lab
gladterm host open lab --cwd /srv -- make
gladterm update status
```

- **插件**。`plugin status`列出视图、文件夹插件、适配器、钩子和启动脚本；若有某项因错误而停止，也会显示错误。`plugin off [NAME]`关闭一个[文件夹插件](worker.md#plugins-in-folders-experimental)或全部文件夹插件。要禁用其他脚本，请将文件移出脚本文件夹，路径见`plugin folder`。`plugin press`用于视图中的按钮。文件夹插件的按钮只能由你在窗口中按下。除非加上`--yes`，`plugin update`只会显示对话适配器将发生的更改。要更新文件夹插件，请打开**插件**并选择**粘贴路径**。`plugin install`、`list`、`remove`和`replay`都不需要打开窗口。`plugin remove`还会删除文件夹插件的[已保存状态](worker.md#saved-state)，并忘记你对它选过的“始终允许”。智能体每次安装、更新或移除插件时，都需要你确认。
- **SSH主机**。端口、密钥和信任关系都由OpenSSH管理。先在`~/.ssh/config`中设置密钥登录。[远程主机上必须运行GladTerm](guide/remote.md)。登录失败时，错误会作为命令结果返回，不会打开对话框。主机状态可以是`connected`、`lost`（终端正等待重新连接）或`closed`。连接属于一个窗口：最后一个相关终端或会话视图关闭时，连接便结束，但主机上的程序继续运行。`host folders`列出已挂载的远程文件夹，例如通过SSHFS挂载的文件夹。
- **配对**。`host pairing`会说明手机或计算机是否已经在设置中配对并获准输入，不会显示配对码或地址。请在设置中配对或断开设备。
- **更新**。`update status`比较当前窗口、已安装程序和正在运行的服务的版本，三者分别在自己重启后才会使用新版本。开发版窗口不知道对应的提交。即使关闭自动检查，`update check`仍会向GitHub查询更新。GladTerm不会下载或安装更新。
- **重启**。`restart window`使用已安装的桌面程序重新打开原来的窗口和会话。`restart service`会结束所有终端，因此窗口会先询问你。[了解重启后保留的内容](guide/README.md#restart-after-an-update)。

## Shell补全

在Bash、Zsh或Fish中，按**Tab**即可补全GladTerm命令。在任何终端中都可使用。请在构建好的源码目录中把启动器加入`PATH`。使用Bash或Zsh时，在仓库根目录运行以下命令。

```sh
export PATH="$PWD/target/release:$PATH"
```

**Bash**从仓库根目录加载[补全函数](../shell/gladterm.bash)。

```bash
source "$PWD/shell/gladterm.bash"
```

**Zsh**在`fpath`中查找[补全文件](../shell/_gladterm)。新开一个Shell，从仓库根目录运行以下命令。

```zsh
fpath=("$PWD/shell" $fpath)
autoload -Uz compinit
compinit
```

**Fish**从仓库根目录加载[补全函数](../shell/gladterm.fish)。

```fish
fish_add_path --path "$PWD/target/release"
source "$PWD/shell/gladterm.fish"
```

如需以后打开的会话也能使用补全，请在Shell配置中用源码目录的绝对路径替代`$PWD`。在`~/.bashrc`中添加`source`一行；在`~/.zshrc`中，把`fpath`一行放在已有的`compinit`或框架初始化代码之前。对于Fish，把`gladterm.fish`放到`~/.config/fish/completions/`。安装程序不会修改这些文件。

输入`gladterm cli split-pane --ri`并按**Tab**即可补全`--right`。输入`gladterm cli perform pane.ba`可补全`pane.balance`。操作名来自`PATH`上的`gladterm actions`，即使命令行以`./gladterm`开头也一样。`gladterm pane`和其他命令组也用同样的方式补全命令、选项及其可选值。补全列表包含桌面专用操作；[窗口命令的规则](#window-commands)仍然适用。补全不会列出你的窗口或会话，不会连接远程主机，也不会执行正在编辑的命令。

## 控制已运行的桌面窗口

`gladterm cli`是原有的一组窗口命令，仍可使用，输出也保持不变。新脚本建议使用上面介绍的命令组，它们既可以明确指定目标，也能操作工具和终端。在打开的GladTerm窗格中逐条试试以下命令。第一条在同一项目中打开新Shell；接下来的命令要在这个新Shell中运行。

```sh
gladterm cli spawn --cwd "$PWD"
gladterm cli set-tab-title "Build and test"
gladterm cli split-pane --right
gladterm cli list
gladterm cli perform pane.balance
```

要从其他终端指定目标窗口，先运行`gladterm cli list-windows`。用它列出的窗口ID代替`12345`。进程的第一个窗口使用进程ID；从菜单打开或拖出创建的窗口有独立ID，即使第一个窗口关闭，仍可通过该ID访问。

```sh
gladterm cli --window 12345 list --json
gladterm cli --window 12345 set-window-title "Backend"
gladterm cli --window 12345 split-pane --bottom --cwd "$PWD" -- /bin/bash -i
gladterm cli --window 12345 activate-tab --tab-index 1
```

将`--window ID`放在命令之前。明确指定的窗口优先于`GLADTERM_WINDOW`和会话提示`GLADTERM_SESSION`。如果无法唯一确定窗口，请直接指定窗口ID。`list-windows`会查找本机所有桌面窗口，不接受窗口ID。桌面命令和脚本在本机运行；全局选项`--socket`用来选择会话服务，对桌面命令和脚本无效。

### 窗口命令

用法为`gladterm cli [--window ID] COMMAND`。方向可选`left`、`right`、`up`和`down`。

| 命令 | 结果 |
|---|---|
| `list-windows [--json]` | 列出各窗口及其窗格。JSON格式返回一个窗口对象数组。 |
| `list [--json]` | 列出一个窗口的内容。如果选中了本地终端，表格会用`*`标出活动终端。两条列举命令都接受`--format table`和`--format json`。 |
| `chat claude`、`chat codex`或`chat opencode` | 以当前目录为工作目录，在新标签页中[打开对话](agents.md#open-chat-from-your-shell)，并输出窗格编号。执行命令的Shell必须仍然控制当前活动的本地窗格。 |
| `spawn [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | 打开标签页，输出窗格编号。JSON格式返回新窗格对象。 |
| `split-pane [SIDE] [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | 拆分活动窗格。可选`--top`、`--bottom`（默认）、`--left`或`--right`。`--horizontal`也是向右拆分。输出与`spawn`相同。 |
| `activate-pane --pane-id N` | 将焦点移至指定窗格。 |
| `activate-tab --tab-index N` | 切换到第N个标签页，从1开始计数。 |
| `set-tab-title TITLE` | 重命名活动标签页。用`""`恢复默认名称。 |
| `set-window-title TITLE` | 为窗口命名，切换标签页或窗格时标题保持不变。用`""`恢复为随活动会话变化的标题。 |
| `get-pane-direction DIRECTION` | 输出指定方向的相邻窗格编号；没有相邻窗格时不输出内容。 |
| `activate-pane-direction DIRECTION` | 将焦点移至相邻窗格。 |
| `zoom-pane` | 在分屏布局中切换窗格的放大状态。 |
| `move-pane-to-new-tab` | 将分屏中的窗格移到独立标签页，并保持程序运行。 |
| `adjust-pane-size SIZE` | 用`wider`、`narrower`、`taller`或`shorter`将最近的、可沿对应方向调整的分隔线移动一步。 |
| `get-text [--pane-id N]` | 输出终端当前可见网格中的文本，默认取活动窗格。 |
| `send-text --pane-id N TEXT` | 将一个参数作为文本粘贴到明确指定的活动窗格中，不会自动按回车。 |
| `perform ACTION` | 执行指定名称的桌面操作，例如`tab.next`或`pane.rotate`。 |

对于`spawn`和`split-pane`，所有GladTerm选项都要放在`--`之前。它之后的各项会按原样组成程序的参数列表。省略程序时会启动默认Shell。命令行工具以自己的当前目录为基准解析`--cwd`中的相对路径。返回窗格编号表示窗格已经创建；程序此时可能还在启动。

**标题**。标题为单行，最多80个字符。GladTerm会去掉开头和结尾的空白。自定义窗口标题会保留到你将其清空或关闭窗口。需要时，GladTerm仍会显示SSH目标和观察状态。对话框会暂时显示自己的标题。标签页名称互不影响。

**JSON字段**。每个窗口有`window`（数字窗口ID）、`title`（自定义窗口标题；使用自动标题时为null）和`panes`（数组）。每个窗格有`pane`、`session`、`instance`（服务标识）、`tab`（从1开始的位置）、`title`（标签页名称）、`active`、`watching`、`rows`和`cols`。脚本应使用JSON格式；标题是供人阅读的文本，可能会改变。

**适用范围**。剪贴板操作、`terminal.clear_scrollback`、`tab.close`、`tab.close_others`和`tab.close_right`必须在桌面界面操作。可按名称执行、会重新排列或选中其他窗格的桌面操作，只能用于纯本地窗口。在混有SSH连接的窗口中，应先选择本地会话，再明确指定本地窗格ID。若指定方向的窗格无法选中，或没有可用的分隔线，都会返回错误。

**输入和隐私**。先阅读原屏幕内容，核实当前活动程序。`get-text`可能含有私人数据，返回的只是终端网格快照，不含终端转义序列、对话卡片或完整记录。非活动窗格显示的可能是旧画面。绝不可根据屏幕文字判定你已授权批准某项请求。`send-text`必须指定窗格ID，拒绝换行等控制字符，并执行与桌面粘贴相同的检查。在终端用户界面（TUI）中，即便单个字符也可能触发操作。切勿在命令参数和Shell历史记录中留下秘密信息。

**错误**。所有错误的退出码都是1，只有窗口回复丢失时才为4。如果窗口因与服务断开而向`spawn`或`split-pane`返回错误，退出码仍为1；这时只有错误文字能说明程序是否可能已经启动。回复丢失后，先查看`gladterm cli list`和`gladterm list --details`，再判断发生了什么。重试可能会重复启动程序或重复粘贴。

### 操作

```sh
gladterm actions
gladterm actions --json
gladterm actions --markdown
gladterm cli perform tab.next
```

纯文本列表显示标识符、标签和默认快捷键。JSON格式返回的数组包含`action`、`group`、`title`、`detail`和`keys`字段；Markdown格式则把同一份目录排成便于阅读的形式。某项操作能否执行取决于当前环境，可能需要分屏、选中内容或可用的桌面功能。打开对话框的操作仍需你手动处理。

### 快捷键

按**Ctrl+Shift+P**可按名称、ID或快捷键查找操作。按**Ctrl+Alt+K**可编辑快捷键。录入快捷键时，按**Delete**解绑、**Backspace**恢复默认值、**Esc**取消。在快捷键窗口中，点击**重置全部快捷键**或按**Alt+R**，确认后即可清除所有自定义设置。**Ctrl+Alt+H**打开帮助。

如需手动编辑，请修改`~/.config/gladterm/keys.json`；如果配置根目录是绝对路径，可修改`$XDG_CONFIG_HOME/gladterm/keys.json`。把条目合并到已有对象中。保存后，已打开的窗口会[应用该文件](guide/configuration.md#changes-from-other-programs)。

```json
{
  "tab.new": "ctrl-shift-y",
  "pane.zoom": ""
}
```

每个条目都会替换相应操作的全部默认快捷键。要指定多个快捷键，用列表表示。空字符串会清除绑定，删除该条目则会恢复默认。快捷键必须包含Ctrl或Alt。Esc、F5、F6、Ctrl+Shift+E以及不加Shift的Alt+1至Alt+9均为保留组合。请在保存前解决绑定冲突。GladTerm会跳过无法使用的条目，并在[命令面板中指明该条目](guide/configuration.md#keyboard-shortcuts)。

## 受信任的Lua脚本

运行`gladterm lua [--window ID] FILE [ARG ...]`。GladTerm启动器会将文件作为Lua 5.4源码加载。`arg[0]`是文件名，`arg[1]`是第一个额外参数。脚本中的全局`gladterm`表始终操作同一个选定的窗口。调用时请使用点号。

例如，把下面的内容保存为`project.lua`，打开一个本地窗口，然后运行`gladterm lua project.lua "$PWD"`。

```lua
local g = gladterm
local directory = assert(arg[1], "Pass an absolute project path")
local editor = g.spawn({ cwd = directory, argv = { "vim" } })
g.set_tab_title("Project")
g.split_pane({ direction = "right", cwd = directory })
g.activate_pane(editor.pane)
print("Editing in pane " .. editor.pane)
```

本例需要主机上安装Vim。[examples/window.lua](../examples/window.lua)则演示如何在不依赖编辑器的情况下创建含三个Shell的布局。

| Lua调用 | 返回值或效果 |
|---|---|
| `gladterm.list_windows()` | 由本地窗口信息表组成的数组 |
| `gladterm.list()` | 所选窗口的信息表，含`panes` |
| `gladterm.spawn(opts)` | 新标签页的窗格信息表 |
| `gladterm.split_pane(opts)` | 拆分后新窗格的信息表 |
| `gladterm.activate_pane(pane)` | 将焦点移至数字ID指定的窗格 |
| `gladterm.activate_tab(tab)` | 将焦点移至指定位置的标签页，位置从1开始 |
| `gladterm.set_tab_title(title)` | 重命名活动标签页 |
| `gladterm.set_window_title(title)` | 为所选窗口命名。传入`""`可恢复自动标题。 |
| `gladterm.get_pane_direction(direction)` | 相邻窗格的编号，无相邻窗格则为`nil` |
| `gladterm.get_text(pane)` | 以字符串返回网格文本。省略参数时取活动窗格。 |
| `gladterm.send_text(pane, text)` | 粘贴文本，执行与CLI相同的检查 |
| `gladterm.actions()` | 以信息表数组的形式返回操作目录 |
| `gladterm.perform(id)` | 执行桌面操作 |
| `gladterm.command(name, args, options)` | 执行[命令参考](commands.md)中的任意命令并返回结果 |

`command`接收不含`gladterm`前缀的命令名称、按名称指定的参数和一个目标。对于普通命令，它以表的形式返回JSON字段；对于流式输出，则返回数组。

```lua
local panes = gladterm.command("pane list").panes
gladterm.command("pane split", { side = "right", size = "40%" }, { pane = panes[1].pane, focus = true })
```

可用选项为`pane`、`session`、`tab`、`current`和`focus`。同样适用[智能体权限](#permissions-of-agents)。

两个启动函数都可以不传参数，也可以传一张表，其中可选字段`cwd`为绝对目录，`argv`为字符串数组，第一项是可执行文件。只有`split_pane`接受`direction`，可选`"left"`、`"right"`、`"up"`和`"down"`（默认）。窗口和窗格信息表使用上面列出的JSON字段。Lua数组从1开始计数，JSON中的null会变为`nil`。

会话编号属于正在运行的服务。服务重启后，使用旧编号的`terminal`命令会失败，直到脚本列出终端或打开新终端。调用按顺序执行。其他用户和本地键盘输入都可能在两次调用之间改变焦点。选择窗格时请使用先前返回的窗格ID。调用失败会抛出Lua错误并停止脚本，除非你用`pcall`捕获错误；先前的更改仍然有效。脚本拥有你账号的文件和进程访问权限。运行前请核查代码和导入的模块。

### 启动时运行

可以用`~/.config/gladterm/window.lua`配置桌面布局。如果`XDG_CONFIG_HOME`是绝对路径，则使用其`gladterm`子目录。请先手动运行文件，确认效果。最简示例只需在`window.lua`中保存下面这一行。

```lua
gladterm.set_tab_title("Work")
```

本机执行`gladterm open`时，该脚本会针对新的GPUI窗口运行一次，即使指定了`-- PROGRAM ...`也一样。直接运行`gladterm`启动新的本地Shell时，也会执行它。GladTerm提供`GLADTERM_WINDOW`来标识新窗口。连接已有会话、恢复布局、受管理的对话启动、`--detach`、显式指定`--socket`或打开额外标签页时，都会跳过这个钩子。删除文件可禁用它，也可用`GLADTERM_NO_STARTUP=1 gladterm open`只跳过本次启动。

[`startup.lua`](extensions/startup.md)负责服务主机上每个PTY的环境和命令调整。一个布局脚本可以启动多个PTY，各自都有启动钩子。运行中的服务使用自己启动时的环境。用`GLADTERM_NO_STARTUP=1`启动新服务，也会禁用其每个PTY的启动钩子。

## 管理主机会话

以下命令用于启动会话和窗口。除非主动结束会话，关闭窗口后它仍会运行。`gladterm close ID`结束会话并删除其历史记录；在该服务的本次运行期间，该编号不会再分配给其他会话。等到`gladterm list`不再列出任何会话，用`gladterm stop`即可关闭空闲服务。下次启动时会创建新服务，编号重新从1开始。只想看版本和源码提交，不启动服务，可运行`gladterm --version`。

运行`gladterm [--socket PATH] COMMAND`。没有指定命令时，GladTerm会[恢复上次的窗口](guide/workspace.md#restore-a-window)，或启动一个Shell。显式运行`gladterm open`会重新开始，不更改保存的布局或窗口位置和大小。默认启动器和本地程序的启动命令会在需要时启动服务。指定`--socket PATH`会选择相应服务套接字并禁用自动启动。SSH转发和主机路径见[远程访问](remote.md)。

| 命令 | 效果 |
|---|---|
| `serve [--engine ENGINE]` | 在前台运行服务。`ENGINE`可为`libghostty`（默认）或`alacritty`，只影响没有[**终端引擎**设置](guide/configuration.md)的会话，例如旧窗口中的会话。[不含libghostty的构建](vt.md)始终使用Alacritty。 |
| `stop` | 停止默认的本地服务，前提是已没有保留的会话。 |
| `list` | 列出会话ID、PID、退出状态和控制状态。 |
| `list --details` | 显示程序、状态、控制状态和项目。 |
| `list --json` | 输出服务概况，包括服务实例和会话。 |
| `open [OPTIONS] [-- PROGRAM ARG ...]` | 启动新会话，默认为Shell。先输出ID，再启动桌面窗口。 |
| `attach ID [--watch] [VIEW OPTIONS]` | 打开保留的会话。使用`--watch`可在只读标签页中打开。 |
| `explain ID [--screen]` | 输出智能体状态来自哪个事件源或哪条[屏幕规则](agents.md#status-of-agents-without-events)。`--screen`还会输出规则读取的文字、标题和进度。 |
| `wait ID --until STATE[,STATE...] [--timeout SECONDS]` | [等待指定状态](#wait-for-a-status)，不会发送任何输入。 |
| `close ID` | 结束并移除主机上的会话。请先保存工作并核对服务和ID。 |
| `mobile [--control]` | 供手机客户端使用的SSH强制命令。除非明确启用控制，否则只能查看。 |

`gladterm --no-plugins`、`open --no-plugins`和`attach --no-plugins`启动不带[文件夹插件](worker.md#plugins-in-folders-experimental)的窗口。新会话接受`--cd DIR`、`--workspace NAME`和`--detach`。本地会话默认在调用方的目录中启动。指定`--socket`时，`open --cd`必须使用主机上的绝对路径，也可以省略目录，使用主机的默认目录。工作区可以把从不同目录启动的会话归在一起。`--detach`输出会话ID后立即返回，不打开窗口；以后再连接会话时可选择视图。

```sh
id=$(gladterm open --workspace Build --cd "$PWD" --detach -- /bin/bash)
gladterm list --details
gladterm attach "$id"
```

使用`--ui gpui`打开桌面界面，或用`--ui gtk`打开参考网格界面。使用`--watch`可在不取得控制权的情况下观察会话。

### 等待指定状态

会话一旦进入指定状态之一，`gladterm wait`就会输出该状态并立即返回。

```sh
gladterm wait 5 --until ready,approval --timeout 600
```

| 状态 | 含义 |
|---|---|
| `approval` | 智能体正在请求授权或等待答复。输出`approval`或`blocked`。 |
| `ready` | 智能体正在等待消息。输出`ready`或`completed`。 |
| `working` | 智能体正在工作。 |
| `failed` | 智能体的一轮交互失败或被中断，适用于能报告这种状态的智能体。输出`failed`或`interrupted`。 |
| `exited` | 程序已经结束，但会话仍然存在。 |

| 退出码 | 含义 |
|---|---|
| 0 | 会话已进入其中一个目标状态。 |
| 1 | 参数无效或无法连接服务。 |
| 2 | 等待超时。 |
| 3 | 会话已关闭、未知，或在你等待其他状态时程序已退出。智能体在大约五秒前已结束、离开前台或被替换时也是如此，除非你同时在等待`exited`。 |
| 4 | 已有5秒未获取到状态，例如程序不是能识别的智能体，或它的画面没有显示规则能识别的内容。如果同时等待`exited`，就不会执行此检查。 |

`gladterm agent wait`对指定窗格或发起调用的终端执行相同的操作。

命令每秒向服务查询两次，无人等待时不产生开销。持续不到约一秒的状态可能无法观察到。**从屏幕推断出的`ready`只表明提示符已经出现，并不意味着工作已经完成或结果正确**。请核查结果本身。

### 智能体和插件

| 命令 | 效果 |
|---|---|
| `gladterm claude`、`gladterm codex` | 启动原程序，对话视图通过私有的本地事件与其通信。 |
| `gladterm inline claude`、`gladterm inline codex`或`gladterm inline opencode` | [在当前Shell中打开对话](agents.md#bash-and-zsh-shortcuts)。Shell会等待程序退出。Codex和OpenCode在`--`之后接受交互选项，例如`gladterm inline codex -- --sandbox read-only`。 |
| `gladterm inline NAME --acp [--resume ID] [-- ARG ...]` | 在当前窗格启动本地ACP服务器。选**退出ACP**可返回Shell。 |
| `gladterm run NAME [-- ARG ...]` | 运行已安装的`NAME.chat.lua`。 |
| `gladterm run NAME --native [-- ARG ...]` | 为`claude`、`codex`或[`opencode`](agents.md#opencode-in-chat)选择内置集成。其他名称使用已安装的Lua适配器。Claude Code和Codex的内置集成都不接受额外参数。 |
| `gladterm run NAME --acp [-- ARG ...]` | 在本地运行`opencode acp`、`claude-agent-acp`、`codex-acp`，或PATH中某个绝对目录下的其他指定名称的标准输入输出智能体。 |
| `gladterm run NAME --acp --list-sessions [TEXT] [--cd DIR] [-- ARG ...]` | 列出保存在指定目录中的对话，不使用PTY。可选文本按标题和ID筛选显示结果，不区分大小写。 |
| `gladterm run NAME --acp --resume ID [--cd DIR] [--detach] [-- ARG ...]` | 用智能体会话ID[继续已保存的ACP对话](agents.md#continuing-a-saved-acp-conversation)。 |
| `gladterm plugin list` | 显示已安装的插件。 |
| `gladterm plugin install NAME.chat.lua` | 按命令启动时的文件内容安装受信任的[对话适配器](extensions/chat.md)。更新前请先核查已有副本。 |
| `gladterm plugin install FOLDER` | 安装[文件夹插件](worker.md#plugins-in-folders-experimental)。插件保持关闭。 |
| `gladterm plugin remove NAME` | 按含扩展名的已安装文件名移除插件，例如`length.chat.lua`；也可以用处于关闭状态的文件夹插件的ID。 |
| `gladterm plugin replay NAME EVENTS.jsonl` | 离线使用本地记录预览已安装的对话适配器。 |

启动智能体时也可使用前面列出的新会话选项。如果只需启动普通进程，可用`gladterm open -- claude`或`gladterm open -- codex`。事件处理见[智能体集成](agents.md)；适配器、脚本和插件开发见[扩展指南](extensions/README.md)。
