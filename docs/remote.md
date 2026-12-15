# 会话在主机，窗口在控制端

**当前范围是自己控制的两台 Linux 机器，连接同一个可信账户。** A 上运行 gladtermd、PTY、终端引擎、Shell 和原版应用。B 上运行 GUI、输入法、剪贴板、阅读插件和本地草稿。两边用相同版本。A 不需要图形桌面。已有会话在 B 关窗后继续运行，只要 A 的服务还活着。

## 从桌面连接主机

1. 在主机 A 的终端执行 `gladterm list`，确认原来的后台在运行。若还没有后台，可以先运行 `gladterm open --detach`。使用默认后台时，以下命令会打印主机的 socket 路径。自定义 `--socket` 启动的后台请用原来的绝对路径。

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
   ```

2. 在控制端 B 用 `ssh user@host` 确认主机指纹，配置好免交互的密钥登录。要使用自定义端口、密钥文件、IPv6 或跳板机，请在 `~/.ssh/config` 配置别名。A 的 SSH 服务需允许 [StreamLocal 转发](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding)。
3. 在 B 的 GladTerm 点左上角图标 → **Connect to host…**，或按 **Ctrl+Shift+H**。在 **Settings** 中也可以打开 **Remote hosts**。输入可信的 SSH 别名或 `user@host`，把主机 A 的 socket 路径填入第二行。预填路径使用本机用户编号，注意核对。点击 **Save & connect**。
4. **Sessions** 显示所选主机的会话。选中一行，按回车接入，按 W 只读观看。已被控制的会话默认只读。**New shell** 在这台主机上新建会话。首次连接不会自动执行远程安装或重启后台。
5. 窗口中可同时保留本机和 SSH 标签。远程标签及窗口标题显示 SSH 目标，Ctrl+Shift+G 可按目标搜索。Ctrl+Shift+T 在当前主机新建标签。Ctrl+Shift+O 查看当前主机的会话。要切换回本机列表，打开 **Hosts** 再点 **This computer** 一行的 **Sessions**。使用 `--socket` 启动时这一行代表原始 socket，标为 **Startup socket**。

**连接与恢复**　同一窗口中同一 SSH 目标的标签共享一条转发。关掉最后一个标签时会释放隧道，A 上的会话继续运行。断开后按 **F5** 或点 **Reconnect**，GladTerm 会在旧 SSH 进程退出后重新建立隧道，只尝试接回该标签原来的后台实例和会话。网络中断时旧 SSH 进程可能需要一段时间才会退出。请核对重连后的画面，按页脚提示恢复输入。不会重放按键。关闭整个窗口只保存启动时连接的后台的多标签布局。下次打开需主动连接 SSH 主机。

**配置和边界**　`$XDG_CONFIG_HOME/gladterm/hosts.json`（默认 `~/.config/gladterm/hosts.json`）仅保存 SSH 目标和 socket 路径。端口、私钥和主机信任由本机 OpenSSH 配置管理。**Forget** 只从常用列表移除目标，不会中断已打开的标签。**Edit** 可以修改所选主机，保存以 SSH 目标为准。更换同一目标的 socket 前请先分离其现有标签。主机名仅接受 ASCII 字母、数字、点、下划线和连字符并以字母或数字开头。路径额外允许斜杠。主机的 shell 与 Yazi 可直接使用。文件、Git 侧栏显示的是控制端项目。需要本地事件的 Chat 启动器只在本机标签提供。

## 手动转发

A 上在希望作为工作目录的位置启动后台。使用能独立存活的用户服务或本机终端，避免退出 SSH 登录时服务被系统一起结束。以下命令使用私有临时目录，记录打印的绝对路径。

```bash
host_dir=$(mktemp -d)
printf '%s\n' "$host_dir/control"
./gladterm --socket "$host_dir/control" serve
```

B 上启动 [OpenSSH 的本地 Unix socket 转发](https://man.openbsd.org/ssh.1#L)。替换示例中的主机、用户及 A 打印的路径。使用你已经信任的 SSH 主机配置。保持这条命令运行。第二个终端需要下方打印的 B 端路径。

```bash
local_dir=$(mktemp -d)
printf '%s\n' "$local_dir/host"
ssh -NT -o ExitOnForwardFailure=yes -L "$local_dir/host:/tmp/替换为A的目录/control" user@host
```

B 上另开一个终端。先用 list 验证转发能到达服务。服务端需允许 [StreamLocal 转发](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding)。本地出现 socket 并不保证远端可达。若策略禁止，联系主机管理员。

```bash
sock=/tmp/替换为B的目录/host
./gladterm --socket "$sock" list
./gladterm --socket "$sock" open --ui gpui -- bash --noprofile --norc -i
# 关窗后查找原会话编号，再接管同一会话
./gladterm --socket "$sock" list
./gladterm --socket "$sock" attach --ui gpui 1
```

**恢复原标签**　先确认 A 上后台和原程序仍在。结束旧隧道，在 B 的同一个本地路径重新建立转发。若旧 SSH 异常退出后留下本地 socket，确认旧隧道已退出且路径是自己在 B 创建的临时转发后，才可移除该残留项。不要删除 A 的服务 socket。回到离线标签，按 F5 或点 Reconnect。主控会暂停输入，请先检查当前画面，按页脚提示恢复键入。原标签的本地草稿仍在，F6 可重新打开。已发出的按键或粘贴仍可能生效，客户端不会重发。

若别人已经接管，等对方释放控制再重试。后台重启后即使会话编号相同也会拒绝接回。若改用了新的 B 端私有目录，请从旧窗口复制出草稿，用新路径执行 list 和 attach。隧道结束后只清理自己创建的临时目录。

## 慢连接上的键入

[输入积压实验](../native-ui/tests/pressure.py)在私有 Xvfb 中键入 78 个字母、Tab 和回车，代理把真实后台的每个输入回复延迟 30 ms，终端应用把实际收到的字节写到文件。合并相邻的排队按键前后各采一轮，从发起键入到读到最后一个字节分别为 2,795 ms 和 502 ms，输入请求从 80 次减少到 14 次，内容逐字节相同。这是连续输入的模拟链路，不能推算单键到屏幕的延迟。

同一文件还覆盖服务完全停顿时的输入缺失。旧版在 211 个字符中只收到 130 个时仍收到了下一次回车。新版遇到队列溢出会暂停，等待操作者明确恢复。已交给后台的前缀仍可生效，请核对后清除不完整的命令。

## 在两端交接

在 A 用 GPUI 控制会话，在 B 运行下面的命令。也可在 B 的会话列表里点 **Watch**，或选择一个还未打开的会话按 W。F5 刷新列表。手动 `attach ID` 仍要求独占，失败时不会擅自切换模式。

```bash
./gladterm --socket "$sock" attach 1 --watch
```

1. [B 端只读窗口](images/native-watch.png)显示 Watching，可选择和复制。网格跟随主控的滚动位置和尺寸。若画面放不下，在本地缩小字号或放大窗口。F6 可阅读，草稿编辑和粘贴关闭。按键、鼠标报告、焦点和大小变化不会发送到 PTY。
2. A 按 Ctrl+Shift+O，点 [Release PTY 1](images/native-release.png)。A 继续观察。只释放该标签，之前已提交的输入仍可能生效。
3. B 确认当前画面后点 **Take control**。若有人仍在控制，按 Esc 返回观察。没有排队等待接管或强制抢占。新主控进入网格时可能调整 PTY 尺寸，导致 TUI 重绘。要交回 A，交换操作顺序中的设备角色即可。

`--watch` 只针对这个标签。新建 Shell 是另一个可写会话。`--observe` 仍只限制 Reader，切回原始终端可以输入。两者都不能用来给不可信的人分配受限账户。

## 哪些部分仍耦合

- **写入权**　每个会话同一时刻只有一条连接可以改输入、尺寸和滚动位置。两个 GUI 均在接收键入前发出 `claim`。重复声明同一连接没有额外效果。独立脚本第一次成功 input、scroll 或 resize 也会取得控制。list 里 controlled 表示被占用，detached 表示可以接管。断开后等后台处理 EOF 再接管。远端半开连接可能长期占用控制权，当前没有强制抢占。
- **连接**　每个原生标签独占一条控制连接和一条画面连接。`watch` 将整条控制连接改为只读，释放其全部控制权。查找时另外打开一次短连接，按实例读取屏幕和历史，观察者查找不会移动共享视口。claim 失败后继续只读。各客户端可以独立拉取画面，不能独立滚动同一个 PTY 的历史。
- **实例**　后台启动时生成随机实例编号，list、spawn、claim 和 watch 返回 instance。原生窗口在新建和接管时检查已有窗口的实例，另一路画面连接也须在第一帧匹配。传入过期 instance 时后台拒绝 spawn、claim 和 poll。该编号用于识别服务重启，不提供身份认证。
- **权限**　持有 socket 即可新建任意命令、关闭会话、读屏。close 是显式管理操作，独占输入不会阻止它。两侧目录都必须是个人私有目录。SSH 转发不提供多用户授权。勿直接监听公网、共享路径、转发代理或给不信任的插件访问权。
- **应用语义**　可见文字随帧传输。原版程序按 A 的环境运行。普通 `open` 默认使用 A 的服务目录，`open --cd /主机绝对路径` 可选择 A 上的其他目录。B 的当前目录不参与解析。B 的插件文件、草稿、附件路径和应用私有事件文件不会自动同步。需要额外事件源的 Claude Code 和 Codex 实验桥尚未远程化。
- **前台匹配**　[自动匹配](worker.md#按前台程序选择适配器)按需在控制连接发送 `foreground`，Linux 主机返回前台进程组号和程序名。控制端本地选择已安装的 Lua 文件，主机不指定代码路径。观察窗口的自动模式直接使用 Rust Lens。向已匹配的应用交接草稿时，主机核对 `input` 中的 `target` 和 `expected`，这是对已复核粘贴的检查，不提供身份认证。
- **故障边界**　程序结束后保留最终画面，直到 close。后台崩溃、退出登录时被系统回收、重启或同地址服务被替换都不承诺恢复。正式分发前要验证协议版本、网络背压和不同延迟下的操作反馈。手动 list 后明确接管，不依赖历史编号自动重连。

## 已跑过的验证

[端到端用例](../native-ui/tests/remote.py)用[独立 OpenSSH 夹具](../tests/ssh_tunnel.py)在同一 Linux 机器上走环回连接。临时密钥、固定的测试主机公钥和单连接 sshd，测试显示器及 HOME 独立。服务端 SSH 进程只挂入测试后台的 socket。需要本机能运行 bubblewrap，Ubuntu 26.04 上使用 OpenSSH 10.2 和[原生窗口依赖](../native-ui/README.md)。

```bash
mkdir -p target/ssh-test
(cd target/ssh-test && apt download openssh-server && dpkg-deb -x openssh-server_*.deb .)
native-ui/tests/run.sh native-ui/tests/remote.py
native-ui/tests/run.sh native-ui/tests/sharing.py
native-ui/tests/run.sh native-ui/tests/hosts.py
native-ui/tests/run.sh native-ui/tests/hosts.py --unknown-host
native-ui/tests/run.sh native-ui/tests/workspace.py
```

[主机面板测试](../native-ui/tests/hosts.py)在同一个窗口里连接两个不同的后台，两边都有 PTY 1。通过界面保存主机、只读接入、主动接管和新建远程 Shell。强制结束 SSH 后按 F5 回到同一 Bash，检查远端和本地各自的变量。分离最后一个远端标签后检查转发目录已移除，再通过已保存的主机连接。移除配置后已打开的远端标签仍然可用。重新打开窗口只恢复本机布局。

通过隧道新建 Bash。GPUI 在第一键之前已取得控制，本机 GPUI 和 GTK 均无法夺取。远端设置 n=6，第一次计算得 42。草稿输入后强制断开 SSH，仍可从旧窗口复制出原草稿。在原路径重建隧道后，按 F5 在同一个窗口接回，计算得 54，Reader 草稿仍在。再换窗口接管，计算得 48。三次均是同一 Bash PID，断线和暂停时的输入没有重发。未使用两台物理机器，未覆盖公网丢包、漫长的网络分区、凭据轮换或移动端。

[双窗口交接](../native-ui/tests/sharing.py)在本机和 SSH 两端切换控制权两次，同一 Bash 变量依次算出 42、56、70。观察端能用鼠标选中并复制对端的计算结果。缩放窗口、滚轮、粘贴和直接打字都没有改变 PTY，提前接管被拒绝，主控释放后双方在主动接管前都不能输入。
