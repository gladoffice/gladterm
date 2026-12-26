# 在Linux上自定义GladTerm

打开GladTerm并使用本地Shell。请在GladTerm源代码目录中开始每个示例，该目录中应当能看到`examples/`和`plugins/`。如果Shell找不到`gladterm`，请使用`~/.local/bin/gladterm`，或在已构建的检出目录中使用`./gladterm`。[GladTerm Daily](daily.md#what-stays-separate)有自己的命令和文件夹。只运行你信任的脚本。

## 用一个脚本打开三个Shell

```sh
gladterm lua examples/window.lua "$PWD"
```

新的**Development**标签页中，左侧有一个Shell，右侧有两个Shell。三者均从当前目录启动。按**Ctrl+Shift+Space**在三个Shell之间移动。原标签页保持打开。

打开[window.lua](../examples/window.lua)了解工作原理。第一个参数转换为`arg[1]`，即传给每个Shell的目录。如果要创建自己的双窗格布局，将脚本另存为`my-layout.lua`，把`"Development"`改成你的项目名称，删除含有`direction = "down"`的那一行。运行`gladterm lua my-layout.lua "$PWD"`试用。每次运行都会创建新标签页。参见[窗口脚本](cli.md#trusted-lua-scripts)，了解其他操作。

### 自动运行脚本

GladTerm通常在`~/.config/gladterm/`目录中查找。如果设置了绝对路径形式的`XDG_CONFIG_HOME`，请改用其`gladterm`子目录。根据要更改的内容选择相应钩子。

- 在`window.lua`中加入`gladterm.set_tab_title("Work")`，为新本地窗口的第一个标签页命名。运行`gladterm open`试用。恢复已保存的布局时会跳过此[窗口钩子](cli.md#on-startup)。
- 在`startup.lua`中加入`env.MY_PROJECT = "demo"`，更改每个新会话的环境。打开新Shell标签页，然后运行`echo "$MY_PROJECT"`。重新连接到正在运行的Shell会跳过此[会话钩子](startup.md)。

已有相应文件时，请直接编辑该文件，以保留其他设置。删除示例中的各行即可撤销对未来窗口或会话的更改。

## 将自己的命令放在侧栏中

停靠视图在切换标签页时始终可见。先使用[snippets视图](../plugins/views/snippets.lua)。它可以复制命令，但不执行命令。

```sh
case "$XDG_CONFIG_HOME" in
  /*) views="$XDG_CONFIG_HOME/gladterm/views" ;;
  *)  views="$HOME/.config/gladterm/views" ;;
esac
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

如果询问是否替换已有文件，请输入**n**保留自己的更改。按**Ctrl+Shift+P**，搜索**snippets**并按**回车**。点击**Show Rust checks**，再点击第一行的**复制**。粘贴到文本编辑器中即可看到`cargo check --workspace`。

将**snippets**标题栏拖到终端右边缘进行分屏。再次点击**复制**。之前打开的Rust列表依然保留。要让它在切换标签页时保持可见，请选择**snippets**，右键点击顶层标签页，并选择**将视图移到右侧停靠栏**。[更多窗格操作](guide/workspace.md#launch-a-tab-or-split)

要自定义视图，请运行`echo "$views/snippets.lua"`获取文件路径。在编辑器中打开该文件，并将`"git status --short --branch"`替换为`"pwd"`。保存后，在面板中点击**重新加载**。Git列表会重新打开，第一项为`pwd`。如需移除视图，请关闭它并删除该副本。[更多视图示例](worker.md#add-a-custom-docked-view)

## 启动对话适配器

安装之前先检查[示例](../plugins/length.chat.lua)。

```sh
gladterm plugin install plugins/length.chat.lua
gladterm run length
```

发送一条消息，查看返回的长度。用`gladterm plugin remove length.chat.lua`移除安装好的副本。有关接口的说明，参见[对话适配器](chat-adapters.md)。
