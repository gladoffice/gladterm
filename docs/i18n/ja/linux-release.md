# Linux版GladTerm・v1.0.0-alpha.0.dev.8プレアルファ版

この手順は、x64およびARM64のLinuxで**v1.0.0-alpha.0.dev.8**を使う場合を対象としています。配布中のビルドは[GitHub Releases](https://github.com/gladoffice/gladterm/releases)で確認してください。パッケージを1つ選び、そのリリースページからリンクされている手順に従ってください。GitHubのソースアーカイブにはバイナリが含まれていません。ベータ版の前に、独立した第三者によるセキュリティレビューを予定しています。復旧に備えて、別の端末もインストールしたままにしてください。

## まず試してみること

- `gladterm`を実行し、ビルドを開始してからウィンドウを閉じます。**実行を続ける**を選び、もう一度`gladterm`を実行すると、同じシェルに戻れます。
- プログラムを開くにはプラス記号（**+**）、ツールを開くには**新しいペイン**にポインターを合わせて、[タブまたは分割ペインを開きます](guide/workspace.md#launch-a-tab-or-split)。タイトルバーからタブや端末の履歴を検索できます。
- **F6**で元の端末とチャットを切り替えます。多くの[質問や権限の要求](agents.md#answer-questions-and-permission-requests-in-chat)にはチャットで応答できます。サインインは元のCLIで行ってください。
- [SSH](remote.md)を使って、2台目のLinuxデスクトップからセッションの様子を見たり、操作したりできます。

## パッケージを選ぶ

リリース用ワークフローでは、アーキテクチャごとにUbuntu 24.04のネイティブランナーで実行ファイルを1回ビルドします。同じCPUなら、5種類の配布形式はすべて同じバイナリを使います。ダウンロードの前に`uname -m`を実行してください。

| コマンドの出力 | ダウンロード時の表記 | DEBの接尾辞 | ほかの形式 |
| --- | --- | --- | --- |
| `x86_64` | x64 | `amd64` | `x86_64` |
| `aarch64` | ARM64 | `arm64` | `aarch64` |

以下のコマンドに出てくるファイル名はx64用です。ARM64では表の2行目にある接尾辞に置き換えてください。すべての形式で、互換性のあるシステムライブラリ、グラフィックスドライバー、X11またはWaylandのデスクトップが必要です。AppImageでも互換性のあるglibc、XCB、xkbcommonのランタイムライブラリが必要です。

- **tar.gz**は管理者権限なしでホームディレクトリにインストールできます。[Daily](daily.md)にも対応しています。
- **AppImage**はsudoもデスクトップエントリも使わずに起動できます。通常版と同じプロファイルを使用します。
- **deb**、**rpm**、**pkg.tar.zst**は、すべてのユーザー用に`/usr/bin/gladterm`とデスクトップエントリをインストールします。ライブラリのバージョンはパッケージマネージャーが確認します。すでに`~/.local/bin/gladterm`がある場合は、そちらが優先されることがあります。インストール方法を切り替える前に、`command -v gladterm`で確認してください。通常版はどの形式でインストールしても、設定とセッションを共有します。

どの形式でも、デスクトップエントリを登録すると、ファイルマネージャーでテキストを開くアプリの選択肢にGladTermが追加されますが、既定のアプリは変わりません。[GladTermでファイルを開く](guide/workspace.md#open-files-with-gladterm)を参照してください。ダウンロードしただけのAppImageにはデスクトップエントリがありません。代わりに`"$image" edit FILE...`のようにファイルを渡してください。

## ダウンロードしたファイルを検証する

**v1.0.0-alpha.0.dev.2**以降、リリース用ワークフローでは、公開するバイナリパッケージすべてに署名付きのビルド証明が必要です。ダウンロード先のディレクトリで次の[GitHub CLIコマンド](https://cli.github.com/manual/gh_attestation_verify)を実行してください。Debianパッケージのファイル名は、ダウンロードしたファイルの正確な名前に置き換えてください。

```bash
gh attestation verify gladterm-1.0.0-alpha.0.dev.8-linux-amd64.deb \
  --repo gladoffice/gladterm \
  --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
  --source-ref refs/tags/v1.0.0-alpha.0.dev.8
```

このコマンドは、ダウンロードしたファイルが対象のリリースタグに対して実行されたGladTermのパッケージ作成ワークフローで生成されたことを確認します。検証に失敗した場合はそこで中止し、ファイル名とタグを確認してからダウンロードし直してください。署名付きのビルド証明は、GitHubが配布ファイルとは別に保管しています。ローカルパッケージを`apt`、`dnf`、`pacman`でインストールしても、この検証は実行されません。

`sha256sum`の出力を、リリースページの**Assets**欄に表示されているSHA-256ダイジェストと比較することもできます。以前のリリースである**v1.0.0-alpha.0.dev.1**でできるのは、このダイジェストの確認だけです。

## ウェブサイトのスクリプトでインストールする

インストーラーはx64かARM64かを判別し、公開されているLinux用のtarアーカイブをダウンロードして、そのSHA-256ダイジェストを確認してから、アーカイブ内のインストーラーを実行します。Bash、curl、tar、gzip、GNUの基本ユーティリティが必要です。一般ユーザーとして実行してください。

```sh
curl -fsSL https://gladterm.com/install.sh | sh
```

このパイプはウェブサイトから取得したコードをそのまま実行します。実際に実行されるスクリプトを先に読みたい場合は、`curl -fsSL https://gladterm.com/install.sh -o install.sh`で保存して内容を確認してから、`sh install.sh`を実行してください。署名付きのビルド証明を別途確認するには、[アーカイブを自分で検証](#verify-the-download)し、アーカイブから手動でインストールする手順に従ってください。

アプリのメニューから**GladTerm**を開くか、`~/.local/bin/gladterm`を実行してください。インストーラーは、シェルの設定、実行中のセッション、インストール済みのDailyには手を加えません。`gladterm`で別のビルドが起動する場合は、`command -v gladterm`と`PATH`を確認してください。

更新するには、[デーモンの切り替え](#switch-the-daemon)を行い、ウェブサイトのコマンドをもう一度実行してください。削除するには、デーモンを停止し、保存しておいたスクリプトで`sh install.sh --uninstall`を実行するか、次のコマンドを使ってください。削除時には、検証済みアーカイブをダウンロードして、その中のアンインストーラーを実行します。設定とレイアウトは残ります。

```sh
curl -fsSL https://gladterm.com/install.sh | sh -s -- --uninstall
```

## Nixで実行・インストールする

[Nix](https://nixos.org/download/)で`nix-command`と`flakes`を有効にしていれば、プロファイルに追加せずにGladTermを実行できます。

```sh
nix run github:gladoffice/gladterm
```

ランチャーをプロファイルに登録しておくには、[nix profile add](https://nix.dev/manual/nix/stable/command-ref/new-cli/nix3-profile-add.html)を使ってください。以後は`gladterm`で直接起動できます。

```sh
nix profile add github:gladoffice/gladterm
gladterm --version
```

このflakeは、ウェブサイトのインストーラーと同じ公開済みのx64またはARM64用アーカイブを使います。Nixがアーカイブを検証し、Nixストア内のライブラリを見つけられるように実行ファイルを調整します。初回はグラフィックスライブラリもダウンロードする場合があります。ウィンドウを開くにはグラフィカルデスクトップが必要です。画面のないマシンでは、`nix run github:gladoffice/gladterm -- --version`でCLIを確認できます。

更新後は新しいウィンドウで新しい`gladterm`を使い、そこから[サービスを再起動](guide/README.md#restart-after-an-update)してください。プロファイルから削除する前には、`gladterm stop`で[デーモンを停止](#switch-the-daemon)します。`nix profile list`で登録名を確認したうえで、更新なら`nix profile upgrade gladterm`、削除なら`nix profile remove gladterm`を実行してください。設定とセッションデータにはGladTermの通常のプロファイルを使用します。

特定のリリースを使い続けるには、`github:gladoffice/gladterm/COMMIT`のように、そのリリースの「Point Linux installers at v…」コミットのIDをアドレスに追加してください。アーカイブはタグを付けた後で公開されるため、リリースタグを指定すると1つ前のバージョンになります。

## システムパッケージをインストールする

**dev.3から更新する場合**：同版のdebおよびrpmパッケージは、`/usr/lib/gladterm`を権限`0700`、所有者`root`でインストールしていたため、一般ユーザーがアクセスできませんでした。dev.4以降のシステムパッケージは`/usr/libexec/gladterm`を権限`0755`で使用します。ランチャーは引き続き`/usr/bin/gladterm`にあります。以下の通常のパッケージ更新コマンドを使ってください。デスクトップアプリをsudoで起動しないでください。

ダウンロードしたファイルを検証し、作業を保存してください。使用中のインストールを更新する前には、[デーモンを停止](#switch-the-daemon)してください。ダウンロード先のディレクトリで、使っているディストリビューションのコマンドを実行します。

### UbuntuとDebian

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

GitHubが提供するのはRPMの署名ではなく、ビルド証明です。このオプションを付けないと、zypperは処理を止め、署名がないことについて確認を求めます。

### Arch LinuxとArch Linux ARM

```bash
sudo pacman -U ./gladterm-1.0.0alpha.0.dev.8-1-x86_64.pkg.tar.zst
```

pacmanではパッケージのリリース番号の区切りにハイフンを使うため、パッケージのバージョン表記では`alpha`の前のハイフンを省いています。CLIには元のバージョンが表示されます。GitHubが提供するのはpacmanの署名ではなく、ビルド証明です。ローカルのポリシーで署名付きパッケージしか認められていない場合は、検証済みのtar.gzアーカイブかAppImageを使ってください。

`/usr/bin/gladterm`は一般ユーザーとして起動してください。告知とライセンスは`/usr/share/doc/gladterm/`にあります。

## AppImageを実行する

[ダウンロードしたファイルを検証](#verify-the-download)したら、そのディレクトリで一般ユーザーとして次のコマンドを実行してください。

```bash
image=./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.AppImage
chmod +x "$image"
"$image"
```

FUSEが使えない場合は`"$image" --appimage-extract-and-run`を実行してください。セッションを一覧表示するには`"$image" list`を実行します。イメージをアンマウントした後もデーモンがプログラムを使えるように、各ビルドはプログラムを`${XDG_CACHE_HOME:-$HOME/.cache}/gladterm/appimage/`の下にキャッシュします。

更新するには、新しいファイルをそのバージョン固有の名前のままダウンロードして検証し、実行権限を付けて起動してください。固定のファイル名を使っている場合は、同じディレクトリ内で新しいファイルの名前を変更し、古いファイルに置き換えてください。マウント中のイメージに直接書き込むと`Text file busy`で失敗することがあります。AppImageのセッションが実行中の間は、キャッシュを残してください。

キャッシュにはビルドごとにフォルダーが追加され、GladTermが古いフォルダーを自動で削除することはありません。空き容量を増やすには、[デーモンを停止](#switch-the-daemon)し、AppImageで開いたすべてのウィンドウを閉じてから、`appimage`キャッシュディレクトリを削除してください。次回の起動時にプログラムが再度コピーされます。

使用中のシステムにdeb、rpm、Archのいずれかのパッケージをインストールできる場合は、その方法を優先してください。それ以外の場合は、Linux用の[Homebrew](https://brew.sh)で次のコマンドを使うと、AppImageが`~/Applications`に配置され、メニュー項目と`gladterm`コマンドが追加されます。FUSEと前述のライブラリが必要です。ウェブサイトのスクリプトからインストールした場合は同じメニュー項目を使うので、先にそちらをアンインストールしてください。

```bash
brew install --cask gladoffice/tap/gladterm
```

更新するには[デーモンを停止](#switch-the-daemon)して、`brew update && brew upgrade --cask gladterm`を実行します。削除する場合は`brew uninstall --cask gladterm`を実行してください。

自分でダウンロードしたAppImageを削除するには、そのAppImageを使って[デーモンを停止](#switch-the-daemon)してから、ダウンロードしたファイルを削除します。どのビルドも動作していないことを確認できたら、AppImageのキャッシュディレクトリを削除してください。

## プレビュー版のアーカイブをインストールする

CPUに合ったアーカイブを選んでください。Bash、グラフィカルセッション、動作するグラフィックスドライバー、システムフォント、XCBとxkbcommonのランタイムライブラリが必要です。デスクトップアプリはX11またはWayland上で動作します。リリースパッケージはglibc 2.39を備えたUbuntu 24.04でビルドしているため、通常はglibc 2.39以降が必要です。ローカルでビルドしたものは、ビルドに使ったマシンのさらに新しいバージョンを必要とする場合があります。自分のマシンのバージョンは`getconf GNU_LIBC_VERSION`で確認してください。必要なGLIBCのバージョンがないと表示されたら、そのマシンでソースからビルドするか、互換性のあるビルドを使ってください。このプレビュー版のためにシステムライブラリを入れ替えないでください。

アーカイブを展開する前に、[ダウンロードしたファイルを検証](#verify-the-download)してください。

```bash
bundle=gladterm-1.0.0-alpha.0.dev.8-linux-x86_64
tar -xzf "$bundle.tar.gz" &&
    "./$bundle/scripts/install.sh" &&
    ~/.local/bin/gladterm
```

インストール後、**Ctrl+Shift+T**でシェルを開き、`pwd`と入力します。そのタブを閉じて**実行を続ける**を選びます。**Ctrl+Shift+O**で「セッション」を開き、そのシェルを選択して**Enter**を押すと、同じプロセスに戻れます。

自分のユーザーでインストールしてください。アンインストールや以前の版への復帰に備え、展開したディレクトリは残してください。アーカイブには[プレビュー版の注意事項](alpha-notes.md)、LICENSE、NOTICE.md、SECURITY.md、THIRD-PARTY-LICENSES.txt、[テーマのクレジット](../licenses/theme-licenses.txt)、および`assets/fonts/`内のフォントライセンスが含まれます。インストーラーは`~/.local/lib/gladterm/`または[Dailyのフォルダー](daily.md#what-stays-separate)にもライセンスと第三者に関する告知を配置します。これらの文書にあるソースや開発ガイドへのリンクは、リポジトリ全体を対象としています。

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

## ソースからインストールする

対象は、X11またはWaylandを使用し、VulkanまたはOpenGLドライバーが正常に動作するLinux環境です。リファレンスビルドにはx86-64のUbuntu 26.04.1を使いました。[ビルドに必要なパッケージ](guide/README.md#build-and-install)と[デスクトップ版用のRust 1.100.1](../native-ui/README.md#build-and-run)をインストールしてください。リポジトリのルートから自分のユーザーで次を実行します。

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh
~/.local/bin/gladterm --version
~/.local/bin/gladterm
```

起動時の設定が既定のままなら、初回にシェルが開きます。`pwd`を実行し、ウィンドウ全体を閉じて**実行を続ける**を選びます。元の端末から`~/.local/bin/gladterm`を実行してください。同じシェルが再度開き、先ほどの`pwd`の出力が見えるはずです。保存したレイアウトを変えずに新しいウィンドウを開くには、`~/.local/bin/gladterm open`を実行してください。

通常のインストールは、チェックアウトしたソースから実行した場合とセッションや設定を共有します。作業用の端末と分けたい場合は、代わりに[Dailyの手順](daily.md)に従ってください。通常版を更新してもDailyは変わりません。

## 作業を中断せずにアップグレードする

前の版の展開済みディレクトリ、または動作するチェックアウトとそのビルド済みファイルを残してください。以前のビルドを持っていない場合、問題があればアンインストールして復旧することになります。更新の前に、`${XDG_CONFIG_HOME:-$HOME/.config}`と`${XDG_STATE_HOME:-$HOME/.local/state}`の下に`gladterm`ディレクトリがあれば、自分だけがアクセスできる場所にバックアップしてください。機密データが含まれることがあります。このバックアップで実行中のプロセスは復元できません。

新しいアーカイブは別のディレクトリに展開してください。ソースからの場合は、別のチェックアウトで両方のコンポーネントをビルドします。異なるプレビュー版のビルドに切り替える場合は、まず以前のディレクトリで`./scripts/install.sh --uninstall`を実行し、使われなくなったヘルパーを削除してください。実行中のプログラム、設定、保存済みのレイアウトはそのままです。余分なファイルがあると報告されたら、中身を確認してから先に進んでください。続いて新しいディレクトリで`./scripts/install.sh`を実行します。同じビルドなら、そのまま再インストールできます。すでに開いているウィンドウやデーモンは、読み込み済みのコードで動き続けます。CLIに表示されるのはインストール済みランチャーのバージョンだけです。実行中のセッションをまだ使う場合は、古いウィンドウを開いたままにして、デーモンの切り替えを後回しにしてください。

### デーモンを切り替える

インストール済みの更新版で作業を続けるには、[サービスを再起動](guide/README.md#restart-after-an-update)を使ってください。何が終了するのかが一覧表示され、レイアウトが復元されます。GladTermを削除する場合や古いバージョンに戻す場合は、自分でデーモンを停止してください。

以下の`~/.local/bin/gladterm`は、システムパッケージなら`/usr/bin/gladterm`に、AppImageならそのファイルのパスに置き換えてください。

1. 別の端末から`~/.local/bin/gladterm list --details`を実行してください。対象のセッションをリモートから利用している人がいれば、その人にも確認してください。
2. 作業を保存し、通常の手順でプログラムを終了して、必要な出力をコピーしてください。終了した各セッションを**セッション**から削除します。**セッションを終了すると履歴は破棄され、実行中のプログラムも終了する場合があります**。
3. GladTermのウィンドウを閉じてください。一覧が空になったら`~/.local/bin/gladterm stop`を実行します。残っているセッションがあると報告された場合は、先にその状態を確認してください。
4. 新しいバージョンをインストールしたら、GladTermをもう一度起動してください。削除やロールバックを行う場合は、デーモンを停止したままにします。

## アンインストールまたはロールバックする

動作中のGladTermを削除する前に、[デーモンを停止](#switch-the-daemon)してください。システムパッケージの場合は`sudo apt remove gladterm`、`sudo dnf remove gladterm`、`sudo pacman -R gladterm`のいずれかを実行します。ユーザー設定はホームディレクトリに残ります。古いバージョンに戻すには、その後で[検証済み](#verify-the-download)の旧版パッケージをインストールしてください。AppImageなら、前の版のファイルを起動します。

ユーザー単位でインストールした場合は、**現在の**ビルドのインストールに使った展開済みディレクトリまたはチェックアウトから、アンインストーラーを実行してください。

```bash
./scripts/install.sh --uninstall
```

これにより、インストール済みのアプリ、メニュー項目、アイコンが削除されます。設定、プラグイン、保存済みレイアウトは残ります。インストール先に余分なファイルがあると表示されたら、内容を確認し、残したいファイルを別の場所に移してから先に進んでください。

ロールバックするには、保存しておいた**前の版**のディレクトリから`./scripts/install.sh`を実行してください。新しいビルドに古いファイルを直接上書きすると、古いアンインストーラーが認識しないヘルパーが残ることがあります。新しいバージョンの設定と状態は別に保存してください。`~/.local/bin/gladterm open`を起動し、新しいシェルで動作を確認してください。

**dev.8以前は、新しいバージョンが保存した設定ではウィンドウを開けません**。設定を1つ変える、「ファイル」で別の表示に切り替える、**選択を記憶する**を選ぶだけでも該当します。古いバージョンを開く前に、保存しておいた設定ディレクトリを復元してください。コピーがない場合は、該当ファイルを別の場所に移すと、古いバージョンが既定値で起動します。

```bash
mv ~/.config/gladterm/settings.json ~/.config/gladterm/settings-newer.json
```

**dev.3に戻す場合**：同版のdebとrpmには[ディレクトリのアクセス権の問題](#install-a-system-package)があります。代わりに[dev.3のtar.gzアーカイブ](https://github.com/gladoffice/gladterm/releases/tag/v1.0.0-alpha.0.dev.3)を使ってください。アーカイブを改めて用意する場合は、新しいバージョンを削除する前に検証し、別のディレクトリに展開してください。

```bash
bundle=gladterm-1.0.0-alpha.0.dev.3-linux-x86_64
gh attestation verify "$bundle.tar.gz" \
  --repo gladoffice/gladterm \
  --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
  --source-ref refs/tags/v1.0.0-alpha.0.dev.3 &&
    tar -xzf "$bundle.tar.gz"
```

新しいバージョンを削除したら、一般ユーザーとして`"./$bundle/scripts/install.sh"`を実行してください。

## 既知の制限

- ウィンドウを閉じてもセッションが続くのは、デーモンが動作している間だけです。再起動するとセッションは終了し、サインアウトでも停止する場合があります。対応するエージェントは[会話を再開](agents.md#continuing-after-a-restart)できます。
- デスクトップとホストには一致するビルドを使ってください。ネットワーク接続が途切れた後は、何かを再送する前に、実際の端末の状態を確認してください。前回送った内容がすでにプログラムに届いている可能性があります。
- 使えるエージェント機能はプログラムと起動方法によって異なります。見慣れない入力要求や承認要求は、端末に戻って確認してください。
- [スクリーンリーダー](guide/terminal.md#use-a-screen-reader)は端末のテキストとチャットを読み取れますが、実際のデスクトップでOrcaを使って試した人はまだいません。[リリースチェックリスト](../TODO.md)と[トラブルシューティングガイド](guide/troubleshooting.md)を参照してください。
