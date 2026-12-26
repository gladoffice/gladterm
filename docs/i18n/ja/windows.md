# Windows版GladTerm

Windows版GladTermは、新しく公開された署名のないプレビュー版です。1.0.0-alpha.0.dev.8より後の[リリース](https://github.com/gladoffice/gladterm/releases)には、x64用とARM64用それぞれにインストーラーとポータブルZIPがあります。実機ではまだほとんど試されていないため、別の端末も使えるようにしておいてください。

GladTermはWindows 11向けに作られています。Windows 10バージョン1809以降でもインストーラーは実行できますが、動作未確認です。サービス、ウィンドウ、パッケージの自動テストは、x64ではGitHubのWindows Server上で、ARM64ではWindows 11上で行っており、どちらもグラフィックスカードはありません。サービスのテストではPowerShell、cmd、Git Bashは実物を使い、Codex、Claude Code、ACPエージェントにはテスト用の代替プログラムを使っています。

## パッケージを選ぶ

| ファイル | 用途 |
| --- | --- |
| `gladterm-VERSION-windows-CPU-setup.exe` | インストーラー |
| `gladterm-VERSION-windows-CPU.zip` | インストールせずに使えるポータブルフォルダー |

IntelまたはAMDのx64プロセッサーには`x86_64`を、SnapdragonなどのARM64には`aarch64`を選びます。自分のPCの種類は**設定→システム→バージョン情報**の**システムの種類**で確認できます。どちらのパッケージにも管理者権限やVisual C++ランタイムは必要ありません。

ダウンロードしたファイルのチェックサムを、同じ場所にある`.sha256`ファイルの値と比較してください。

```powershell
Get-FileHash .\gladterm-*-setup.exe
```

[GitHub CLI](https://cli.github.com/)を使えば、そのファイルがGladTermのリリース用ワークフローでビルドされたことも確認できます。正確なファイル名を指定してください。

```powershell
gh attestation verify gladterm-VERSION-windows-x86_64-setup.exe --repo gladoffice/gladterm --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml
```

## 署名のないインストーラーを開く

GladTermにはまだコード署名証明書がありません。そのため、ブラウザーからダウンロードしたインストーラーを起動すると、Microsoft Defender SmartScreenがインストーラーの起動を一旦止め、**WindowsによってPCが保護されました**と表示します。発行元は不明と表示されます。

1. まずチェックサムを比較してください。
2. **詳細情報**を選び、**実行**を選びます。

SmartScreenは署名のないファイルのダウンロード回数をファイルごとに数えるので、バージョンが変わるたびに警告が表示されます。組織によっては**実行**を選べない場合があります。Windows 11の**スマートアプリコントロール**により、例外を認めずに署名のないプログラムがブロックされることがあります。無効にするとコンピューター全体に影響するため、GladTermのためだけに無効にしないでください。

ZIPの場合は、ダウンロードしたファイルの**プロパティ**を開き、**許可する**を選んでから展開してください。そうしないと、ZIPに含まれるプログラムごとにWindowsが警告する場合があります。PowerShellでは`Unblock-File`が同じ働きをします。

## インストールする

インストーラーは英語と中国語に対応しています。GladTermを自分のアカウントの`%LOCALAPPDATA%\Programs\GladTerm`にコピーし、スタートメニューに**GladTerm**を追加します。次の2つのオプションがあります。

- **Add the gladterm command to PATH**（gladtermコマンドをPATHに追加）は選択済みです。完了後は新しい端末を開いてください。
- **Add "Open in GladTerm" to the menu of folders**（フォルダーのメニューに「GladTermで開く」を追加）は選択されていません。Windows 11では、項目は**その他のオプションを確認**の中に表示されます。

エクスプローラーの**プログラムから開く**では、インストール済みのGladTermをどのファイルにも使用できます。[自分で選ばない](guide/workspace.md#open-files-with-gladterm)限り、どのファイル形式の既定アプリにもなりません。アンインストールすると、この項目も削除されます。

ZIPを使う場合は、書き込み可能な場所にフォルダーを展開し、`gladterm-start.exe`を開きます。`gladterm.exe`はコマンドライン用です。ポータブル版もインストール版と同じ設定とセッションを使います。**プログラムから開く**には自動登録されませんが、自分で`gladterm-start.exe`を選べます。

## 更新する

以前のバージョンが入っている状態で、新しいインストーラーを実行してください。セッションのサービスが実行中の場合は、何をするか確認が表示されます。

- 既定は**Keep all sessions running**（すべてのセッションの実行を続ける）です。インストーラーは使用中のプログラムを`.exe.old-1`に改名して退避し、元の場所に新しいプログラムを配置します。実行中のセッションと開いているウィンドウは以前のバージョンのままです。切り替えるには[ウィンドウとサービスを再起動](guide/README.md#restart-after-an-update)してください。古いファイルは次回の更新で削除されます。
- **End all sessions**（すべてのセッションを終了）は、セッション内のプログラムも終了します。終了できないセッションがある場合、ファイルは一切変更されません。
- **Cancel**（キャンセル）では何も変更しません。

インストーラーは、それより新しいバージョンを置き換える場合に確認を求めます。サイレントインストールでは、確認せずに置き換えます。

セッションを終了する場合は、インストーラーをGladTermの外から実行してください。GladTerm内で実行すると、インストーラー自身も終了してしまいます。

ZIPから更新するには、セッションを終了し、`gladterm stop`を実行してからウィンドウを閉じ、フォルダーを入れ替えてください。Windowsでは実行中のプログラムを置き換えられないため、ポータブル版は再起動するだけでは更新されません。

## アンインストールする

**設定→アプリ→インストールされているアプリ**を使ってください。実行中のセッションがあれば、アンインストーラーは終了する前に確認します。開いているウィンドウをすべて閉じるまで待機し、その後、設定と履歴も削除するか確認します。既定の**No**（いいえ）を選ぶと、`%APPDATA%\gladterm`と`%LOCALAPPDATA%\gladterm`に設定と履歴が残ります。自分でプログラムのフォルダーに追加したファイルは、どちらを選んでも残ります。

ポータブル版にはアンインストーラーがありません。サービスを停止してから、フォルダーを削除してください。

## 管理者権限

GladTermは管理者としては実行できません。設定、プラグイン、環境は自分のアカウントに属し、そのアカウントのすべてのプログラムが変更できます。**管理者として実行**を選んだ場合や昇格した端末から起動した場合は、ウィンドウ、サービス、そして`--version`以外のすべての`gladterm`コマンドがメッセージを表示して終了します。代わりにスタートメニューからGladTermを開くか、ZIPの`gladterm-start.exe`をダブルクリックしてください。

管理者権限が必要なコマンドには、タブ内で`sudo`を使ってください。Windows 11バージョン24H2以降で利用できます。Windowsのシステム設定（**Settings → System → Advanced**）にある**Enable sudo**をオンにし、既定の**In a new window**（新しいウィンドウで実行）か、出力をタブで確認できる**Input closed**（入力を閉じる）を選んでください。**Inline**は避けてください。タブに入力できる同じアカウントのプログラムが、昇格したコマンドにも入力できてしまうためです。

```powershell
sudo netstat -ab
```

`sudo`を使わない場合は、別のウィンドウでPowerShellを管理者として開いてください。

```powershell
Start-Process powershell -Verb RunAs
```

SSHなどでネットワーク経由でサインインした管理者には、確認画面なしで最初からこの権限が付与されることがあります。その場合もGladTermは起動を拒否します。管理者権限のないアカウントでサインインしてください。

ユーザーアカウント制御がオフ（`EnableLUA`が0）の場合、または組み込みのAdministratorアカウントを管理者承認モード（`FilterAdministratorToken`）なしで使う場合は、GladTermは通常どおり動作します。そのアカウントのすべてのプログラムが同じ権限を持ち、権限を分離する必要がないためです。GladTermはこの状態を、Windowsと、管理者だけが変更できるコンピューターの設定から読み取ります。オプションや環境変数でこの判定を変えることはできません。

インストーラーを管理者として起動した場合、最後にGladTermを開くオプションは表示されません。セッションを終了することもできません。アンインストーラーも同様です。この状態でセッションの終了が必要になると、どちらも何も変更せず、通常の権限で起動し直すように案内します。

## ウィンドウを開かずにインストールする

インストーラーは[Inno Setup](https://jrsoftware.org/ishelp/topic_setupcmdline.htm)で作成されており、そのオプションを指定できます。スクリプトでは、次のオプションが便利です。

| オプション | 動作 |
| --- | --- |
| `/VERYSILENT /SUPPRESSMSGBOXES` | 質問を表示しません。セッションは実行を続けます |
| `/SESSIONS=end` | すべてのセッションを終了します。[管理者として実行](#administrator-rights)した場合、サービスの実行中は何も変更せず、コード7で終了します |
| `/SESSIONS=cancel` | サービスの実行中は何も変更せず、コード7で終了します |
| `/MERGETASKS=folder` | フォルダーのメニューに項目を追加します。`!folder`はその項目を削除し、`!path`はPATHを変更しません |
| `/DIR="D:\GladTerm"` | 別のフォルダーにインストールします |
| `/LOG="setup.log"` | ログを出力します |

アンインストーラー`unins000.exe`では`/VERYSILENT /SUPPRESSMSGBOXES`を指定できます。ウィンドウを表示しない場合、自動的にセッションを終了することはありません。GladTermが実行中であれば、何も変更せずエラーで終了します。セッションを終了するには`/SESSIONS=end`を追加してください。それでもウィンドウが開いている間は処理できません。`/DELETEDATA`を指定すると設定と履歴も削除します。

更新時には、以前のフォルダーとオプションを引き継ぎます。

## デスクトップ

ウィンドウの移動、サイズ変更、配置はWindowsが行います。Windows 11では、最大化ボタンにポインターを合わせるとレイアウトを選べます。ショートカットはLinuxと同じです。AltGrでは文字を入力でき、Ctrl+Altとほかのキーの組み合わせはショートカットとして機能します。

エディターと「ファイル」は、Windowsで次のように動作します。

- 「ファイル」で削除すると、ごみ箱に移動します。ほとんどのUSBメモリやネットワークフォルダーなど、ごみ箱がないドライブでは、削除を拒否して何も変更しません。
- `CON`や末尾がピリオドの名前など、Windowsで予約されている名前やWindowsが書き換える名前は使えません。すでにそのような名前が付いているファイルや、非常に長いパスにある既存のファイルは扱えます。
- 保存しても、ファイルのアクセス許可、属性、他のデータストリームは保持されます。別のプログラムがファイルを開いたままで保存できない場合、保存は失敗し、下書きが残ります。
- ネットワークフォルダーや、クラウドドライブからまだダウンロードされていないファイルでは、サムネイルや詳細情報を自動取得しません。
- Windowsにはモード、所有者、グループというUnix形式の項目がないため、「ファイル」ではこれらを表示しません。
- Windowsは一般権限のプログラムから管理者として実行中のプログラムにファイルをドロップすることを許可しません。GladTermも例外ではありません。
- 応答しないプログラムの上にファイルをドラッグすると、そのプログラムが応答するか終了するまでGladTermも止まる場合があります。Windowsが応答を待つためです。

次のコマンドには対応していません。メニューやコマンドパレットにも表示されません。

- 指定した範囲のスクリーンショットと「スクロールスクリーンショット」。Win+Shift+Sを押して画像を貼り付けてください。`gladterm screenshot pane`と`window`は使えます。
- デスクトップのカラーピッカーとプライマリ選択。
- 新しいペインの`--env`。変数はシェルで設定してください。

リモートホストへの接続にはWindowsのOpenSSHクライアントを使います。プライベートソケットへの転送ができないため、トンネルはこのコンピューターからしか到達できないランダムなアドレスとポートを使います。ウィンドウを開いている間は、同じコンピューターにサインインしているほかのユーザーのプログラムから接続される可能性があります。複数のユーザーが同時に使うコンピューターでは、リモートホストを使わないでください。

## シェル

新しい端末では、PowerShell 7、Windows PowerShell、cmdの順に探し、最初に見つかったものを起動します。ユーザー環境変数`SHELL`にプログラムの絶対パスが設定されている場合は、そちらが優先されます。GladTermはGit for WindowsのBashやWSLのディストリビューションも検出します。

GladTermはどちらのPowerShellでもプロンプトにマーカーを追加します。マーカーはコマンドの開始位置と終了位置、終了コード、現在のフォルダーを伝えます。ユーザープロファイルが先に実行され、プロンプトの見た目は変わりません。マーカーにはPSReadLineが必要です。どちらのPowerShellも既定で読み込みます。ほかのシェルでもコマンドは動作しますが、終了コードは取得できません。新しいタブのマーカーを無効にするには、**設定→端末→シェルのプロンプトとコマンドに印を付ける**をオフにします。この場合でも、PowerShellは現在のフォルダーを通知します。

Windowsにはフォアグラウンドのプロセスグループがありません。GladTermは、シェルが最後に起動したプログラムをフォアグラウンドにあるとみなします。独自のウィンドウを開くプログラムは対象外です。

## 端末を終了するとき

端末は、その中で動作するプログラムをまとめて管理します。端末を閉じると、コンソールのないサーバーも含め、GladTermがそれらを終了します。ただし、ウィンドウを表示するプログラムと、そこから起動したプログラムは開いたままです。未保存の作業があるかもしれないためです。CodexやACPエージェントを終了した場合も、エージェントが開いたものには同じ扱いが適用されます。エージェントのヘルパーがクラッシュするか強制終了されると、そのヘルパーが起動したプログラムはただちに終了します。エージェントのほかのプログラムは端末を閉じるまで実行を続けることがあります。シェル自体が終了した場合は、そのコンソールを使っていないプログラムは実行を続けます。

`gladterm terminal signal`で使えるのは`interrupt`、`terminate`、`kill`です。ほかのシグナルに対応するものはWindowsにはありません。

## サービスを停止する

最後のウィンドウを閉じた後も、サービスは端末を維持します。サービスを停止せずに、インストーラーで[GladTermを更新](#update)できます。セッションを終了してサービスを停止する必要があるのは、ZIPなどのファイルを手動で置き換えるときだけです。

```powershell
gladterm list
gladterm stop
```

セッションがある間は`stop`を実行しても停止は拒否されます。PCを再起動するかサインアウトすると、サービスとその端末は終了します。

## ファイルの場所

| ファイル | 場所 |
| --- | --- |
| 設定、キー、プラグイン、`startup.lua` | `%APPDATA%\gladterm\` |
| 制御ソケットとチャットイベント | `%LOCALAPPDATA%\gladterm\run\` |
| サービスのクラッシュログ | `%LOCALAPPDATA%\gladterm\crash.log` |
| デスクトップアプリのクラッシュ、エラー、警告 | 制御ソケットのディレクトリ内の`desktop.log` |

サービスがクラッシュすると、バージョン、時刻、ソースコード内の位置、定型メッセージが`crash.log`に1行記録されます。端末のテキスト、セッションやコマンドラインのテキストは記録されません。64 KBに達するとファイルの先頭から記録し直します。GladTerm自体のコードの外で起きたクラッシュは、Windowsのイベントビューアーの**Windowsログ→Application**に記録されます。

デスクトップアプリのエラーと警告は、制御ソケットのディレクトリ内の`desktop.log`に記録されます。このファイルは自分のコンピューターに残ります。自分のファイルのパスが含まれる場合があるため、誰かに送る前に内容を確認してください。

最初の通知を表示するとき、`HKEY_CURRENT_USER\Software\Classes\AppUserModelId`の下にGladTermの名前が追加されます。Windowsが通知を表示するために必要な登録です。

`XDG_CONFIG_HOME`または`XDG_RUNTIME_DIR`に絶対パスを設定すると、それぞれ1番目、2番目のディレクトリが置き換わります。この場合は`crash.log`が`$XDG_RUNTIME_DIR\gladterm\`に保存されます。Windowsのソケットパスの上限は107バイトです。

制御ソケットは、ほかのシステムと同じUnixソケットです。ディレクトリには自分のアカウントだけがアクセスでき、ソケットもこのアクセス許可を引き継ぎます。GladTermは[管理者としては実行できません](#administrator-rights)。

## npmのプログラム

npmはClaude CodeやCodexなどのプログラムに`.cmd`ランチャーを付けてインストールします。GladTermはこのランチャーを読み取り、指定されたスクリプトをNodeで直接起動します。それ以外のバッチファイルはすべてcmd経由で実行しますが、cmdはあらゆる引数をそのまま渡せるわけではありません。GladTermは、引用符、パーセント記号、制御文字をcmdに渡すことを拒否します。

## 制限事項

- 実行中のシェルの端末内でチャットを使えるのは、ACPエージェントだけです。チャット付きの新しいタブを開くには、`gladterm claude`か`gladterm codex`を使うか、プラスメニュー（**+**）で**OpenCode**をクリックしてください。
- 端末から別のユーザーとして、または高い権限で起動したプログラムは、端末と一緒には終了しません。
- コマンドプロンプトとGit Bashからは、`copy`などの組み込みコマンドが動作中かどうかをGladTermが判別できません。そのため、一度でも何かを入力すると、閉じる前に確認画面が表示されます。PSReadLineを使っていないPowerShellも同様です。PSReadLineを使うPowerShellでは、コマンドの実行中にだけ確認します。
- GladTermは、プログラムがパスワードを画面に表示せずに読み取っていることを検出できません。その間も[スクリーンリーダー](guide/terminal.md#use-a-screen-reader)には端末のテキストが渡されますが、表示されない文字は渡されません。
- 新しいセッションにはlibghosttyエンジンが使われます。Windowsではまだ実際に試した人はおらず、libghosttyの開発者はこのビルドをARM64向けにはテストしていません。**設定→端末→端末エンジン**ではAlacrittyも選べます。

## Build and test the service

Install Rust and the Visual Studio Build Tools with the C++ workload. For the [libghostty engine](vt.md#build-for-other-targets) also install Python 3.12 or later with pip. Without it, leave out the first command and `--features ghostty`. Every session then uses Alacritty. Then build and test from the root.

```powershell
python scripts/build_ghostty.py
cargo build --release --locked --features ghostty
cargo test --release --locked --features ghostty
python tests/windows/test_service.py
```

To run the desktop from a checkout, build it and put it next to the other programs. Then start `gladterm.exe`.

```powershell
cargo build --release --locked --manifest-path native-ui/Cargo.toml
copy native-ui\target\release\gladterm-ui.exe target\release\
python scripts\fetch_7zip.py target\release
```

Videos, HEIC photos and some sounds need an `ffmpeg.exe`, either on `PATH` or the small one of GladTerm. Its build needs a Unix shell and make. Run `python3 scripts/build_ffmpeg.py --target x86_64-pc-windows-msvc` in WSL, on Linux or on macOS, with [make and nasm](../native-ui/README.md#build-and-run) installed. Use `aarch64-pc-windows-msvc` for ARM64. Copy the folder `target/ffmpeg/x86_64-pc-windows-msvc` to the same place in the checkout on Windows, and then run `python scripts\build_ffmpeg.py target\release` there.

The test copies the programs to a temporary folder and keeps all its data there. To try a build beside an installation, set absolute folders of your own for `XDG_RUNTIME_DIR` and `XDG_CONFIG_HOME`.

## Build the packages

Install Rust, Git for Windows, Python 3.12 or later with pip, [7-Zip](https://www.7-zip.org/), [Inno Setup 6.7](https://jrsoftware.org/isdl.php), and the Visual Studio Build Tools with a Windows SDK and the C++ libraries for the target CPU. An x64 computer can build for both CPUs after `rustup target add`. First build FFmpeg on another system and copy it, as described above.

```powershell
python scripts\package_windows.py x86_64
python scripts\package_windows.py --placeholder all x86_64
```

The packages appear in `target\dist`. `tests\windows_package.py` installs, updates and removes them. It changes your account and PATH, so run it only on a disposable computer.

- [resources.rs](../packaging/windows/resources.rs) gives each program its icon, version and manifest during a normal `cargo build`. The manifest selects UTF-8, per-monitor scaling and long paths. GPUI links its own manifest into the desktop, without UTF-8 and long paths. The package script replaces it.
- [gladterm.ico](../packaging/windows/gladterm.ico) comes from `assets/gladterm.svg` with the dark center of the macOS icon, in nine sizes from 16 to 256 pixels. The smallest is drawn pixel by pixel in `assets/gladterm-16.svg`. `wizard.png` is the same picture for the installer window. Run `node scripts/app-icons.mjs` after changing the logo.
- [gladterm-start](../packaging/windows/programs/src/start.rs) opens GladTerm without a console window and shows errors in a dialog. Start menu, folder menu and installer use it.
- [gladterm.iss](../packaging/windows/gladterm.iss) is the installer. Its Start menu entry has the application ID `gladterm`. The desktop sets the same ID for notifications and taskbar pins.
- [fetch_7zip.py](../scripts/fetch_7zip.py) takes `7z.exe` and `7z.dll` out of the official installer of 7-Zip and checks its SHA-256.
- [build_ffmpeg.py](../scripts/build_ffmpeg.py) builds `ffmpeg.exe`. In the workflow, [a job on Linux](../.github/workflows/ffmpeg-windows.yml) does this for both CPUs.
- The programs contain the C runtime. The script refuses a program that needs the Visual C++ runtime, has the wrong CPU or names a local folder.

### How a package is made

The [workflow](../.github/workflows/windows-package.yml) runs only on demand and for a release. A manual run builds and tests both CPUs or the one you choose. Without `--release` the filename has `test` and the commit in it, and the installer shows them. Only the release workflow passes `--release`. The x64 test of a manual run also updates the last two packages of that branch, with a window and a session open.

`--placeholder all` packages stand-ins in place of every program, `--placeholder desktop` only for the desktop. Both test the installer when a program does not build. Add any further file to `stage` in [package_windows.py](../scripts/package_windows.py). The installer copies the whole folder.

The installer relies on this behavior.

- `gladterm list` prints one session per line and starts with its number. `gladterm close ID` ends it. `gladterm stop` ends an idle service.
- `gladtermd.exe` is the service. Its helpers start from the folder where it started, even after its file was renamed.
- Every `gladterm` command except `--version` ends with code 77 if GladTerm [refuses to run](#administrator-rights). The installer then does not offer to open it or try to end sessions, and `gladterm-start` lets the desktop show the message.
- User data is only in the two [folders above](#where-files-are). An uninstallation with `/DELETEDATA` removes both.

### Publish them

The job `windows` in [preview.yml](../.github/workflows/preview.yml) builds and tests the x64 and ARM64 packages for a release and in a manual run on `main`. They need the same checksums and build provenance as the others. If they fail, nothing is published for any system.

Signing, publishing and the text on the release page follow the packages of that job. To leave out ARM64, give the job `arch: x86_64` and correct the [release notes](alpha-notes.md), the READMEs, the website and this guide.

### WinGet

[packaging/winget](../packaging/winget) has the manifest templates. `scripts/winget.py` fills in the version, checksums and links for a folder with the installers or their `.sha256` files. It leaves out ARM64 if there is no such installer. A manual run of the package workflow for both CPUs validates the result. So does a release.

```powershell
python scripts\winget.py target\dist manifests
winget validate --manifest manifests
```

Nothing is submitted. After a release with Windows installers, a maintainer can propose these files in [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) under `manifests/g/GladOffice/GladTerm/VERSION/`. WinGet compares the checksum, so publish the release first and never replace its files. Afterwards the update notice can offer `winget upgrade GladOffice.GladTerm`.

### Code signing

A signature names the publisher and lets SmartScreen carry its trust from one version to the next. It does not remove the first warnings. Since 2024 that is also true for EV certificates. The table follows [Microsoft's comparison](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options) and the [terms of SignPath Foundation](https://signpath.org/terms.html), read in December 2026.

| Option | Cost | Needs |
| --- | --- | --- |
| Azure Artifact Signing | About $10 a month | A paid Azure subscription and an identity check. Open to organizations in the USA, Canada, the EU and the UK, and to individuals in the USA and Canada. Signs from GitHub Actions |
| OV certificate | $150 to $300 a year | An identity check. The key stays on a hardware token or in a cloud HSM. Only the latter works with GitHub Actions |
| EV certificate | $400 a year or more | As above, with a stricter check and no advantage in SmartScreen |
| SignPath Foundation | Free for accepted open source projects | A public code signing policy, multi-factor authentication and an approval of each release. Windows then names SignPath Foundation as the publisher |
| Microsoft Store | Free as MSIX | A developer account and another package format. An EXE installer in the Store still needs an own certificate |

To add a signature, sign the programs in `stage` before the ZIP and installer are made. Then pass Inno Setup a `SignTool`, so that it also signs the installer and the uninstaller. Use a timestamp, or the signature ends with the certificate.
