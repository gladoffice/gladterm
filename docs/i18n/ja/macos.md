# macOSでGladTermを使う

macOS版GladTermはAppleの署名のない初期プレビュー版です。1.0.0-alpha.0.dev.8より後の[リリース](https://github.com/gladoffice/gladterm/releases)には、CPU別のディスクイメージが含まれます。

GladTermには、IntelまたはAppleシリコンを搭載したMacとmacOS 11以降が必要です。自動テストはmacOS 15を搭載したGitHubのMacのみで実行しています。パッケージは両方のCPUで、ソースコードはIntelでテストしています。テストには本物のCodex、Claude Code、ACPエージェントの代わりに代役のプログラムを使っています。手動での確認例は、macOS 11のIntel MacBook Proで1人がGladTermを開き、動作を確認したものです。macOS 12～14は未テストです。Appleシリコン版はまだ誰も手動で試していません。

## インストール

[Homebrew](https://brew.sh)なら、次のコマンド1つでCPUに合うアプリケーションと`gladterm`コマンドをインストールできます。その後、[初回の起動を許可](#open-an-application-that-is-not-notarized)してください。

```bash
brew install --cask gladoffice/tap/gladterm
```

以前にディスクイメージからGladTermをインストールした場合は、先にアプリケーションをゴミ箱に移し、自分で`/usr/local/bin/gladterm`に作成したリンクを削除してください。設定は残ります。

Homebrewを使わない場合は、ディスクイメージからインストールします。

1. `uname -m`を実行します。Intelの場合は`x86_64`のイメージ、出力が`arm64`の場合は`aarch64`のイメージを選んでください。
2. チェックサムを照合します。両方のファイルをカレントディレクトリに置いてください。

   ```bash
   shasum -a 256 -c gladterm-*-macos-*.dmg.sha256
   ```

   [GitHub CLI](https://cli.github.com/)を使って、GladTermのリリースワークフローでビルドされたイメージかどうかも確認できます。

   ```bash
   gh attestation verify gladterm-*-macos-*.dmg --repo gladoffice/gladterm \
     --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
     --source-ref refs/tags/vVERSION
   ```

3. イメージを開き、**GladTerm**を**アプリケーション**フォルダーにドラッグしてください。イメージの中やダウンロード先に置いたままでは、サービスは起動しません。
4. コマンドラインから使うには、アプリケーション内の実行ファイルへのリンクを作成します。Appleシリコンの場合は`/usr/local/bin`がまだ存在しないことがあります。

   ```bash
   sudo mkdir -p /usr/local/bin
   sudo ln -s /Applications/GladTerm.app/Contents/MacOS/gladterm /usr/local/bin/gladterm
   gladterm --version
   ```

Finderでは、プレーンテキストとフォルダーの**このアプリケーションで開く**メニューにGladTermが表示されます。それ以外は「**その他…**」から選べます。自分で[既定のアプリケーションに設定](guide/workspace.md#open-files-with-gladterm)しない限り、どの項目の既定にもなりません。ファイルを開いてGladTermが起動した場合は、Dock内のアイコンをクリックするか**Command+N**を押すと、保存済みのレイアウトでいつものウィンドウが開きます。

### 公証されていないアプリケーションを開く

GladTermにはまだApple Developerアカウントがありません。アプリケーションにはアドホック署名が付いています。破損は検出できますが、開発者の本人確認には使えない署名です。このため、ダウンロードしたGladTermの初回起動はmacOSにブロックされます。

1. GladTermを一度開きます。警告が出たら、**ゴミ箱に移す**ではなく**完了**を選んでください。
2. **システム設定→プライバシーとセキュリティ**を開き、**セキュリティ**までスクロールして、GladTermの横にある**このまま開く**を選びます。
3. パスワードを入力して確定します。

この操作は、ファイルのチェックサムがGladTerm自身のワークフローで公開された値と一致することを確認してから行ってください。Homebrewはこの照合を自動で行いますが、インストール後には同じ3つの手順が必要です。端末で`xattr -d -r com.apple.quarantine /Applications/GladTerm.app`を実行した場合も同じ効果があります。

アドホック署名はビルドごとに変わります。更新後、フォルダーやマイク、ほかのアプリケーションへのアクセスを許可するようmacOSから再び求められることがあります。

## キーボード

CommandキーはGladTermが使い、Controlキーは端末内のプログラムに渡します。Optionキーは文字の入力に使うか、プログラムのAltキーとして働きます。次の表にないショートカットについては、[デスクトップのアクション](actions.md)やほかのガイドでCtrlと書かれている箇所をCommandに読み替えてください。独自のショートカットを設定した場合はそちらが優先されます。

ウィンドウ内では、Macのメニューと同じ記号（⌃はControl、⌥はOption、⇧はShift、⌘はCommand）を使います。この表のCmd+Shift+Pは⇧⌘Pと表示されます。

| 操作 | キー |
| --- | --- |
| 新しいウィンドウ | Cmd+N |
| 新しいタブ、ペインを閉じる | Cmd+T、Cmd+W。またはCmd+Shift+T、Cmd+Shift+W |
| 次のタブ、前のタブ | Ctrl+Tab、Ctrl+Shift+Tab。またはCmd+Shift+]、Cmd+Shift+[ |
| 1～9番目のタブに移動 | Cmd+1…9またはCmd+Option+1…9 |
| 右に分割、下に分割 | Cmd+D、Cmd+Shift+D |
| 次のペイン、前のペイン | 次はCmd+Shift+SpaceまたはCmd+]、前はCmd+[ |
| 指定方向のペインにフォーカス | Cmd+Option+arrow（矢印キー） |
| ペインを拡大 | Cmd+Shift+Enter |
| コピー、貼り付け | Cmd+C、Cmd+V。またはCmd+Shift+C、Cmd+Shift+V |
| エディターで折りたたむ、展開 | Cmd+Option+[、Cmd+Option+] |
| 端末、チャット、エディター内で検索 | Cmd+F |
| 次の一致箇所 | Cmd+GまたはF3。Shift+F3で前の一致箇所へ |
| スクロール履歴を消去 | 端末でCmd+K |
| 先頭、末尾にスクロール | Cmd+Home、Cmd+End |
| 前のプロンプト、次のプロンプト | Cmd+Shift+Up、Cmd+Shift+Down |
| チャットと端末の切り替え | Cmd+LまたはF6 |
| ファイルを検索、AIの会話を検索 | Cmd+Shift+F、Cmd+Shift+Y |
| 新しいCodex | Cmd+Shift+I |
| コマンドパレット、ヘルプ | Cmd+Shift+P、Cmd+? |
| 設定 | Cmd+, |
| 最小化、フルスクリーン | Cmd+M、Ctrl+Cmd+F |
| 非表示、終了 | Cmd+H、Cmd+Q |
| **エディター** | |
| 置換、すべて置換 | Cmd+Option+F、Cmd+Option+Enter |
| 指定行へ移動 | Ctrl+G |
| 次に一致する箇所を選択、一致する箇所をすべて選択 | Cmd+D、Cmd+Shift+L |
| カーソルを追加 | Option+click（クリック） |
| **ファイル** | |
| 新しいファイル、新しいフォルダー | Cmd+Option+N、Cmd+Shift+N |
| ドットで始まる名前を表示／非表示 | Cmd+Shift+. |
| 複製、プロパティ | Cmd+D、Option+Enter |
| ゴミ箱に移す | Cmd+BackspaceまたはDelete |
| 戻る、進む、親フォルダーへ | Cmd+[、Cmd+]、Cmd+Up |
| パスをコピー、相対パスをコピー、名前をコピー | Cmd+Shift+C、Cmd+Option+Shift+C、Cmd+Option+C |
| **パネル、検索、設定** | |
| 現在のビューのオプションを選ぶ | Cmd+Optionと該当の英字または数字。ほかのガイドではAltと表記 |
| 検索対象の隠しファイル、関連する会話 | Cmd+Option+Y |
| インデックスを削除 | Cmd+Option+Backspace |
| ファイルまたはエディターのメニュー | Cmd+Option+O |
| 設定ページ | Cmd+数字 |

ファイルの「**移動先…**」にはMacでのキー割り当てがありません。Cmd+Mはウィンドウの最小化に使うためです。キーの動作はキーボードフォーカスがあるビューによって決まります。たとえばCmd+Dは、エディターでは次の一致箇所を選択し、ファイルでは項目を複製します。

テキスト欄とエディターでの操作は次のとおりです。

| キー | 操作 |
| --- | --- |
| Option+Left, Option+Right | 単語単位で移動 |
| Cmd+Left, Cmd+Right | 行の先頭、末尾に移動 |
| Cmd+Up, Cmd+Down | テキストの先頭、末尾に移動 |
| Option+Backspace, Option+Delete | 1単語削除 |
| Cmd+Backspace | 行頭まで削除 |

移動しながら選択するにはShiftを加えてください。端末では、Option+LeftとOption+RightはそれぞれEsc bとEsc f、Cmd+LeftとCmd+RightはCtrl+AとCtrl+E、Cmd+BackspaceはCtrl+Uを送ります。Kittyキーボードプロトコルを有効にしたプログラムには、Optionと矢印キーの組み合わせがそのまま渡され、Commandを使うキー操作は渡されません。

マウス操作では、Cmd+click（クリック）はリンクを開くか選択範囲に追加し、Shift+clickは選択範囲を広げます。Cmdとホイールの組み合わせで画像や「ファイル」のアイコンを拡大・縮小できます。Ctrl+clickは右クリックになります。プログラムがマウスを使っている間も、Shift+drag（ドラッグ）でテキストを選択できます。

- USおよびABCキーボード配列では、端末内でOptionがAltとして機能します。ほかの配列では`@`や`[`などの文字を入力します。
- US配列では、Option+Eのほか、Optionを押しながらI、N、Uまたはバッククォートキーを押すと、アクセント記号の入力が始まります。
- Cmd+[とCmd+]を使うには、Optionを押さなくても角括弧を入力できる配列が必要です。フランス語キーボードで数字を入力するには、Shiftを押したままにしてください。
- 文字キーを押し続けると、その文字が繰り返し入力されます。

## ファイルの保存場所

| ファイル | 場所 |
| --- | --- |
| 設定、キー、プラグイン、`startup.lua` | `~/.config/gladterm/`または`$XDG_CONFIG_HOME/gladterm/` |
| ウィンドウレイアウト、保存済みのエージェントとの会話の本文を含む検索インデックス、更新チェック | `~/.local/state/gladterm/`または`$XDG_STATE_HOME/gladterm/` |
| 制御ソケットとチャットイベント | `getconf DARWIN_USER_DIR`の出力するディレクトリ内の`gladterm-<uid>/` |

`XDG_RUNTIME_DIR`が絶対パスで指定されていれば、最後の行のディレクトリはそのパスに置き換わります。macOSのソケットパスは103バイトまでなので、短いパスにしてください。ソケットの隣にある`.lock`ファイルは、そのソケットの所有プロセスがまだ動作中であることを示します。

新しいシェルは、macOSの「ターミナル」と同じ起動ファイルを読み込みます。ZshとFishはログインシェルで、Zshは`~/.zprofile`も読み込みます。Bashはログインシェルではないため、`shopt login_shell`はオフで、`~/.bash_logout`は実行されません。それでも`/etc/profile`に加え、`~/.bash_profile`、`~/.bash_login`、`~/.profile`のうち最初に見つかったファイルを読み込み、`~/.bashrc`は読み込みません。Finderから起動した場合のようにロケールが設定されていなければ、サービスは`LC_CTYPE=UTF-8`を使います。GladTermは`PATH`、ホームディレクトリ、`/opt/homebrew/bin`、`/usr/local/bin`からエージェントを探します。

## 更新とアンインストール

まずセッションを終了してサービスを停止してください。アプリケーションを置き換えるだけでは、実行中のサービスは変わりません。すでに置き換えた場合は[ウィンドウとサービスを再起動](guide/README.md#restart-after-an-update)してください。

```bash
gladterm list
gladterm stop
```

更新するには、GladTermを終了して**アプリケーション**フォルダー内のアプリケーションを置き換えてください。GladTermを開いたままだとFinderは置き換えを拒否します。Homebrewの場合は`brew update && brew upgrade --cask gladterm`を実行してください。新しいバージョンを開くかどうか、macOSから改めて確認されます。アンインストールするには、GladTermをゴミ箱に移して`/usr/local/bin`のリンクを削除してください。設定と保存済みの状態は、自分で削除するまで残ります。

```bash
sudo rm /usr/local/bin/gladterm
rm -r ~/.config/gladterm ~/.local/state/gladterm
rm -f ~/Library/Preferences/dev.gladterm.desktop.plist
```

Homebrewの場合は、代わりに`brew uninstall --cask gladterm`を実行してください。設定と保存済みの状態も削除するには`--zap`を追加します。

## 制限事項

- GTKクライアントにはLinuxが必要です。
- macOSに付属するBash 3.2は「ファイル」から求められたときにフォルダーを移動しますが、プロンプトには次にEnterを押すまで元の名前が表示されます。Bashの補完にはBash 4以降が必要です。Zshにはこの問題はありません。
- 行単位で入力を読み取るプログラムが受け取れるのは1行あたり最大1023バイトです。これより長い貼り付けはmacOSに途中で切り詰めさせず、GladTermが拒否します。
- シェルが終了すると、macOSはそのシェルのバックグラウンドプログラムを端末から切り離します。プログラムは実行を続けますが、それ以降の出力は失われます。
- 新しいセッションにはlibghosttyエンジンが使われます。まだmacOSで実際に使った人はおらず、libghosttyの開発者がテストしているのもmacOS 14以降だけです。**設定 → 端末 → 端末エンジン**ではAlacrittyも選べます。
- スクロールスクリーンショットとプライマリ選択は利用できないため、メニューにも表示されません。
- `gladterm screenshot`で端末を撮影できるほか、自分で範囲を選択して画面を撮影できます。ウィンドウ、タブ、ビューの撮影と`gladterm screenshot color`にはLinuxが必要です。
- macOSは、デスクトップの外で起動したものからはログインキーチェーンを使わせません。SSH経由のコマンドでサービスを起動した場合、そのすべての端末で動くプログラムがサインアウト状態に見えることがあります。後でMac上で開いたウィンドウでも同じです。コマンドとウィンドウがそのことを知らせます。セッションを終了できるようになったら、**設定→バージョン情報と更新**で**サービスを再起動**を選んでください。
- 「ファイル」ではGNOMEのSFTPフォルダーを開けません。代わりにSSHファイルシステムをマウントしてください。
- macOSはシステム付属プログラムの環境を公開しません。`/bin/zsh`でフォルダーを移動するときは、代わりに`cd`コマンドが表示され、実行前に内容を確認できます。
- Linuxと同じく、PDFのプレビューにはPopplerが必要です。たとえばHomebrewから入手できます。Office文書をプレビューするには、さらに**アプリケーション**フォルダーにLibreOfficeが必要です。
- 終了時には、未保存の文書や下書きがあれば確認を求められます。この確認でログアウトや再起動も中断されます。ファイル操作の実行中も同様です。確認を終えてから改めて操作してください。
- 画像に追加するテキストの中国語・日本語・韓国語には、既定で同梱のSource Han Sansが使われます。最近のmacOSのPingFangのように、CoreTextでしか描画できないフォントはフォントメニューに表示されません。
