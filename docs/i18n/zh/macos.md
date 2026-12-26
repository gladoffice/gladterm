# macOS上的GladTerm

GladTerm的macOS版尚处于早期预览阶段，没有苹果开发者签名。1.0.0-alpha.0.dev.8之后的[发布版本](https://github.com/gladoffice/gladterm/releases)为两种CPU架构分别提供磁盘映像。

GladTerm需要运行于Intel或Apple silicon上的macOS 11或更高版本。自动化测试只在GitHub的macOS 15电脑上运行。安装包在两种CPU上均有测试，源代码在Intel上测试。这些测试用替代程序模拟Codex、Claude Code和ACP智能体，不使用真实程序。曾有人在运行macOS 11的Intel MacBook Pro上打开GladTerm，可以正常运行。macOS 12至14尚未测试。还没有人手动使用过Apple silicon版本。

## 安装

如果使用[Homebrew](https://brew.sh)，一条命令即可安装适合你的CPU架构的应用程序及`gladterm`命令。然后[允许首次启动](#open-an-application-that-is-not-notarized)。

```bash
brew install --cask gladoffice/tap/gladterm
```

如果以前通过磁盘映像安装过GladTerm，请先将它移到废纸篓，并删除你在`/usr/local/bin/gladterm`创建的链接。设置会保留。

如果没有Homebrew，请使用磁盘映像安装。

1. 运行`uname -m`。Intel选择`x86_64`映像，如果命令输出`arm64`，则选择`aarch64`。
2. 核对校验和。两个文件必须都在当前目录中。

   ```bash
   shasum -a 256 -c gladterm-*-macos-*.dmg.sha256
   ```

   使用[GitHub CLI](https://cli.github.com/)还可以验证映像由GladTerm的发布工作流构建。

   ```bash
   gh attestation verify gladterm-*-macos-*.dmg --repo gladoffice/gladterm \
     --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml
   ```

3. 打开映像，将**GladTerm**拖到**Applications**（应用程序）。服务无法直接从映像启动，也无法从下载后一直留在原处、未移入应用程序文件夹的副本启动。
4. 如需使用命令行，请为应用程序内的程序创建链接。在Apple silicon上，`/usr/local/bin`可能尚不存在。

   ```bash
   sudo mkdir -p /usr/local/bin
   sudo ln -s /Applications/GladTerm.app/Contents/MacOS/gladterm /usr/local/bin/gladterm
   gladterm --version
   ```

在Finder中，普通文本和文件夹的**Open With**（打开方式）菜单会提供GladTerm，其他文件请使用**Other…**（其他）。除非你[主动将它设为默认应用程序](guide/workspace.md#open-files-with-gladterm)，否则它不是任何此类文件的默认应用程序。如果GladTerm由某个文件打开，点击程序坞中的图标或按**Command+N**即可打开平时使用的窗口，并恢复其已保存的布局。

### 打开未经过公证的应用程序

GladTerm尚无Apple Developer账户。应用程序使用临时签名，只能防止文件损坏，无法标明开发者身份，因此macOS会阻止下载的应用程序首次运行。

1. 打开GladTerm一次。在警告框中选择**Done**（完成），不要选**Move to Trash**（移到废纸篓）。
2. 打开**System Settings→Privacy & Security**（系统设置→隐私与安全性），向下滚动到**Security**（安全性），点击GladTerm旁边的**Open Anyway**（仍要打开）。
3. 输入密码确认。

只有在文件的校验和已与GladTerm自身发布工作流生成的校验和核对无误后，才执行这一操作。Homebrew会替你核对校验和，通过它安装的应用程序也需要完成以上三步。在终端运行`xattr -d -r com.apple.quarantine /Applications/GladTerm.app`有相同的效果。

临时签名随每次构建而变化。更新后，macOS可能会再次询问是否允许访问文件夹、麦克风或其他应用程序。

## 键盘

Command用于GladTerm，Control用于终端内的程序。Option可以输入字符，也可以充当终端程序的Alt。此表未列出的快捷键，凡[桌面操作](actions.md)及其他指南中使用Ctrl的地方，均改用Command。你自定义的快捷键优先于这些快捷键。

窗口用Mac菜单中的符号显示快捷键：⌃为Control，⌥为Option，⇧为Shift，⌘为Command。表中的Cmd+Shift+P显示为⇧⌘P。

| 用途 | 按键 |
| --- | --- |
| 新建窗口 | Cmd+N |
| 新建标签页、关闭窗格 | Cmd+T、Cmd+W；也可用Cmd+Shift+T、Cmd+Shift+W |
| 下一个、上一个标签页 | Ctrl+Tab、Ctrl+Shift+Tab；也可用Cmd+Shift+]、Cmd+Shift+[ |
| 转到第1至9个标签页 | Cmd+1…9；也可用Cmd+Option+1…9 |
| 向右、向下分屏 | Cmd+D、Cmd+Shift+D |
| 下一个、上一个窗格 | Cmd+Shift+Space或Cmd+]、Cmd+[ |
| 按方向切换窗格焦点 | Cmd+Option+arrow |
| 放大窗格 | Cmd+Shift+Enter |
| 复制、粘贴 | Cmd+C、Cmd+V；也可用Cmd+Shift+C、Cmd+Shift+V |
| 在编辑器中折叠、展开 | Cmd+Option+[、Cmd+Option+] |
| 在终端、对话或编辑器中查找 | Cmd+F |
| 下一个匹配项 | Cmd+G或F3；Shift+F3返回上一个 |
| 清除滚动历史 | 终端中按Cmd+K |
| 滚动到开头或末尾 | Cmd+Home、Cmd+End |
| 上一个、下一个提示符 | Cmd+Shift+Up、Cmd+Shift+Down |
| 对话和终端 | Cmd+L或F6 |
| 搜索文件、AI对话 | Cmd+Shift+F、Cmd+Shift+Y |
| 新建Codex | Cmd+Shift+I |
| 命令面板、帮助 | Cmd+Shift+P、Cmd+? |
| 设置 | Cmd+, |
| 最小化、全屏 | Cmd+M、Ctrl+Cmd+F |
| 隐藏、退出 | Cmd+H、Cmd+Q |
| **编辑器** | |
| 替换、全部替换 | Cmd+Option+F、Cmd+Option+Enter |
| 转到行 | Ctrl+G |
| 选择下一个、全部匹配项 | Cmd+D、Cmd+Shift+L |
| 添加光标 | Option+click |
| **文件** | |
| 新建文件、新建文件夹 | Cmd+Option+N、Cmd+Shift+N |
| 显示或隐藏以点开头的名称 | Cmd+Shift+. |
| 创建副本、属性 | Cmd+D、Option+Enter |
| 移到废纸篓 | Cmd+Backspace或Delete |
| 后退、前进、上一级文件夹 | Cmd+[、Cmd+]、Cmd+Up |
| 复制路径、相对路径、名称 | Cmd+Shift+C、Cmd+Option+Shift+C、Cmd+Option+C |
| **面板、搜索和设置** | |
| 视图的某一选项 | Cmd+Option加字母或数字；其他指南中称Alt |
| 搜索中的隐藏文件、相关对话 | Cmd+Option+Y |
| 删除索引 | Cmd+Option+Backspace |
| 文件或编辑器菜单 | Cmd+Option+O |
| 设置页面 | Cmd+digit |

文件面板中的“**移动到…**”在这里没有快捷键，因为Cmd+M使窗口最小化。快捷键的功能由当前拥有键盘焦点的视图决定，因此Cmd+D在编辑器中选择下一个匹配项，在文件面板中创建副本。

在文本字段和编辑器中：

| 按键 | 操作 |
| --- | --- |
| Option+Left、Option+Right | 按词移动 |
| Cmd+Left、Cmd+Right | 转到行首或行尾 |
| Cmd+Up、Cmd+Down | 转到文本开头或末尾 |
| Option+Backspace、Option+Delete | 删除一个词 |
| Cmd+Backspace | 删除到行首 |

加按Shift可在移动时选择文字。在终端中，Option+Left和Option+Right发送Esc b和Esc f，Cmd+Left和Cmd+Right发送Ctrl+A和Ctrl+E，Cmd+Backspace发送Ctrl+U。启用了Kitty键盘协议的程序会收到原样的Option加方向键，但不会收到任何Command组合键。

使用鼠标时，Cmd+click可以打开链接或将内容添加到选区，Shift+click扩展选区，按住Cmd滚动滚轮可缩放图片和文件面板中的图标。Ctrl+click相当于右键。程序正在使用鼠标时，Shift+drag可选择文字。

- 使用US和ABC键盘布局时，Option在终端中充当Alt。在其他布局中则用于输入`@`和`[`等字符。
- US布局中，Option+E、I、N、U及反引号键用于开始输入带音标的字符。
- Cmd+[和Cmd+]要求键盘布局不借助Option即可输入方括号。使用法语键盘时，按住Shift输入数字。
- 长按字母键会重复输入该字母。

## 文件存放位置

| 文件 | 位置 |
| --- | --- |
| 设置、按键、插件、`startup.lua` | `~/.config/gladterm/`或`$XDG_CONFIG_HOME/gladterm/` |
| 窗口布局、包含已保存智能体对话文字的搜索索引、更新检查 | `~/.local/state/gladterm/`或`$XDG_STATE_HOME/gladterm/` |
| 控制套接字和对话事件 | `gladterm-<uid>/`，位于`getconf DARWIN_USER_DIR`输出的目录内 |

绝对路径形式的`XDG_RUNTIME_DIR`会替换最后一个目录。请保持路径简短，因为macOS将套接字路径限制为103字节。套接字旁边的`.lock`文件表示其所有者仍在运行。

新Shell为登录Shell，与macOS的终端应用一样。Zsh还会读取`~/.zprofile`。Bash读取`/etc/profile`，以及`~/.bash_profile`、`~/.bash_login`和`~/.profile`中第一个存在的文件，而不读取`~/.bashrc`。如果未设置区域信息（例如从Finder启动时），服务使用`LC_CTYPE=UTF-8`。GladTerm在`PATH`、你的主目录、`/opt/homebrew/bin`及`/usr/local/bin`中查找智能体。

## 更新或卸载

先结束会话并停止服务。替换应用程序不会更新正在运行的服务。如果已经替换，[重启窗口和服务](guide/README.md#restart-after-an-update)。

```bash
gladterm list
gladterm stop
```

更新时，请退出GladTerm，并替换**Applications**（应用程序）中的应用。如果GladTerm仍在运行，Finder会拒绝替换。使用Homebrew时，运行`brew update && brew upgrade --cask gladterm`。macOS会再次询问是否要打开新版。如需卸载，将GladTerm移到废纸篓，并移除`/usr/local/bin`中的链接。设置和已保存的状态会保留，直到你删除它们。

```bash
sudo rm /usr/local/bin/gladterm
rm -r ~/.config/gladterm ~/.local/state/gladterm
```

使用Homebrew时，改为运行`brew uninstall --cask gladterm`。添加`--zap`可同时删除设置和已保存的状态。

## 限制

- GTK客户端和Daily配置文件需要Linux。
- macOS自带的Bash 3.2可以按文件面板的要求切换文件夹，但提示符会保留旧名称，直到下一次按Enter。Bash补全需要Bash 4或更高版本。Zsh不受影响。
- 按整行读取内容的程序每行最多接收1023字节。GladTerm拒绝较长的粘贴内容，而不是让macOS将其截断。
- Shell退出时，macOS会断开其后台程序与终端的连接。程序继续运行，但后续输出会丢失。
- 新会话使用libghostty引擎。还没有人在macOS上使用过它，其开发者也只在macOS 14或更高版本上进行测试。**设置→终端→终端引擎**也提供Alacritty。
- 此处不支持滚动选择和主选区，菜单不显示这两项功能。
- `gladterm screenshot`可以截取终端画面，也可以根据你选择的区域截图。窗口、标签页或视图的截图及`gladterm screenshot color`需要Linux。
- 文件面板无法打开GNOME的SFTP文件夹。请改为挂载SSH文件系统。
- macOS隐藏其自身程序的环境。在`/bin/zsh`中更改文件夹时会改为提供`cd`命令，等待你检查。
- 与Linux一样，PDF文件的预览需要Poppler，例如通过Homebrew安装。Office文档还需要将LibreOffice安装到**Applications**（应用程序）。
- 退出时会询问如何处理未保存的文档和草稿。这也会中断注销或重启操作，处理完毕后请再次选择注销或重启。
- 添加到图片的中文、日文和韩文文字默认使用随附的思源黑体。字体菜单省略只能由CoreText绘制的字体，例如新版macOS中的苹方字体。

## Build an image

Install Rust, Python 3.12 or later with pip, the Xcode command line tools and, for the x86_64 image, nasm.

```bash
scripts/package-macos.sh x86_64
tests/macos-app.sh target/dist/gladterm-*-macos-x86_64.dmg
```

Either CPU can build for both after `rustup target add`. To test the service and command line alone, pass `--without-desktop` before the CPU. The tests run only an image for the current CPU.

The package script signs with [macos-image.sh](../scripts/macos-image.sh). It signs every program in the application, then the application, and turns on the hardened runtime. Without the variables below it signs ad hoc and says so.

| Variable | Meaning |
| --- | --- |
| `GLADTERM_SIGN_IDENTITY` | Developer ID Application certificate in a keychain, by name or SHA-1 |
| `GLADTERM_NOTARY_KEY` | Path of the `.p8` file of an App Store Connect API key |
| `GLADTERM_NOTARY_KEY_ID`, `GLADTERM_NOTARY_ISSUER` | IDs of that key |

With an API key the script sends the application and then the image to Apple, waits for the answers, staples both tickets and asks Gatekeeper. A refusal prints Apple's log and stops the build. Tests cover this path with a certificate made on the runner and a stand-in for Apple's service. It has never run with a real account.

Three programs have [entitlements](../packaging/macos/entitlements.plist): the launcher, the service and the desktop. They let a program in a terminal ask to control other applications and to use the microphone and camera. macOS puts these questions to GladTerm, and the hardened runtime would refuse without asking. The other programs have none. No program may load foreign libraries, create executable memory or be debugged.

To test signing without another build, run the workflow **GladTerm macOS** with the part `window` and the number of an earlier run.

### Sign and notarize releases

The release workflow signs and notarizes as soon as five repository secrets exist. With none of them it builds as before, and the summary of the run says that the images are not signed. With only some of them it stops and names the others.

1. Join the [Apple Developer Program](https://developer.apple.com/programs/enroll/) with an Apple Account that uses two-factor authentication. It costs 99 USD a year. The signature shows the name of the account. That is your legal name for an individual, or the name of an organization, which needs a D-U-N-S number.
2. On a Mac, open **Keychain Access → Certificate Assistant → Request a Certificate From a Certificate Authority**. Enter your email address, choose **Saved to disk** and save the request.
3. As the Account Holder, open [Certificates](https://developer.apple.com/account/resources/certificates/add), choose **Developer ID Application** with the **G2 Sub-CA** and upload the request. Do not choose Apple Development, Apple Distribution or Developer ID Installer. Download the certificate and open it, so that it joins its private key in the keychain **login**.
4. In Keychain Access under **My Certificates**, select the certificate with its private key and export both as `certificate.p12` with a new, long password. Keep a copy of the file and the password offline.
5. In [App Store Connect](https://appstoreconnect.apple.com/access/integrations/api), open **Users and Access → Integrations → App Store Connect API → Team Keys**. Request access if asked, then generate a key with the access **Developer**. Download the `.p8` file, which Apple offers only once. Note the **Key ID** in the list and the **Issuer ID** above it.
6. Add the secrets with [GitHub CLI](https://cli.github.com/), or under **Settings → Secrets and variables → Actions**. The last three commands ask for the value.

   ```bash
   base64 -i certificate.p12 | gh secret set MACOS_CERTIFICATE --repo gladoffice/gladterm
   gh secret set MACOS_NOTARY_KEY --repo gladoffice/gladterm < AuthKey_KEYID.p8
   gh secret set MACOS_CERTIFICATE_PASSWORD --repo gladoffice/gladterm
   gh secret set MACOS_NOTARY_KEY_ID --repo gladoffice/gladterm
   gh secret set MACOS_NOTARY_ISSUER --repo gladoffice/gladterm
   ```

   | Secret | Content |
   | --- | --- |
   | `MACOS_CERTIFICATE` | `certificate.p12` in Base64 |
   | `MACOS_CERTIFICATE_PASSWORD` | Its password |
   | `MACOS_NOTARY_KEY` | The whole text of the `.p8` file |
   | `MACOS_NOTARY_KEY_ID` | Key ID, 10 characters |
   | `MACOS_NOTARY_ISSUER` | Issuer ID, a UUID |

7. Try it without a release. Run **Linux preview packages** by hand on `main` and look for **signed and notarized** in the summary. Apple can take hours for the first submissions of a new account. Download an image from the run in a browser, open it and start GladTerm. macOS should ask only whether to open a file from the internet.
8. Then remove [the steps for an application that is not notarized](#open-an-application-that-is-not-notarized) from this guide, and the word unsigned from the READMEs, the website and the release checklist. The release notes change by themselves.

Everybody who can push a branch can use repository secrets. Give write access only to people you trust with the certificate. Only the release workflow reads these secrets, on version tags and on `main`. The workflow for branches never gets them. If the key or certificate leaks, revoke it on the pages of steps 3 and 5. After a certificate is revoked, macOS can also refuse the images published with it. Developer ID certificates are valid for five years.

### Homebrew

[gladterm.rb.in](../packaging/homebrew/gladterm.rb.in) is the template of the Homebrew Cask for macOS and Linux. It is offered in the organization's own tap, the repository `gladoffice/homebrew-tap`, where each program has one file in `Casks/`. This command prints the Cask of a published release with its checksums.

```bash
scripts/homebrew_cask.py 1.0.0-alpha.1
```

To set up the tap, create the repository with [this README](../packaging/homebrew/README.md) and let the release workflow write to it. The key is valid for that one repository and does not expire.

```bash
gh repo create gladoffice/homebrew-tap --public --description 'Homebrew tap of GladOffice'
ssh-keygen -q -t ed25519 -N '' -C gladterm-release -f tap-key
gh repo deploy-key add tap-key.pub --allow-write --title 'GladTerm releases' --repo gladoffice/homebrew-tap
gh secret set HOMEBREW_TAP_KEY --repo gladoffice/gladterm < tap-key
```

Delete both key files afterward. If the organization forbids deploy keys, allow them under **Settings → Repository → Deploy keys** of the organization. After each release the last job of the workflow writes `Casks/gladterm.rb` and nothing else. Without the secret it only warns, and with a wrong key it fails alone. The release stays published. In both cases, update the tap by hand.

```bash
scripts/update-tap.sh 1.0.0-alpha.1 git@github.com:gladoffice/homebrew-tap.git
```

The official repository has other rules.

| | Own tap | Official homebrew/cask |
| --- | --- | --- |
| Install | `brew install --cask gladoffice/tap/gladterm` | `brew install --cask gladterm` |
| Acceptance | Yours | Review by Homebrew. At least 75 stars, 30 forks or 30 watchers, three times as many if the author submits it, and usually a repository older than 30 days |
| Unsigned application | Installs, but macOS blocks the first launch, also after each update | Refused. Applications must pass Gatekeeper |
| New versions | Our workflow writes them | Homebrew's bot follows `livecheck`, or a pull request with `brew bump-cask-pr` |

Homebrew marks every download for Gatekeeper and has deprecated the option that avoided it, so a Cask does not make an unsigned application easier to open. Offer the Cask to the official repository only after notarization and a stable release. Homebrew asks users to trust an own tap, and the full name in the install command does that for GladTerm alone.

GladTerm recognizes an installation with Homebrew and shows `brew update && brew upgrade --cask gladterm` when a new release exists.
