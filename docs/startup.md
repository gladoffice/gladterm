# 全局启动脚本

可以用 Lua 编写启动脚本，也可以指定预编译的 Rust 启动程序。两种方式都在服务端运行。每个新 PTY 只选一种。默认无配置时直接启动目标程序。如果只想在控制端改动终端显示和草稿，请使用[阅读插件](worker.md)。

## Lua 脚本

**在运行 gladtermd 的机器上**，将可信的 Lua 5.4 代码保存为 `~/.config/gladterm/startup.lua`。如果服务设置了绝对路径 `XDG_CONFIG_HOME`，则只查找 `$XDG_CONFIG_HOME/gladterm/startup.lua`。配置位置由服务的环境决定。相对路径的 XDG 设置会被忽略，服务也不会在项目目录中搜索启动文件。Lua 已编入后台程序，无需单独安装解释器。

以下示例为所有新会话设置环境变量，仅在启动普通 Bash 时切换到主目录并打印问候。如果想留在当前目录，删去设置 cwd 的那一行。

```lua
env.EDITOR = "vim"

if argv[1]:match("[^/]+$") == "bash" and #argv == 1 then
    cwd = os.getenv("HOME")
    print("Welcome to GladTerm")
end
```

保存后运行 `./gladterm open -- /bin/bash`，在新终端键入 `printf '%s\n' "$EDITOR" "$PWD"`。若 Bash 的个人配置另有赋值，将以 Bash 随后执行的配置为准。删除或移走启动文件即可对新会话停用，不用重启后台。

## Rust 启动程序

[可独立编译的例子](../examples/startup.rs)将 Bash 提示符设置为 `ready> `。在服务端仓库根执行下列命令，选择一个新服务。若已有会话在使用，先看下方的独立 socket 说明，保留原服务。

```sh
cargo build --release --locked --bins --example startup
GLADTERM_STARTUP_EXEC="$PWD/target/release/examples/startup" ./gladterm serve
```

在另一个终端运行 `./gladterm open -- /bin/bash --noprofile --norc -i`。出现 `ready>` 即生效。可修改示例中的 `Command`，用 `.env()`、`.current_dir()` 或 `.args()` 调整目标程序的环境、目录和参数。构建双引擎版本时加上 `--features ghostty`。

**新标签的提示符可能不同。** GladTerm 先设置环境，Shell 再读取自己的启动文件。本机用 Rust 阅读插件打开第一项，再用 Ctrl+Shift+T 打开普通 Bash。第二项没有出现预期的 `ready>`，检查这个测试进程的初始环境确认已收到该值，随后系统的 `/etc/bash.bashrc` 重新设置了 PS1。如果希望普通 Bash 也显示同样的提示符，可在自己的 Bash 配置中设置。GladTerm 不会跳过用户的 Shell 配置。

服务直接执行指定的绝对路径。启动程序收到的首个参数是目标程序名，余下是目标程序的参数。示例用 `args_os()` 保留每项边界，最后通过 Unix `exec` 进入目标程序。这样后台跟踪的 PID 保持不变。不要将参数拼接成需要 Shell 再次解析的字符串。运行源码前需自行编译。服务不会加载 Rust 动态库，也不会编译用户输入。

`GLADTERM_NO_STARTUP=1` 优先级最高，跳过所有启动逻辑。其次为服务进程显式设置的 `GLADTERM_STARTUP_EXEC`，仅接受可信绝对路径。设置后不会读取 `startup.lua`，即使程序不存在也直接报错。两项都未指定时按上文查找 Lua 文件。修改这些环境变量只影响以新环境启动的服务。请使用自己控制的程序和目录，避免让不可信项目替换全局启动程序。

## 执行约定

