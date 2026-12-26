# Linux版GladTerm · v1.0.0-alpha.0.dev.8预alpha版

本说明面向x64和ARM64 Linux上的 **v1.0.0-alpha.0.dev.8**。请在[GitHub Releases](https://github.com/gladoffice/gladterm/releases)查看可用的构建版本。选择一个安装包，并按照其发行页面链接的说明操作。GitHub的源码压缩包不包含可执行文件。计划在beta版前进行独立的第三方安全审查。请保留另一款终端，以便必要时恢复操作。

## 可以试试什么

- 运行`gladterm`，开始一次构建，然后关闭窗口。选择**保持运行**，再次运行`gladterm`，即可回到同一个Shell。
- 悬停在加号（**+**）上选择程序，或悬停在**新建窗格**上选择工具，以[打开标签页或分屏](guide/workspace.md#launch-a-tab-or-split)。从标题栏可以搜索标签页和终端滚动历史。
- 按**F6**在原终端与对话视图之间切换。对话视图能让你回答许多[问题和授权请求](agents.md#answer-questions-and-permission-requests-in-chat)。请通过原有CLI登录。
- 使用[SSH](remote.md)可从另一台Linux桌面计算机观察或控制会话。

## 选择安装包

发行工作流使用Ubuntu 24.04原生运行器，针对每种架构构建一次可执行文件。针对同一CPU的五种格式使用相同的可执行文件。下载前先运行`uname -m`。

| 输出 | 下载标签 | DEB后缀 | 其他格式 |
| --- | --- | --- | --- |
| `x86_64` | x64 | `amd64` | `x86_64` |
| `aarch64` | ARM64 | `arm64` | `aarch64` |

下文命令展示的是x64文件名。ARM64请替换为第二行的后缀。所有格式均需要兼容的系统库、显卡驱动及X11或Wayland桌面环境。AppImage仍然需要兼容的glibc及XCB和xkbcommon运行库。

- **tar.gz**安装到你的主目录，无需管理员权限，也支持[Daily版](daily.md)。
- **AppImage**无需sudo或桌面菜单项即可运行。它与普通版共用配置。
- **deb**、**rpm**和**pkg.tar.zst**安装`/usr/bin/gladterm`和供所有用户使用的桌面菜单项。软件包管理器会检查库的版本。现有的`~/.local/bin/gladterm`可能优先于新安装的版本。更换安装方式前请运行`command -v gladterm`检查。所有普通版安装方式共用设置和会话。

每种格式安装的桌面菜单项都会在文件管理器中提供GladTerm作为文本文件的打开方式，但不会将其设为默认程序。见[用GladTerm打开文件](guide/workspace.md#open-files-with-gladterm)。如果只是下载了AppImage，就没有此菜单项。可直接把文件传给它，如`"$image" edit FILE...`。

## 验证下载文件

自**v1.0.0-alpha.0.dev.2**起，发行工作流要求每个发布的二进制软件包都具有签名的构建来源证明。在下载目录下运行以下[GitHub CLI命令](https://cli.github.com/manual/gh_attestation_verify)。请将其中的Debian文件名替换为你下载文件的准确名称。

```bash
gh attestation verify gladterm-1.0.0-alpha.0.dev.8-linux-amd64.deb \
  --repo gladoffice/gladterm \
  --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
  --source-ref refs/tags/v1.0.0-alpha.0.dev.8
```

这会检查所下载的文件是否来自GladTerm针对该发行标签运行的打包工作流。如果验证失败，请停止操作，核对文件名和标签后重新下载。GitHub单独保存签名的来源证明。使用`apt`、`dnf`或`pacman`安装本地软件包时不会执行此检查。

你还可以将`sha256sum`的输出与发行页面**Assets**下的SHA-256摘要比较。此前的**v1.0.0-alpha.0.dev.1**版本只支持此摘要检查。

## 使用网站脚本安装

安装程序识别x64或ARM64架构，下载已发布的Linux压缩包，验证其SHA-256摘要，并运行包内安装程序。它需要Bash、curl、tar、gzip和GNU核心工具。请以普通用户身份运行。

```sh
curl -fsSL https://gladterm.com/install.sh | sh
```

上述管道命令会执行来自网站的代码。如果希望先阅读将要运行的脚本，可以用`curl -fsSL https://gladterm.com/install.sh -o install.sh`将其保存下来，检查后再运行`sh install.sh`。要独立检查已签名的构建来源，请[自行验证压缩包](#verify-the-download)，并按照手动安装压缩包的说明操作。

从应用菜单打开**GladTerm**，或运行`~/.local/bin/gladterm`。安装程序不会改动Shell配置、运行中的会话或Daily版安装。如果`gladterm`启动的是其他构建版本，请检查`command -v gladterm`和你的`PATH`。

更新时，请[切换服务](#switch-the-daemon)，再运行网站命令。卸载时，先停止服务，再用保存的脚本运行`sh install.sh --uninstall`，或使用以下命令。卸载过程会下载并验证压缩包，以运行其中的卸载程序。你的设置和布局保持不变。

```sh
curl -fsSL https://gladterm.com/install.sh | sh -s -- --uninstall
```

## 用Nix运行或安装

安装[Nix](https://nixos.org/download/)，启用`nix-command`和`flakes`功能后，即可运行GladTerm，无需将其加入配置。

```sh
nix run github:gladoffice/gladterm
```

要将启动器保留在配置中，可使用[nix profile add](https://nix.dev/manual/nix/stable/command-ref/new-cli/nix3-profile-add.html)。之后即可直接使用`gladterm`。

```sh
nix profile add github:gladoffice/gladterm
gladterm --version
```

flake使用网站安装程序所用的同一份已发布的x64或ARM64压缩包。Nix会验证压缩包并调整可执行文件，使其在Nix store中查找相关库。首次运行时可能还会下载图形库。打开窗口需要图形桌面。在无图形界面的计算机上，可用`nix run github:gladoffice/gladterm -- --version`检查CLI。

更新时，请在新窗口中使用新的`gladterm`，并在那个窗口中[重启服务](guide/README.md#restart-after-an-update)。删除配置条目前，用`gladterm stop`[停止服务](#switch-the-daemon)。先用`nix profile list`核对条目名称，再运行`nix profile upgrade gladterm`或`nix profile remove gladterm`。设置和会话数据使用GladTerm普通版的配置。

如果要固定在某个发行版本，请在地址后添加其“Point Linux installers at v…”提交的ID，例如`github:gladoffice/gladterm/COMMIT`。发行标签指向的是前一个版本，因为压缩包在打标签之后才发布。

## 安装系统软件包

**从dev.3升级**？该版本的deb和rpm软件包将`/usr/lib/gladterm`的权限设为`0700`，所有者设为`root`，导致普通用户无法访问。从dev.4起，系统包改用`/usr/libexec/gladterm`，权限为`0755`。启动器仍为`/usr/bin/gladterm`。请使用下文常规的软件包升级命令。切勿用sudo运行桌面端。

验证下载文件并保存工作。如果现有安装可以正常使用，请在升级前[停止服务](#switch-the-daemon)。从下载目录运行适用于你的发行版的命令。

### Ubuntu和Debian

```bash
sudo apt install ./gladterm-1.0.0-alpha.0.dev.8-linux-amd64.deb
```

### Fedora

```bash
sudo dnf install ./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.rpm
```

### openSUSE

```bash
sudo zypper install --allow-unsigned-rpm ./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.rpm
```

GitHub提供构建来源证明，而非RPM签名。不加此选项，zypper会停止并询问如何处理缺失的签名。

### Arch Linux和Arch Linux ARM

```bash
sudo pacman -U ./gladterm-1.0.0alpha.0.dev.8-1-x86_64.pkg.tar.zst
```

软件包版本号中`alpha`之前的连字符被省略了，因为pacman将连字符保留给软件包发行编号。CLI仍显示原始版本号。GitHub提供构建来源证明，而非pacman签名。如果本地策略要求软件包必须签名，请改用已验证的tar.gz压缩包或AppImage。

请以普通用户身份启动`/usr/bin/gladterm`。声明和许可证位于`/usr/share/doc/gladterm/`。

## 运行AppImage

[验证下载文件](#verify-the-download)后，以普通用户身份在下载目录中运行以下命令。

```bash
image=./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.AppImage
chmod +x "$image"
"$image"
```

如果FUSE不可用，可运行`"$image" --appimage-extract-and-run`。要列出会话，请运行`"$image" list`。每个构建版本都会将其程序缓存在`${XDG_CACHE_HOME:-$HOME/.cache}/gladterm/appimage/`下，以便服务在映像卸载后仍可使用它们。

要升级，下载并验证具有独立文件名的新文件，添加可执行权限后启动即可。如果需要使用固定的文件名，请在同一目录下重命名新文件，以替换旧文件。直接写入已挂载的映像可能出现`Text file busy`错误。只要还有AppImage会话在运行，就请保留缓存。

每个构建版本都会在缓存中添加自己的文件夹，GladTerm绝不会删除旧缓存。要释放空间，请[停止服务](#switch-the-daemon)，关闭所有AppImage窗口，再删除`appimage`缓存目录。下次启动时会重新复制程序。

如果系统能够安装deb、rpm或Arch软件包，建议优先使用。否则，在Linux上使用[Homebrew](https://brew.sh)运行以下命令，可将AppImage放进`~/Applications`，并添加菜单项和`gladterm`命令。必须具备FUSE和上述运行库。网站脚本安装的版本使用相同的菜单项，因此请先将其卸载。

```bash
brew install --cask gladoffice/tap/gladterm
```

更新时请[停止服务](#switch-the-daemon)，然后运行`brew update && brew upgrade --cask gladterm`。卸载时运行`brew uninstall --cask gladterm`。

要删除自行下载的AppImage，请用同一个AppImage[停止服务](#switch-the-daemon)，删除下载的文件；确认没有任何构建版本在运行后，再删除AppImage缓存目录。

## 安装预览版压缩包

选择适合你CPU的压缩包。你需要Bash、图形会话、可用的显卡驱动、系统字体，以及XCB和xkbcommon运行库。桌面端在X11或Wayland下运行。发行包是在使用glibc 2.39的Ubuntu 24.04上构建的，因此通常需要glibc 2.39或更高版本。自己构建的版本可能要求构建计算机所用的较新版本。运行`getconf GNU_LIBC_VERSION`检查你的计算机。如果可执行文件报告缺少某个GLIBC版本，请在该计算机上从源码构建，或使用兼容的构建版本。不要为了试用预览版而替换系统库。

解压前先[验证下载文件](#verify-the-download)。

```bash
bundle=gladterm-1.0.0-alpha.0.dev.8-linux-x86_64
tar -xzf "$bundle.tar.gz" &&
    "./$bundle/scripts/install.sh" &&
    ~/.local/bin/gladterm
```

安装之后，按**Ctrl+Shift+T**打开Shell，输入`pwd`。关闭其标签页并选择**保持运行**。按**Ctrl+Shift+O**打开会话，选择该Shell并按**回车**，即可回到同一进程。

请以自己的用户身份进行安装。保留解压目录，以便卸载或回退版本。压缩包包含[预览版说明](alpha-notes.md)、LICENSE、NOTICE.md、SECURITY.md、THIRD-PARTY-LICENSES.txt、[主题署名](../licenses/theme-licenses.txt)及`assets/fonts/`中的字体许可证。安装程序还将许可证和第三方声明放在`~/.local/lib/gladterm/`或[Daily版文件夹](daily.md#what-stays-separate)中。文档中的源码和开发指南链接指向完整仓库。

## Build a preview archive

From a clean source checkout with the desktop dependencies and Rust 1.100.1 active, run the following. The script stops if Git reports local changes, then records the commit that `gladterm --version` prints. For a source tree without Git, set `GLADTERM_BUILD_COMMIT` to the commit it came from. The packaging tests need Xvfb, xauth, xdotool and a software graphics driver such as Mesa Lavapipe. To build the other four formats, install the tools from the [release workflow](../.github/workflows/preview.yml), including makepkg, pacman, fakeroot, libarchive-tools, zstd and squashfs-tools. The AppImage step fetches a pinned Type 2 runtime and checks its SHA-256 digest.

```bash
scripts/package-linux.sh
archive=target/dist/gladterm-1.0.0-alpha.0.dev.8-linux-$(uname -m).tar.gz
tests/linux-preview.sh "$archive"
```

Pass a previous extracted build directory as the second test argument to verify a live upgrade and launch a shell after rollback. For example, run `tests/linux-preview.sh "$archive" /path/to/previous-build`. The test runs a temporary installation with a private home and X server. Only use archives you trust. To build and test the remaining four formats, run the following commands.

```bash
scripts/package-formats.sh "$archive"
tests/linux-packages.sh target/dist 1.0.0-alpha.0.dev.8
```

To test an upgrade, pass the directory containing the verified older packages for this architecture as the third argument to `tests/linux-packages.sh`. Keep just one previous version in that directory. The tests install each system package into a private root, start a terminal, check the Bash result on screen and remove the package. They check that the original shell survives an upgrade and that removal preserves user files. AppImage tests replace a private copy and reconnect to the running shell. The AppImage also includes the runtime source and instructions for rebuilding it.

Run the tests as an ordinary user. Local package transactions require unprivileged user namespaces. The [Linux preview packages workflow](../.github/workflows/preview.yml) tests all five formats on each native architecture. Its Ubuntu runners provide the runtime libraries and check Debian dependencies. The isolated RPM and pacman databases skip dependency resolution, so check dependency installation on Fedora and Arch separately.

A manual run keeps the files under Actions for seven days. Run it on `main` to test attestation and verification without publishing a release. For these builds, verify with `--source-ref refs/heads/main` and `--source-digest` followed by the full commit ID from the run.

Before publishing, confirm the minimum glibc version on the binaries from the workflow, not on a local build. Extract the archive for each architecture and run the following command inside it. Update the [glibc requirement](#install-a-preview-archive) if the highest version is not 2.39.

```bash
objdump -T target/release/* native-ui/target/release/gladterm-ui |
    grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -n1
```

To publish, wait for **GladTerm Linux** to pass on `main`, then push the matching `v` tag for an alpha, beta or release candidate. Publication requires a matching version, successful CI for the commit, valid package checksums and verified build provenance for the ten Linux packages, both macOS images and the four Windows packages. If a macOS or Windows build fails or its runner never starts, nothing is published, for Linux either. Choose **Re-run failed jobs**, which builds the tagged commit again. The release includes checksum files only for the macOS and Windows packages. The others stay in Actions. Regular branch pushes do not publish downloads. If the release exists but the final **installers** job fails, choose **Re-run failed jobs** within seven days, while the workflow files are available. It updates `packaging/linux.json` without publishing again.

## 从源码安装

目标环境为使用X11或Wayland的Linux，且具备可用的Vulkan或OpenGL驱动。参考构建环境为x86-64上的Ubuntu 26.04.1。安装[构建依赖](guide/README.md#build-and-install)以及[桌面端需要的Rust 1.100.1](../native-ui/README.md#build-and-run)。在仓库根目录中，以自己的用户身份运行以下命令。

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh
~/.local/bin/gladterm --version
~/.local/bin/gladterm
```

采用默认启动设置时，首次启动会打开一个Shell。运行`pwd`，关闭整个窗口并选择**保持运行**。从原来的终端运行`~/.local/bin/gladterm`。Shell应当重新打开，且仍显示`pwd`的输出。要创建不改变已保存布局的新窗口，请运行`~/.local/bin/gladterm open`。

普通版安装与源码目录共用会话及设置。若要让工作的终端保持独立，请改为参照[Daily版说明](daily.md)。更新普通版不会改动Daily版。

## 不中断工作地升级

保留之前的解压目录或正常工作的源码目录及其构建文件。如果没有较早的构建版本，只能通过卸载来恢复。更新前，如有`${XDG_CONFIG_HOME:-$HOME/.config}`和`${XDG_STATE_HOME:-$HOME/.local/state}`下的`gladterm`目录，请将它们备份到私有位置。它们可能含有敏感数据。这样的备份无法恢复运行中的进程。

在独立目录解压新的压缩包，或在单独的源码目录中构建两个组件。在不同预览版之间切换时，先从上一版本目录运行`./scripts/install.sh --uninstall`，删除不再使用的辅助程序。运行中的程序、设置和保存的布局保持不变。如果它报告额外的文件，请先核查这些文件，再继续。然后从新目录执行`./scripts/install.sh`。相同构建版本可以直接重新安装。已打开的窗口和服务会保留已加载的代码。CLI版本仅表示安装的启动器版本。如果仍需使用活动会话，请保留旧窗口，并推迟服务的切换。

### 切换服务

要继续使用已安装的更新，请使用[重启服务](guide/README.md#restart-after-an-update)。它会列出要结束的内容，并恢复布局。要卸载GladTerm或回退到较早版本，则请自行停止服务。

如果使用系统软件包，请将下文中的`~/.local/bin/gladterm`换成`/usr/bin/gladterm`；如果使用AppImage，则换成AppImage的路径。

1. 从另一个终端运行`~/.local/bin/gladterm list --details`。请与正在远程使用这些会话的人确认。
2. 保存你的工作，正常退出程序并复制所需输出。在**会话**中移除各个已结束的会话。**结束会话会丢弃其滚动历史，并且可能终止运行中的程序**。
3. 关闭GladTerm窗口。列表为空后，运行`~/.local/bin/gladterm stop`。如果它报告仍有会话，请先检查，再继续。
4. 安装新版本后再启动GladTerm。若要卸载或回退，请让服务保持停止状态。

## 卸载或回退版本

卸载正常工作的版本前，请[停止服务](#switch-the-daemon)。若是系统软件包，请运行`sudo apt remove gladterm`、`sudo dnf remove gladterm`或`sudo pacman -R gladterm`。用户配置仍保存在主目录。若要回退到早期版本，接着安装该版本[已验证](#verify-the-download)的软件包文件。如果使用AppImage，则启动较早的文件。

对于按用户安装的版本，请从安装**当前**构建版本时使用的解压目录或源码目录运行卸载程序。

```bash
./scripts/install.sh --uninstall
```

这会移除已安装的应用、菜单项和图标。配置、插件和保存的布局不会被删除。如果安装程序报告安装目录中有额外的文件，请核查并先将要保留的文件移走。

要回退版本，请从保存的**上一版本**目录运行`./scripts/install.sh`。直接用较旧文件覆盖较新构建版本，可能会留下旧卸载程序不认识的辅助程序。请单独保留较新版本的配置和状态。运行`~/.local/bin/gladterm open`并检查新的Shell。

**dev.8及更早版本无法使用较新版本保存的设置打开窗口**。哪怕只是在设置中更改过一项设置、在文件视图中选择过另一种视图，或选择过**记住我的选择**，也会导致这一问题。打开旧版本之前，请恢复配置目录的副本。如果没有副本，可将文件移走，使旧版本使用默认设置启动：

```bash
mv ~/.config/gladterm/settings.json ~/.config/gladterm/settings-newer.json
```

**回退到dev.3**？该版本的deb和rpm软件包存在[目录权限问题](#install-a-system-package)。请改用[dev.3的tar.gz压缩包](https://github.com/gladoffice/gladterm/releases/tag/v1.0.0-alpha.0.dev.3)。若需重新下载，在卸载新版本之前，先在单独的目录中验证并解压它。

```bash
bundle=gladterm-1.0.0-alpha.0.dev.3-linux-x86_64
gh attestation verify "$bundle.tar.gz" \
  --repo gladoffice/gladterm \
  --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
  --source-ref refs/tags/v1.0.0-alpha.0.dev.3 &&
    tar -xzf "$bundle.tar.gz"
```

移除较新版本后，请以普通用户身份运行`"./$bundle/scripts/install.sh"`。

## 已知限制

- 只要会话的服务仍在运行，关闭窗口后会话就能继续存在。重启会结束会话，退出登录也可能导致会话停止。受支持的智能体可以[继续对话](agents.md#continuing-after-a-restart)。
- 桌面端与主机端使用的构建版本必须一致。网络中断后，重新发送任何内容之前请先查看终端的实际画面。先前发送的内容可能已经送达程序。
- 智能体功能取决于程序和启动方式。遇到不熟悉的提示或授权请求时，请返回终端视图查看。
- [屏幕阅读器](guide/terminal.md#use-a-screen-reader)可获取终端文本和对话视图，但尚未有人在实际桌面上试用Orca。见[发行清单](../TODO.md)和[故障排查指南](guide/troubleshooting.md)。
