# GladTerm for iPhone

最低部署目标为 iOS 15.0，使用 SwiftUI 和共享 Rust 连接核心，目标设备包括升级到 iOS 15 的 iPhone 7。部署目标只说明编译配置，兼容性仍需真机确认。

## 在手机上使用

1. 在 Linux 主机安装带有 `gladterm mobile` 的版本。检查 `~/.local/bin/gladterm list` 能列出会话，并确保手机通过受信网络或 VPN 可以 SSH 到该主机。
2. 打开「设备公钥」，选择「只读」或「可控制」，复制**整行**追加到主机登录用户的 `~/.ssh/authorized_keys`。保留开头的 `restrict,command=…`。修改权限时替换同一公钥的旧行。只读也能看到该账户所有会话的内容，可控制时能操作 Shell，请仅授权给可信设备。
3. 点「添加主机」，填写地址、端口和用户名。用可信设备直接在主机上执行 `ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub`，核对完整的 SHA256 指纹后再保存。指纹变化会阻止连接。核实主机换钥原因以后，移除旧主机再添加。
4. 从会话列表打开 PTY。手机显示当前终端的纯文本快照，支持滚动和选择复制。若要输入，请先在原主控释放，再点「接管」。「发送」只写入单行文本，执行命令需另外点 Enter。TUI 可能对单键立即作出响应。
5. 返回列表会释放控制。应用进入后台时断开连接并清空本地输入，回到前台需主动重新连接。无自动重发。若要撤销权限，删除主机上的授权行并断开旧连接。移除手机中的主机记录只会删除本地地址和指纹。

私钥通过 [Keychain](https://developer.apple.com/documentation/security/ksecattraccessiblewhenunlockedthisdeviceonly) 存储，仅在本机解锁后可访问。界面没有导出私钥的入口。

## 只用 GitHub Actions 构建

将 [工作流](../../.github/workflows/ios.yml) 纳入仓库默认分支。在 Actions 中选择 **GladTerm iOS → Run workflow**，保持 `ad_hoc` 关闭。作业使用 [macOS 26 Runner](https://github.com/actions/runner-images/blob/main/images/macos/macos-26-Readme.md) 和 Xcode，通过 XcodeGen 生成工程，并在模拟器中运行 `testRestrictedAuthorizationAndDeviceKeySurviveRelaunch`。测试从设备公钥页切换授权模式，再重启验证相同设备密钥和默认只读状态。涉及 iOS 或共享核心的 PR 也会运行无凭据作业。

成功后下载 `GladTerm-iOS`。其中 `GladTerm-simulator.zip` 适用于 Apple Silicon 的 iOS 模拟器，`GladTerm-unsigned.zip` 用于检查真机构建。两个压缩包都不能直接装到 iPhone 上。

### 可选的 Ad Hoc 安装包

当前 [TestFlight](https://apps.apple.com/us/app/testflight/id899247664) 要求 iOS 16 或以上。iPhone 7 可走 [Ad Hoc 注册设备分发](https://developer.apple.com/help/account/provisioning-profiles/create-an-ad-hoc-provisioning-profile/)。

1. 需要 Apple Developer Program 账户、已注册的 iPhone UDID、明确的 App ID、Apple Distribution 证书及配对私钥。创建包含该设备与证书的 Ad Hoc 描述文件。
2. 在 GitHub 仓库创建名为 `ios-signing` 的 **Environment**，限制部署到默认分支，配置审核人。将下表中的值保存为该环境的 Secrets，参考 [GitHub 的 Xcode 签名说明](https://docs.github.com/en/actions/how-tos/deploy/deploy-to-third-party-platforms/sign-xcode-applications)。请勿把证书和描述文件提交到仓库。
3. 在默认分支手动运行工作流并勾选 `ad_hoc`。先完成无凭据构建和模拟器测试，签名作业随后在单独的 macOS Runner 执行。脚本从描述文件读取 Team ID 与 Bundle ID。
4. 下载 `GladTerm-AdHoc` 里的 IPA，通过 Apple Configurator 或 Xcode 的 Devices and Simulators 安装到已注册设备。GitHub CI 负责打包，安装仍需可用的设备安装工具。Linux 上也可评估 [ideviceinstaller](https://github.com/libimobiledevice/ideviceinstaller)，具体机型未验证。IPA 内嵌描述文件，包含设备标识，务必控制仓库和产物的访问权限。此签名产物保留一天。

| Environment Secret | 内容 |
|---|---|
| `IOS_P12_BASE64` | 带私钥的 Apple Distribution 证书 .p12 文件的 Base64 |
| `IOS_P12_PASSWORD` | 导出 .p12 时的密码 |
| `IOS_PROFILE_BASE64` | Ad Hoc .mobileprovision 文件的 Base64 |

### 本地 Apple Silicon Mac

准备 Xcode 26 或更新版本、Rust stable 和 Homebrew。从仓库根执行以下命令。

```bash
brew install xcodegen librsvg
mobile/ios/prepare.sh
open mobile/ios/GladTerm.xcodeproj
```

工程、生成的 Swift 绑定和静态库均不纳入版本控制。Rust 核心、工程配置或 Swift 源文件列表发生变化后重新运行 `prepare.sh`。

## Linux 上验证 Swift 和 Rust 的连接

此测试需要 Linux Swift 6.2、Rust 以及仓库的 [OpenSSH 测试夹具](../../tests/ssh_tunnel.py)。在仓库根执行以下命令，测试会在隔离环境中生成临时密钥，以只读与可控制两种模式连接真实 Bash，检查中文输入、单独回车、释放控制和 Swift 析构。测试不依赖 iOS SDK，也不涵盖 SwiftUI 或钥匙串。

```bash
cargo build --locked --release
(cd mobile/core && cargo build --locked --features bindings --lib --bin bindgen)
PYTHONPATH="$PWD:$PWD/mobile/tests" python3 mobile/ios/Tests/connection.py
```
