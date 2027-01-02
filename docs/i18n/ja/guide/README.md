# GladTermユーザーガイド

GladTermでは、Linux、macOS、Windowsのいずれかのホスト上で、シェルやプログラムが端末セッション内で動きます。デスクトップウィンドウはそのセッションに接続します。プログラムを動かしたまま、ウィンドウを閉じて後で開き直すことも、[別のコンピューターに切り替える](remote.md)こともできます。

| やりたいこと | 参照先 |
|---|---|
| シェルを開く、ビルドを試す、アップグレードする | [初回起動](#first-launch)・[インストール](#build-and-install)・[更新](#update-or-uninstall)・[開発ビルドを分離する](#isolate-a-development-build) |
| コピー、貼り付け、検索、スクリーンショット撮影、入力メソッドやスクリーンリーダーの使用、画像の表示 | [端末とキーボード](terminal.md)・[画像](terminal.md#show-pictures)・[スクリーンショット](terminal.md#save-a-screenshot)・[スクリーンリーダー](terminal.md#use-a-screen-reader) |
| Markdownを読む、エージェントと作業する | [チャット](terminal.md#chat) |
| ウィンドウを配置する、ペインを分割する、ファイルを編集する | [タブの色付け・複製・開き直し](workspace.md#arrange-tabs-and-panes)・[タブやペインを別のウィンドウに移動](workspace.md#move-work-to-another-window)・[固定したドックを分割](workspace.md#split-a-pinned-dock)・[エディター](workspace.md#edit-a-local-file)・[ファイルマネージャーからファイルを開く](workspace.md#open-files-with-gladterm)・[大きなファイル](large-files.md)・[コードの折りたたみ](editing.md#fold-code-in-the-file-editor)・[検索インデックス](index.md)・[Git](workspace.md#inspect-git-changes) |
| 画像を編集する、音声や動画を再生する、アーカイブを開く | [画像エディター](workspace.md#edit-a-picture)・[音声](workspace.md#play-a-sound-file)・[動画](workspace.md#play-a-video)・[アーカイブ](workspace.md#extract-and-compress-archives)・[Office文書](workspace.md#preview-an-office-document)・[ほかの形式のプレビュー](workspace.md#preview-other-formats) |
| エージェントの状況を追う、実行中のシェルを探す | [セッションと通知](workspace.md#sessions-and-notifications)・[再接続と復元](workspace.md#reattach-and-restore)・[エージェントのステータス](../agents.md#status-of-agents-without-events)・[再起動後にエージェントとの会話を続ける](../agents.md#continuing-after-a-restart) |
| 色、フォント、ショートカット、起動時の動作を変える | [GladTermのカスタマイズ](../customize.md)・[設定](configuration.md)・[アクションリファレンス](../actions.md) |
| アダプターを追加する、新しいセッションの動作を変える | [拡張機能ガイド](../extensions/README.md) |
| シェル、スクリプト、エージェントからウィンドウ、端末、エージェントを操作する | [コマンドラインとLua](../cli.md)・[全コマンド](../commands.md)・[エージェントの権限](../cli.md#permissions-of-agents)・[MCP](../mcp.md)・[WezTermからの移行](../wezterm.md)・[互換性](../compatibility.md) |
| SSHで接続する、スマートフォンから作業状況を確認する | [デスクトップとモバイルから接続する](remote.md) |
| エラーを解決する | [トラブルシューティング](troubleshooting.md) |

## 初回起動

[インストール](#build-and-install)後、デスクトップのランチャーから**GladTerm**を選ぶか、`gladterm`を実行してください。初回は端末が1つ開きます。**新しいペイン**をクリックすると、**ファイル**、**Git**、**セッション**を選べます。起動時から左側にファイルとセッションを表示するには、[起動時の設定](configuration.md#startup)でドックを有効にしてください。2回目以降は、可能であれば[メインウィンドウを復元](workspace.md#restore-a-window)します。新規の状態で始めるには、ランチャーを右クリックして**New terminal window**を選ぶか、`gladterm open`を実行します。

ひととおり試すには、起動スクリプトをカスタマイズしていない通常のシェルでプロジェクトを開いてください。

1. プロジェクトのディレクトリで`gladterm`を実行し、シェルに`pwd`と入力します。`gladterm open`では保存済みのレイアウトが変わらないため、この例ではメインウィンドウを使ってください。
2. 「**+**」にポインターを合わせて**右に分割**を選び、**端末**をクリックすると、隣に2つ目のシェルが開きます。**Ctrl+Shift+Space**でペインを順に切り替えられます。名前でコマンドを探すには**Ctrl+Shift+P**を押してください。
3. 右上の「**×**」をクリックして**実行を続ける**を選びます。最初の端末で`gladterm list --details`を実行してください。どちらのセッションも残っているはずです。
4. `gladterm`を実行すると、2つのシェルが再び横に並んで開きます。シェルを終了するには、そのシェルに`exit`と入力してください。セッションを削除するまでは最後の画面が残ります。

サービスは必要になったときに起動し、`SHELL`や`PATH`を含む起動元の環境を引き継ぎます。`TMUX`や`TERM_PROGRAM`のような別の端末の変数は、セッションには渡りません。こうした変数を意図して設定するには、[`startup.lua`](../startup.md)かシェルの起動ファイルを使ってください。`SHELL`が未設定の場合は`/bin/sh`を使います。Windowsでは[PowerShellを優先します](../windows.md#shells)。セッションを維持するにはサービスが動き続けている必要があります。ログアウトするとユーザーのプロセスが停止することがあり、再起動すると必ず終了します。その後、対応するエージェントは[会話を続ける](../agents.md#continuing-after-a-restart)ことができます。

特定のプログラムを実行するには、`gladterm open -- top`のように`--`の後にコマンドを指定してください。デスクトップウィンドウを開かずシェルを起動する場合は、`gladterm open --detach`を使い、後から「セッション」で接続します。

## ビルドとインストール

公開済みのLinuxビルドを使うには、[ウェブサイトのインストーラー](../linux-release.md#install-with-the-website-script)、[Nix](../linux-release.md#run-or-install-with-nix)、[ディストリビューションのパッケージ](../linux-release.md#install-a-system-package)のいずれかを選んでください。Macでは[macOSでGladTermを使う](../macos.md)の手順で初期プレビュー版をインストールできます。Windows 11向けにも、署名のないインストーラーを使う新しいプレビュー版があります。[WindowsでGladTermを使う](../windows.md)を参照してください。

GladTermのビルドには、X11またはWaylandを使うLinuxデスクトップ、動作するVulkanまたはOpenGLドライバー、[rustup](https://rustup.rs)、Cコンパイラー、pkg-config、Python 3が必要です。動画と一部の音声の再生やHEIC写真の表示に使う[小型版FFmpeg](../../native-ui/README.md#build-and-run)をビルドするには、makeとpip、さらにx64ではnasmもインストールしてください。デスクトップのビルドではPythonを使って翻訳を更新します。繁体字中国語を再生成する場合は、`pipx install OpenCC==1.4.1`で上流版のOpenCCをインストールし、PATHから`opencc`を呼び出せることを確認してください。Ubuntuで一般的に使うビルド用パッケージとフォントには以下のものがあります。

```bash
sudo apt install build-essential nasm pkg-config python3 python3-pip pipx libxkbcommon-dev libxkbcommon-x11-dev \
  libwayland-dev libfontconfig1-dev libfreetype-dev fonts-dejavu-core \
  fonts-noto-core fonts-noto-cjk fonts-noto-color-emoji
```

グラフィックスドライバーは自分のシステムに合わせて選びます。たとえばMesaが対応するハードウェアでは`mesa-vulkan-drivers`を使えます。両方のプロジェクトをリポジトリのルートからビルドしてください。`rust-toolchain.toml`によりリポジトリ全体でRust 1.100.1が選ばれ、必要であれば最初のコマンドでインストールされます。

```bash
rustup toolchain install
cargo build --release --locked
./native-ui/build.sh
./gladterm
```

ビルドディレクトリとは別にコピーを置くには、ふだんのユーザーでインストーラーを実行します。

```bash
./scripts/install.sh
~/.local/bin/gladterm --help
```

インストーラーは`~/.local/lib/gladterm`にコピーを、`~/.local/bin`にランチャーを、`$XDG_DATA_HOME`（通常は`~/.local/share`）の下にデスクトップのメニュー項目とアイコンを配置します。必要に応じてシェルの`PATH`に`~/.local/bin`を追加してください。このガイドで`gladterm`と書いてあるところでは、リポジトリ内の`./gladterm`も使えます。

## 更新とアンインストール

GladTermはインストールに使った方法で更新してください。パッケージごとの詳しい手順は[インストールガイド](../linux-release.md)にあります。

| インストール方法 | 更新方法 |
| --- | --- |
| ウェブサイトのスクリプト | `curl -fsSL https://gladterm.com/install.sh \| sh`をもう一度実行します |
| tar.gzアーカイブ | 新しいアーカイブを展開し、中の`scripts/install.sh`を実行します |
| deb、rpm、Archのパッケージ | 新しいパッケージをダウンロードし、`apt`、`dnf`、`zypper`または`pacman`で[インストールします](../linux-release.md#install-a-system-package) |
| AppImage | [新しいファイルに置き換え](../linux-release.md#run-an-appimage)、実行権限を付けます |
| Nixプロファイル | `nix profile upgrade gladterm`を実行します |
| macOSアプリ | GladTermを終了し、「アプリケーション」フォルダー内のものを置き換えます |
| Homebrew | `brew update && brew upgrade --cask gladterm`を実行します |
| Windowsのインストーラー | [新しいインストーラーを実行します](../windows.md#update) |
| WindowsのZIP | セッションを終了し、すべてのウィンドウを閉じます。GladTermのフォルダーでPowerShellを開いて`.\gladterm.exe stop`を実行し、PowerShellを閉じます。その後、[フォルダーを置き換えます](../windows.md#update) |
| ソースのチェックアウト | 新しいリリースをチェックアウトし、以下の手順に従います |

開いているウィンドウと実行中のサービスは、読み込み済みのバージョンを使い続けます。新しいバージョンを使うには[再起動して](#restart-after-an-update)ください。

### 更新後の再起動

**設定 → バージョン情報と更新**で**ウィンドウを再起動**を選ぶか`gladterm restart window`を実行すると、同じウィンドウを保ったままインストール済みのデスクトップに切り替わります。セッションは実行を続けます。同じプロセスに属するすべてのウィンドウが一緒に再起動します。いずれかのウィンドウに未保存の編集や下書き、ファイル操作などの未完了の処理、別のホストのタブ、プラグインのビューがある場合、GladTermは再起動を拒否して何も変更しません。新しいプログラムが20秒以内に起動しない場合は、元のウィンドウが残ります。`startup.lua`と`window.lua`は再実行されません。

**サービスを再起動**または`gladterm restart service`はローカルのサービスを置き換えます。**すべての端末が終了します**。GladTermはまず、タブがないものも含めたセッションと、各セッションで実行中のプログラムを一覧表示します。確定するまで何も終了しません。確定後はレイアウトが復元され、各シェルは元のフォルダーで起動し直しますが、履歴は復元されません。**前回のレイアウトを復元**と**エージェントの会話を続ける**が有効なら、タブを開いたときに保存済みの[エージェントとの会話が再開します](../agents.md#continuing-after-a-restart)。一覧を確認した後にセッションや別のプログラムが始まった場合、GladTermは何も終了せず、新しい一覧を表示します。ただし、一覧にあるプログラムと同じ名前のプログラムは、再確認なしで終了します。先に作業を保存し、再起動が完了するまでこれらの端末では何も起動しないでください。

- 独自の`--socket`を使うウィンドウなど、ほかのGladTermプロセスはサービスを再起動する前に閉じてください。別のソケットやリモートホストのサービスが再起動されることはありません。
- コマンドから再起動する場合は、エージェントからの呼び出しでも、ウィンドウに[権限の確認](configuration.md#cli-permissions)と同じような質問が表示されます。確認がキーボードフォーカスを奪うことはありません。回答をクリックするか、先に**Ctrl+Alt+G**を押してください。「常に許可」の対象にはなりません。
- 開いているウィンドウがなければ、`gladterm restart service`は一覧と確認用の値を出力します。その一覧のセッションだけを終了するには`--yes VALUE`を追加してください。このコマンドはGladTermの外から実行します。
- 再起動が途中で止まると、新しいウィンドウに理由とレイアウトファイルの名前が表示されます。開ききれなかったものを開くには`gladterm layout restore --file FILE`を実行してください。
- NixとAppImageではバージョンごとに別のフォルダーを使うため、今のコピーから新しいバージョンとして再起動することはできません。GladTermは再起動を拒否し、その理由を表示します。ウィンドウを閉じ、新しいバージョンを開いてください。そちらの「バージョン情報」でサービスが古いと表示されたら、そのウィンドウからサービスを再起動します。それまではセッションは動き続けます。
- サービスがすでにインストール済みのバージョンなら、再起動してもバージョンは変わらないことが確認画面に表示されます。
- Windowsでは、先にインストーラーで新しいプログラムを配置してください。ZIP版を実行中に置き換えることはできません。[更新](../windows.md#update)を参照してください。

実行中のサービスとインストール済みのサービスが異なる場合は、「バージョン情報」に表示されます。以前のバージョンのサービスも同じ方法で再起動できます。

### 更新の通知

GladTermは起動から約5秒後、その後は1日1回、GitHubに最新のリリースを問い合わせます。新しいバージョンがあればタイトルバーの右側にアイコンが表示されます。クリックするとリリースノートや現在のインストール方法に合った更新手順を確認でき、ブラウザーでリリースページを開けます。**このバージョンを無視**を選ぶと、さらに新しいリリースが出るまでアイコンは表示されません。GladTermが更新をダウンロードしたりインストールしたりすることはありません。

自動確認を停止するには**設定 → バージョン情報と更新**の**アップデートを確認**をオフにします。同じページの**今すぐ確認**と**アップデートを確認**コマンドは、自動確認がオフでも使えます。自動確認に失敗しても通知は出ず、翌日まで待ちます。

確認時には、公開されている[最新リリース](https://api.github.com/repos/gladoffice/gladterm/releases/latest)を取得するため、`api.github.com`へのHTTPSリクエストが1件だけ送られます。ヘッダーは`Host`、`Accept: */*`、`User-Agent: GladTerm`だけで、識別子、アカウント、インストール済みのバージョンは含まれません。他のリクエストと同様に、GitHubにはあなたのIPアドレスが見えます。`HTTPS_PROXY`、`ALL_PROXY`、`NO_PROXY`の指定が反映されます。GladTermは最終確認時刻、最新リリース、無視したバージョンを状態フォルダー（通常は`~/.local/state/gladterm`）の`update.json`に保存します。これにより、ほかのウィンドウや次回起動時に同じ問い合わせを繰り返さずに済みます。

### ソースのチェックアウトを更新する

1. 両方のプロジェクトをビルドします。プレビュー版のバージョンを変更する場合は[アップグレードガイド](../linux-release.md#upgrade-without-interrupting-work)を参照してください。同じビルドを再インストールするには、`./scripts/install.sh`をもう一度実行します。開いているウィンドウと実行中のサービスは読み込み済みのバージョンを使い続けます。
2. 新しいビルドに切り替えるには、[ウィンドウとサービスを再起動](#restart-after-an-update)してください。手動でサービスを停止するには、まず`gladterm list --details`で確認します。削除する各セッションで作業を終え、ローカルの下書きを保存してください。**コマンド`gladterm close ID`でセッションを削除すると、そこで実行中のプログラムも終了する場合があります**。`ID`には現在のサービスの一覧にある番号を指定し、終了済みのセッションも削除します。
3. 一覧が空になったら、`gladterm stop`を実行します。次に`gladterm open`を実行すると、更新後のローカルサービスが起動します。必要なセッションが残っているうちは、この手順を後回しにできます。

### アンインストール

チェックアウト内で`./scripts/install.sh --uninstall`を実行してください。実行中のプロセス、設定、プラグイン、保存済みのウィンドウ状態はそのまま残ります。

## 開発ビルドを分離する

インストール済みのランチャーとチェックアウトは、通常、同じローカルサービスを使います。作業中のセッションに影響を与えず別のサービスを試すには、専用のソケットを使ってください。1つ目の端末でチェックアウトに移動し、次のコマンドを実行して、そのまま動かしておきます。

```bash
dev=$(mktemp -d)
printf '%s\n' "$dev"
./gladterm --socket "$dev/control" serve
```

2つ目の端末で同じチェックアウトに移動し、表示されたディレクトリに置き換えます。このテストの**すべてのコマンド**の先頭に`--socket`を指定してください。

```bash
dev=/tmp/REPLACE_WITH_PRINTED_DIRECTORY
./gladterm --socket "$dev/control" open --cd "$PWD" --workspace Dev
./gladterm --socket "$dev/control" list --details
```

ソケットを明示して接続するには、サービスがすでに起動している必要があります。このモードでは、ローカル専用のエージェントランチャーのデスクトップショートカットを使えません。設定、起動スクリプト、保存済みのレイアウトも分離するには、サービスとウィンドウを起動する前に**両方の端末**で`XDG_CONFIG_HOME`と`XDG_STATE_HOME`にそれぞれ新しいディレクトリの絶対パスを設定してください。シェルは引き続きあなたのアカウントと個人のファイルを使います。テスト後はテスト用セッションの作業を終了し、最初の端末で**Ctrl+C**を押してフォアグラウンドのテスト用サービスを停止してください。
