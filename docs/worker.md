# 写一个可热重载的插件

GPUI 默认按前台程序选择适配器。没有匹配项时使用 [Rust Lens](../native-ui/src/lens.rs)。它会识别标题、链接、Diff 和已测试的 Claude Code 主题选择页，也提供本地 `/upper` 变换。可以用 `--plugin` 换成自己的 Lua 脚本或预编译的 Rust 程序。三种方式都能[叠加 JSON 规则](extensions.md)。一次只选择一个投影实现。切回网格后，Reader 的工作线程会退出。

## 扩展点一览

以下是当前 Linux GPUI 客户端和后台公开给用户的入口。可以同时启用一个 Reader 和多份规则。选择其他 Reader 会替换当前投影。表中没有的回调名称不能直接写进脚本。

| 位置 | 当前可以做什么 | 入口 |
|---|---|---|
| 每个新 PTY 执行目标程序前 | 设置参数、环境、工作目录，或启动包装程序。重新连接不会再次执行 | [全局启动脚本](startup.md)，Lua 或可执行程序 |
| 指定程序启动前 | 取得项目目录、参数、独立日志路径，选择 CLI 并配置其公开事件源 | [启动适配器](#编写启动适配器)的 `launch(ctx)` |
| 进入或重载 Reader | 按前台程序选择适配器，每个标签可以覆盖、禁用、重载 | [自动选择](#按前台程序选择适配器)、Plugins、F5 |
| VT 解析后、Reader 排版前 | 处理可见逻辑行，隐藏、替换、重组段落，定义编辑器与只读状态。重绘可合并，滚动会重读 | [`screen`](#事件与返回值) |
| 应用事件进入 Reader 时 | 处理显式绑定的事件文件，首批回放与后续追加分开处理，组织多轮消息和工具状态 | [`events`](#用-lua-接自己的事件文件)，含 `initial` 和 `records` |
| 新程序的 Chat 消息、工具和状态 | 为每个会话提供事件来源，映射到共用对话界面，声明受限的输入能力 | [NAME.chat.lua 和离线回放](chat-adapters.md) |
| 主投影完成、富文本排版前 | 按文字叠加样式、复制按钮或只读限制。规则不读取草稿 | [JSON 规则](extensions.md) |
| 文档渲染和交互 | 段落、Markdown、代码、Diff、折叠卡、进度、信息字段、行内操作、按钮和表单 | [排版](#编排输出和输入区)、[行内操作](#在文字旁插入操作)、[表单](#给卡片操作加表单) |
| 草稿编辑和复核 | 声明编辑区、模板、斜杠补全、追问和可复核提示符。明确点击或按快捷键触发变换，结果返回本地编辑器 | [输入模板](#输入模板和原屏复核)、[`draft`](#添加草稿操作)及其 `action`、`fields` |
| 自定义停靠视图 | 打开时按项目根目录生成内容，用户点击后更新 | [Lua 视图](#添加自己的停靠视图)的 `open` 和 `click` |

### 内置 Chat 和原版程序

Claude Code 和 Codex 的托管会话使用内置 Rust 适配器。上表的屏幕、事件和草稿请求可以用于自己的 Reader。内置 Chat 另提供两种[可组合的 Lua Hook](#给内置-chat-添加-lua-hook)。普通终端没有公开逐字节 PTY、VT 状态写入、任意按键、剪贴板、选择、菜单、GPU 绘制或任意会话生命周期回调。

* [Claude 适配器](../src/bin/gladterm-claude.rs)登记 `SessionStart`、`UserPromptSubmit`、`MessageDisplay`、`PreToolUse`、`PostToolUse`、`PostToolUseFailure`、`PermissionRequest`、`PermissionDenied`、`Interrupt`、`Stop`、`StopFailure`。它只记录筛选后的观察结果。提交标记不带提问正文。官方的 [UserPromptSubmit](https://code.claude.com/docs/en/hooks#userpromptsubmit) 可以由用户自己的钩子阻止提交或添加上下文。[MessageDisplay](https://code.claude.com/docs/en/hooks#messagedisplay) 可以替换原版界面的增量显示，不能改变会话记录或模型上下文。该事件始于 [Claude Code 2.1.152](https://github.com/anthropics/claude-code/blob/main/CHANGELOG.md#21152)。
* [Codex 适配器](../src/bin/gladterm-codex/events.rs)通过 [app-server](https://developers.openai.com/codex/app-server/) 观察线程状态、轮次开始和结束、项目开始和完成、助手增量、三类审批请求、请求解决和错误。没有调用 `turn/start` 或代答审批。Codex 自己的 [Hooks](https://developers.openai.com/codex/hooks/) 另行配置。
* [Chat 提交](../native-ui/src/chat.rs)在 Claude Code 和 Codex 中都可以直接发送。普通 Reader 的[复核粘贴](../native-ui/src/main.rs)只把文字写入原屏，随后可继续编辑。原始终端、其他客户端和工具输入不会经过 Chat 草稿。

### 给内置 Chat 添加 Lua Hook

在仓库根目录执行以下命令，在自己的本地 Chat 中试用。默认不加载示例。

```sh
dir="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/chat-hooks"
mkdir -p "$dir"
cp -i plugins/chat-hooks/10-privacy.lua "$dir/"
cp -i plugins/chat-hooks/20-language.lua "$dir/"
```

回到托管 Chat 按 **F5**，输入 `你好 private@example.com` 后按回车。先看到“请用中文回答。”以及下一行“你好 [email]”。检查后再次发送。含 `PRIVATE:` 的提问会被拦截。移走脚本后在每个已开的 Chat 按 F5 可停用。[邮箱示例](../plugins/chat-hooks/10-privacy.lua)只替换一个固定邮箱，[语言示例](../plugins/chat-hooks/20-language.lua)匹配常用汉字区间，可能把日文或代码当成中文。

此目录中的普通 `.lua` 文件按文件名排序运行，前一个脚本的结果是下一个脚本的输入。每个脚本在当前 Chat 的工作线程上有独立的 Lua 状态，重载或退出视图会重建或释放。入口为 `function handle(event)`，其中 `event.harness` 是 `claude`、`codex` 或第三方 Chat 适配器的文件名去除 `.chat.lua`。[ACP 模式](agents.md#双向-acp)使用启动时指定的 NAME，同一个名称的两种模式使用相同的 Hook。只写草稿的 Chat 没有发送操作。

| event.kind | event.text | 处理时机 |
| --- | --- | --- |
| `before_prompt_send` | 当前草稿 | 点击 Send 或回车。修改后显示新草稿，确认时重新执行整条链，重复处理同一内容应保持不变 |
| `before_message_display` | 当前累计的助手正文 | 每批事件对有变动的消息执行一次，在 Markdown 排版之前。重新加载也会处理已有记录 |

`event.initial` 指示本次是否读入初始记录，`event.complete` 表示消息在适配器中已结束，提交草稿时两者分别为 false 和 true。返回 `{}` 保持原文，`{text = "…"}` 替换文本，`{block = "原因"}` 中止处理。返回的正文最多 64 KiB，发送仍受 8 KiB 和原屏状态限制。输入脚本失败时保留草稿，输出处理出错时请按 F6 查看原屏。脚本改不了工具、审批或发送条件。

使用[受限 Lua](../shared/lua_script.rs)，每个状态 8 MiB，每次调用约 200 万条指令或 100 毫秒的预算，按指令间隔检查。没有文件和网络访问。只加载可信脚本，脚本能看到提问和回复。原屏和事件文件仍可含未过滤的回复，流式片段也可能先出现敏感文本，不能把显示过滤当作安全边界。

### 如果要增加翻译或脱敏

以下为扩展建议。输入时先让用户选择偏好语言，自动模式只统计自然语言，排除代码、路径和引用。短句或混合语言优先沿用会话偏好。若希望原模型直接按指定语言回答，可通过原程序的提交钩子添加语言偏好。若想保持原对话，按段异步翻译已完成的自然语言，保留原文、代码、链接目标和审批原文。历史回放不应再次向原模型提问。

敏感信息需要在交给原程序之前检查。把修改后的内容交给用户复核，必须脱敏的路径在检测失败时保留草稿并停止发送。显示时遮盖只改变视图，原屏、日志、剪贴板和原程序上下文可能仍有原文。外部模型可由独立进程按需运行并在多个会话间共享，避免在绘制、每次按键或每个增量上运行推理。现有 Lua Reader 无法自行访问网络或启动模型。独立可执行插件具有本机用户权限，需要单独处理权限和数据边界。

## 添加自己的停靠视图

想在终端旁常驻一组命令或检查清单，可以写一个本地 Lua 视图。它和标签的 Reader 独立，切换标签不会读入新标签的终端内容。试用 [snippets.lua](../plugins/views/snippets.lua) 时，在仓库根目录运行以下命令。

```sh
views="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/views"
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

按 **Ctrl+Shift+L** 打开 Layout，选 [**snippets**](images/native-dock-plugin.png)。只有这一个视图插件时可按 **1**。点 **Show Rust checks** 切换命令列表，点一行的 **Copy** 复制该行。命令不会自动进入终端。编辑安装副本后点 **Reload** 重新加载，视图内的临时状态随之重置。点视图标题栏的关闭按钮释放实例。要卸载，关闭它并删除安装副本。

每次打开布局菜单只列出目录里的普通文件，选中时才运行。文件名为 `名称.lua`，名称以 ASCII 字母或数字开头，可含字母、数字、点、横线和下划线。和 Reader 一样，只有绝对路径的 `XDG_CONFIG_HOME` 会生效，否则使用 `~/.config`。视图不用 `plugin install`。

例如，将下面的文件保存成同一目录里的 `review.lua`，重新打开 Layout 后选择 **review**。

```lua
local checked = false
function view(event)
    if event.id == "check" then checked = not checked end
    return {
        {kind = "heading", text = "提交前检查"},
        {kind = "text", text = event.root},
        {kind = "copy", text = "git diff --cached --check"},
        {kind = "button", id = "check", text = checked and "已检查，点此撤销" or "标记为已检查"},
    }
end
```

`view(event)` 首次收到 `kind = "open"`。点击普通按钮后再收到 `kind = "click"` 和按钮 `id`。每次返回完整的新布局，按数组顺序从上到下排列，超出视图后可滚动。复制按钮由宿主绘制和处理，不回调 Lua，也不接收隐藏的复制值。

- 返回 1 至 64 行，每行的 `kind` 取 `heading`、`text`、`copy` 或 `button`。`text` 是一行非空的可打印文字，最多 1024 个字符。按钮还需要同一布局中唯一的 `id`，长度 1 至 32，仅限 ASCII 字母、数字、横线和下划线。
- `event.root` 是控制端本地项目路径。远端会话也只使用本地视图。本接口不提供终端屏幕、键盘、剪贴板读取、文件读写、网络或命令执行。要按输出内容排版，请用下文的 Reader。
- 每个打开的视图有独立的 Lua 工作线程。脚本最多 256 KiB，Lua 堆上限 8 MiB，加载与每次回调各约 200 万条指令或 100 毫秒，按先达到的限制报错。出错时视图显示原因，修正后点 **Reload**，Shell 仍可使用。仅安装你信任的脚本。Lua 钩子无法中断正在执行的 C 函数，同一进程内也无法隔离虚拟机本身崩溃。

构建后可用 `native-ui/tests/run.sh native-ui/tests/dock_plugin.py` 在独立 HOME 和 Xvfb 里测试安装、切换命令、复制、超时、修复后重载及关闭。

## 管理当前标签的插件

在 GPUI 窗口按 **Ctrl+Shift+P**，点 **Install / update…**（I）选择本机的 Lua 插件、启动适配器或 JSON 规则。也可以复制文件的绝对路径，点 **Paste path**（P）。安装对当前用户的所有标签可用，选用哪一个 Reader 则由每个标签单独决定。

检查来源、目标、权限和内容。更新时选择同名文件，[核对改动](images/native-plugin-update.png)。红色显示被替换的行，绿色显示新内容。点 **Back**（退格）取消，点 **Install** 或 **Update**（Y）保存预览中的版本。预览期间如果已装副本被修改，请重新选择文件并核对变化。预览只检查 Lua 语法或 JSON 规则，不运行插件，也不会下载依赖。

回到列表后按空格选中高亮项，再点 **Apply**。如果你更新了当前正在使用的插件，直接关闭面板会暂停关联的 Reader，按 F6 可显式重载。其他窗口按 F5 重载。启动适配器的启动命令只在新会话生效。

也可用终端安装，无需图形桌面或运行中的后台。下面的例子把仓库里的三个文件复制到本机，安装过程不会执行插件。

```sh
./gladterm plugin install plugins/lens.lua
./gladterm plugin install plugins/guide.json
./native-ui/build.sh --example rust_lens
./gladterm plugin install --native native-ui/target/release/examples/rust_lens
./gladterm plugin list
```

1. 在终端里运行 `cat tests/guide.txt`。按 **Ctrl+Shift+P** 或从左上角图标菜单选择 **Plugins**，打开[当前标签的插件面板](images/native-plugins.png)。X11 输入法开启时根据底部提示先完成选词。
2. 选中 lens.lua，再点 guide.json。也可以用 ↑ ↓ 移动、空格选中。只能选择一种 Reader，多份规则按选中顺序叠加。再点一次规则即可移除。点 **Apply** 或回车会立即打开 Reader。按 Esc 放弃本次选择。面板打开期间原 Reader 实例已停止。若没有更新当前插件，取消时会恢复之前的阅读状态。
3. 要热重载，修改 `plugin list` 列出的安装副本，在 Reader 按 F5。要回到网格但保留这组选择，按 F6。要清空当前标签的插件选择，在面板点 **Disable** 或按 Delete。此后 F6 发送给应用，重新启用用 Ctrl+Shift+P。草稿保留在原标签内。
4. 要卸载，先对使用该插件的标签停用或换掉它，再运行例如 `./gladterm plugin remove lens.lua`。删除的是安装副本。没有常驻监视器，已在运行的实例不会被其他进程远程终止。若插件出错，输入暂停以保护终端，可重新打开面板选 Rust Lens 或 Disable。

插件目录为 `$XDG_CONFIG_HOME/gladterm/plugins`，未设置绝对路径时用 `~/.config/gladterm/plugins`。如果主目录也是相对路径，管理命令会要求设置绝对路径。仅列出普通文件，卸载只接受列表中本地文件的文件名。文件名用 ASCII 字母、数字、点、横线和下划线，以字母或数字开头。Lua 用 .lua，规则用 .json。安装无扩展名的可执行文件必须指定 `--native`，仅用于完全信任的本地程序。命令行安装不会覆盖同名文件。Reader 在应用时检查脚本和规则内容。不要将插件目录交给不可信的进程写入。

选择仅在当前标签存活期间保留。新建、重新连接和按 R 恢复的标签默认按前台匹配，具有本机事件绑定的控制标签优先选择 Session events。接回时可以用 `--plugin` 或 `--events` 指定其他来源。

## 编写启动适配器

当程序能提供结构化输出，或能用官方钩子写事件时，把启动和阅读写进同一份 `NAME.adapter.lua`。如果只需改变可见文字的排版，直接使用[按前台匹配的脚本](#按前台程序选择适配器)。两者都不需要改 GladTerm 源码。

**先试 Bash**　在 Linux 上[构建并运行同一版本的后台与客户端](../native-ui/README.md#构建和运行)。先阅读 [status.adapter.lua](../plugins/status.adapter.lua)。启动适配器可以用当前用户权限运行任意程序，安装和列出插件不会执行它。在另一个终端运行以下命令。

```bash
./gladterm plugin install plugins/status.adapter.lua
./gladterm plugin list
./gladterm run status
```

1. 在新 Bash 中输入 `true`，回车，再运行 `sh -c 'exit 7'`。按 F6，最近的结果排在最前。点 Collapse finished 收起退出码为 0 的结果，退出码 7 仍然可见。点 Expand finished 还原。按 **Ctrl+Shift+E** 打开三行草稿框。
2. 点 **Directory** 插入 `pwd`，按 Ctrl+A 选中，再按 **Alt+2** 生成 `help pwd`。点 **Review paste** 核对原屏和草稿。点 **Paste once** 后仍能在 Bash 里编辑，按回车才执行。只想做笔记时，用 **Quote** 引用退出状态，再点 **Copy draft** 复制。
3. 关闭窗口后用 `./gladterm attach ID` 接回。F6 重读当前 PTY 的日志。可用 `./gladterm list` 查编号。也可以从 `./gladterm run status --cd ~/项目 --detach` 开始，稍后再接回。
4. 修改插件目录里的安装副本，按 F5 重载阅读逻辑和输入模板。启动参数的变化要到下一次 `run` 才生效。结束示例后，确认工作已保存，执行 `./gladterm close ID` 回收这个会话及日志。用 `./gladterm plugin remove status.adapter.lua` 卸载。卸载不会结束运行中的 Bash。

[![在 Bash 退出结果下方用模板编辑 help pwd](images/native-adapter-input.png)](images/native-adapter-input.png)

示例使用跳过个人初始化文件的交互式 Bash，在每次显示提示符前用内置 `printf` 追加序号和退出码。首次是启动提示。回车空行也可能出现新提示，退出前没有再显示提示符的命令不会产生结果。日志不包含命令正文、输出或路径。最多记录 8192 次提示，界面显示最近 8 个结果。达上限后可另开会话。这个示例不会修改日常 Shell 配置。

### 启动与阅读分开执行

| 入口 | 由谁调用 | 输入和返回值 |
|---|---|---|
| `launch(ctx)` | 用户执行 `./gladterm run NAME [--cd DIR] [--detach] [-- ARG ...]` 后，新 PTY 内的[启动器](../src/bin/gladterm-adapter.rs)调用一次 | `ctx.cwd` 为绝对工作目录，`ctx.events` 为已创建的私有 JSONL 路径，`ctx.args` 是分隔符后的参数数组。返回 `{argv = {"程序", "参数"}, env = {EVENT_LOG = ctx.events}}`，环境表可省略。 |
| `handle(event)` | 按 F6 打开 Reader、按 F5 重载或有新记录时，由控制端的阅读插件调用 | `event.kind == "events"`。按 `event.initial` 和 `event.records` [读取批次](#用-lua-接自己的事件文件)，返回 `readonly`、`blocks` 和可选的 `sections`、`composer`。 |

两个入口使用[相同的受限 Lua 环境](../shared/lua_script.rs)，各自创建独立的 Lua 状态。不要靠全局变量从启动端传值到阅读端。启动器先进入 `ctx.cwd`，未传 `--cd` 时为调用端当前目录。它直接执行 `argv`，不会展开通配符、变量或命令替换。请把参数逐项放入表中。需要 Bash 等解释器时，不要把参数插入命令字符串。自定义程序继承后台环境及[启动脚本](startup.md)所做的环境修改。

让程序通过自己支持的配置或参数把事件追加到 `ctx.events`。也能启动可信的独立 Rust 桥接程序。原屏的 stdin、stdout 和 stderr 仍连接 PTY。终端无法补造程序未暴露的消息或输入状态。没有事件时检查程序的事件来源和权限，按 F6 回原屏。

**自定义输入区**　在第一次返回结果时给出 [`composer`](#编排输出和输入区)，可指定标题、提示文字、行数、等宽字体和宽屏侧排。只在启动适配器的阅读器（文件名以 `.adapter.lua` 结尾）中生效。布局在本次阅读期间固定。事件接口不接收草稿正文和键盘输入。只读窗口不显示输入区。

### 输入模板和原屏复核

在 `NAME.adapter.lua` 顶层声明可选的 `input` 表。模板与复核规则可以分别使用。控制端在第一次调用 `handle` 前读取一次，按 F5 重新加载。只有 `gladterm run NAME` 启动并自动绑定的本地适配器会话能用这些声明，接回同一会话也可以。手动绑定 `--events FILE --plugin FILE` 的自定义脚本只能使用本地编辑和复制。

```lua
input = {
    templates = {
        {label = "Directory", text = "pwd"},
        {label = "Bash help", text = "help ${selection}"},
        {label = "List files", text = "ls -la"}
    },
    commands = {
        {name = "branch", text = "git branch --show-current"},
        {name = "files", text = "ls -la"},
        {name = "help", text = "help ${selection}"},
        {name = "status", text = "git status --short"}
    },
    review = {program = "bash", prompt = "status$ "}
}
```

- **按钮**按顺序绑定 Alt+1 到 Alt+3，只有打开草稿时可用。标签互不重复，最多 18 个字母、数字、空格、短横线或下划线。每段模板最多 8192 字节，可换行。模板只改本地文字，不能执行命令。事件回调返回的 `actions`、`input` 不会注册操作。
- **选区**默认由模板覆盖。用一次 `${selection}` 可把选区原文放到指定位置，没有选区时光标停在那里。模板不做 Shell 转义，引用内容中的特殊字符可能改变命令含义。
- **复核**默认关闭。开启后，`handle` 须返回 `readonly = false`，只读规则仍可撤下入口。前台可执行文件名必须匹配 `program`，提示符是 1 到 128 字节的可打印 ASCII 整行文本，须包含非空格字符。末尾空格计入光标列。只接受最新画面中未软换行的主屏提示行，且程序须开启括号粘贴、未接管鼠标。前台程序切换后用 F5 重新识别。`codex` 和 `claude` 使用各自的内置限制。
- **粘贴**只接受 8 KiB 内的单行可打印文字。复核会离开事件流。点 **Paste once** 时后台重新检查画面版本、前台进程组和程序名。画面改变会取消复核，草稿仍留在标签内。GladTerm 不附加回车。

提示行匹配只能检查可见文字和光标，无法证明程序内部输入为空、正在编辑文字或没有等待确认。主屏程序也可能把粘贴当成操作。只在熟悉的文本提示符使用复核，登录、授权和确认应回原屏处理。

### 自定义追问

在[上面的 Bash 示例](#编写启动适配器)里运行 `true` 和 `(exit 7)`，按 F6 和 Ctrl+Shift+E。在退出码为 7 的卡片上点 **Follow up…**，选 **Diagnose**，输入备注，点 **Add to draft**。草稿会追加该卡片的标题、退出状态、完整问题和备注。关闭 Quote details 会省去退出状态。多行追问可复制，Bash 的单行粘贴限制仍然生效。

[![针对实际 Bash 退出结果选择排查问题并填写中文备注](images/native-follow-up.png)](images/native-follow-up.png)

在安装副本的顶层 `input` 表内设置 `follow_up`。例如，把 [status.adapter.lua](../plugins/status.adapter.lua) 里的同名字段替换成下面这组，保存后按 **F5**。

```lua
follow_up = {
    {label = "解释", text = "这个退出码能说明什么？"},
    {label = "排查", text = "排查这个问题还需要哪些信息？"},
    {label = "复现", text = "如何在干净的 Shell 里复现这个结果？"}
},
```

提供 2 到 6 个问题。标签遵循上面的按钮规则，在这组问题中保持唯一。每个问题是一行非空文字，最多 240 个码点，不支持 `${selection}`。选择问题时可以预览全文。客户端在首次调用 `handle` 前读取问题，后续事件不能改写它们。手动绑定的事件插件和未声明问题的适配器使用内置问题。

追问适用于 `kind="activity"` 且状态不是 `attention` 的卡片。进度更新保留填写中的备注。标题、状态、正文或 ID 变化时，需要复制备注并重新打开表单。请为不同任务分配不同的 ID。客户端无法区分所有可见信息及 ID 都相同的任务。

### 草稿历史与补全

在可编辑的 Reader 草稿中试用。原始终端仍把 Ctrl+R、Tab 等按键交给前台程序。

| 操作 | 效果 |
|---|---|
| Ctrl+S | 保存当前草稿，不动剪贴板和原屏。 |
| Ctrl+R 或 History | 打开本标签的历史，输入文字按子串查找，忽略大小写。方向键或滚轮选择，回车、Tab 或点击会用选中的整条历史替换当前草稿。想保留两份文字时，先用 Ctrl+S 保存。 |
| Esc 或 Cancel | 关闭搜索，恢复原文、光标和选区。Clear all 只清本标签的历史，保留当前草稿。 |
| 输入草稿前缀 | 从第三个 Unicode 码位起，在草稿末尾提示最近一条以相同文字开头的历史，区分大小写。按 Tab 或点击补全，Esc 收起。 |
| 在最后一行开头输入 `/` | 已声明 `input.commands` 的启动适配器会列出匹配项。用上下键或滚轮选择，按 Tab 或点击展开。回车换行，Esc 只收起列表。 |

| 按关键字找历史 | 输入斜杠选择命令 |
|---|---|
| [![在草稿中搜索 GIT](images/native-draft-history.png)](images/native-draft-history.png) | [![Bash 适配器的本地命令](images/native-slash-commands.png)](images/native-slash-commands.png) |

**记录范围**　Ctrl+S、点击 **Copy draft** 和经复核后由后台接受的草稿粘贴都会收录全文。接受粘贴不代表命令已执行。普通选区复制、原屏输入或粘贴、取消复核、搜索词都不收录。历史只在当前标签的内存中保存，最多 32 条不重复的非空白草稿，每条至多 8 KiB。重复使用会移到最前，超出条数后移除最旧一条。切换标签、F5、F6 会保留历史。分离、关窗或重启后无法从后台恢复。

**隐私**　历史和搜索词不会随事件请求交给适配器。补全可能在屏幕上显示以往的草稿，分享屏幕前可用 **Clear all** 清空历史。恢复后的文字和普通草稿一样，主动使用屏幕插件的 Transform 时会交给该插件。

**命令声明**　`commands` 只从启动适配器顶层的 `input` 读取，独立于三个按钮名额。最多 64 条，名称为 1 到 32 个 ASCII 字母、数字、短横线或下划线，不能重名。名称中省略开头的斜杠。每段 `text` 使用和按钮相同的文本限制。展开只替换行尾命令，保留前面的行。可用一次 `${selection}` 指定展开后的光标位置。例如输入 `/he`，按 Tab 再输入 `pwd`，得到 `help pwd`。列表不会探测 Shell、文件系统或原程序内部支持的命令。

若已安装旧版示例，可通过 `./gladterm plugin list` 找到安装副本，在它的 `input` 中加入上面的 `commands`，回到 Reader 按 F5。安装命令不会覆盖现有文件。

**安装和接回**　`run` 只接受已安装的名字，不执行项目目录下的同名文件或插件目录中的符号链接。插件列表中此类文件标为 Adapter。启动适配器需要自己的事件来源，不能在别的标签中当作普通屏幕插件勾选。在原标签的插件面板可以换成 Rust Lens 或 Disable。控制窗口重新接回时从本机插件目录读取同名 Lua 文件，不会重新执行启动命令。安装副本已被移除或出错时，按提示回到原屏。只读 `--watch` 和远端文件不会自动绑定。

**日志与信任边界**　每个 PTY 有自己的私有目录。事件文件是本机明文，分离窗口和关掉 Reader 都不会停止程序写入。关闭会话或正常停止后台会回收该目录，强制终止后台可能留下文件。Reader 只接受最多 1 MiB 的追加日志。自定义程序能以用户权限写文件，开发者须在写入端限制大小、过滤敏感字段。Lua 阅读环境的限制不能约束已执行的外部程序。这里的 [GPUI 测试](../native-ui/tests/adapters.py)覆盖了重连、卸载、热重载，以及编辑期间真实 Bash 命令结束时的光标和布局。

## 按前台程序选择适配器

通过 [`gladterm codex`](agents.md#一键启动-codex) 或 [`gladterm claude`](agents.md#一键启动-claude-code) 建立的本机会话默认选中内置 Session events。接回时显式指定的 `--plugin` 或 `--events` 优先。自动绑定的事件不会交给 `codex.auto.lua` 或 `claude.auto.lua`。要使用自己的屏幕适配器，可以在插件面板切换到 Match foreground app。

Linux 上，选择 [Match foreground app](images/native-prompt-plugins.png) 后，每次打开 Reader、按 F5 或恢复阅读标签都会重新匹配。默认按以下顺序选取。

1. 只在本机插件目录查找同名的 `程序名.auto.lua` 普通文件。例如 `codex.auto.lua` 可覆盖内置 Codex 适配器。不要把不希望自动启用的脚本命名成这种形式。
2. 内置 Codex、Claude Code 使用[本地草稿](agents.md#在原版应用里交接草稿)。其他程序使用 Rust Lens。
3. 在 Ctrl+Shift+P 面板选 Rust Lens、明确选择脚本或用 `--plugin` 打开时，直接使用指定插件。只读观察、已退出的 PTY 和 Session events 不会自动匹配 Lua。文件有误会暂停输入，可改选 Rust Lens 或 Disable。

例如，给 Bash 的 Reader 安装一个自动提供审查和解释模板的脚本。

```bash
d=$(mktemp -d)
cp plugins/review.lua "$d/bash.auto.lua"
./gladterm plugin install "$d/bash.auto.lua"
rm -r "${d:?}"
./gladterm open -- bash --noprofile --norc -i
```

按 F6，输入 `shutdown order` 后按 Alt+2，草稿会增加解释请求。原屏不变。想取消自动匹配时，运行 `./gladterm plugin remove bash.auto.lua`，在 Reader 里按 F5。自动匹配使用同一份 screen 和 draft API，仍可叠加规则。自动匹配的交互式 TUI 可使用本地草稿，只有符合宿主复核条件时才能交接，其余场景可复制。手动选择的通用插件仍会在备用屏或鼠标接管时暂停。

后台从 PTY 的前台进程组取组长可执行文件名，只返回组号和文件名。独立版 Claude 的 `claude/versions/版本号` 识别为 `claude`。脚本解释器、命令包装、管道、嵌套 tmux 或 ssh 可能只识别出外层。打开 Reader 时还未完成启动，可等原屏稳定后按 F5。已启用的脚本在本次阅读期间会收到后续网格内容，包括中途换程序后的内容，自动匹配不持续监控进程。程序名和远程端都无法证明应用身份。不要交给脚本任何超出信任范围的文本。自动匹配不启动外部可执行文件或 Python。

## 先试一个 Lua 插件

先启动 `./gladterm serve`。在仓库根执行以下命令。

```sh
./gladterm open --ui gpui --plugin "$PWD/plugins/lens.lua" -- bash --noprofile --norc -i
```

在新窗口输入 `cat tests/guide.txt` 后按 F6。启用 X11 外部输入法时依照页脚提示完成切换。在链接后点击 Copy，检查剪贴板里的网址。在草稿里输入 `/upper hello` 并点击 Transform。预期草稿变为 `HELLO`，终端没有新增输入。改动 [lens.lua](../plugins/lens.lua) 的标题样式后，按 F5 重载。示例只处理每段的首个 HTTPS 链接，演示中使用空格分隔网址。Lua 自带的 upper 只适合这里的英文示例。要恢复内置版本，按 Ctrl+Shift+P，选 Rust Lens 并点击 Apply。

自定义脚本必须定义 `handle(event)`。下例给每个非空标题加上复制按钮，其余段落保持原样。

```lua
function handle(event)
    if event.kind == "draft" then return {text = event.text} end
    local blocks = {}
    for _, text in ipairs(event.lines) do
        if text:sub(1, 2) == "# " and #text > 2 then
            local title = text:sub(3)
            blocks[#blocks + 1] = {
                text = title, style = "title",
                links = {{0, utf8.len(title)}}
            }
        elseif text ~= "" then
            blocks[#blocks + 1] = {text = text, style = "body"}
        end
    end
    return {blocks = blocks, readonly = false}
end
```

## 编排输出和输入区

**内置 Reader**　在 Bash 中运行下面两条命令。第二条命令只比较两段文字，Git 发现差异后退出码为 1。按 F6 阅读，点卡片标题可折叠或展开。

```bash
printf '%s\n' '# Retry policy' 'Increase **retries** to `5`.' '[Guide](https://example.org/retries)' '```rust' 'fn retries() -> u8 {' '    5' '}' '```'
git diff --no-index <(printf 'start\n2\nend\n') <(printf 'start\n5\nend\n')
```

[![真实文件和 Git 输出。Rust 代码下方标出 3 改成 5 的位置，左右两列是旧行号和新行号](images/native-rich-reader.png)](images/native-rich-reader.png)

- **Markdown** 支持单行的标题、粗体、斜体、删除线、行内代码、引用和 HTTP(S) 链接。链接同时展示文字和目标地址。Copy 只写剪贴板。图片、HTML 和无法可靠映射的链接保留原文。不会取回远端内容。这里只处理独立段落，暂不拼接跨行强调、列表层级或表格。内置屏幕插件仍优先把行首的 `+ ` 和 `- ` 当增删行。
- **代码** 用三个反引号和可选短语言名开头，单独一行三个反引号结束。支持 Rust、Python、JavaScript、JSON。其他语言和超过 32 KiB 的代码块保留行号和正文，跳过语法高亮。长度按 UTF-8 计算，每行计入一个换行字节。
- **统一 Diff** 按 `@@` 标头核对新旧行数，左列是旧行号，右列是新行号。单行替换按字素比较，标出共同前后缀之间的差异。多行变动只标整行。在同时有改动和上下文的完整变更段点 **Changes only** 隐藏未改动的行，点 **Show context** 恢复。屏幕只包含半段时不会猜行号或提供筛选。
- **复制和引用** 拖选后按 Ctrl+C 或点 Quote selection 只取可见文字，不含行号、控件或隐藏行。卡片上的 Copy 和 Quote 始终取整块正文，包含筛掉的上下文。Quote 给每行添加引用前缀后插入本地草稿。折叠、切换视图或正文变化会清除选区。
- **消息卡片** 在带格式的事件消息上点 **Source** 查看原段落，点 **Preview** 返回排版。整卡复制保留 Markdown 标记和代码围栏。新内容到达后，变化的卡片展开并恢复预览。未闭合的围栏不会和下一条消息配对。

屏幕模式只读当前可见的逻辑行。内置插件把围栏的语言放到标题里，代码块复制只取围栏内的内容。行尾空白、换行编码和不可见内容无法保证还原。F6 随时返回原屏。需要核实命令、权限或发送内容时以原屏为准。

**自定义布局**　在仓库根目录执行以下命令，确保后台已启动。

```sh
./gladterm open --plugin "$PWD/plugins/commands.lua" -- env 'PS1=$ ' bash --noprofile --norc -i
```

新窗口中依次运行 `cat /etc/os-release` 和 `printf 'https://example.org/  Docs\n'`，然后按 F6。点 [Quote](images/native-layout.png)，拉宽窗口查看[右侧输入区](images/native-split.png)，再按 Alt+2 把引用合成一行。草稿和输入法仍由宿主管理。点击 Review paste 后需要在原屏复核并再次确认，粘贴不附加回车。

[示例脚本](../plugins/commands.lua)用行首的 `$ ` 猜测命令边界，把 `cat` 输出视作代码，把 `git diff` 输出视作 Diff。提示符变化或输出中含有相同前缀都可能导致分组错误。程序的权限提示、输入状态和命令是否成功不能由这种匹配判定。

Lua 和独立程序都能在屏幕结果中附加 `sections` 和 `composer`。例如以下 Lua 返回值把前两段排成一个代码块，第三段保持独立。

```lua
return {
    readonly = false,
    blocks = {
        {text = "local value = 2", style = "code"},
        {text = "print(value)", style = "code"},
        {text = "2", style = "body"}
    },
    sections = {{id = "sample", title = "Lua", kind = "code", start = 0, count = 2}},
    composer = {
        label = "笔记", placeholder = "输入问题或引用输出",
        rows = 5, monospace = true, side = true
    }
}
```

- 第三方插件按段落选择 Markdown。例如 ``{text = "请检查 **配置** 和 `main`", style = "markdown"}``。普通 `body` 保持字面值。卡片内每段仍对应一条逻辑行。行内操作区间若跨越被隐藏的标记或排版后切入同一个字素，整行保留原文。
- 代码组可以用 `title = "rust"` 或带扩展名的标题，例如 `cat main.rs`。除完整语言名外也识别 `rs py js jsx mjs`。识别语言只读取标题，不访问文件。
- `start` 是从零开始的段落编号，`count` 是正整数，组必须按顺序排列、互不重叠、不能越界。`kind` 可用 `card`、`code`、`diff`、[`activity`](#任务卡片)。Diff 的增删色用段落的 `added` 和 `removed` 样式指定。
- `id` 由 1 到 32 个 ASCII 字母、数字、横线或下划线组成，同一屏中不能重复。相同 ID 的标题、类型、操作、正文、链接和样式都保持一致时才沿用折叠、原文或筛选状态。重新加载或离开 Reader 后重置。
- 标题和输入提示各最多 120 个码点，输入区名称最多 32 个，均须单行且非空。`rows` 可设为 1 到 8，实际高度受窗口限制。`monospace` 和 `side` 默认关闭。开启侧排后，窗口宽度至少 1040 逻辑像素时，输入区靠右并占满可用高度。只读状态隐藏编辑器和引用操作，仍可复制。
- Rust 开发者使用 `Reply::Screen(Screen { blocks, ..Screen::default() })`，可填写 `sections`、`composer`、`actions` 和 `readonly`。旧版结构体变体的调用方需改用这个写法并重新编译。已有 JSON 屏幕回复可以省略新增字段。

## 任务卡片

构建进度、部署步骤和工具调用可以共用 `activity` 分组。宿主负责状态标签、进度条、统计、折叠、复制和引用。Lua 屏幕插件的 `handle` 可以返回以下内容。

```lua
return {
    readonly = true,
    blocks = {{style = "markdown", text = "已完成 **8** 项，剩下 **2** 项。"}},
    sections = {{
        id = "build", kind = "activity", title = "Build",
        state = "running", progress = 80, start = 0, count = 1
    }}
}
```

[![GPUI 显示 tasks.lua 读取的四条本地示例任务，包含失败和进度更新](images/native-activities.png)](images/native-activities.png)

- `state` 必填，可用 `pending`、`started`、`running`、`finished`、`failed`、`attention`、`unknown`。只知道开始事件时用 started，明确报告执行中时用 running。finished 表示已结束，失败请单列为 failed。
- `progress` 可省略。已知时给 0 到 100 的整数，达到 100 也不会自动改状态。卡片折叠后进度仍可见。只变更进度时保留选区和折叠状态，正文或状态变化时恢复展开。每个并发任务应使用不同且稳定的 `id`。
- 至少两张任务卡时显示统计栏。Collapse finished 只影响 finished，Expand finished 展开所有 finished。待检查数只统计 failed 和 attention。折叠不会改变草稿、PTY 或插件的运行状态。
- [Rust 接口](../native-ui/plugin-api/src/lib.rs) 对应 `SectionKind::Activity { state: ActivityState::Running, progress: Some(80) }`。JSON 中 `kind`、`state` 和 `progress` 与 `start` 同级。Copy 和 Quote 使用 `blocks` 正文。事件视图里的 [Follow up…](#自定义追问) 会额外引用标题，状态和进度只有写入正文才会被引用。
- [Bash 示例](../plugins/status.adapter.lua) 使用真实退出码。[tasks.lua](../plugins/tasks.lua) 用任务名称作键，同名任务共享一张卡。需要区分同名调用时改用事件源提供的稳定编号。[工具卡片](agents.md#工具调用卡片)也使用相同接口。

## 在文字旁插入操作

在仓库根执行下面的命令，后台尚未启动时先在另一个窗口运行 `./gladterm serve`。

```sh
./gladterm open --ui gpui --plugin "$PWD/plugins/inline.lua" -- sh -c 'printf "%s\n" "# Release checklist" "**构建**  Track #42 before merging the fix for #107 today." && exec bash --noprofile --norc -i'
```

按 F6，点 **#107** 后的 **Ask…**，选择问题并填写备注。点 **Add to draft** 后，问题只引用 #107，之前的草稿保留。拖选整行按 Ctrl+C，剪贴板只有可见正文。缩窄窗口时按钮跟着段落重新排版。[实际窗口](images/native-inline.png) · [完整脚本](../plugins/inline.lua)

给 `blocks` 中的段落加一个 `links` 列表。这里的 `start = 3` 跳过两个汉字和一个空格，`stop = 6` 指向末尾之后。

```lua
{text = "工单 #42", style = "body", links = {
    {start = 3, stop = 6, copy = true, id = "ask", label = "Ask"}
}}
```

在 `handle(event)` 中处理点击。此例没有字段，点击即生成草稿。需要表单时，给同一个对象加上[和卡片相同的 fields](#给卡片操作加表单)。宿主给表单按钮加省略号，用户提交时才发出请求。

```lua
if event.kind == "draft" and event.action == "ask" then
    return {text = "请说明 " .. event.text .. " 的下一步。"}
end
```

- 本次草稿请求的 `text` 只有匹配文字，表单值在 `fields`。插件处理屏幕时仍能看到传入的整屏文本。请求不含已有草稿。回复追加到本地编辑器，发送仍需单独操作。
- 每个区间可声明一个操作，`copy = true` 同时显示宿主的 Copy。单独的 `{3, 6}` 只显示 Copy。操作名不能是 Copy，其他命名规则与[草稿操作](#添加草稿操作)相同。不同区间可以使用同一个操作 ID。后加的 JSON 规则遇到已占用的区间会跳过冲突的 Copy。
- 只有可编辑的屏幕插件能触发自定义操作。观察端、历史和事件视图只保留声明的 Copy。Markdown 无法保留完整匹配文字时，该行显示原文。拖选及引用不包含按钮文字。
- 相同文字可能出现多次。行内表单绑定打开时的终端帧，哪怕只更新了其他行也会拒绝提交。可复制备注、取消并重新打开。需要跨帧填写时，使用具有稳定 ID 的卡片。等待回复时，画面、草稿或字段变化都会取消本次追加。
- [Rust 示例](../native-ui/examples/rust_lens.rs) 在 HTTPS 链接旁增加 **Cite**，点击可将 `<网址>` 加入草稿。Rust 插件的 `Block.links` 现在使用 `Vec<Link>`，复制区间写作 `Link::Copy(start, stop)`，自定义操作使用 `Link::Action`。Lua 和 JSON 的纯复制区间仍用二元数组。

## 排列信息字段和按钮

在 [Git 审查示例](#给卡片操作加表单)中，变更段标题下方会显示修改前后的行号范围和净增行数。Git 在 `@@` 后面提供函数名等上下文时，它会单独占一行。点任一字段复制值。点 **Test plan** 直接追加测试问题，**Review…** 和 **Explain…** 分别打开审查和解释表单。

[![实际 Git Diff 上方的三列摘要、整行函数名和三个操作](images/native-card-layout.png)](images/native-card-layout.png)

下面是一个 `sections` 元素。`facts` 里的字段按声明顺序平分一行，空间不够时自动换行。`wide = true` 独占一行。字段会随标题折叠。它们只参与阅读视图的排版，点 **Copy**、**Quote** 或提交表单取的仍是卡片原文。需要交给插件处理的文字请放进正文。

```lua
{
    id = "build", kind = "card", title = "Build", start = 0, count = 2,
    facts = {
        {label = "目标", value = "Linux"},
        {label = "耗时", value = "12 s"},
        {label = "输出", value = "target/release/example", wide = true}
    },
    actions = {
        {id = "diagnose", label = "排查"},
        {id = "summarize", label = "摘要"}
    }
}
```

每组最多 6 个字段，标签互不重复，最长 24 个码点。值是最多 160 个码点的非空单行文字。每张卡片最多 3 个操作。单个操作位于标题栏，多个操作在正文上方单独排成一组。折叠、切换视图和重载时无需保存字段，下一份投影决定当前内容。只读窗口可以复制字段值。事件插件可以声明字段，操作由客户端提供[本地追问](#自定义追问)。

Rust 用 `Section.facts: Vec<Fact>` 和 `Section.actions: Vec<SectionAction>`。在 [Rust Lens](../native-ui/examples/rust_lens.rs) 中，连续多行链接会显示行数和不同网址数。出现重复链接时点 **Unique URLs**，按首次出现顺序追加去重后的网址。示例每行只识别第一个 HTTPS 网址。

**更新自己的插件**　把卡片里的 `action = {id = "ask", label = "Ask"}` 改为 `actions = {{id = "ask", label = "Ask"}}`。Rust 插件改用 `actions: vec![action]`，没有摘要时填 `facts: vec![]` 并重新编译。已安装的插件需要更新安装副本，按 F5 重载。点击时收到的 `event.action` 仍是单个操作 ID。

## 给一张卡片添加操作

点 [commands.lua 的 Explain code 或 Review diff](images/native-split.png)，将这段代码或 Diff 组成一条待编辑的问题。这个示例只准备文字，不会启动模型。在独立 Rust 示例里，连续两段以上的 HTTPS 链接会合成一张卡片。点 Extract URLs 可把每行第一个网址提到草稿末尾。

屏幕插件在每个分组的 `actions` 列表中声明操作。没有表单时，点击按钮会直接调用插件的文本变换接口。此时 `event.text` 只有卡片正文，段落之间用换行分隔。即使草稿为空也可以点击。用户已有的草稿不会随这次请求发给插件。以下两段分别放在 Lua 的分组声明和 `handle` 的开头。

```lua
-- 一个 sections 元素
{ id = "source", kind = "code", title = "Lua", start = 0, count = 2,
  actions = {{ id = "explain_code", label = "准备提问" }} }
```

```lua
if event.kind == "draft" and event.action == "explain_code" then
    return {text = "请解释这段代码。\n" .. event.text}
end
```

- 卡片操作和下方的草稿操作共用 ID 和名称规则。卡片操作名不能与宿主按钮重名。所有卡片保留 Copy 和 Quote，普通卡片和任务卡片还保留 Source 和 Preview，Diff 保留 Changes only 和 Show context，均忽略 ASCII 大小写。相同操作可以在不同卡片上复用。输入来源由按钮位置决定，若要执行不同逻辑，请取不同的 ID。
- 点击卡片操作时，宿主会把返回的非空文字追加到草稿末尾，必要时先换行。终端帧或草稿文字已经变化、输入法正在合成或正在切换视图时，迟到的结果不会追加。处理期间仍能键入。
- 卡片折叠时只有标题。只读时可以展开和复制，引用与插件操作都隐藏。插件不能借此接口发送按键。独立可执行程序仍有本地用户权限。

## 给卡片操作加表单

先[构建并运行本地后台](../native-ui/README.md#构建和运行)。从仓库根目录另开一个 Bash，直接使用仓库里的 [review.lua](../plugins/review.lua)，不用改动已安装的插件。

```bash
./gladterm open --plugin "$PWD/plugins/review.lua" -- bash --noprofile --norc -i
```

在新窗口里运行下面的例子。Git 会报告两段文字不同，退出码为 1。也可以在自己的项目中运行 `git --no-pager diff`。

```bash
git --no-pager diff --no-index <(printf 'start\n2\nend\n') <(printf 'start\n5\nend\n')
```

1. 按 **F6**，在草稿里先写一句背景说明。点行号摘要下方的 **Review…**。
2. 选择 Performance，点 Suggest tests 旁的开关，填写备注。Enter 只换行。窗口宽度达到 1040 逻辑像素时，表单会移到右侧。
3. 点 **Add to draft**。原草稿后会追加问题和变更段全文，包括 Changes only 隐藏的上下文。此操作不调用模型、不粘贴、不发送回车。示例按可见的 `@@ -` 标记和行前缀分组，不能用于恢复完整补丁。
4. 点 **Cancel** 或按 **Esc** 放弃填写。F5 重载、切换标签、关闭或离开 Reader 都会清除临时字段。想保留备注请先复制。原有本地草稿独立保存。

[![在实际 Git 变更下方填写中英文审查备注](images/native-form.png)](images/native-form.png)

**插件能看到什么**　打开表单、选项变化和文字编辑都由客户端处理。屏幕插件仍会接收可见终端输出。只有点 Add to draft 时，这次请求才会包含字段值和对应卡片的全部正文。已有草稿不会随表单交给插件。独立可执行程序仍有当前用户权限，请只运行可信插件。只读窗口和不可编辑的终端状态没有屏幕插件表单。事件卡片使用[本地追问](#自定义追问)，字段值不交给事件插件。

**内容变化时**　同一张卡片在视口中移动不会丢掉备注。提交时若卡片消失，或正文、标题、摘要、操作列表发生改变，窗口会提示复制备注并重新打开。已提交后取消无法撤回发给插件的数据。若返回时已取消，或终端帧、主草稿、表单值已变化，旧结果不会写入草稿。

### 声明字段

给分组 `actions` 中的按钮增加 `fields`。数组顺序就是显示顺序。每个表单最多六个字段。字段 ID 遵循分组的 ID 规则，标签最多 24 个码点，同一表单内 ID 和标签各自唯一。

```lua
actions = {{
    id = "hunk", label = "Review",
    fields = {
        {id = "focus", label = "Review focus", kind = "choice",
         options = {"Correctness", "Performance", "Readability"}},
        {id = "tests", label = "Suggest tests", kind = "toggle", checked = true},
        {id = "notes", label = "Additional context", kind = "text",
         placeholder = "Optional constraints or questions"},
    }
}}
```

| kind | 初始值和限制 | 提交的值 |
|---|---|---|
| `choice` | 2 到 6 个不同的选项，每项最多 24 个码点，默认选第一项 | 选中的字符串 |
| `toggle` | `checked` 可省略，默认关闭 | 布尔值 |
| `text` | 初始为空，可选单行提示 `placeholder` 最多 100 个码点 | 多行文字，所有文本框合计最多 8 KiB，不能含 NUL |

在 `handle(event)` 中用 `event.action == "hunk"` 区分表单，读取 `event.fields.focus`、`event.fields.tests` 和 `event.fields.notes`。返回 `{text = ...}` 即可。未声明字段的卡片操作仍直接返回变换后的正文。字段和控件随表单关闭释放。

[Rust 插件](../native-ui/examples/rust_lens.rs) 用 `SectionAction { button, fields }`、`Field` 和 `Control` 声明表单。匹配 `Request::Draft { text, action, fields }`，用 `FieldValue::Text` 和 `FieldValue::Checked` 读取结果。

```bash
./native-ui/build.sh --example rust_lens
./gladterm open --plugin "$PWD/native-ui/target/release/examples/rust_lens" -- \
  sh -c 'echo https://example.org/terminal; exec bash --noprofile --norc -i'
```

按 F6 后点 **Format link…**，选择 Markdown 或 Plain text 并填入链接名。上面的命令在交互式 Bash 启动前打印网址，以免命令本身也被识别成一行链接。连续多行链接仍使用 Extract URLs。

## 添加草稿操作

在控制端执行 `./gladterm plugin install plugins/review.lua`，在 Bash 标签中按 Ctrl+Shift+P，选中 review.lua 后点 Apply。在草稿里输入一段文字，点击 [Draft actions 的按钮](images/native-actions.png) 或按 Alt+1、Alt+2、Alt+3，依次对应审查模板、解释模板、移除模板前缀。操作修改本地草稿。只有点击 Review paste，检查原屏并确认 Paste once 才会尝试粘贴。

在 [Lua 示例](../plugins/review.lua) 里，可以直接修改 `templates` 表和 `actions` 列表。编辑安装副本，F5 重载后生效。要添加自己的按钮，在屏幕结果中声明 `actions = {{id = "review", label = "审查"}}`，然后在 `handle(event)` 的草稿分支处理 `event.action == "review"`。未指定操作的 Transform 仍使用 `event.action == nil`。JSON 规则只修饰文档，无法注册草稿操作。

- 每次投影最多 3 个操作。ID 用 1 到 32 个 ASCII 字母、数字、横线或下划线。按钮名用 1 到 18 个字母、数字、汉字、横线、下划线或内部空格。ID 与按钮名各自不能重复。
- 只有可编辑的 Reader 会显示这些操作和接收对应快捷键。观察端、滚动历史、已结束的程序和要求只读的插件没有这组按钮。切到原始网格后 Alt 数字仍由程序接收。
- 点击时需要有非空草稿且屏幕投影已更新。插件收到当时的草稿文本。若回复时草稿文字已经变化或正在合成文字，保留用户输入。按钮没有向终端发按键或批准操作的接口。独立可执行程序仍有本机用户权限。

## 用 Lua 接自己的事件文件

先在本机运行 `./gladterm serve`。下面的例子会新建 Bash，显示一张任务卡，再更新同一张卡。所有命令都从仓库根执行。在新窗口点 Draft，再点 Quote。现在执行下面追加日志的命令，卡片会变成“测试通过”，草稿保留引用时的 `> Compiling`。输入追问后点 Copy draft，按 F6 可回到 Bash。输入 `exit` 结束测试 Shell 并关闭窗口，最后清理这次的测试会话和临时文件。

```bash
d=$(mktemp -d)
printf '%s\n' '{"task":"Build","status":"running","progress":60,"detail":"Compiling"}' > "$d/build.jsonl"
sid=$(./gladterm open --detach -- bash --noprofile --norc -i)
./gladterm attach "$sid" --rich --events "$d/build.jsonl" --plugin "$PWD/plugins/tasks.lua" &
viewer=$!
# 在启动命令的终端中，等看到卡片后执行下一行
printf '%s\n' '{"task":"Build","status":"done","detail":"测试通过"}' >> "$d/build.jsonl"
# 测试完成并关窗后执行
wait "$viewer"
./gladterm close "${sid:?}"
rm -r "${d:?}"
```

还可以在关窗前连续更新同一任务。本次用 `open --rich` 和空文件启动，连续追加 1,000 条后只有一张卡，点击 Copy 得到 `step 999`。F6 返回 Bash，计算 7 × 9 得到 63。这里只验证最后一次更新可见，不要求逐帧画出中间状态。

```bash
for i in {0..999}; do
  printf '{"task":"Build","status":"running","detail":"step %d"}\n' "$i"
done >> "$d/build.jsonl"
```

[示例脚本](../plugins/tasks.lua)维护任务出现顺序和每个任务最新的内容。可以改成自己的字段和分组。事件来自文件，原屏更新不会重复触发脚本。文件名和脚本由客户端显式指定，默认内置实现只理解[列出的三类来源](agents.md)。从插件面板换到普通插件后，普通插件只会收到原屏投影及用户显式操作。恢复 Session events 才会重新读取文件。

- Linux 本机使用 inotify。文件需事先存在，最后一级不能是符号链接。每行一个 UTF-8 JSON 对象，换行后才交付。只追加，整份最多 1 MiB。文件更换、可观测的截短、格式错误或超限会暂停输入并释放监听。不能检测两次读取间同一文件的所有原地改写。
- 打开时新建插件实例，第一次 `initial=true`，记录可以为空。此后追加的行按读取批次交付，不保证一行触发一次。F5、切回标签、重新打开都会重读历史。按内容重建视图，避免据此执行外部操作。切到网格后由上游自行管理写入和清理。
- 事件插件只接收 `events`。宿主忽略事件回复中的草稿操作和卡片操作。普通事件插件使用默认输入区，[启动适配器](#输入模板和原屏复核)可以设置初始布局和本地模板。事件插件无法通过 API 读取草稿或向 PTY 写入。切换到普通插件后，显式点击 Transform 等操作会把当前标签的草稿交给该插件。脚本得到该文件中的**全部字段**，只交给受信任的代码。独立程序的操作系统权限仍然不受此限制。长日志还会受下文的文档、Lua 内存及进程消息上限约束。

## 用 Rust 编写独立插件

[示例程序](../native-ui/examples/rust_lens.rs)与内置 Lens 使用同一个 [gladterm-plugin 接口](../native-ui/plugin-api/src/lib.rs)。这个本地 crate 仅直接依赖 serde 和 serde_json。另建 Rust 二进制项目时可在它的 `Cargo.toml` 中使用以下依赖，替换为本机路径。将示例复制到 `src/main.rs` 即可独立构建。用 `serve(handle)` 处理事件并返回 `Result<Reply, String>`，宿主负责校验返回值。接口仍在开发中，尚未发布到 crates.io。

```toml
[dependencies]
gladterm-plugin = { path = "/path/to/gladterm/native-ui/plugin-api" }
```

使用仓库里的示例时，启动服务后在控制端执行以下命令。

```sh
./native-ui/build.sh --example rust_lens
./gladterm open --plugin "$PWD/native-ui/target/release/examples/rust_lens" -- bash --noprofile --norc -i
```

与上面相同，运行 `cat tests/guide.txt` 后用 F6 进入 Reader。改 Rust 代码后先重新编译再按 F5。路径指向可执行程序，`.lua` 和 `.py` 后缀留给脚本。宿主不会编译 `.rs` 源文件，也不加载第三方动态库。

进程从标准输入逐行读取 UTF-8 JSON 请求，按顺序向标准输出写一行 JSON 并刷新。请求体见下表。回复用两元素数组打包，成功时为 `[null,{"blocks":[{"text":"Hello","style":"title"}],"readonly":false}]` 或 `[null,{"text":"HELLO"}]`，出错时为 `["说明如何修正",null]`。标准输出专用于协议，标准错误丢弃。每方向每条消息含换行最多 1 MiB，一次只有一个请求在途。首次交换超时 1 秒，此后 350 毫秒，计时不包括创建进程和读取规则。重载、关闭或切到别的标签会结束这次实例，回到 Reader 会重新启动。需要跨标签切换保留的信息不能只放在插件内存中。

**只执行信任的程序。** 宿主用独立进程组回收插件。独立运行可隔离普通崩溃，插件仍继承控制端用户权限和环境，能自行读文件、联网、派生进程。可信的应用适配器可以结合程序正式提供的事件源生成段落和只读状态。宿主提供的是现成编辑器和段落组件，尚无任意控件注册、应用内部输入状态同步或代为批准操作的接口。

## 事件与返回值

下表用 JSON 表示数据形状。Lua 传递 table，列表从下标 1 开始。行内区间从 0 开始。内置 Rust 通过线程通道移动请求，内置实现直接复用字符串。Lua 只在自己的工作线程里创建虚拟机并转换数据。两者都不需要解释器子进程，也不在每次请求时编码 JSON。

| 输入事件 | 宿主期待的返回值 |
|---|---|
| `{"kind":"events","initial":true,"records":[{"task":"Build","detail":"Running"}]}` | `{"blocks":[…],"readonly":true}`。Rust 对应 `Request::Events`，可使用 sections。只在显式绑定事件文件时取代 screen 和 draft |
| `{"kind":"screen","lines":["…"]}` | `{"blocks":[…],"readonly":false,"actions":[{"id":"upper","label":"Uppercase"}]}`。actions、sections 和 composer 可省略。宿主还会检查访问权限、历史偏移、程序是否退出和 bracketed paste 模式 |
| `{"kind":"draft","text":"…"}` | `{"text":"…"}`。用户点击 Transform 时发送 |
| `{"kind":"draft","text":"…","action":"upper"}` | `{"text":"…"}`。用户触发指定操作时发送。Rust 示例用 Alt+1 转大写，Alt+2 转小写 |
| `{"kind":"draft","action":"hunk","text":"…","fields":{"focus":"Performance","tests":false,"notes":"中文"}}` | `{"text":"…"}`。用户点 Add to draft 后，插件收到卡片正文和字段值 |

屏幕输入是 VT 解析之后的可见文本，按软换行拼接，可能从历史或逻辑行中部开始。刷新允许合并。没有输出流的逐字保证，也没有对外部工具的执行授权。第一次载入和历史滚动都可能收到相同文字。不要在屏幕匹配时触发副作用。

段落样式可选 `body markdown title label code accent added removed`。可选的 `links` 用于[插入 Copy 或自定义操作](#在文字旁插入操作)，不会导航。每项使用按 Unicode 码点计的左闭右开区间，边界必须落在完整字素之间，各项依次递增且不重叠。它指向插件返回的原始段落，Markdown 排版时由宿主换算到可见文字，无法反算 PTY 坐标。不要把它当 UTF-8 字节、UTF-16 单元或终端列。URL 识别属于默认插件，可能只复制到视口边界，未使用 OSC 8 隐含地址。

每次最多 200 段、65,536 码点（含信息字段的标签和值）、64 个行内区间和 3 个草稿操作。每个分组还可声明 3 个卡片操作。[GPUI Worker](../native-ui/src/worker.rs) 校验结果后才叠加规则。远程终端的屏幕文本同样是外部输入。不要根据文字匹配自动授权、发送命令或者执行外部代码。需要独立的工具调用状态和编辑器状态时，参见[应用适配的已验证范围](agents.md)。

## Lua 运行边界

[脚本宿主](../native-ui/src/lua.rs) 使用 mlua 0.12.3 和 Lua 5.4。运行环境只提供 assert、error、ipairs、next、pairs、select、tonumber、tostring、type、math、utf8 和经过裁剪的 string、table。string.find 总是按字面值查找，位置按字节，不能直接用作 Copy 的码点索引。没有 string.match、gmatch、gsub、dump、table.move、文件访问、系统调用、加载其他模块、协程、可设置的元表或 pcall 与 xpcall。若脚本保留跨帧状态，F5 会重新创建状态。该运行环境只适用于 Reader 插件，服务端启动脚本有自己的作用范围。

脚本源文件上限为 256 KiB，Lua 虚拟机堆上限为 8 MiB。初始化和每次调用分别有约 200 万条虚拟机指令与 100 ms 的预算。每 1,000 条指令检查一次，并检查停用请求。脚本出错或耗尽预算会结束该次插件实例。Lua 状态销毁后归还其持有的内存，分配器可能保留空闲页。**只运行受信任的本地脚本。** 指令钩子不能在读取文件、编译、C 函数内部立即打断运行。宿主自己的 Rust 对象和运行时库也不计入 Lua 堆限额。进程内插件没有操作系统级故障隔离。

## 内置 Rust、Lua、独立 Rust 与 Python 同负载测量

[实验程序](../native-ui/examples/rule_cost.rs)对实际的 GPUI Worker 发送相同的 40 行、每行 100 个码点的文本。每行含中文，每 8 行有一个 HTTPS 地址。四种实现都会校验 5 个链接的文字与位置，核对各档规则的整份结果，并执行一次 `/upper` 草稿变换。这里只要求在该输入上输出相同，Lua 和独立 Rust 示例的识别范围比完整 Lens 小。复现命令在仓库根执行，按本机可用逻辑核调整绑定。

```sh
./native-ui/build.sh --example rule_cost --example rust_lens
ext="$PWD/native-ui/target/release/examples/rust_lens"
for p in builtin plugins/lens.lua "$ext" plugins/lens.py plugins/lens.py "$ext" plugins/lens.lua builtin
do
    taskset -c 12,13 native-ui/target/release/examples/rule_cost "$p" urls
done
```

每行单独启动一次基准进程，按执行顺序列出。首帧从启动 Worker 算起。热请求含输入拷贝、跨线程排队、投影、返回校验和规则计算，独立 Rust 和 Python 还计入 JSON 编解码与进程间通信。每档预热 40 次，取 300 次热请求升序第 151、286 个值作为 p50 和 p95 估算。PSS 是第一档结束后宿主相对开始的增量与插件子进程总量。下表 0 规则取首档，64 条规则中 40 条命中，每条多一个 Copy。

| 路径 | 首帧 ms | 0 规则热 p50 / p95 µs | 64 规则热 p50 / p95 µs | PSS 宿主增量 / 子进程 KiB |
|---|---:|---:|---:|---:|
| 内置 Rust | 0.167 | 21.3 / 24.5 | 208.4 / 219.3 | 301 / 0 |
| Lua | 0.440 | 86.7 / 103.7 | 278.8 / 321.6 | 624 / 0 |
| 独立 Rust | 1.011 | 109.5 / 120.9 | 303.9 / 322.1 | 197 / 705 |
| Python | 29.579 | 161.6 / 190.7 | 471.6 / 492.6 | 224 / 9,821 |
| Python | 42.850 | 232.4 / 251.3 | 605.6 / 627.8 | 200 / 9,828 |
| 独立 Rust | 1.586 | 190.3 / 202.5 | 557.4 / 573.2 | 221 / 685 |
| Lua | 0.627 | 153.0 / 174.8 | 554.6 / 617.9 | 637 / 0 |
| 内置 Rust | 0.212 | 35.8 / 43.1 | 409.4 / 469.0 | 149 / 0 |

**实测限制**　Ubuntu x86-64，i7-12700H，release 编译。未锁频，主机有其他操作，64 条规则单独计算的 p50 从 186.8 到 345.7 µs。主机调度、频率、共享页的影响不可忽略。实验没有 PTY、GUI、排版或 GPU，不能推算最终键入延迟。内存口径也不代表每开一个标签都会新增同样的量。首次试验用正则匹配地址，Rust 首帧为 0.686–1.505 ms、PSS 增量 944–981 KiB。改为直接扫描后两者都降低，但不能将全部时间差归因于这一项修改。

**决定**　固定的默认投影使用 Rust。一般用户脚本先用 Lua，单纯改颜色或添加按钮先用 JSON 规则。该负载下，零规则时嵌入式 Lua 两轮都比独立 Rust 快，进程边界、数据转换和实现差异都影响结果。64 条规则时，匹配已占去较多时间，第二轮两个实现的中位数接近。需要文件访问、原生库或进程隔离时选择独立 Rust。对复杂分析先用真实数据衡量节约的计算时间能否覆盖通信成本。避免对每行、每个字符或每个后台 PTY 分别跨进程请求。Python 适配器保留给明确选择它们的用户和实验。

### 增加草稿操作后的实测

以上表格是加入操作按钮前的基线。当前 Rust 示例还返回草稿、卡片和行内操作，基准只比较段落、Copy 范围和普通 Transform 的结果。创建进程移入工作线程后，测量程序从所有线程的 children 读取子进程。使用上面的 urls 命令和 CPU 12、13 单次顺序运行，新版独立 Rust 示例报告宿主 PSS 增量 378 KiB，插件子进程 573 KiB。

为区分宿主开销与插件实现变化，另取增加动作接口前后的两个 release 版 rule_cost，对同一份未声明操作的插件，按旧、新、新、旧顺序运行。用 `taskset -c 4,6`，保留每个进程开头和结尾零规则档的热请求 p50。每格是四个 p50 的最小和最大值，单位 µs。

| 同一负载 | 原宿主 | 加入动作接口后 |
|---|---:|---:|
| 内置 Rust | 55.5–104.7 | 58.4–101.1 |
| Lua | 361.0–505.0 | 339.7–460.3 |
| 独立 Rust，未声明操作 | 286.0–355.1 | 338.1–438.5 |

独立进程的结果偏慢，值得在固定频率和更稳定的负载下复查。相同版本也有明显漂移，当前数据无法将差值归因于新接口。这组测量不含 GUI、PTY 和键盘事件。停用路径另由[真实标签测试](../native-ui/tests/plugins.py)检查工作线程和进程退出，并验证原来绑定在 Bash 的 F6 能直接生效。

### 带操作的分组开销

先用相同的 40 行和 5 个链接做普通、分组、分组、普通四轮进程级比较。开头和结尾零规则档的普通 Lua 投影 p50 为 445–990 µs，10 张带操作卡片为 645–1041 µs。主机未锁频，波动足以掩盖差值。随后改用同一个 Lua 实例在相邻请求间交替处理，缩短对照间隔。

```sh
./native-ui/build.sh --example rule_cost
taskset -c 4,6 native-ui/target/release/examples/rule_cost --cards urls
```

[rule_cost](../native-ui/examples/rule_cost.rs) 复用 lens.lua，在同一个 Lua 实例中依次执行 A、B、C、C、B、A，每次核对正文、链接、卡片、字段和按钮数量。预热 25 轮后记录 500 轮，每种情况 1000 个样本。每轮对同类两次耗时取平均，最后一列给出相邻方案的 500 个配对差值的中位数。

| 同一批 40 行、5 个链接 | p50（µs） | p95（µs） | 相对上一行的配对中位增量（µs） |
|---|---:|---:|---:|
| A 普通段落 | 106.5 | 167.4 | — |
| B 每 4 段一张卡，每卡 1 个操作 | 130.2 | 218.3 | +28.8 |
| C 每卡 3 个信息字段、3 个操作，其中 1 个有文本框 | 215.1 | 369.5 | +80.8 |

数值来自本次 Linux 发布构建，绑核 4 和 6，未锁频。此前四轮交替版本的普通路径 p50 为 678 µs，分组后为 890 µs，配对中位增量为 166 µs。两次运行的基线差异很大，只比较同一次运行内的方案。

测量含输入复制、排队、Lua 构造、转换和校验，到主线程收到投影为止。未点击按钮，也未测 PTY、GPUI 布局、字形整形、绘制和键入延迟。这个结果只描述该负载，不应据此推断高帧率重绘或多窗口的成本。

### 阅读视图的排版开销

内置 Lens 和显式选择 Markdown 的插件复用[同一套排版代码](../native-ui/src/worker/rich/mod.rs)。工作线程先校验插件段落和操作，再应用规则，最后生成显示文字、着色区间和行号。GPUI 绘制与选区命中使用同一份显示文字。原屏模式不执行这一步。宿主保留整块正文，行号和按钮只参与视图布局。

```sh
./native-ui/build.sh --bins --example rule_cost
native-ui/target/release/examples/rule_cost --rich
native-ui/target/release/examples/rule_cost builtin
```

在 i7-12700H、Linux x86-64 的一次 release 运行中，`--rich` 按表中顺序复用同一个内置 Worker，每档前 25 次预热，再取 500 次。第一列时间单列每档第一次请求，包含该档首次用到的初始化。测量从复制输入到收到结果，含线程调度、校验、解析和生成显示数据，不含 PTY、GPUI 字形整形、绘制或键入延迟。

| 40 行输入 | 首次请求 µs | 热 p50 / p95 µs |
|---|---:|---:|
| 38 行函数和两行围栏，标记为 text | 115 | 15.6 / 20.2 |
| 40 段中文、粗体、行内代码和斜体 | 116 | 76.6 / 128.0 |
| 同一批函数，标记为 rust，内容不变 | 27,540 | 20.3 / 26.2 |
| 同一批 Rust 函数，每帧改一个标识符 | 659 | 544.4 / 794.0 |

选择按需编译语法查询，同进程共享。每个 Reader 只缓存上一帧各代码块的内容和着色区间，按顺序对比语法与完整源码。任一行变化都重新解析该块，避免错过跨行注释。块消失后回收缓存，关闭 Reader 释放工作线程的解析器。32 KiB 限制控制单块输入大小，无法保证最坏用时。连续改变大代码块仍需在真实负载下评估。

主机未锁频，负载波动明显。早期无缓存实验中，text 和重复 Rust 的热 p50 分别为 118.2 和 4,617.2 µs，首次 Rust 请求为 204 ms。同一普通文本基准 `builtin` 的零规则热 p50 在改动前为 134.8–162.0 µs，改动后为 23.2–30.1 µs。不能把跨运行差异归因于缓存。更有参考价值的是上表同进程、相同代码下重复展示和持续编辑的差距。

本机 `gladterm-ui` 发布文件从 43,317,032 增至 46,507,544 字节，增加约 3.04 MiB。文件大小不代表常驻内存。新增的直接依赖 pulldown-cmark、tree-sitter-highlight 和四套语法包在锁定版本的 Cargo 清单中均声明 MIT。语法随客户端构建，运行时不下载代码。

## Python 对照路径

GPUI 显式选择 `.py` 文件时才启动 Python 插件进程。GTK 对照客户端继续使用 Python。原始 [Python Lens](../plugins/lens.py) 和 [Codex](../plugins/turns.py)、[Claude](../plugins/claude.py) 读事件的实验脚本可以在这个路径复现。后两项依赖本机事件文件，Lua 受限插件只能读取宿主给它的事件。

将下例保存为自己的 `headings.py`，运行 `./gladterm open --plugin "$PWD/headings.py" -- bash --noprofile --norc -i`，在新窗口输入 `cat tests/guide.txt` 后按 F6。点标题后的 Copy 可以复制标题。编辑脚本修改样式后，按 F5 重载。Transform 只改本地草稿。

```python
def handle(event):
    if event["kind"] == "draft":
        return {"text": event["text"].strip()}

    blocks = []
    for line in event["lines"]:
        if line.startswith("# ") and line[2:]:
            title = line[2:]
            blocks.append({"text": title, "style": "title", "links": [[0, len(title)]]})
        elif line.strip():
            blocks.append({"text": line, "style": "body"})
    return {"blocks": blocks, "readonly": False}
```

## GTK 对照客户端中的 Python 进程边界

[Worker](../ui/worker.py) 在 Linux 上用 GLib 默认主循环调度。只加载自己审过的 Python 文件。**插件继承用户权限和环境，能访问文件、网络和终端内容。** 单独解释器、`-I`、进程组和资源限制只减小误操作或故障的影响。不要让仓库、终端输出或远程会话决定要执行的代码路径。

- `Worker(path, on_error)` 在首次 `request(payload, callback)` 时启动子进程。插件实现 `handle(payload: dict) -> dict`，来回都是 UTF-8 JSON，不能直接返回 GTK 控件。模块全局状态保留到关闭。每次只能有一个未完成请求，调用方合并过时的画面。响应回调可直接发下一次请求。
- 子进程标准流接到空设备。插件打印内容不会混入 RPC。socketpair 在主线程侧非阻塞，按读写就绪收发。每条消息含换行最多 1 MiB，子进程地址空间上限 256 MiB。启动、JSON 编解码和回调本身仍占主线程时间。上限控制传输，不能阻止构造大对象时的开销。
- 首次请求含启动限时 1 秒，其后 350 毫秒。首版共用 350 毫秒，在并发编译时仅启动 Python 和导入模块就耗 227–330 毫秒，正常请求也会超时。这两个值用于故障恢复，不能用作交互延迟目标。GLib 定时器受主循环调度延迟影响。
- 超时、异常、非法返回和崩溃会关闭实例并触发 `on_error(str)`。禁用或重载时调用 `close()` 撤销事件源、丢弃未交付结果、杀掉进程组并异步等待退出。重载新建 Worker，状态从零开始。Linux 父进程死亡信号处理 GUI 异常退出且插件还卡在 handle 的情况。脱离进程组的后代、插件自己创建的后台任务和磁盘副作用仍需要可信约束。
- 生产版本应按权限拆分读屏、接触草稿、产生输入和文件访问。第三方不可信代码需要独立的能力约束。上层负责检查内容和当前会话是否匹配，不能因超时重发用户输入。

## 重现

`/usr/bin/python3 -m unittest -v tests.test_worker` 覆盖真实子进程的重载、取消、Unicode 大帧、冷启动无限打印、热调用超时、异常和崩溃。下面的微基准测从调用到 GLib 回调的往返，用原样返回区分序列化和调度成本。没有 PTY、GUI 绘制或语义分析。冷启动后每组 500 次连续请求，采用中位数和最近秩 p95。

```bash
/usr/bin/python3 - <<'PY'
from pathlib import Path
from statistics import median
from tempfile import TemporaryDirectory
from time import perf_counter_ns
from ui.worker import Worker, GLib

with TemporaryDirectory() as directory:
    plugin = Path(directory) / "echo.py"
    plugin.write_text("def handle(x): return x")
    loop = GLib.MainLoop()
    errors = []
    worker = Worker(str(plugin), lambda msg: (errors.append(msg), loop.quit()))
    for n in (4096, 65536, 524288):
        samples = []
        data = {"text": "a" * n}
        def submit():
            start = perf_counter_ns()
            def done(value):
                samples.append((perf_counter_ns() - start) / 1e6)
                if len(samples) < 501:
                    submit()
                else:
                    loop.quit()
            worker.request(data, done)
        submit()
        loop.run()
        assert not errors, errors
        print(n, "first", samples[0], "p50", median(samples[1:]), "p95", sorted(samples[1:])[474])
    print(next(row for row in Path(f"/proc/{worker._proc.pid}/smaps_rollup").read_text().splitlines() if row.startswith("Pss:")))
    worker.close()
PY
```

实测一次，Ubuntu 26.04、i7-12700H、Python 3.14.4，并发编译中，未绑核。首次启动含 4 KiB 往返 56.96 ms。末尾插件单进程 PSS 10,247 KiB，含刚处理完大帧的内存。该时刻的 PSS 不能直接外推为空闲时常驻值。

| 单向 ASCII 文本 | 热往返 p50 (ms) | 热往返 p95 (ms) |
| --- | ---: | ---: |
| 4 KiB | 0.334 | 0.638 |
| 64 KiB | 1.959 | 4.857 |
| 512 KiB | 17.893 | 32.592 |

在本次负载下，512 KiB 原样往返的中位数已超过 60 Hz 的 16.7 ms 帧间隔。若每帧都往返整段历史，插件即使没有计算也会落后。建议按需提供可见文本、变化区间或快照索引，异步更新，主网格与键盘路径独立。真实多插件竞争、结构化字段密度和 GPU 呈现成本仍需分别测量。
