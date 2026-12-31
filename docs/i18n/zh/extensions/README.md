# 扩展GladTerm

从程序提供的数据着手。普通PTY向GladTerm提供终端状态和已渲染的单元格。如果程序还发布结构化事件，那么它可以提供消息边界、工具ID和完成信号。实时协议连接可以双向传递请求。下述各类扩展的生命周期和权限各不相同。

| 目标 | 入口 | 运行位置 |
|---|---|---|
| 为每个新PTY设置环境、命令或工作目录 | [全局启动](startup.md#global-startup)、`startup.lua`或可执行文件 | 服务主机，每个新PTY运行一次 |
| 在终端旁放置检查清单或代码片段 | [停靠视图](#dock-views)、`views/NAME.lua` | 桌面端，视图打开期间 |
| 绘制跟随智能体状态的小伙伴、徽标或面板，或替换窗口的某个部分 | [文件夹插件](../worker.md#plugins-in-folders-experimental)、`plugins/ID/`，实验性 | 桌面端，其任一显示位置可见期间 |
| 通过独立的编辑器呈现结构化消息、工具及状态 | [托管对话或`NAME.chat.lua`](chat.md) | 本地启动器和桌面端 |
| 检查外发消息或转换助手的Markdown | [对话钩子](chat.md#chat-hooks)、`chat-hooks/*.lua` | 桌面端，每个打开的对话 |
| 直接连接使用协议的智能体 | [实时ACP](chat.md#live-acp) | 本地ACP主机及智能体进程 |

仓库中的命令假定已有[构建完成的服务和原生客户端](../../native-ui/README.md)，并从仓库根目录运行。如有需要，请用`./gladterm serve`启动对应版本的服务。不要重启仍在运行会话的服务。[在独立套接字上隔离实验](startup.md#try-global-startup-in-isolation)。

## 安装和恢复

**配置根目录**指的是`XDG_CONFIG_HOME`为绝对路径时的`$XDG_CONFIG_HOME/gladterm`，否则为`$HOME/.config/gladterm`；Windows上则为`%APPDATA%\gladterm`。桌面进程和服务进程可能有不同的环境和主目录。桌面端使用其配置根目录下的`plugins/`。文件名须由ASCII字母、数字、点、下划线或连字符组成，以字母或数字开头。请保证此目录不对其他用户开放，并且只安装可信来源的普通文件。

```sh
./gladterm plugin install plugins/length.chat.lua
./gladterm plugin list
```

运行`./gladterm run length`，启动已安装的对话适配器。如需卸载，运行`./gladterm plugin remove length.chat.lua`。钩子、停靠视图和启动脚本各有自己的目录。

## 停靠视图

视图是可滚动的本地栏，在标签页切换期间保持独立状态。要试用[snippets示例](../../plugins/views/snippets.lua)，请在当前Shell中设置桌面端的配置路径。

```sh
case "$XDG_CONFIG_HOME" in
  /*) config="$XDG_CONFIG_HOME/gladterm" ;;
  *)  config="$HOME/.config/gladterm" ;;
esac
mkdir -p "$config/views"
cp -i plugins/views/snippets.lua "$config/views/"
```

按**Ctrl+Shift+P**，搜索**snippets**，按**回车**，点击**Show Rust checks**，再点击某一行的**复制**。将内容粘贴到安全的地方进行检查。控件只复制所显示的文本。要创建自己的视图，请将以下内容保存为`$config/views/review.lua`，再在命令面板中搜索**review**。

```lua
local done = false
function view(event)
    if event.id == "check" then done = not done end
    return {
        {kind = "heading", text = "Before commit"},
        {kind = "text", text = event.root},
        {kind = "copy", text = "git diff --cached --check"},
        {kind = "button", id = "check", text = done and "Undo" or "Mark checked"},
    }
end
```

首次调用`view`时接收`kind = "open"`，点击按钮时接收`kind = "click"`及`id`。每次调用按顺序返回整个布局。即使为远程标签页，`event.root`仍然是桌面端的项目路径。复制操作始终在宿主程序内完成。这里的Lua不能访问屏幕、键盘，无法读取剪贴板或执行命令。

将视图标题栏拖到窗格边缘进行分屏，或拖到中央与目标窗格叠放。移动视图会保留Lua状态。重新打开已保存的窗口不会启动自定义视图。

返回1–64行，每行为以上四种类型之一。每个`text`字段须为一行非空的可打印文字，至多1,024个字符。每个按钮的ID必须唯一，由1–32个ASCII字母、数字、下划线或连字符组成。查找视图时仅列出普通文件。选中视图会启动该视图的工作线程。**重新加载**重置状态并重试修正后的文件。关闭视图即可释放其资源，之后删除已安装的副本完成卸载。参见[宿主](../../native-ui/src/dock_plugin.rs)和[交互测试](../../native-ui/tests/dock_plugin.py)。

## Lua环境和信任

[受限脚本宿主](../../shared/lua_script.rs)运行停靠视图、钩子和适配器的Lua代码。它接受UTF-8编码的Lua 5.4源码，最大256 KiB。每个状态的Lua堆空间为8 MiB。加载和每次调用的预算均约为200万条虚拟机指令或100 ms处理器时间，每1,000条指令检查一次。请保持回调函数简短。钩子无法中断正在运行的C函数。宿主的内存分配不计入Lua堆空间。进程内部故障可能影响桌面应用。

可用的全局对象有`assert`、`error`、`ipairs`、`next`、`pairs`、`select`、`tonumber`、`tostring`、`type`、`math`、`utf8`及精简的`string`和`table`。`string.find`按字面字节搜索。不提供`string.match`、`gmatch`、`gsub`、`dump`、`table.move`、`pcall`、`xpcall`、协程、模块加载、用户元表设置，以及文件、进程或网络API。

**检查每个启动器**。即使`launch`函数受到限制，仍然可以选择任意程序，以用户权限运行。全局启动Lua具有不同的环境，可以访问系统。请将终端文本、远程输入及事件文件视为不可信数据。显示筛选器无法从PTY、原始日志或剪贴板中抹除秘密信息。不要在测试样本或日志中放入凭据、私有路径及消息内容。
