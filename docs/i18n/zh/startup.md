# 全局PTY启动

使用Lua或已编译的程序自定义服务启动PTY的方式。关于启动智能体，请参见[对话适配器](chat-adapters.md)。

对于桌面端中新开的本地Shell，GladTerm可以在不改动启动文件的情况下加载[Bash和Zsh快捷方式](agents.md#bash-and-zsh-shortcuts)。全局启动程序或脚本以实际的Shell作为参数，并优先于该辅助机制。显式命令和分离启动也会跳过自动快捷方式。

## 提示符和命令的标记

桌面应用的新Bash和Zsh标签页用OSC 133标记提示符和命令。这样`gladterm terminal run`和`gladterm events`就知道命令何时结束以及退出码，**Ctrl+Shift+Up**则可在提示符之间跳转。你的Shell文件不发生变化，仍照常加载。如需对新标签页禁用此功能，请取消选中**设置→终端→在Shell中标记提示符和命令**。Windows上的[PowerShell标签页](windows.md#shells)也有此类标记，使用同一项设置。

- **钩子**。标记在`PROMPT_COMMAND`、`precmd`、bash-preexec、Starship和Oh My Zsh之后最后发出。这些程序读取到的退出码和`PIPESTATUS`与没有标记时相同。
- **没有重复标记**。如果你的提示符或钩子已经发送OSC 133，GladTerm不会再添加任何标记。
- **只有自己的标记才起作用**。标记带有一个其他程序无法获取的密钥。在这类标签页中，其他Shell的标记（例如通过SSH运行的Fish）仅用于在提示符之间跳转。请在其中使用`gladterm terminal send`。
- **丢失钩子**。在Bash 5.1或更高版本中，标记在执行`source ~/.bashrc`后仍保留，除非导出了`PROMPT_COMMAND`。如果某条命令移除了钩子，则直到你输入下一条命令为止，该命令都会被视为仍在运行。此后，标签页的行为与没有标记时相同。
- **Powerlevel10k**在最后重新构建提示符，因此提示符末尾的标记会丢失。退出码仍有效。如需启用所有标记，请在`.p10k.zsh`中设置`POWERLEVEL9K_TERM_SHELL_INTEGRATION=true`。
- **Fish 4**会自行标记命令。仍在开发中的Zsh 5.10也会自行标记，但不包含退出码。GladTerm会用自己的标记替换这些标记。如果关闭该设置，Zsh的标记会保留。
- **没有标记**的情况包括：Bash低于4.4版（例如macOS的3.2版）、`PS1`为只读、通过SSH运行的Shell、在另一个Shell中运行的Shell、使用`gladterm open -- bash`之类的明确命令启动，以及使用`startup.lua`或`GLADTERM_STARTUP_EXEC`时的所有标签页。这类脚本还会停用[Shell快捷命令](agents.md#bash-and-zsh-shortcuts)，[**在终端中切换到此目录**](guide/workspace.md#change-the-terminal-directory)也会先让你确认一条`cd`命令。

## Lua脚本

在运行“**`gladtermd`**”的主机上，将可信的Lua 5.4代码保存为`~/.config/gladterm/startup.lua`。如果服务设置了绝对路径形式的`XDG_CONFIG_HOME`，就只在`$XDG_CONFIG_HOME/gladterm/startup.lua`查找。在Windows上，该文件为`%APPDATA%\gladterm\startup.lua`。服务使用自己的环境，忽略相对XDG路径，并在查找启动文件时跳过项目目录。服务已内置Lua，无需安装独立的解释器。

此示例为每个新会话设置`EDITOR`。当你不带参数启动Bash时，它还会切换到主目录并输出问候语。移除`cwd`那一行即可保留当前目录。

```lua
env.EDITOR = "vim"

if argv[1]:match("[^/]+$") == "bash" and #argv == 1 then
    cwd = os.getenv("HOME")
    print("Welcome to GladTerm")
end
```

保存文件，运行`./gladterm open -- /bin/bash`，然后在新终端中输入`printf '%s\n' "$EDITOR" "$PWD"`。Bash随后会读取自己的启动文件，可能覆盖这些设置。移动或删除Lua文件即可在不重启服务的情况下禁用其对新会话的作用。

## Rust启动程序

[独立示例](../examples/startup.rs)将Bash提示符设置为`ready> `。在服务主机上的仓库根目录中运行以下命令，启动一个新服务。如果有活动会话，请让其服务继续运行。参照下文**错误和恢复**中的做法，使用独立套接字，但将`GLADTERM_NO_STARTUP=1`替换成此处所示的`GLADTERM_STARTUP_EXEC`赋值。向`open`传递相同的`--socket`选项。

```sh
cargo build --release --locked --bins --example startup
GLADTERM_STARTUP_EXEC="$PWD/target/release/examples/startup" ./gladterm serve
```

在另一个终端中运行`./gladterm open -- /bin/bash --noprofile --norc -i`。出现`ready>`提示符，即可确认启动器已运行。编辑示例中的`Command`，用`.env()`更改环境，用`.current_dir()`更改工作目录，或用`.args()`更改参数。在构建命令中添加`--features ghostty`可纳入两种引擎。

新Shell会运行自己的启动脚本。当项目需要特定工作目录时，请在启动配置中设置它。

服务在你提供的绝对路径处运行可执行文件。第一个参数为目标程序的名称，后续为该程序的参数。示例用`args_os()`保留参数边界，并使用Unix的`exec`将启动器替换为目标程序。这样可保留服务所跟踪的PID。避免将各个参数拼接成字符串，再交给Shell重新解析。请自行编译可执行文件。服务既不加载Rust共享库，也不编译用户输入。

服务按以下顺序检查启动设置。

1. `GLADTERM_NO_STARTUP=1`跳过所有全局PTY启动自定义操作。对于桌面端，它还会关闭[文件夹插件](worker.md#plugins-in-folders-experimental)。
2. 服务环境中的`GLADTERM_STARTUP_EXEC`通过绝对路径选定可信的可执行文件。服务跳过`startup.lua`，如果可执行文件不存在则报告错误。
3. 如果没有上述两项覆盖设置，服务就会查找前文所述的Lua文件。

对这些环境变量的改动只对使用新环境启动的服务有效。请使用你能控制的程序和目录，避免不可信的项目替换你的全局启动器。

## 启动机制

- 启动机制为每个新PTY运行一次，包括创建会话的标签页和`open --detach`。重新连接、切换标签页或视图、重新加载对话适配器都不影响正在运行的程序。使用SSH转发时，脚本路径、环境、文件和程序都属于服务主机，客户端不必安装脚本。
- [启动适配器](extensions/chat.md#write-an-adapter)也经过全局启动流程。在这种情况下，`argv[1]`为启动器名称，由启动器稍后启动实际程序。程序继承环境更改。适配器切换到调用方的目录或通过`--cd`指定的目录。
- `argv`包含完整的命令，从可执行文件开始。如果省略命令，服务使用自身的`SHELL`，若没有该值或其为空，则使用`/bin/sh`。Windows[选择Shell的方式不同](windows.md#shells)。目标程序支持某个参数时，可使用`table.insert(argv, "--login")`追加，或将整个数组替换为`argv = {"/bin/bash", "--noprofile", "--norc", "-i"}`。数组必须从1开始，至少包含一项，不得有空缺。GladTerm直接传递参数，原样保留空格和美元符号。
- `env`最初为空表，用于覆盖子进程的环境变量。使用`os.getenv("NAME")`读取继承的值，用`env.NAME = "value"`为目标程序设置值。
- `cwd`的初始值为`nil`，即保留当前PTY的初始目录。本地`open`默认使用调用方的目录，接受`--cd`。新标签页使用已选终端的当前目录。未指定目录的远程启动使用服务的工作目录。对`env`和`cwd`的更改仅对本次启动有效。
- [启动器](../src/startup.rs)在新PTY中运行脚本，销毁Lua状态，再用`exec`以相同的PID启动目标程序。在Windows上，它将目标程序作为子进程启动，等待其结束并返回它的退出码。直接启动或使用Rust启动器时不会创建Lua状态。检查启动文件是否存在仍然需要访问配置目录。请将配置目录放在响应迅速的本地文件系统上。
- **只加载你信任的文件**。脚本以运行服务的用户权限执行。它能够访问文件、启动程序、读取命令行、服务环境及你在启动期间输入的所有内容。绝不要将远程参数拼接到`os.execute`命令中，也不要将敏感数据输出到滚动历史中。启动器没有沙箱、脚本超时或自动重试机制。等待输入的脚本只会阻塞它自己的会话。

## 错误和恢复

如果Rust启动器路径无效，或文件没有执行权限，服务会拒绝会话请求。启动器开始运行后，会在PTY中报告错误。如果服务无法检查Lua文件路径，或该路径指向的不是普通文件，也会拒绝请求。

如果出现Lua错误、无效参数或目标程序无法启动，请检查PTY中显示的错误和建议的解决办法。会话以非零状态退出，防止原命令在缺少预期配置的情况下运行。

修复启动器或移走脚本。也可以使用`GLADTERM_NO_STARTUP=1`启动服务。以下命令启动临时服务，其套接字位于自己的私有目录内。请让托管活动会话的服务继续运行。

```sh
rescue=$(mktemp -d)
printf 'In another terminal, run ./gladterm --socket %s/control open\n' "$rescue"
GLADTERM_NO_STARTUP=1 ./gladterm --socket "$rescue/control" serve
rmdir "$rescue"
```

## 启动开销

在i7-12700H上的一项[测试](../bench/startup.md)中，最简Rust启动器将Bash启动时间延长约0.3至0.4 ms，最简Lua脚本延长约0.7至0.8 ms。两者各运行一次，除Windows外不留下进程。你编写的代码也会增加其自身的执行时间。
