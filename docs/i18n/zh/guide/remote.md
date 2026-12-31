# 桌面和移动设备访问

[指南](README.md)·[会话交接](workspace.md#reattach-and-restore)·[故障排除](troubleshooting.md)

**主机**运行服务、终端引擎、Shell和程序。**桌面端**绘制窗口，处理剪贴板、输入法、对话适配器及本地草稿。两者可以在同一台电脑上运行。要在桌面端远程使用，请在两台可信的电脑上运行版本一致的GladTerm。主机可在没有图形界面的情况下运行。

主机需要Linux或macOS。桌面端可以运行在Linux、macOS或Windows上。我们的自动化测试用Linux桌面端连接Linux主机。在macOS上，测试通过SSH启动服务，但窗口运行在同一台Mac上。测试不覆盖从macOS或Windows桌面端发起的SSH连接，也不覆盖从另一台电脑连接macOS主机。从Windows连接之前，请先阅读有关[共用电脑](../windows.md#desktop)的说明。在Mac主机上，通过SSH启动的服务[无法使用登录钥匙串](../macos.md#limitations)。

**请像保护Shell访问权限一样保护控制套接字**。获得控制套接字的人能读取屏幕、启动程序和移除会话，甚至能移除他人正在控制的会话。将套接字和所有转发端点保存在私有目录中。通过SSH使用你自己信任的账户。

## 从桌面端连接

1. 在主机上运行`gladterm list`。如果没有服务，`gladterm open --detach`会启动Shell，但不打开窗口。确保注销后主机仍保持服务运行。
2. 在主机启动服务时所用的环境中，输出默认套接字路径。如果启动的是自定义服务，请使用其实际的绝对路径。

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
   ```

   [macOS主机](../macos.md#where-files-are)使用另一个目录。

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-$(getconf DARWIN_USER_DIR)}" "$(id -u)"
   ```

3. 在桌面端，通过可信的指纹校验主机身份，并配置基于密钥的非交互式OpenSSH登录。如果使用自定义端口、身份或跳板主机，请在`~/.ssh/config`中使用别名。服务器必须允许Unix套接字转发（StreamLocal）。
4. 在GladTerm中按**Ctrl+Shift+H**。输入SSH别名或`user@host`，并粘贴主机的套接字路径。默认推测的路径使用桌面端的用户ID，可能与主机不同。选择**保存并连接**。
5. 在会话列表中选中一行，按**回车**连接，或按**W**旁观。**新建终端**在该主机上启动程序。已由其他窗口控制的会话以只读方式打开。

本地和远程标签页可共用一个窗口。输入前，请核对标签页标题中的SSH目标。**Ctrl+Shift+T**在活动主机上打开Shell。**Ctrl+Shift+O**列出该主机的会话。要返回，请打开主机列表，选择**本机**或**启动时指定的套接字**旁边的**会话**。

- 在旁观模式下，由控制端设置网格尺寸和滚动位置。你可以复制文字。请控制端选择**交出控制权**，然后选择**接管**。更换控制端可能导致TUI调整大小并重绘。旁观标签页不影响其他会话及新Shell。
- Shell使用主机上的路径。文件、编辑器、Git和未发送的对话草稿保留在桌面端。要处理远程文件，请[在桌面端挂载项目](#open-a-mounted-remote-folder)。要使用[结构化对话](../remote.md#pick-up-a-running-claude-code-or-codex-session)，请在主机上启动托管的Claude Code或Codex会话，并使用桌面端的主机选择器。
- 同一窗口内，相同目标的标签页共用SSH连接。分离最后一个标签页后会释放隧道，除非**会话**仍在显示该主机。请关闭会话列表，或将它切换到另一台主机。断开后，请在断开连接的窗格中按**F5**或选择**重新连接**。继续操作前请检查屏幕。队列中的输入绝不会重放。
- [桌面配置目录](configuration.md)中的`hosts.json`保存目标信息和套接字路径。OpenSSH管理密钥和信任关系。**移除**删除配置，但保留活动连接。更改某个主机的套接字前，请在每个窗口中断开该主机的连接。

## 打开已挂载的远程文件夹

文件面板可以打开现有的**SSHFS**挂载点或以Linux路径呈现的**GVfs SFTP**文件夹。桌面端负责身份验证和访问控制。仅打开远程终端不会授予文件面板访问远程文件的权限。远程电脑需要SFTP服务器，但可以不安装GladTerm。

1. 在GNOME的文件应用中连接到`sftp://myhost/`，并打开项目。或者，在安装了SSHFS的情况下，将可信项目挂载到一个空的本地文件夹中。替换别名及远程路径。此示例以只读方式挂载。

   ```bash
   mkdir "$HOME/work-project"
   sshfs -o ro myhost:/srv/project "$HOME/work-project"
   ```

2. 在GladTerm中按**Ctrl+Shift+B**打开**文件**。点击路径，在**已挂载的远程文件夹**下选择一个位置。打开菜单时，GladTerm会列出当前挂载点。如果文件夹未显示，直接输入它的本地挂载路径即可。切换终端时该文件夹保持不变。
3. 按**Ctrl+Alt+F**进行[项目搜索](workspace.md#search-a-project)。请检查文件夹，尤其当有多个文件窗格时。按**Alt+1**只搜索名称。在结果上按**回车**即可打开。请在挂载点内开始搜索，因为搜索其上级目录时会跳过其他文件系统。
4. 选择文件即可在编辑器中打开。要保存编辑，请以可写方式挂载（挂载时省略`-o ro`）。账户及文件系统必须允许安全替换文件，包括创建临时文件并重命名。如果保存失败，请保持草稿打开，在断开连接前复制所做的更改。
5. 保存更改，将文件面板切换至本地文件夹，并关闭来自挂载点的文档。在GNOME文件应用中弹出该位置，或在桌面端卸载上述SSHFS挂载点。

   ```bash
   fusermount3 -u "$HOME/work-project"
   ```

服务器没有响应期间，所有需要访问该文件夹的操作都会等待，服务器恢复响应后继续。终端和本地文件照常工作。在Linux上，每个等待中的操作可能占用一个后台线程，最多64个。如果全部都在等待，终端也会停止响应，直到服务器响应为止。GladTerm在这类等待或长时间任务中增加的线程会保持空闲，直到退出GladTerm。

内容搜索会通过挂载点读取文件。缩小文件夹范围并使用文件匹配模式，可减少传输量。延迟较高的连接中特别容易因大量小文件而变慢。[文件名索引](index.md)可以加速反复执行的名称搜索，但不缓存文件内容。

如果另一程序在服务器上新增文件，挂载点可能仍显示此前的文件列表。请等待缓存刷新，再在项目搜索中按**F5**。

## 从Shell使用现有SSH配置

在桌面端替换成主机的实际套接字和SSH别名。保持此命令运行。

```bash
local_dir=$(mktemp -d)
printf '%s\n' "$local_dir/host"
remote=/run/user/1000/gladterm-1000/control
ssh -NTC -L "$local_dir/host:$remote" myhost
```

在桌面端的第二个终端中，将`sock`设为输出的**本地**路径。使用`list`验证连接。最后一条命令重新打开该服务的上一个窗口或在主机上打开Shell。使用`attach ID`连接至指定会话。如果使用`open --cd`，请提供主机上的绝对目录路径。

```bash
sock=/tmp/REPLACE_WITH_PRINTED_DIRECTORY/host
gladterm --socket "$sock" list
gladterm --socket "$sock"
```

明确指定`--socket`绝不会启动替代服务。工作结束后，关闭转发进程。详情请见[SSH指南](../remote.md)。

## 从手机查看会话

[Android](../../mobile/README.md)和[iOS](../../mobile/ios/README.md)配套应用采用设备语言。以下步骤使用英文控件名称。请使用可通过局域网或VPN访问的主机，主机须支持OpenSSH公钥登录，具有Ed25519主机密钥并已安装GladTerm。授权行[能找到常见的安装方式](../../mobile/README.md#connect-over-ssh)。检查`gladterm --help`中是否包含`mobile`。

1. 在手机上打开**Device public key**（设备公钥）。选择**Read only**（只读）或**Allow control**（允许控制），然后选择**Copy authorization line**（复制授权行）。
2. 将**完整的一行**（包括限制与强制命令）追加到主机用户的`~/.ssh/authorized_keys`中。保留其他密钥。单独添加公钥可能授予普通SSH登录权限。如需更改权限，请替换该密钥原先的一行。将私钥保留在手机上。
3. 选择**Add host**（添加主机），输入地址、用户名和端口，再点击**Check fingerprint**（检查指纹）。在可信的主机终端上运行`ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`。比较完整的SHA256指纹，只有完全一致时才点击**Confirm and connect**（确认并连接）。
4. 选择会话，旁观其当前的纯文本视图。拖动以平移，长按以复制。如果使用允许控制的密钥，先让桌面端交出控制权，再点击**Take control**（接管）。使用方向键或**Tab**在菜单中移动。发送文字，检查屏幕，并在需要时使用独立的**Enter**（回车）按钮。有些程序会响应单个按键。点击**Release**（交出控制权）即可归还控制权。

只读访问涵盖此账户的每个GladTerm会话，包括屏幕上可见的敏感文字。控制权限可以通过已有Shell执行命令。手机不能创建或移除会话、调整终端大小、打开对话或在后台接收通知。切入后台会断开连接并丢弃未发送文字。重新连接后，再次发送任何内容前，请先检查屏幕。如果手机丢失，请在各主机上撤销其密钥，并结束该手机对应的活动SSH连接。
