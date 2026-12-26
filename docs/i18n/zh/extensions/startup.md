# PTY启动

## 全局启动

全局启动在**托管PTY的主机**上执行，每个新会话执行一次，包括创建PTY的新标签页及分离启动。重新连接、重新加载、视图切换及标签页切换不影响正在运行的程序。对于SSH转发，采用服务的环境、文件系统及Shell。

[服务启动器](../../src/startup.rs)按以下顺序选择第一个适用的选项。

1. `GLADTERM_NO_STARTUP=1`跳过全局自定义操作。
2. `GLADTERM_STARTUP_EXEC`通过绝对路径选择可信的可执行文件。路径有误会导致启动失败。
3. 如果服务的[配置根目录](README.md#installation-and-recovery)中存在普通文件`startup.lua`，则在新PTY中运行它。不查找项目目录。请将配置目录放在响应迅速的文件系统上。
4. 服务直接启动指定的程序。此启动途径及上述可执行文件途径均不运行Lua虚拟机。

每次启动时服务都会重新读取Lua文件。删除该文件即可禁用以后的运行。更改服务的环境变量，需要在相应环境中启动服务。全局启动在适配器启动器之前运行，因此这类会话中的第一个参数可能就是启动器本身。启动器的环境会传给目标程序。适配器进入它所请求的目录。

### 隔离试用全局启动

为了不影响其他会话，请在两个启动环境变量均未设置的环境中，从仓库根目录运行以下命令。记下输出的套接字路径，在第二个终端中使用。

```sh
lab=$(mktemp -d)
mkdir -p "$lab/config/gladterm"
cat > "$lab/config/gladterm/startup.lua" <<'LUA'
env.EDITOR = "vim"
if argv[1]:match("[^/]+$") == "bash" then
    cwd = os.getenv("HOME")
    print("Welcome to GladTerm")
end
LUA
printf 'Socket for the other terminal: %s/control\n' "$lab"
XDG_CONFIG_HOME="$lab/config" ./gladterm --socket "$lab/control" serve
```

在第二个终端中运行`./gladterm --socket /path/from/above/control open -- /bin/bash --noprofile --norc -i`，将示例路径替换为输出的路径。在新PTY中使用`printf '%s\n' "$EDITOR" "$PWD"`，确认输出包含`vim`及你的主目录。普通交互式Shell在读取自身的启动文件时可以覆盖先前的设置。退出测试Shell，只停止这一个测试服务，再删除其临时配置和目录。如需恢复，请使用`GLADTERM_NO_STARTUP=1`和独立的私有套接字启动另一个服务。

### Lua字段

- `argv`是从1开始的非空连续数组，第一项为可执行文件。如果省略命令，服务选择自身的`SHELL`，若没有该值或其为空，则选择`/bin/sh`。要覆盖该设置，可以指定例如`argv = {"/bin/bash", "--noprofile", "--norc", "-i"}`。参数之间的边界保留不变，不发生通配符展开、Shell替换或变量展开。
- `env`的初始值为空表，用于覆盖子进程的环境变量。使用`os.getenv("NAME")`读取继承的值。键为不含`=`的非空字符串，值为字符串。
- `cwd`的初始值为`nil`，即保留会话的初始工作目录。本地`open`默认使用调用方的目录，用`--cd`可指定其他目录。没有指定目录的远程启动使用服务的目录。

全局Lua以运行服务的用户权限执行，包括文件和进程访问权限。受限Lua环境及其预算规则不适用。避免因等待用户输入而发生阻塞，绝不要将不可信的参数拼接到Shell代码中。脚本或目标程序启动出错时，该PTY以错误结束。查找文件失败可能直接导致创建请求被拒。请修正文件后再打开其他会话。

### 编译的启动程序

[Rust示例](../../examples/startup.rs)将Bash的提示符设置为`ready> `。仅为套接字使用一个全新的临时目录，Shell仍留在仓库根目录。

```sh
cargo build --release --locked --bins --example startup
lab=$(mktemp -d)
printf 'Socket for the other terminal: %s/control\n' "$lab"
GLADTERM_STARTUP_EXEC="$PWD/target/release/examples/startup" \
  ./gladterm --socket "$lab/control" serve
```

使用上文相同的隔离Bash命令。该可执行文件在自身程序名之后接收目标程序及其参数。用`args_os()`保留每个元素，设置`Command`，然后使用Unix的`exec`保留会话首进程的PID及控制PTY。请自行编译二进制文件。Rust共享库或源文件不能用作此命令。[启动集成测试](../../tests/test_startup.py)涵盖执行、失败和重新连接。
