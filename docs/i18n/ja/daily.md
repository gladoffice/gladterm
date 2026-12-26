# LinuxでGladTerm Dailyを使う

ふだんの作業には**GladTerm Daily**を使えば、同じアカウントで`./gladterm`をビルドし直したりテストしたりできます。Dailyは自分で選んだビルドのローカルコピーです。再インストールしない限り、更新されません。

## インストールと起動

検証済みの[Linuxプレビューアーカイブ](linux-release.md#install-a-preview-archive)を展開したディレクトリで`./scripts/install.sh --daily`を実行し、続いて`~/.local/bin/gladterm-daily`を実行してください。これでプレビュー版がDailyプロファイルにインストールされます。

ソースからインストールする場合は、2つの部分を同じチェックアウトからビルドします。必要なツールチェーンと依存関係は[デスクトップガイド](../native-ui/README.md)を参照してください。

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh --daily
~/.local/bin/gladterm-daily
```

**GladTerm Daily**を開くと、前回のウィンドウに戻れます。初回は端末が1つ開きます。[起動時の設定](guide/configuration.md#startup)はインストール先ごとに個別に選んでください。ランチャーを右クリックして**New terminal window**を選ぶと、保存済みのレイアウトはそのままで新しいシェルを開けます。`~/.local/bin`が`PATH`に含まれていれば、次のコマンドも使えます。

| 操作 | Daily | 開発用チェックアウト |
|---|---|---|
| 前回のウィンドウを再開 | `gladterm-daily` | `./gladterm` |
| シェルを起動 | `gladterm-daily open` | `./gladterm open` |
| セッションを確認 | `gladterm-daily list` | `./gladterm list` |
| エディターでファイルを開く | `gladterm-daily edit FILE...` | `./gladterm edit FILE...` |
| セッション1に再接続 | `gladterm-daily attach 1` | `./gladterm attach 1` |
| デスクトップウィンドウを探す | `gladterm-daily cli list-windows` | `./gladterm cli list-windows` |

ファイルマネージャーの**Open with**には、**GladTerm Daily**が独立したアプリケーションとして表示されます。これを選ぶと、ファイルはDailyのウィンドウで開きます。

セッション番号はデーモンごとに割り振られます。セッションを閉じる前に、使っているコマンドとセッション一覧を確認してください。通常版の`gladterm`と`./gladterm`は同じ開発用プロファイルを使用します。Dailyを操作する場合は、ヘルプのコマンド例にある`gladterm`を`gladterm-daily`に置き換えてください。

デスクトップでウィンドウを切り替えるときにDailyを見分けやすくするには、Dailyのシェルで`gladterm-daily cli set-window-title "Daily"`を実行してください。

それぞれが使っているビルドを調べるには、`gladterm-daily --version`と`./gladterm --version`の出力を比較してください。Gitのチェックアウトからビルドした場合はコミットが表示されます。コミットしていない変更の有無は表示されません。実行中のサービスがインストール済みのファイルより古いこともあります。

Dailyで既定のローカルシェル（BashまたはZsh）を新しく開き、引数なしで`claude`または`codex`と入力してください。最初はエージェント本来の画面が表示されます。**F6**を押すと同じペインでチャットに切り替わります。もう一度**F6**を押して端末に戻り、通常どおりエージェントを終了すれば、元のシェルで作業を続けられます。チャットを開いたままエージェントが終了すると、入力は一時停止し、下書きはタブに残ります。端末をクリックして続けてください。

**新しいCodex**では整形された応答が表示されるのに、`codex`と入力するとチャットに端末の画面がそのまま表示される場合は、新しい既定のシェルで`type codex`を実行してください。この[シェルショートカット](agents.md#bash-and-zsh-shortcuts)は関数として表示されるのが正常です。アップグレード後も古いサービスが動き続け、ショートカットのないシェルを起動していることがあります。セッションを閉じてもよいときに[サービスを更新して](#update-or-remove)ください。それまでは**新しいCodex**を使えば、独立した管理対象の会話を始められます。

`opencode`と入力すると、[チャットに対応するOpenCodeのTUI](agents.md#opencode-in-chat)が開きます。それ以外の認識済みACPプログラムで独立した会話を新しいタブに開くには、タブを右クリックして**新しいACPの会話**を選んでください。現在のシェルでACPを直接起動する場合は`gladterm-daily inline opencode --acp`を実行します。終了するには、処理が終わり下書きが空の状態で**ACPを終了**を選びます。

Claude CodeとCodexでは、既存のエイリアスと関数が優先されます。対応するCodexのオプションを指定しても、構造化されたチャットを使えます。サブコマンド、その他の引数、パイプ、リダイレクト、明示的な起動コマンドを使うと、自動連携は行われません。Dailyが個人のシェル起動ファイルを書き換えることはなく、すでに開いているシェルの定義も変わりません。エイリアス、CLIの直接利用、手動設定、自動連携の無効化については[BashとZshのショートカット](agents.md#bash-and-zsh-shortcuts)を参照してください。

## 個別に管理されるもの

| Dailyのファイル | 既定の場所 |
|---|---|
| 実行ファイルと補助プログラム | `~/.local/lib/gladterm-daily/` |
| メニュー項目 | `~/.local/share/applications/gladterm-daily.desktop` |
| 設定、キー、ホスト、プラグイン、`startup.lua`、`window.lua` | `~/.config/gladterm-daily/` |
| 前回のウィンドウレイアウト | `~/.local/state/gladterm-daily/last-window.json` |
| 前回の検索入力 | `~/.local/state/gladterm-daily/search.json` |
| セッションとデスクトップの制御ソケット | `$XDG_RUNTIME_DIR/gladterm-daily-<uid>/` |

メニュー項目とアイコンの配置には`XDG_DATA_HOME`が使われます。設定と状態の保存先には、絶対パスで指定した`XDG_CONFIG_HOME`と`XDG_STATE_HOME`が反映されます。`XDG_RUNTIME_DIR`が未設定の場合、ランタイムのベースディレクトリは`/tmp`です。

GladTermは実行ファイルの実体があるディレクトリに基づいてプロファイルを選びます。インストール先ディレクトリの名前は変更しないでください。Dailyは独自の初期設定で起動します。既存の設定を引き継ぐには、信頼できるファイルだけをDailyの設定ディレクトリにコピーしてください。[プラグイン](worker.md)や[自動化](automation.md)には`gladterm-daily`を使ってください。LuaとMCPも同様です。Dailyのシェルからでも、チェックアウトにある`./gladterm`が操作するのは開発用プロファイルです。プロファイルをまたいで自動化する場合は、対象プロファイルのウィンドウ一覧でIDを確認し、`--window ID`でウィンドウを明示的に指定してください。

シェルとプログラムは、ふだんと同じホームディレクトリとXDG環境を使います。どちらのプロファイルもあなたのユーザー権限で実行され、同じプロジェクト、シェル設定、CLIのログイン情報にアクセスできます。明示的な[起動時の上書き設定](startup.md)は、それを継承するデーモンに引き続き適用されます。`--socket`を明示すると、デスクトップのプロファイルとは別にデーモンを選べます。[リモートアクセス](remote.md)には、ホスト上の実際のソケットを使ってください。Dailyのソケットのパスは、そのホストのデーモンと同じ環境で次のコマンドを実行するとわかります。

```bash
printf '%s/gladterm-daily-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
```

一時的にLANで共有する場合は、Dailyで**Ctrl+Shift+H**を押し、[SSHを使わずにペアリングする手順](remote.md#pair-without-ssh)に従ってください。継続的にSSHでアクセスする場合、[モバイル用アプリ](../mobile/README.md)は既定では標準プロファイル用の制限付きコマンドを生成します。スマートフォンとDailyをペアリングするには、そのコマンドの実行ファイルだけをホスト上の`~/.local/bin/gladterm-daily`に変更してください。制限と`mobile`引数、選択した権限は変更しないでください。SSHログイン時のランタイムディレクトリがDailyと同じであることも確認してください。

## 更新または削除する

更新するには、新しいビルドでもう一度Dailyをインストールします。元に戻せるように、以前展開したディレクトリか、以前ビルドしたチェックアウトを残しておいてください。すでに開いているウィンドウとセッションは元のバージョンで動き続けます。デーモンも切り替えるには、作業を終え、不要になったDailyのセッションを閉じて、Dailyのウィンドウを終了します。`gladterm-daily list`で確認してから`gladterm-daily stop`を実行してください。セッションが残っているとデーモンは停止を拒否します。次に`gladterm-daily`を起動すると、インストール済みのビルドが使われます。

削除するには、先にセッションのないデーモンを停止し、`./scripts/install.sh --daily --uninstall`を実行してください。インストールしたファイル、コマンド、メニュー項目、アイコンが削除されます。設定、プラグイン、レイアウト、実行中のプロセスには影響しません。

削除後、以前のバージョンに戻すには、保存しておいた以前のディレクトリから`./scripts/install.sh --daily`を実行してください。バックアップの作成・復元には、上で示したDailyの設定と状態のパスを使います。

自分のセッションに影響を与えず両方のビルドを一緒にテストするには、ビルド後に`native-ui/tests/run.sh native-ui/tests/daily_install.py`を実行してください。テストでは一時的なホームディレクトリと専用のXディスプレイを使います。
