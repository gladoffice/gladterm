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
     --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml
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

新しいシェルは、macOSの「ターミナル」と同様にログインシェルとして起動します。Zshは`~/.zprofile`も読み込みます。Bashは`/etc/profile`に加え、`~/.bash_profile`、`~/.bash_login`、`~/.profile`のうち最初に見つかったファイルを読み込み、`~/.bashrc`は読み込みません。Finderから起動した場合のようにロケールが設定されていなければ、サービスは`LC_CTYPE=UTF-8`を使います。GladTermは`PATH`、ホームディレクトリ、`/opt/homebrew/bin`、`/usr/local/bin`からエージェントを探します。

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
```

Homebrewの場合は、代わりに`brew uninstall --cask gladterm`を実行してください。設定と保存済みの状態も削除するには`--zap`を追加します。

## 制限事項

- GTKクライアントとDailyプロファイルにはLinuxが必要です。
- macOSに付属するBash 3.2は「ファイル」から求められたときにフォルダーを移動しますが、プロンプトには次にEnterを押すまで元の名前が表示されます。Bashの補完にはBash 4以降が必要です。Zshにはこの問題はありません。
- 行単位で入力を読み取るプログラムが受け取れるのは1行あたり最大1023バイトです。これより長い貼り付けはmacOSに途中で切り詰めさせず、GladTermが拒否します。
- シェルが終了すると、macOSはそのシェルのバックグラウンドプログラムを端末から切り離します。プログラムは実行を続けますが、それ以降の出力は失われます。
- 新しいセッションにはlibghosttyエンジンが使われます。まだmacOSで実際に使った人はおらず、libghosttyの開発者がテストしているのもmacOS 14以降だけです。**設定 → 端末 → 端末エンジン**ではAlacrittyも選べます。
- スクロールスクリーンショットとプライマリ選択は利用できないため、メニューにも表示されません。
- `gladterm screenshot`で端末を撮影できるほか、自分で範囲を選択して画面を撮影できます。ウィンドウ、タブ、ビューの撮影と`gladterm screenshot color`にはLinuxが必要です。
- 「ファイル」ではGNOMEのSFTPフォルダーを開けません。代わりにSSHファイルシステムをマウントしてください。
- macOSはシステム付属プログラムの環境を公開しません。`/bin/zsh`でフォルダーを移動するときは、代わりに`cd`コマンドが表示され、実行前に内容を確認できます。
- Linuxと同じく、PDFのプレビューにはPopplerが必要です。たとえばHomebrewから入手できます。Office文書をプレビューするには、さらに**アプリケーション**フォルダーにLibreOfficeが必要です。
- 終了時には、未保存の文書や下書きがあれば確認を求められます。この確認でログアウトや再起動も中断されるため、確認を終えてから改めて操作してください。
- 画像に追加するテキストの中国語・日本語・韓国語には、既定で同梱のSource Han Sansが使われます。最近のmacOSのPingFangのように、CoreTextでしか描画できないフォントはフォントメニューに表示されません。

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
