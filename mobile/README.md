# GladTerm 手机管理端

手机连接已有的 Linux GladTerm 后台。用它从手机检查正在运行的任务，必要时接管一个终端。手机界面为中文。Android 使用 Jetpack Compose，iOS 使用 SwiftUI。两者通过 UniFFI 共享 Rust SSH 客户端，手机不启动桌面 GPUI 或本地 Shell。

## 第一次连接

1. 在 Linux 主机按照[安装说明](../README.md#安装到当前-linux-用户)更新 GladTerm。用 `~/.local/bin/gladterm --help` 检查是否有 `mobile`，用 `gladterm list` 检查已有会话。没有会话时可先启动 `gladterm open --detach`。授权只需要新版启动器，不要求重启现有后台。
2. 确认手机能通过局域网或自己的 VPN 访问主机的 SSH 服务。需要 OpenSSH 公钥登录、Ed25519 主机密钥以及允许执行受限命令。无需开放 GladTerm 网络端口。此应用不会配置或启动 sshd。
3. 在手机点 **设备公钥**，选 **只读** 或 **可控制**，点 **复制授权行**。将完整的一行加入主机登录用户的 `~/.ssh/authorized_keys`。保留文件中的其他行。可用 `install -d -m 700 ~/.ssh` 准备目录，编辑完成后用 `chmod 600 ~/.ssh/authorized_keys` 限制权限。切换权限时替换此前的同一把公钥，避免重复。每台手机使用独立的密钥。不要把手机私钥复制到主机。
4. 手机点 **添加主机**，填入主机 IP 或域名、Linux 用户名和 SSH 端口，点 **检查指纹**。在可信的主机终端运行下面的命令，逐字比对 SHA256 指纹。相同才点 **确认并连接**。

   ```bash
   ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub
   ```

5. 选中会话会先进入只读画面。手机按约半秒的间隔请求有变化的屏幕，拖动查看屏幕其余部分，长按复制。若已有主控，在桌面按 **Ctrl+Shift+O → Release**，再在手机点 **接管**。发文字后查看原程序回显，按单独的 **Enter** 发送回车。终端程序仍可能收到单个字符就立即执行操作。需要交还桌面时点 **释放**。

切到后台会断开连接并放弃本机未发送的输入。断网后重连需要再次选择会话和接管。不会自动回放按键。已发出的输入可能已经生效。被接管后长时间没有手机请求，主机侧独立桥进程会在 30 秒超时后退出并释放控制。

## 授权与限制

[OpenSSH 的 restrict 与 command](https://man.openbsd.org/sshd.8#AUTHORIZED_KEYS_FILE_FORMAT) 将这把公钥绑定到一个固定的主机命令。**保留完整的授权行**。单独安装无前缀的密钥会授予普通 SSH 账户访问能力。应用连接时不接受密码，不会自行接受变更后的主机密钥。更换主机密钥后，需要核实变更、移除旧主机再重新添加。

- **只读** 可以读取这个用户所有 GladTerm 会话的 PID、状态和当前屏幕，包括可能显示的敏感信息。主机拒绝接管、输入、新建和关闭请求。它不提供逐项目、逐终端授权。
- **可控制** 额外允许接管、回到实时画面、单行输入及 Enter、Esc、Ctrl+C。可以通过已有 Shell 执行任意用户命令，风险等同信任一台能操作该账户的设备。只授予完全可信的设备。应用不代替你确认权限提示。丢失手机时，从每台主机撤销公钥，并中断已有的该设备 SSH 连接。在手机中移除主机只删除地址和指纹。
- 应用按原始终端当前视口显示纯文本。它不改变 PTY 尺寸，不提供完整键盘、终端颜色、独立历史滚动、结构化 Chat、附件、后台推送或新建会话。全屏 TUI 与双宽文字排版可能和桌面不同。高频更新时输入可能因画面变化被拒绝，请先核对新画面。
- 手机 IP 访问与桌面管理器相互独立。手机不读取电脑的 `~/.ssh/config`，不使用桌面插件。配对密钥由手机生成，Android 用 Android Keystore 中的密钥加密后保存在不参与备份的应用目录，iOS 用 Keychain。
- 若 SSH 登录的运行时目录不同或后台使用自定义路径，在主机上将授权行中的命令改为 `~/.local/bin/gladterm --socket /主机绝对路径/control mobile`，允许控制时在末尾保留 ` --control`。不要对不可信输入做命令拼接。

## 构建

Android 需要 Linux x86_64、Rust、JDK 21、Android SDK 36、NDK 27.0.12077973。默认读取 `$HOME/Android/Sdk`，可用 `ANDROID_HOME` 和 `ANDROID_NDK_HOME` 指定工具目录。以下从仓库根执行。

```bash
rustup target add aarch64-linux-android x86_64-linux-android
./mobile/android-build.sh
```

产物为 `mobile/android/app/build/outputs/apk/debug/app-debug.apk`，供 64 位 Android 9 或更高版本测试。首次构建需要下载依赖。调试签名仅适合试用。iOS 的最低目标为 15.0，参见 [iPhone 构建与签名](ios/README.md)。

## 复测

先按[桌面 SSH 测试说明](../docs/remote.md#已跑过的验证)准备独立 sshd 和 bubblewrap，编译根目录 release 二进制。测试主机只绑定环回地址，在临时目录里使用新密钥，启动独立 Bash。Python 仅用于驱动测试。

```bash
PYTHONPATH=$PWD python3 mobile/tests/host.py
(cd mobile/core && cargo build --locked --features bindings && \
  target/debug/bindgen generate --library target/debug/libgladterm_mobile.so \
    --language python --no-format --out-dir target/debug)
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" python3 mobile/tests/connection.py
```

Android 端到端用例只用于专用、可清空的 `gladterm-test` 模拟器，会清除此模拟器内的 GladTerm 应用数据并启动 UI Automator 测试服务。使用轻量的 API 31 AOSP ATD x86_64 镜像，首次运行创建 AVD。以下示例用端口 5582，另开终端执行安装和测试。

```bash
export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
"$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" 'system-images;android-31;aosp_atd;x86_64'
echo no | "$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager" create avd \
  --name gladterm-test --device pixel_6 --package 'system-images;android-31;aosp_atd;x86_64'
"$ANDROID_HOME/emulator/emulator" -avd gladterm-test -port 5582 -no-snapshot -memory 3072
# 在另一终端中等待启动完成后执行
"${ANDROID_HOME:-$HOME/Android/Sdk}/platform-tools/adb" -s emulator-5582 install -r \
  mobile/android/app/build/outputs/apk/debug/app-debug.apk
PATH="${ANDROID_HOME:-$HOME/Android/Sdk}/platform-tools:$PATH" PYTHONPATH=$PWD uv run --with uiautomator2==3.12.0 python mobile/tests/android.py
```