- 每个新 PTY 执行一次，包含新建会话的标签和 `open --detach`。重连、切换标签、切换视图和重载阅读插件都不会执行它。SSH 转发时，脚本路径、环境、文件和程序均位于服务端。控制端无需复制此脚本。
- [启动适配器](worker.md#编写启动适配器)同样会经过全局启动脚本。此时 `argv[1]` 是启动器，实际程序稍后由它执行。环境修改仍会继承，适配器会进入调用端的目录或 `--cd` 指定的目录。
- `argv` 是完整命令数组，第一项为可执行程序。未指定命令时，后台先取自己的 `SHELL`，缺失或为空时使用 `/bin/sh`。可用 `table.insert(argv, "--login")` 追加适合目标程序的参数，也可以整体替换为 `argv = {"/bin/bash", "--noprofile", "--norc", "-i"}`。数组从 1 开始、非空且不能留洞。参数不会经 GladTerm 拼成 Shell 命令。空格和美元符号原样传递。
- `env` 是待写入子进程的环境变量表，初始为空。用 `os.getenv("NAME")` 读取当前环境，`env.NAME = "value"` 指定目标程序的值。`cwd` 初始为 nil，未指定时沿用此次 PTY 的起始目录。本机 `open` 默认用调用目录，可传 `--cd`。新标签复用当前普通会话的起始目录。未指定目录的远程调用使用服务目录。修改这两者只影响本次启动的目标程序。
- [启动器](../src/startup.rs)在新 PTY 内单独执行脚本，随后销毁 Lua 状态并用 `exec` 进入目标程序。进程号保持不变。没有脚本或选择 Rust 程序时不创建 Lua 状态。启动文件的检查仍会访问配置目录。建议把配置放在响应快的本地文件系统上。
- **只加载自己信任的文件。** 这是服务用户权限下的普通代码，可做文件操作和启动程序。它可以读到命令行、服务环境及用户在启动期间键入的内容。不要用远端传来的参数拼接 `os.execute`，也不要将敏感数据打印到滚动历史。启动器不提供沙箱、脚本超时或自动重试。脚本等待输入时该会话会停在启动阶段，其他会话仍可继续。

## 错误与恢复

Rust 启动程序路径错误或不可执行时，创建会话的请求直接返回错误。若程序已经运行，其后的错误由启动程序在 PTY 中报告。Lua 抛错、参数不合法或目标程序启动失败时，在该 PTY 中查看错误和修正提示。该会话以非零状态结束，原命令不会在缺少预期配置的情况下继续运行。若启动文件不是普通文件，或服务无法查询路径，创建会话的请求会直接报错。

优先修复启动程序或移走脚本。也可在启动服务时明确设置 `GLADTERM_NO_STARTUP=1`。下面的命令用独立的私有目录启动临时服务，可保留现有会话。切勿为此停止仍在使用的后台。

```sh
rescue=$(mktemp -d)
printf '在另一终端使用 ./gladterm --socket %s/control open\n' "$rescue"
GLADTERM_NO_STARTUP=1 ./gladterm --socket "$rescue/control" serve
rmdir "$rescue"
```

## 验证和启动成本

按[双引擎构建说明](vt.md)准备 release 版。在仓库根执行以下命令。两个测试命令分别使用默认引擎和 Ghostty。[黑盒测试](../tests/test_startup.py)使用临时用户目录、真实启动文件、CLI 和 PTY，覆盖同进程号、重连、脚本更新、目录与环境、错误、救援、SIGPIPE 以及等待输入的脚本与其他会话并存。

```sh
cargo build --release --locked --features ghostty --bins --example startup
/usr/bin/python3 -B -m unittest tests.test_startup
GLADTERM_ENGINE=ghostty /usr/bin/python3 -B -m unittest tests.test_startup
taskset -c 10,11 /usr/bin/python3 -B bench/startup.py
```

[启动对照](../bench/startup.py)在 i7-12700H、Ubuntu x86-64、Bash 5.3.9、系统 Python 3.14.4 的机器上进行。每个引擎使用同一份双引擎 release 二进制启动两个隔离服务，分别使用临时 HOME。一个服务设置 `GLADTERM_STARTUP_EXEC`，另一个服务负责其余三组。依次请求无脚本、Rust、Lua、Python，再逆序请求，预热两轮后采样 20 轮，每格 40 次。上一进程回收后才发起下一次。各组只改 PS1，无脚本组使用等长提示符。Python 组是实验中显式启动的独立解释器，参数携带引导程序，和其他组的请求大小略有差异。

计时从本机程序发起 spawn 到读到 100×40 终端上预期的交互 Bash 提示符，不含写配置、运行启动器 CLI、加载 Bash 个人配置、GUI 呈现和网络开销。表中是 p50 / p95，单位毫秒。

| 后端 | 无脚本 | Rust 可执行程序 | Lua | Python 对照 |
|---|---:|---:|---:|---:|
| Alacritty | 1.248 / 1.593 | 1.550 / 1.974 | 1.975 / 2.122 | 11.368 / 11.763 |
| Ghostty | 1.311 / 1.517 | 1.745 / 2.015 | 2.126 / 2.419 | 11.561 / 12.000 |

这轮使用逻辑核 10、11，未锁频，开始时一分钟负载约 0.98。Rust 相对 Lua 的中位数差是 0.425 和 0.381 毫秒。启动逻辑只执行一次，两者都没有常驻的脚本进程。通常可优先选易于修改的 Lua。对大量短命令或已经有 Rust 工具链的复杂初始化，可以直接指定原生程序。以上数字不包含用户脚本自己的计算和 I/O。

### 早期三组对照

早期版本按无脚本、Lua、Python、Python、Lua、无脚本的顺序交错，每个引擎用一个服务，同样每格 40 次。

| 构建与负载 | 后端 | 无脚本 | Lua | Python 对照 |
|---|---|---:|---:|---:|
| 初版，1 分钟负载约 1.59 | Alacritty | 1.464 / 1.843 | 2.259 / 2.645 | 12.388 / 14.582 |
| 初版，1 分钟负载约 1.59 | Ghostty | 2.256 / 2.410 | 3.375 / 3.665 | 18.385 / 19.690 |
| 显式销毁 Lua，1 分钟负载约 3.22 | Alacritty | 4.131 / 5.009 | 6.335 / 8.239 | 37.381 / 42.761 |
| 显式销毁 Lua，1 分钟负载约 3.22 | Ghostty | 3.730 / 4.059 | 5.610 / 6.025 | 30.653 / 32.698 |

两轮均为逻辑核 10、11，未锁频，第二轮主机有其他编译任务。应在同一行比较。Lua 相对无脚本的中位数差约 0.8～2.2 毫秒，Python 对照约 10.9～33.3 毫秒。不能用两轮间的变化推断显式销毁开销，也不能用这一组最小脚本预测用户实际脚本、首次冷启动或批量同时创建会话的延迟。
