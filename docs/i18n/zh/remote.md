# 在主机上运行会话并从桌面端控制

| 目标 | 使用方式 | 要求 |
|---|---|---|
| 快速旁观同一网络上的终端或在其中输入 | [Wi-Fi / LAN](#pair-without-ssh) | 两台可以相互访问的设备和私密邀请。不需要SSH、VPN或云端账户。 |
| 跨网络使用同一个临时查看器 | [Cloudflare Tunnel](#use-your-own-cloudflare-tunnel) | 你自己的隧道、主机名及连接器。 |
| 使用完整的远程标签页、结构化对话，或经常从桌面端访问 | [SSH](#full-desktop-tabs-over-ssh) | 可访问的SSH服务器和版本一致的Linux构建。 |

Linux压缩包包含主机和桌面客户端两端的程序。[手机应用](../mobile/README.md)为独立预览版。[GladTerm Daily](daily.md#what-stays-separate)在主机上有专用命令和套接字。

## 不通过SSH进行配对

此方式适合快速查看正在运行的终端或进行短时间交接。需要在Linux上运行本地GladTerm桌面应用，并使用版本匹配的手机或桌面端应用。共享默认关闭。局域网内无需账户或互联网连接。

1. 在主机上打开Shell。如需交出控制权，请先选择目标标签页，按**Ctrl+Shift+O**并选择**交出控制权**。你可以保留另一个窗口来管理共享。
2. 在本地窗口中按**Ctrl+Shift+H**。选择**共享这台电脑**，再选择**局域网**，并选择与另一台设备位于同一网络上的Wi-Fi或以太网地址。除非要使用容器或VPN网络，否则请忽略相应的接口。
3. 如需查看，请保持**只读**。选择**允许控制**后，对方设备可以接管尚未被控制的终端，并以你的身份运行命令。无论选哪一项，对方都能看到所有会话的屏幕，包括其中的私密信息。
4. 选择**生成配对码**。在手机上的GladTerm中扫描二维码。在第二台Linux桌面端设备上，私下复制邀请，打开**Ctrl+Shift+H→使用配对码连接**并选择**粘贴配对码并连接**。请像保护密码一样保护配对码。最先获得配对码的任何人都可以立即连接。请避免使用共享剪贴板历史及截图来传递配对码。
5. 选择要旁观的会话。如需输入，选择**接管**，检查屏幕，再发送一行文字；按**回车**是另一步操作。保持共享面板打开。选择**停止共享**、关闭设置、切换至其他设置页面或搜索设置内容，都会结束连接，但不会结束终端。

每份邀请有效期为两分钟，仅允许一台设备连接一次。重新打开共享功能即可再次连接。如果手机停留在会话列表上30秒且没有请求，连接可能超时。监听器绑定至选中的私有IPv4地址上的临时端口。如果无法连接，请检查两台设备能否在该Wi-Fi网络上相互通信、是否选中了正确的网络，以及主机防火墙是否允许连接。访客网络通常会隔离客户端。

这是一个受限的文本查看器。它不会创建会话、管理文件、完整重现终端网格，也不提供结构化对话。要使用完整的远程标签页或无人值守访问，请采用下文的SSH方式。共享期间关闭或离开面板会停止辅助程序。断线后，你可能无法判断最后一次输入是否生效。再次输入前请检查原始屏幕。

### 使用你自己的Cloudflare Tunnel

如需进行临时开发测试，[Cloudflare Quick Tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/)可以在无需账户或域名的情况下提供随机的公开主机名。在主机上运行以下命令，并保持其运行。

```bash
cloudflared tunnel --url http://127.0.0.1:7676
```

在下文第2步中使用输出的`*.trycloudflare.com`主机名。请先使用临时只读会话进行测试。结束后停止共享并退出连接器。[workers.dev](https://developers.cloudflare.com/workers/configuration/routing/workers-dev/)地址将流量路由至已部署的Worker。它本身无法提供这种隧道。

要获得固定的主机名，你需要已有的Cloudflare账户、位于Cloudflare上的域名，以及在主机上运行的连接器。GladTerm不配置隧道，也不索取Cloudflare凭据。它没有托管账户服务，也不会自行切换连接路径。

1. 按照[Cloudflare配置指南](https://developers.cloudflare.com/tunnel/get-started/)创建隧道。使用专用主机名，如`term.example.com`。在运行GladTerm桌面应用的同一台电脑上，将服务配置为`127.0.0.1:7676`上的HTTP服务。客户端要求这条连接支持WebSocket协议升级，并使用由受信任的公共证书机构签发的证书。不支持浏览器登录页面和交互式Cloudflare Access验证。
2. 在**共享这台电脑**中选择**Cloudflare Tunnel**。仅输入公开主机名，如`term.example.com`，不带协议或路径。首次测试保持**只读**。按照上述方式创建配对码并配对。二维码本身不能验证公开路由。
3. 停止共享即可关闭本地监听器。隧道及其公共DNS记录仍由你控制。完成后请禁用该路由，以免将流量转发给后来使用同一端口的其他程序。

与局域网模式不同，辅助程序仅绑定至IPv4回环地址的7676端口。此路由的流量经过Cloudflare。原生客户端使用WSS，还会用邀请密钥通过Noise NNpsk0协议验证连接双方的身份。中继方可以观察连接的元数据。密钥绝不会出现在网络URL中。公开端点接受各方发起的握手尝试，因此路由不可用或繁忙时仍然可能无法连接。请勿暴露服务套接字。配对协议尚未接受独立的安全审查。

## 通过SSH使用完整桌面标签页

**使用SSH时，请使用两台由你控制的Linux电脑，均连接至同一个可信账户**。两台电脑的GladTerm版本必须相同。主机A运行`gladtermd`、PTY、终端引擎、Shell及你的应用程序，无需图形桌面。客户端B运行GUI、输入法、剪贴板及对话适配器，并在本地存储草稿。关闭B上的窗口时，只要A上的服务仍在运行，会话就会继续运行。

## 从桌面端连接

1. 在A上运行`gladterm list`，检查服务是否正在运行。如果尚未启动服务，请运行`gladterm open --detach`。如需输出默认套接字路径，在A上运行以下命令。如果使用`--socket`启动了服务，请使用当时指定的绝对路径。

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
   ```

   [macOS主机](macos.md#where-files-are)使用另一个目录。

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-$(getconf DARWIN_USER_DIR)}" "$(id -u)"
   ```

2. 在B上运行`ssh user@host`，验证主机指纹。设置SSH密钥登录，使连接时无需响应交互提示。如果使用自定义端口、身份文件、IPv6地址或跳板主机，请在`~/.ssh/config`中定义别名。A上的SSH服务器必须允许[StreamLocal转发](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding)。
3. 在B上的GladTerm中按**Ctrl+Shift+H**，或点击徽标并在设置中选择**主机**。空窗口中同样可以操作。如果会话列表已显示某个SSH目标，也可以点击其旁边的**主机**。输入可信的SSH别名或`user@host`。在第二个输入框中输入A的套接字路径。请仔细核对建议的路径，因为它使用的是B的用户ID。点击**保存并连接**。
4. **会话**列出选中主机上的会话。选择一行，按**回车**连接，或按**W**以只读模式旁观。如果已有其他控制者，则默认以只读方式打开该会话。**新建终端**在该主机上启动会话。首次连接时，GladTerm不会在主机上安装软件，也不会重启服务。
5. 本地和SSH标签页可以共存于同一窗口。远程标签页和窗口标题显示SSH目标。用**Ctrl+Alt+P**按目标搜索，按**Ctrl+Shift+T**在当前主机上打开标签页，或按**Ctrl+Shift+O**在停靠栏或标签页中列出其会话。如果接着切换到另一台电脑的标签页，原列表保持不变，并提供带有该电脑名称的**显示**按钮。要返回本地列表，请打开**主机**，点击**本机**旁的**会话**。如果使用`--socket`启动GladTerm，则该行指向原套接字，名称为**启动时指定的套接字**。

**重新连接**。同一窗口中，具有相同SSH目标的标签页共享一条隧道。浏览该主机会话的窗格也会保持隧道打开。关闭该主机的标签页并关闭其会话窗格即可断开连接。A上的会话会继续运行。断开后请按**F5**或点击**重新连接**。GladTerm会等待旧的SSH进程退出，网络中断后这可能需要一些时间。之后它会重建隧道，并且仅尝试重新连接该标签页原先对应的服务实例及会话。检查屏幕并按底栏中的说明继续输入。GladTerm绝不会重放按键。如果发送对话消息或进行经确认的粘贴时连接中断，底栏会显示“**无法确认是否送达。请先查看终端再继续。**”。

关闭窗口时，GladTerm只保存它在启动时连接的服务的标签页布局。下次打开窗口时请再次连接SSH主机。

**已保存的主机**。`$XDG_CONFIG_HOME/gladterm/hosts.json`（默认`~/.config/gladterm/hosts.json`）仅保存SSH目标及套接字路径。端口、私钥和主机信任由本地OpenSSH设置管理。点击**移除**会删除保存的主机条目，但已打开的标签页仍然连接着该主机。使用**编辑**修改选中的主机。GladTerm按SSH目标保存条目。更改某个目标的套接字之前，请先分离该目标的现有标签页。主机名必须以ASCII字母或数字开头，可以包含ASCII字母、数字、点、下划线和连字符。路径中还可包含斜杠。

**本地和远程工具**。Shell在主机上运行。无论在窗格还是停靠栏中，**文件**和**Git**都显示B上的项目。依赖本地事件的对话启动器只能用于本地标签页。

## 接续正在运行的Claude Code或Codex会话

如需结构化对话，请**在A上**使用内置启动器。在项目目录中选择以下命令之一。确保主机上的服务能够找到原始CLI程序。

```bash
gladterm claude --cd "$PWD" --detach
gladterm codex --cd "$PWD" --detach
```

1. 在B上使用**Ctrl+Shift+H**连接至A，并选择A上输出的会话编号。**SSH**徽记表示这是远程对话。控制端检测到已识别的提示符时，打开对话视图。使用**F6**手动切换视图，在原终端中完成登录或检查权限对话框。你在对话中控制会话时，如果收到权限请求，会暂停输入并显示该终端。批准请求之后，可以重新打开对话，在工具运行时阅读内容。
2. 如果A仍控制程序，请选择**旁观**并用**F6**阅读和复制消息。如需在B上输入，请在A上交出控制权，然后在B上选择**接管**。请检查当前提示符。尚未发送的草稿保留在你输入它们的窗口中。
3. 如果连接失败，请按**F5**重新连接后检查原始屏幕。在出现“**无法确认是否送达…**”提示后，请先检查CLI是否已接受你的上一条消息，再重新发送。草稿仍保留在对话中。GladTerm绝不会重试发送。

桌面端通过现有SSH隧道读取主机上的结构化记录。第一次读取会恢复保留的对话轮次。之后，活动的对话视图以350 ms加网络延迟为间隔请求完整的新记录。桌面端使用自己的内置适配器和[对话钩子](agents.md)，两者都能读取消息内容。请只连接可信的电脑，并只启用你信任的钩子。服务在写入前会检查会话实例、控制端、事件版本、终端画面及前台进程。这些检查可降低操作冲突的风险，但无法保证CLI一定会接受某条消息。

托管的Claude Code和Codex启动器提供此事件流。主机会[回收较早的轮次](agents.md#long-conversations-and-search)所占空间。重新连接时恢复仍然保留的部分对话。如果适配器失败，按**F6**返回原始屏幕。直接通过`command claude`或`command codex`启动的CLI、手动转发的`--socket`、自定义适配器及ACP都不会启用此远程对话方式。你仍然可以控制原始TUI。GladTerm无法通过PID连接到其他无关终端中的进程。

[Android和iPhone](../mobile/README.md)还可以使用独立的受限SSH命令。请先从只读模式开始。会话列表在有这些信息时显示程序及活动状态。获得控制权后，可以发送单行文字，并使用专门的方向键、Tab、Enter、Esc及Ctrl+C按钮。手机显示终端的文本快照。结构化对话属于桌面端功能。

## 手动转发套接字

在A上的目标工作目录中启动服务。使用注销后仍可继续运行的用户服务或本地终端，使系统不会在SSH会话结束时停止服务。以下命令创建私有的临时目录。请保存它们输出的绝对路径。

```bash
host_dir=$(mktemp -d)
printf '%s\n' "$host_dir/control"
./gladterm --socket "$host_dir/control" serve
```

在B上启动[通过OpenSSH转发本地Unix套接字](https://man.openbsd.org/ssh.1#L)。将`user@host`替换为你已信任的目标，并将`/tmp/host-dir/control`替换为A上输出的路径。请保持该命令运行。你还需要在B上的第二个终端中使用该命令输出的路径。

```bash
local_dir=$(mktemp -d)
printf '%s\n' "$local_dir/host"
ssh -NT -o ExitOnForwardFailure=yes -L "$local_dir/host:/tmp/host-dir/control" user@host
```

在B上再打开一个终端，将`sock`设为B上输出的路径。先运行`list`检查隧道是否能够连接到服务。即使远程端无法访问，本地套接字也可能已经存在。服务器必须允许[StreamLocal转发](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding)。如果服务器禁止此类转发，请联系主机管理员。

```bash
sock=/tmp/client-dir/host
./gladterm --socket "$sock" list
./gladterm --socket "$sock" open --ui gpui -- bash --noprofile --norc -i
# After closing the window, find the original session ID and use it in place of 1.
./gladterm --socket "$sock" list
./gladterm --socket "$sock" attach --ui gpui 1
```

**恢复原标签页**。首先检查A上服务和你的程序是否仍在运行。停止旧隧道，然后在B上的相同本地路径重新建立转发。如果SSH意外退出并留下套接字，请先确认旧隧道已停止，而且该路径确实属于你在B上创建的临时转发，然后才能移除套接字。**绝不要删除A上的服务套接字。**

返回已断开连接的标签页，按**F5**或点击**重新连接**。控制端标签页保持暂停输入状态。检查屏幕，再按照底栏的说明继续输入。按**F6**重新打开本地草稿。已经发送的按键和粘贴内容可能已生效。客户端不会重新发送它们。

如果其他人已经获取控制权，请等对方交出控制权后再试。如果服务已经重启，即使会话ID匹配，GladTerm也拒绝重新连接。如果在B上选择了新的私有目录，请从原窗口复制出草稿，然后使用新路径运行`list`和`attach`。隧道停止后，只清理你自己创建的临时目录。

## 在缓慢的连接上输入

暂停之后，GladTerm会先单独发送第一个输入事件。服务确认接收后，GladTerm可以将此时已排队的普通按键合并发送。单独的回车事件只在前面文字被接受后才传输。在慢速连接上，这可能会多花一次网络往返的时间。一次粘贴或一次输入法提交可以包含多个字符，作为同一个事件发送。

分离标签页会立即关闭其输入队列。如果超时事件和迟到的回复同时到达，优先处理超时事件。两种操作都无法撤回已发送的字节。重新连接后，先检查提示符并清除可能残留的部分命令，再继续。

如果服务停止响应，输入队列溢出，GladTerm会暂停输入并等待你恢复。命令的开头可能已经到达服务。请检查屏幕并清除不完整的命令。

## 在电脑之间交接控制权

在A上的GPUI中控制一个会话，再在B上运行以下命令。你也可以在B的会话列表中点击**旁观**，或选择一个尚未打开的会话并按**W**。按**F5**刷新列表。手动执行`attach ID`要求拥有独占控制权，如果无法获得控制权就会失败。

```bash
./gladterm --socket "$sock" attach 1 --watch
```

1. B上的只读窗口显示**旁观**。可以选择并复制文字。网格跟随控制端的滚动位置和尺寸。如果窗口无法容纳完整屏幕，可以缩小本地字号或扩大窗口。按**F6**阅读内容。草稿编辑和粘贴均被禁用。该窗口不会将按键、鼠标报告、焦点事件或尺寸变更事件发送给PTY。
2. 在A上按**Ctrl+Shift+O**，对会话1选择**交出控制权**。A仍会旁观。只有这个标签页交出控制权。已提交的输入仍可能生效。
3. 在B上检查屏幕，并点击**接管**。如果还有其他控制者，请按**Esc**继续旁观。GladTerm不会将请求排队，也不会强制接管。当新的控制者使终端网格获得焦点时，可能会改变PTY尺寸并触发TUI重绘。要将控制权交回A，交换两者的角色并重复上述步骤。

`--watch`只适用于当前标签页。打开新的Shell会创建独立的可写会话。不适合用此功能给不可信的用户授予对你账户的受限访问权限。

## 客户端共享哪些内容

- **控制权**。同一时间只有一条连接可以发送输入、调整会话尺寸或改变其滚动位置。两个GUI都会在接受按键前发送`claim`。在同一连接上重复执行`claim`无其他效果。独立脚本也可以通过首次成功的`input`、`scroll`或`resize`获得控制权。在`list`中，`controlled`表示会话正在被控制，`detached`表示可以使用。断开后，请等待服务处理EOF，再获取控制权。半开状态的远程连接可能无限期保留控制权。无法强制接管。
- **颜色**。`spawn`和`claim`接受`colors`，其中包含19个数值，分别对应16种ANSI颜色、文字、背景和光标。带有`id`的`colors`用于发送新值。如果没有控制权，服务就会忽略新值。服务只将这些颜色用于[回答程序查询](theme.md#programs-follow-your-theme)。
- **连接**。每个原生标签页有独立的控制连接和单独的显示连接。`watch`将整条控制连接变为只读，并交出它所控制的所有会话的控制权。搜索会临时建立连接，读取该实例的当前屏幕和滚动历史，因此旁观者搜索时共享的视图位置保持不变。`claim`失败时，客户端保持只读。客户端分别获取画面，但共享同一PTY历史记录中的滚动位置。
- **服务标识**。服务启动时生成随机实例ID。`list`、`spawn`、`claim`和`watch`的响应均包含`instance`。创建会话或获取控制权时，原生客户端将该实例与已经关联到窗口的实例进行核对。显示连接的第一帧也必须匹配。服务拒绝`instance`过期的`spawn`、`claim`和`poll`请求。此ID用于检测服务重启，不提供身份验证。
- **权限**。任何能够访问套接字的人都可以启动任意命令、关闭会话和读取屏幕。即使另一条连接拥有输入控制权，管理命令`close`也有效。请确保两台电脑上的套接字目录都只有你的账户能访问。SSH转发不提供针对不同用户的授权机制。不要对外开放监听端口、使用共享路径或启用SSH代理转发，也不要让不可信的插件访问套接字。
- **应用**。各帧携带可见文本。应用程序在A的环境中运行。`open`默认使用A上服务的工作目录。使用`open --cd /absolute/path/on/host`在A上选择其他目录。B的工作目录不起作用。桌面端可以通过主机选择器读取托管的Claude Code和Codex记录。B上的插件文件、草稿及本地附件保留在B上。
- **恢复**。程序退出时，其最终屏幕会一直保留，直到执行`close`。如果服务崩溃、系统在注销时停止服务、服务重启，或在同一地址被其他服务取代，都无法保证恢复。在正式发布之前，仍需要测试协议版本、网络背压以及不同延迟下的用户反馈。请运行`list`并明确获取目标会话的控制权。不要使用已记住的ID自动重新连接。

## Test coverage

### Pairing

Use a private test home with disposable sessions and a trusted LAN. Build the Linux desktop and [mobile Python bindings](../mobile/README.md) first. The desktop test needs a private IPv4 interface and `zbarimg` from Ubuntu's `zbar-tools` package. Only the test uses this QR decoder.

```bash
native-ui/tests/run.sh native-ui/tests/pair.py
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" python3 mobile/tests/pair.py
# Simulate two devices on a private LAN (Linux, Python 3.12+, util-linux and iproute2).
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" unshare -Urn /usr/bin/python3 mobile/tests/pair.py --lan
cargo test --locked --manifest-path pair/Cargo.toml
```

The desktop test decodes the rendered QR in memory, compares it with **Copy invitation**, connects a second desktop and checks that opening another settings page on the host ends viewing. The mobile test uses loopback to check canceled and used invitations, read-only access, control, Unicode input, rejection of a stale Enter and disconnection. The transport tests include a local TLS proxy.

### Check pairing on two devices

Use matching builds and a test account with only disposable sessions. Keep the host terminal visible in a separate window while the sharing panel is open. Do not record the QR code or invitation.

1. **View over Wi-Fi.** Run `echo first` on the host. Create a **Read only** invitation and scan it in the phone app, or join privately on another Linux desktop. Open the session and look for `first`. Run `echo second` on the host. The viewer should show the new output without letting you take control.
2. **Revoke access.** Choose **Stop sharing** on the host. The viewer should disconnect. Run `echo third` on the host and check that the viewer does not update. The original code should no longer connect.
3. **Check control and recovery.** On a trusted device, use a fresh **Allow control** invitation after releasing the host terminal with **Ctrl+Shift+O → Release**. Choose **Take control** on the viewer. Send `echo 你好`, verify the typed line, then press **Enter**. Check that the output appears once on both devices. Disconnect the viewer. Reclaim the original terminal on the host and verify that the shell still accepts input.
4. **Check a public tunnel separately.** With a [test tunnel](#use-your-own-cloudflare-tunnel) running, turn off Wi-Fi on the phone and repeat the read-only and revocation checks over cellular data. Stop sharing and disable the test route afterward.

Local simulations cannot verify camera scanning, Wi-Fi reachability or the public Cloudflare route.

### SSH

The [end-to-end test](../native-ui/tests/remote.py) uses an [isolated OpenSSH fixture](../tests/ssh_tunnel.py) over loopback on a single Linux machine. It uses temporary keys, a pinned test host key, a single-connection `sshd`, and a separate display and `HOME`. Only the test daemon's socket is mounted into the server-side SSH process. The machine must support bubblewrap. The tests ran on Ubuntu 26.04 with OpenSSH 10.2 and the [native UI dependencies](../native-ui/README.md).

```bash
mkdir -p target/ssh-test
(cd target/ssh-test && apt download openssh-server && dpkg-deb -x openssh-server_*.deb .)
native-ui/tests/run.sh native-ui/tests/remote.py
native-ui/tests/run.sh native-ui/tests/remote_handoff.py
native-ui/tests/run.sh native-ui/tests/sharing.py
native-ui/tests/run.sh native-ui/tests/remote_agents.py "$(command -v claude)" "$(command -v codex)"
native-ui/tests/run.sh native-ui/tests/hosts.py
native-ui/tests/run.sh native-ui/tests/hosts.py --unknown-host
native-ui/tests/run.sh native-ui/tests/workspace.py
```

They cover hosts, reconnection to the same shell without replayed keystrokes, and handoff between two windows. The [agent handoff test](../native-ui/tests/remote_agents.py) stops before any choice is confirmed, so it covers no signed-in conversations. It does not cover mobile input either. The [structured Chat test](../native-ui/tests/remote_chat.py) runs the original CLI with a local model server. See the [desktop test commands](../native-ui/README.md) to run it with each CLI.
