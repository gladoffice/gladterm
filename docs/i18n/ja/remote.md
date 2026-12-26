# ホスト上のセッションをデスクトップから操作する

| 目的 | 接続方法 | 必要なもの |
|---|---|---|
| 同じネットワーク上の端末を手軽に閲覧したり入力したりする | [Wi-Fi / LAN](#pair-without-ssh) | 互いに通信できる2台の端末と、当事者だけで共有する招待。SSH、VPN、クラウドアカウントは不要です。 |
| 同じ一時ビューアーを別のネットワークから使う | [Cloudflare Tunnel](#use-your-own-cloudflare-tunnel) | 自分で管理するトンネル、ホスト名、コネクター。 |
| すべての機能を使えるリモートタブや構造化されたチャットを利用する、デスクトップから繰り返し接続する | [SSH](#full-desktop-tabs-over-ssh) | 接続可能なSSHサーバーと、バージョンが一致するLinuxビルド。 |

Linuxアーカイブには、接続する側と受ける側の両方のデスクトップ機能が含まれます。[スマートフォン用アプリ](../mobile/README.md)は別のプレビュー版です。[GladTerm Daily](daily.md#what-stays-separate)はホスト上で専用のコマンドとソケットを使います。

## SSHを使わずにペアリングする

実行中の端末の様子を少し見たいときや、一時的に操作を引き継ぎたいときに使います。Linux上のローカルなGladTermデスクトップと、バージョンが一致するスマートフォン用またはデスクトップ用のビルドが必要です。共有は既定では無効です。LAN内であれば、アカウントもインターネット接続も必要ありません。

1. ホストでシェルを開きます。接続先から操作する場合は、先に対象のタブを選び、**Ctrl+Shift+O**を押して**解放**を選んでください。共有の管理用に別のウィンドウを開いておくこともできます。
2. ローカルウィンドウで**Ctrl+Shift+H**を押します。**このコンピューターを共有**で**Wi-Fi / LAN**を選び、相手の端末と同じネットワークにあるWi-FiまたはEthernetのアドレスを選んでください。コンテナーやVPNのインターフェースは、意図して使う場合以外は選ばないでください。
3. 閲覧するだけなら**読み取り専用**のままにします。**操作を許可**を選ぶと、接続した端末は空いている端末セッションの操作権を取得し、あなたの権限でコマンドを実行できます。どちらを選んでも全セッションの画面が相手に見えます。画面上の非公開情報も相手に見えます。
4. **ペアリングコードを作成**を選びます。スマートフォンではGladTermでコードをスキャンします。別のLinuxデスクトップで使う場合は、ほかの人に見られないように招待をコピーし、**Ctrl+Shift+H → コードで参加**を開いて**招待を貼り付けて接続**を選びます。コードはパスワードと同じように扱ってください。先に入手した人は、誰でもすぐに接続できます。共有されるクリップボード履歴やスクリーンショットは避けてください。
5. 閲覧するセッションを選びます。入力するには**操作権を取得**を選び、画面を確認してテキストを1行送ります。**Enter**は別の操作です。共有パネルは開いたままにしてください。**共有を停止**を選ぶ、設定を閉じる、別の設定ページに切り替える、設定を検索する、のいずれかで接続が終了しますが、端末自体は終了しません。

招待の有効期間は2分で、接続できるのは1台の端末から1回だけです。再接続するには共有を開き直してください。スマートフォンでセッション一覧を開いたまま30秒間リクエストがないと、接続がタイムアウトすることがあります。リスナーは選択したプライベートIPv4アドレスの一時ポートで待ち受けます。接続できないときは、そのWi-Fi上で端末間が通信可能か、正しいネットワークを選んだか、ホストのファイアウォールが接続を許可しているかを確認してください。ゲストネットワークではクライアント間の通信が遮断されていることがあります。

これは機能を絞ったテキストビューアーです。セッションの作成、ファイル管理、端末グリッド全体の再現、構造化されたチャットには対応していません。フル機能のリモートタブや無人接続には、以下のSSH方式を使ってください。共有中にパネルを閉じるか別の画面に移ると補助プログラムが停止します。切断時は直前の入力が届いたかどうかわからない場合があるため、再度入力する前に元の画面を確認してください。

### 自分のCloudflare Tunnelを使う

開発時の一時的なテストには、[Cloudflare Quick Tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/)を使ってアカウントやドメインなしでランダムな公開ホスト名を取得できます。ホストで次のコマンドを実行し、そのまま動かしておいてください。

```bash
cloudflared tunnel --url http://127.0.0.1:7676
```

以下の手順2で、出力された`*.trycloudflare.com`のホスト名を使います。最初は後で破棄できる読み取り専用のセッションで試してください。使い終わったら共有を停止し、コネクターを終了します。[workers.dev](https://developers.cloudflare.com/workers/configuration/routing/workers-dev/)のアドレスは、デプロイ済みのWorkerにリクエストを送るためのもので、それだけでこのトンネルが使えるわけではありません。

固定のホスト名を使うには、既存のCloudflareアカウント、Cloudflareで管理しているドメイン、ホストで実行中のコネクターが必要です。GladTermがトンネルを用意したり、Cloudflareの認証情報を尋ねたりすることはありません。GladTermにはホスティング型のアカウントサービスはなく、接続経路も自動では切り替えません。

1. [Cloudflareの設定ガイド](https://developers.cloudflare.com/tunnel/get-started/)に従ってトンネルを作成します。`term.example.com`のような専用のホスト名を使ってください。サービスには、GladTermデスクトップと同じコンピューターの`127.0.0.1:7676`をHTTPで指定します。クライアントの接続にはWebSocketへのアップグレードと、公的に信頼された証明書が必要です。ブラウザーのログインページや操作を求めるCloudflare Accessの認証画面には対応しません。
2. **このコンピューターを共有**で**Cloudflare Tunnel**を選びます。`term.example.com`のように、スキームやパスを含めず公開ホスト名だけを入力してください。初回テストは**読み取り専用**のままにします。コードを作成し、前述の手順でペアリングします。QRコードだけでは公開経路が正しく接続できることは確認できません。
3. 共有を停止するとローカルのリスナーが閉じます。トンネルと公開DNSレコードは引き続き自分で管理します。後で別のプログラムがそのポートを使ったときに転送されないよう、使い終わったら経路を無効にしてください。

LANモードとは異なり、この補助プログラムはIPv4ループバックのポート7676だけで待ち受けます。この経路の通信はCloudflareを経由します。ネイティブクライアントはWSSを使い、さらに招待に含まれる秘密情報とNoise NNpsk0を使って両方のエンドポイントを認証します。中継側には接続メタデータが見えます。秘密情報がネットワーク上のURLに含まれることはありません。公開エンドポイントはハンドシェイクの試行を受け付けるため、経路が使えない場合や混雑している場合は接続できないことがあります。サービスのソケットを公開しないでください。このペアリングプロトコルは独立した第三者によるセキュリティレビューを受けていません。

## SSHでフル機能のデスクトップタブを使う

**SSHでは、自分で管理するLinuxコンピューター2台から、同じ信頼できるアカウントに接続してください**。両方で同じバージョンを使います。ホストAでは`gladtermd`、PTY、端末エンジン、シェル、アプリケーションが動作します。グラフィカルデスクトップは不要です。クライアントBではGUI、入力メソッド、クリップボード、チャットアダプターが動作し、下書きはBに保存されます。Bでウィンドウを閉じても、Aのサービスが動いている限りセッションは続きます。

## デスクトップから接続する

1. Aで`gladterm list`を実行し、サービスが動作していることを確認します。まだ起動していなければ`gladterm open --detach`を実行してください。既定のソケットパスを表示するには、Aで次のコマンドを実行します。`--socket`を指定してサービスを起動した場合は、そのとき指定した絶対パスを使います。

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
   ```

   [macOSのホスト](macos.md#where-files-are)ではディレクトリが異なります。

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-$(getconf DARWIN_USER_DIR)}" "$(id -u)"
   ```

2. Bで`ssh user@host`を実行してホストのフィンガープリントを確認します。入力を求められずにログインできる鍵認証を設定してください。独自のポート、秘密鍵ファイル、IPv6アドレス、踏み台ホストを使う場合は`~/.ssh/config`にエイリアスを定義します。AのSSHサーバーは[StreamLocal転送](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding)を許可している必要があります。
3. BのGladTermで**Ctrl+Shift+H**を押すか、ロゴをクリックして設定の**ホスト**を選びます。空のウィンドウからでも操作できます。「セッション」にSSHの接続先がすでに表示されていれば、その隣にある**ホスト**をクリックする方法もあります。信頼できるSSHエイリアスか`user@host`を入力し、2番目の欄にAのソケットパスを入力してください。候補のパスにはBのユーザーIDが使われるため、正しいかよく確認してください。最後に**保存して接続**をクリックします。
4. **セッション**には、選択したホストのセッションが表示されます。行を選んで**Enter**を押すと接続し、**W**を押すと読み取り専用で閲覧します。すでに誰かが操作している場合は、既定で読み取り専用として開きます。**新しいシェル**で、そのホスト上にセッションを作成できます。初回の接続時にGladTermがホストにソフトウェアをインストールしたり、サービスを再起動したりすることはありません。
5. 同じウィンドウにローカルタブとSSHタブを開いておけます。リモートタブとウィンドウタイトルにはSSH接続先が表示されます。**Ctrl+Alt+P**で接続先を検索し、**Ctrl+Shift+T**で現在のホスト上にタブを開き、**Ctrl+Shift+O**でそのホストのセッション一覧をドックまたはタブに表示できます。その後、別のコンピューターのタブに切り替えても一覧は残り、そのコンピューター名に続いて「**を表示**」と書かれたボタンが現れます。ローカルの一覧に戻るには**ホスト**を開き、**このコンピューター**の隣の**セッション**をクリックします。GladTermを`--socket`付きで起動した場合、この行は元のソケットを指し、**起動時のソケット**と表示されます。

**再接続**：同じSSH接続先のタブは、ウィンドウ内で1本のトンネルを共有します。そのホストを表示している「セッション」ペインもトンネルを維持します。切断するには、そのホストのタブと「セッション」ペインを閉じてください。Aのセッションは動き続けます。切断後は**F5**を押すか、**再接続**をクリックします。GladTermは元のSSHプロセスが終了するまで待機します。ネットワーク障害の後は時間がかかることがあります。その後トンネルを作り直し、タブが元々接続していたサービスのインスタンスとセッションにだけ再接続を試みます。画面を確かめ、フッターの説明に従って入力を再開してください。GladTermがキー入力を再送することはありません。チャットの送信中や確認済みテキストの貼り付け中に切断された場合は、フッターに「**送達状況が不明です。続ける前に端末を確認してください。**」と表示されます。

ウィンドウを閉じると、GladTermは起動時に接続したサービスのタブレイアウトだけを保存します。次にウィンドウを開いたときはSSHホストに再度接続してください。

**保存済みホスト**：`$XDG_CONFIG_HOME/gladterm/hosts.json`（既定では`~/.config/gladterm/hosts.json`）にはSSH接続先とソケットパスだけを保存します。ポート、秘密鍵、ホストを信頼するかどうかはローカルのOpenSSHの設定で管理します。**登録を解除**を選ぶと保存済みホストが削除されますが、すでに開いているタブの接続は維持されます。選択したホストを変更するには**編集**を使ってください。GladTermはSSH接続先ごとに設定を保存します。ソケットを変更する前に、その接続先の既存タブをデタッチしてください。ホスト名はASCIIの英字か数字で始め、以降はASCIIの英数字、ピリオド、アンダースコア、ハイフンを使えます。パスにはスラッシュも使えます。

**ローカルとリモートのツール**：シェルはホスト上で動きます。**ファイル**と**Git**が表示するのは、ペインでもドックでもBにあるプロジェクトです。ローカルイベントに依存するチャットのランチャーは、ローカルタブでのみ利用できます。

## 実行中のClaude CodeまたはCodexのセッションを引き継ぐ

構造化されたチャットを使うには、**Aで**内蔵ランチャーを使います。プロジェクトのディレクトリで、次のうちどちらかのコマンドを実行してください。対象のCLIをホストのサービスから見つけられることも確認します。

```bash
gladterm claude --cd "$PWD" --detach
gladterm codex --cd "$PWD" --detach
```

1. Bで**Ctrl+Shift+H**を使ってAに接続し、Aに表示されたセッション番号を選んでください。リモートの会話には**SSH**バッジが付きます。操作側で対応するエージェントのプロンプトを認識すると、チャットが開きます。**F6**で手動でビューを切り替えて、元の端末からログインを完了したり、権限の確認ダイアログを確認したりできます。チャットでセッションを操作しているときに権限の要求が届くと、入力が一時停止し、その端末が表示されます。許可した後はチャットを再び開いて、ツールの実行中でも会話を読めます。
2. Aがまだプログラムの操作権を持っている場合は、Bで**閲覧**を選び、**F6**を使ってメッセージを読んだりコピーしたりしてください。Bで入力するにはAで操作権を解放し、Bで**操作権を取得**を選びます。現在のプロンプトを確認してください。未送信の下書きは、それを入力したウィンドウに残ります。
3. 接続が切れた場合は、**F5**で再接続した後、元の画面を確認してください。「**送達状況が不明です…**」と表示されたら、再送する前に、直前のメッセージがCLIに受け付けられたかどうかを確認してください。下書きはチャットに残ります。GladTermが自動で送信し直すことはありません。

デスクトップは既存のSSHトンネル経由でホストの構造化レコードを読み取ります。最初の読み取りで、保持されている会話のやり取りが復元されます。チャットがアクティブな間は、その後350 msの間隔にネットワーク遅延を加えた周期で、完全な形になった新しいレコードを取得します。使われるのはデスクトップ側の内蔵アダプターと[チャットフック](agents.md)で、どちらもメッセージの内容を読み取れます。信頼するコンピューターだけに接続し、信頼できるフックだけを有効にしてください。サービスは入力を書き込む前に、セッションのインスタンス、操作権の所在、イベントのリビジョン、端末のフレーム、フォアグラウンドのプロセスを確認します。これで競合は減りますが、CLIが特定のプロンプトを受け付けるという保証はありません。

このレコードを提供するのは、管理対象のClaude CodeとCodexのランチャーです。ホストは[古い会話のやり取りを破棄する](agents.md#long-conversations-and-search)ため、再接続で復元されるのは保持されている範囲です。アダプターが機能しないときは、**F6**で元の画面に戻れます。`command claude`または`command codex`で直接起動したCLI、手動で転送した`--socket`、カスタムアダプター、ACPでは、このリモートチャット機能は使えません。元のTUIは引き続き操作できます。GladTermとは無関係の端末のプロセスにPIDを指定して接続することはできません。

[AndroidとiPhone](../mobile/README.md)では、別途用意された制限付きのSSHコマンドも使えます。最初は読み取り専用で接続してください。セッション一覧には、取得できれば実行中のプログラムや活動の情報も表示されます。操作権がある場合はテキストを1行ずつ送信し、矢印、Tab、Enter、Esc、Ctrl+Cはそれぞれの専用ボタンで入力します。スマートフォンに表示されるのは端末のテキストのスナップショットです。構造化されたチャットはデスクトップの機能です。

## ソケットを手動で転送する

Aで、作業ディレクトリにしたい場所からサービスを起動します。SSHセッションの終了時にシステムがサービスまで停止しないよう、ログアウト後も動作するユーザーサービスかローカル端末を使ってください。次のコマンドは非公開の一時ディレクトリを作成します。表示された絶対パスを控えてください。

```bash
host_dir=$(mktemp -d)
printf '%s\n' "$host_dir/control"
./gladterm --socket "$host_dir/control" serve
```

Bで[OpenSSHによるローカルUnixソケット転送](https://man.openbsd.org/ssh.1#L)を開始します。`user@host`をすでに信頼している接続先に、`/tmp/host-dir/control`をAで表示されたパスに置き換えてください。このコマンドは実行したままにします。Bに表示されるパスは、Bの2つ目の端末で使います。

```bash
local_dir=$(mktemp -d)
printf '%s\n' "$local_dir/host"
ssh -NT -o ExitOnForwardFailure=yes -L "$local_dir/host:/tmp/host-dir/control" user@host
```

Bで別の端末を開き、Bに表示されたパスを`sock`に設定します。最初に`list`を実行して、トンネルの先のサービスに接続できることを確認してください。リモート側に接続できないときでもローカルソケットが存在する場合があります。サーバーは[StreamLocal転送](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding)を許可している必要があります。サーバーで禁止されていれば、ホストの管理者に連絡してください。

```bash
sock=/tmp/client-dir/host
./gladterm --socket "$sock" list
./gladterm --socket "$sock" open --ui gpui -- bash --noprofile --norc -i
# After closing the window, find the original session ID and use it in place of 1.
./gladterm --socket "$sock" list
./gladterm --socket "$sock" attach --ui gpui 1
```

**元のタブを復元する**：まず、Aでサービスと目的のプログラムがまだ動いていることを確認してください。古いトンネルを停止してから、B上の同じローカルパスに転送を設定し直します。SSHが予期せず終了してソケットが残った場合は、古いトンネルが停止していること、Bで自分が作成した一時転送のパスであることの両方を確認してから削除してください。**Aのサービスのソケットは絶対に削除しないでください**。

切断状態のタブに戻り、**F5**を押すか**再接続**をクリックします。操作権を持つタブでは入力が一時停止したままです。画面を確認し、フッターの説明に従って入力を再開してください。ローカルの下書きを開き直すには**F6**を押します。送信済みのキー入力や貼り付けはすでに反映されていることがあります。クライアントは再送しません。

ほかの人が操作権を取得している場合は、その人が解放するまで待って再試行してください。サービスが再起動していれば、セッションIDが同じでもGladTermは再接続しません。Bで新しい非公開ディレクトリを選んだ場合は、古いウィンドウから下書きをコピーし、新しいパスで`list`と`attach`を実行してください。トンネルを停止してから、自分が作成した一時ディレクトリだけを片付けます。

## 遅い接続での入力

しばらく入力が途切れた後、GladTermは最初の入力イベントを単独で送ります。サービスがそのイベントを受け付けた時点ですでに待機中の通常キーがあれば、まとめて送ることがあります。Enterを別に押した場合は、その直前のテキストが受け付けられてから送られるため、遅い回線では通信1往復分の時間が加わることがあります。貼り付けやIMEの確定は、複数の文字を1つのイベントで送れます。

タブをデタッチすると、入力キューは直ちに閉じます。タイムアウトと遅れた応答が同時に発生した場合はタイムアウトが優先されます。どちらの場合も送信済みのバイトは取り消せません。再接続後はプロンプトを確認し、入力途中のコマンドを消してから作業を続けてください。

サービスが応答しなくなり、入力キューがあふれた場合は、GladTermは入力を一時停止し、ユーザーによる再開を待ちます。コマンドの先頭部分はすでにサービスに届いている可能性があります。画面を確認し、中途半端に入力されたコマンドは消してください。

## コンピューター間で操作権を引き継ぐ

AのGPUIでセッションを操作した状態で、Bで次のコマンドを実行します。Bのセッション一覧で**閲覧**をクリックするか、まだ開いていないセッションを選んで**W**を押す方法もあります。一覧を更新するには**F5**を押してください。手動で`attach ID`を実行する場合は排他的な操作権が必要です。取得できなければ失敗します。

```bash
./gladterm --socket "$sock" attach 1 --watch
```

1. Bの読み取り専用ウィンドウには**閲覧中**と表示されます。テキストの選択とコピーができます。グリッドのスクロール位置とサイズは操作権を持つ側に従います。画面に収まらないときは、手元のフォントサイズを小さくするか、ウィンドウを広げてください。会話を読むには**F6**を押します。下書きの編集と貼り付けは無効です。このウィンドウからPTYにキー入力、マウス入力の通知、フォーカスイベント、サイズ変更イベントが送られることはありません。
2. Aで**Ctrl+Shift+O**を押し、セッション1の**解放**を選んでください。Aは閲覧を続けます。操作権を手放すのはそのタブだけです。送信済みの入力は後から反映されることがあります。
3. Bで画面を確認し、**操作権を取得**をクリックしてください。まだ他の人が操作中なら**Esc**を押して閲覧を続けます。GladTermは取得要求を待ち行列に入れたり、強制的に操作権を移したりしません。新しい操作側がグリッドに入ると、PTYのサイズが変わり、TUIが再描画されることがあります。操作権をAに戻すには、AとBを入れ替えて同じ手順を繰り返します。

`--watch`が適用されるのはそのタブだけです。新しいシェルを開くと、書き込み可能な別のセッションが作成されます。信頼していないユーザーに自分のアカウントへの制限付きアクセスを与える用途には向きません。

## クライアント間で共有されるもの

- **操作権**：入力の送信、セッションのサイズ変更、スクロール位置の変更を行える接続は同時に1つだけです。どちらのGUIも、キー入力を受け付ける前に`claim`を送信します。同じ接続で`claim`を繰り返しても追加の効果はありません。単独のスクリプトでも、最初に成功した`input`、`scroll`または`resize`で操作権を取得できます。`list`の`controlled`はセッションが使用中、`detached`は操作権を取得可能という意味です。切断後は、サービスがEOFを処理するのを待ってから操作権を取得してください。リモート接続が半開きのままだと、操作権がいつまでも解放されないことがあります。強制的に取得する方法はありません。
- **色**：`spawn`と`claim`には`colors`を指定できます。値は19個の数値で、ANSIの16色と文字色、背景色、カーソル色を表します。`colors`に`id`を指定すると新しい値を送れます。操作権がない場合、サービスはこれを無視します。この色は[プログラムからの問い合わせへの応答](theme.md#programs-follow-your-theme)にのみ使われます。
- **接続**：ネイティブの各タブには、制御専用の接続と別の表示用接続があります。`watch`を使うと、制御用接続全体が読み取り専用になり、その接続が持っていたすべてのセッションの操作権を手放します。検索時は短時間だけ別の接続を開いてインスタンスの画面と履歴を読み取るため、閲覧者が検索しても共有中の表示位置は動きません。`claim`が失敗した場合、クライアントは読み取り専用のままです。各クライアントは独立してフレームを取得しますが、同じPTYの履歴を見ているときのスクロール位置は共通です。
- **サービスの識別**：サービスは起動時にランダムなインスタンスIDを生成します。`list`、`spawn`、`claim`、`watch`の応答には`instance`が含まれます。セッションの作成時と操作権の取得時に、ネイティブクライアントはインスタンスがウィンドウに登録済みのものと一致することを確かめます。表示用接続の最初のフレームも一致する必要があります。サービスは古い`instance`を持つ`spawn`、`claim`、`poll`のリクエストを拒否します。このIDはサービスの再起動を検出するもので、認証には使えません。
- **権限**：ソケットにアクセスできる人は誰でも任意のコマンドを起動し、セッションを閉じ、画面を読めます。管理コマンド`close`は、別の接続が入力の操作権を持っているときでも有効です。両方のコンピューターで、ソケットのディレクトリは自分のユーザー以外にアクセスさせないでください。SSH転送だけではユーザーごとの認可は行われません。公開リスナー、共有パス、エージェント転送、信頼できないプラグインからのアクセスは避けてください。
- **アプリケーション**：フレームに含まれるのは、画面に表示されているテキストです。アプリケーションはAの環境で動作します。既定では`open`はAのサービスの作業ディレクトリを使用します。A上の別のディレクトリを選ぶには`open --cd /absolute/path/on/host`を使ってください。Bの作業ディレクトリは影響しません。デスクトップはホストの選択画面を通して、管理対象のClaude CodeとCodexのレコードを読み取れます。Bのプラグインファイル、下書き、ローカルの添付ファイルはBに残ります。
- **復旧**：プログラムの終了後も、`close`を実行するまでは最後の画面を参照できます。サービスがクラッシュした場合、ログアウト時にシステムがサービスを停止した場合、サービスを再起動した場合、同じアドレスのサービスが別のものに置き換わった場合は、復旧を保証できません。正式リリースまでに、プロトコルのバージョン、ネットワークのバックプレッシャー、遅延が異なる環境での利用者へのフィードバックをさらにテストする必要があります。`list`を実行し、対象のセッションの操作権を明示的に取得してください。記憶していたIDだけに基づいて自動的に再接続することは避けてください。

## Test coverage

### Pairing

Use a private test home with disposable sessions and a trusted LAN. Build the Linux desktop and [mobile Python bindings](../mobile/README.md) first. The desktop test needs a private IPv4 interface and `zbarimg` from Ubuntu's `zbar-tools` package. Only the test uses this QR decoder.

```bash
native-ui/tests/run.sh native-ui/tests/pair.py
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" python3 mobile/tests/pair.py
# Simulate two devices on a private LAN (Linux, Python 3.12+, util-linux and iproute2).
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" unshare -Urn /usr/bin/python3 mobile/tests/pair.py --lan
cargo test --locked --manifest-path pair/Cargo.toml
```

The desktop test decodes the rendered QR in memory, compares it with **Copy invitation**, connects a second desktop and checks that opening another settings page on the host ends viewing. The mobile test uses loopback to check canceled and used invitations, read-only access, control, Unicode input, rejection of a stale Enter and disconnection. The transport tests include a local TLS proxy.

### Check pairing on two devices

Use matching builds and a test account with only disposable sessions. Keep the host terminal visible in a separate window while the sharing panel is open. Do not record the QR code or invitation.

1. **View over Wi-Fi.** Run `echo first` on the host. Create a **Read only** invitation and scan it in the phone app, or join privately on another Linux desktop. Open the session and look for `first`. Run `echo second` on the host. The viewer should show the new output without letting you take control.
2. **Revoke access.** Choose **Stop sharing** on the host. The viewer should disconnect. Run `echo third` on the host and check that the viewer does not update. The original code should no longer connect.
3. **Check control and recovery.** On a trusted device, use a fresh **Allow control** invitation after releasing the host terminal with **Ctrl+Shift+O → Release**. Choose **Take control** on the viewer. Send `echo 你好`, verify the typed line, then press **Enter**. Check that the output appears once on both devices. Disconnect the viewer. Reclaim the original terminal on the host and verify that the shell still accepts input.
4. **Check a public tunnel separately.** With a [test tunnel](#use-your-own-cloudflare-tunnel) running, turn off Wi-Fi on the phone and repeat the read-only and revocation checks over cellular data. Stop sharing and disable the test route afterward.

Local simulations cannot verify camera scanning, Wi-Fi reachability or the public Cloudflare route.

### SSH

The [end-to-end test](../native-ui/tests/remote.py) uses an [isolated OpenSSH fixture](../tests/ssh_tunnel.py) over loopback on a single Linux machine. It uses temporary keys, a pinned test host key, a single-connection `sshd`, and a separate display and `HOME`. Only the test daemon's socket is mounted into the server-side SSH process. The machine must support bubblewrap. The tests ran on Ubuntu 26.04 with OpenSSH 10.2 and the [native UI dependencies](../native-ui/README.md).

```bash
mkdir -p target/ssh-test
(cd target/ssh-test && apt download openssh-server && dpkg-deb -x openssh-server_*.deb .)
native-ui/tests/run.sh native-ui/tests/remote.py
native-ui/tests/run.sh native-ui/tests/remote_handoff.py
native-ui/tests/run.sh native-ui/tests/sharing.py
native-ui/tests/run.sh native-ui/tests/remote_agents.py "$(command -v claude)" "$(command -v codex)"
native-ui/tests/run.sh native-ui/tests/hosts.py
native-ui/tests/run.sh native-ui/tests/hosts.py --unknown-host
native-ui/tests/run.sh native-ui/tests/workspace.py
```

They cover hosts, reconnection to the same shell without replayed keystrokes, and handoff between two windows. The [agent handoff test](../native-ui/tests/remote_agents.py) stops before any choice is confirmed, so it covers no signed-in conversations. It does not cover mobile input either. The [structured Chat test](../native-ui/tests/remote_chat.py) runs the original CLI with a local model server. See the [desktop test commands](../native-ui/README.md) to run it with each CLI.
