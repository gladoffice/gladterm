# GladTermのコマンドラインとLua

ウィンドウで行える操作には、すべてコマンドが用意されることを目指しています。人もスクリプトもAIエージェントも、同じコマンドを使います。アプリケーションのインストール後は`gladterm`、[チェックアウトしたコードをビルドした場合](guide/README.md)は`./gladterm`を使います。GladTermの端末内では、その端末に対応するプログラムのパスが`GLADTERM_CLI`に格納されています。

```sh
gladterm window list
gladterm tab new --title Tests -- cargo test
gladterm pane split right --size 40%
gladterm terminal read --session 3 --lines 50
```

`gladterm --help`でグループ一覧、`gladterm GROUP --help`でグループ内のコマンド一覧、`gladterm GROUP COMMAND --help`ですべてのオプションを表示できます。[コマンドリファレンス](commands.md)では、同じ説明とJSONフィールドを1ページにまとめています。このガイドでは、リファレンスにない説明を補います。

- **ウィンドウ**。GladTermの端末内からコマンドを実行すると、その端末を操作しているウィンドウが使われます。それ以外の場所や、どのウィンドウにも表示されていない端末では、開いているウィンドウが1つだけならそれを使います。複数ある場合は、`window list`に表示される番号を使って`--window N`を付けてください。1つもなければ`gladterm open`で開いてください。`status`、`permission`、`agent wait`および大半の`terminal`コマンドはバックグラウンドサービスと通信します。`--session N`を指定すればウィンドウは必要ありません。
- **対象**。対象の指定がなければ、コマンドを実行した端末が対象になります。GladTermの外で実行した場合は、アクティブなペインが対象です。ウィンドウに表示されていない端末では、`pane`と`tab`のコマンド、および`notification mute`と`unmute`に対象の指定が必要です。別の対象を選ぶには`--pane N`、`--session N`または`--tab N`を使ってください。
- **番号**。**セッション**とは、プログラムとその端末の組み合わせです。ウィンドウがなくてもサービス内で維持され、その番号はサービスの再起動まで再利用されません。**ペイン**には1つのセッションまたはツールが表示されます。ウィンドウ内にある限り番号は変わりません。**タブ**の番号は1から数えた位置で、タブを移動すると変わります。スクリプトでは、ペインまたはセッションの番号を記憶してください。
- **フォーカス**。コマンドを実行しても、キーボードフォーカスや表示中のタブは変わりません。結果の表示先に移動するには`--focus`を付けてください。`tab focus`など、移動自体が目的のコマンドにはオプションは要りません。
- **出力**。人が読むための出力はテキストです。[カタログ](commands.md)にあるコマンドでは、`--json`は標準出力に1つのJSON値を出力し、ストリームでは1行ごとに1つずつ出力します。結果のないコマンドは`null`を出力します。`--json`を使った場合、エラーは標準エラー出力に`{"error":TEXT,"code":NAME}`の形式で出力されます。

## 終了コード

| 終了コード | JSONのエラーコード | 意味 |
|---|---|---|
| 0 |  | 完了 |
| 1 | `failed` | 失敗 |
| 2 | `timeout` | 制限時間を超過した |
| 3 | `missing` | 対象が存在しない、または閉じられた |
| 4 | `unknown` | 結果が不明です。コマンドは実行された可能性があるため、再実行する前に確認してください。 |
| 5 | `denied` | 許可されていない、または端末が人の操作を待っている |
| 6 | `usage` | 引数が正しくない |
| 77 |  | Windowsのみ：GladTermは[管理者として実行しません](windows.md#administrator-rights)。 |

ウィンドウまたはサービスが応答しない場合、コードはコマンドがすでに送信されたかどうかによって変わります。送信前なら何も実行されておらず、コードは1です。送信後なら4です。例外は`agent start --message`です。メッセージが送信されていなくてもエージェントが動いていることがあり、その旨がテキストに表示されます。`gladterm wait`、`cli`、`lua`および`actions`は古いコマンドです。`wait`には[独自のコード](#wait-for-a-status)があり、ほかのコマンドは`cli`の応答を受け取れなかった場合の4を除いて、すべてのエラーで1を返します。バージョン間で変わる可能性がある点については、[互換性](compatibility.md)を参照してください。

空白やシェルによって展開されるテキストは引用符で囲んでください。ハイフンで始まる位置引数は、`gladterm window rename --window 2 -- "--计划 甲"`のように、オプションを先に書いてから`--`を置きます。オプションの値には`--title=--json`のように指定できます。プログラムを起動するコマンドでは、`--`より後はすべてそのプログラムのものです。`--json`などのGladTermのオプションはその前に置いてください。1つのコマンドが受け付ける対象は1つです。同じオプションに異なる番号を2つ指定するとエラーになります。

引数の文字コードはUTF-8でなければなりません。引数に機密情報を含めないでください。ほかのプログラムやシェルの履歴に表示されることがあるためです。タブやビューを変更するコマンドはユーザーの操作を待ちません。ダイアログ、ドラッグ中の操作、未確定の入力が妨げになっている場合、失敗してその旨を表示します。

更新後も、すでに動いていたウィンドウやサービスでは新しいコマンドが認識されません。[再起動してください](guide/README.md#restart-after-an-update)。`gladterm restart service`は、このコマンドより古いサービスに対しても動作します。

## エージェントの権限

自分で実行するコマンドには許可が要りません。コマンドの背後にClaude CodeやCodexなどのエージェントがいるとGladTermが認識した場合、4つのレベルのいずれかが適用されます。

| レベル | 対象となる操作 | 既定値 |
|---|---|---|
| レイアウト（Layout） | 一覧の表示、フォーカス、分割、移動、サイズや名前の変更。空のシェルまたはツールを開く。 | 許可 |
| 読み取り（Read） | ほかの端末のテキスト、検索で見つかった内容、会話、大半のスクリーンショット | 毎回確認する |
| 入力 | 端末へのテキスト、キー、メッセージの送信。プログラムやエージェントの起動。ファイルの変更。 | 毎回確認する |
| 管理（Manage） | セッションの終了、履歴の消去、未保存の作業の破棄、ファイルをゴミ箱に移動する操作、設定やプラグインの変更、SSHホストの使用 | 毎回確認する |

`--help`には各コマンドのレベルが表示されます。`--end`や`--`の後に指定するプログラムなど、より高いレベルの権限が必要になるオプションもあります。エージェントは常に自分の端末を読み取れます。

**毎回確認する**場合は、ウィンドウにエージェント、端末、コマンドを明記した確認が表示されます。コマンドを読んでから、回答をクリックしてください。

- **今回のみ許可**は、このコマンドだけを許可します。
- **このセッションで許可**と**常に許可**は、そのエージェントが行う同じレベルのすべてのコマンドに適用されます。**常に許可**は設定に保存され、そこで削除するまで有効です。GladTermが保存できない場合はメッセージが表示され、回答はこのコマンドと、すでに待機している同じ種類のコマンドにだけ適用されます。
- **拒否**はコマンドを拒否します。

管理レベルの場合、確認には**今回のみ許可**と**拒否**しかありません。確認には自動的にキーボードフォーカスが移らないため、文字を打つだけで回答されることはありません。マウスを使わずに回答するには、**Ctrl+Alt+G**を押してください。フォーカスが確認に移り、**拒否**が選択されます。

- 「**←**」、「**→**」または**Tab**で項目を選びます。**拒否**から移動する際は、どのキーを使っても最初に**今回のみ許可**に移ります。
- **Enter**で回答を確定します。キーを押したままにしても回答されず、フォーカスの切り替え直後は**Enter**を押しても拒否しかできません。
- **Page Up**と**Page Down**で長いコマンドをスクロールし、**Home**と**End**で先頭と末尾に移動できます。
- **Esc**、**Ctrl+Alt+G**またはそれ以外のキーを押すと、回答せずに元の場所に戻ります。

次の場合、コマンドは回答なしで失敗します。

- 1分間回答がないか、開いているウィンドウがない場合。後者は直ちに失敗します。いずれも終了コードは5です。
- ウィンドウで16件の確認がすでに回答待ちの場合。確認は1件ずつ表示され、回答の1分間は確認が表示された時点から数えます。
- コマンドが20,000文字を超える場合。誰も内容を確認できないため、GladTermは確認を表示せずに拒否します。

何を許可できるかは、表示されている内容と実行中のプログラムにも左右されます。

- 長いコマンドは、末尾まで表示するまで許可できません。ウィンドウのサイズが変わった場合は、もう一度末尾を確認してください。不可視文字や長い空白はエスケープ表記で表示されます。
- コマンドを表示するのにウィンドウが狭すぎると、**拒否**のみ操作できます。**このセッションで許可**と**常に許可**には、許可対象についての説明を表示するためのスペースも必要です。
- 端末に対する**今回のみ許可**は、確認した時点と同じプログラムがその端末で動いている間だけ有効です。GladTermが判断できない場合は拒否します。[マーク](startup.md#marks-of-prompts-and-commands)のないシェルが自分で実行するコマンドだけは、気付かれない場合があります。
- [プラグインのボタン](worker.md#buttons-that-run-a-command)の場合、確認にはプラグイン名が表示されます。このとき**このセッションで許可**はなく、開いている端末への入力では**今回のみ許可**と**拒否**しかありません。

[設定→CLIの権限](guide/configuration.md#cli-permissions)で規則を変更したり、**常に許可**を取り消したりできます。セッションの間だけ有効な回答については、コマンドラインを使います。`permission list`は規則の下に、そのような回答を持つセッションごとに、エージェントとレベルを表示します。

```sh
gladterm permission list
gladterm permission revoke --session 4
gladterm permission revoke            # for all sessions
```

これらのレベルは、誤操作や単純なプロンプトインジェクションを防ぐためのものです。回避するよう指示されたエージェントを止める壁にはなりません。エージェントはあなたのユーザーとして動き、このコマンドを使わなくてもサービスに接続できるからです。その対策にはサンドボックスを使ってください。

以下の規則にはエージェントに対する例外がありません。

- エージェントが承認を待っている端末には、誰も入力できません。自分のコマンドも同様です。ウィンドウで回答してください。
- エージェントは、これらのコマンドを使って自分の権限を変更したり、確認に回答したり、GladTermの設定フォルダーに書き込んだりできません。
- エージェントが入力したりプログラムを起動したりした端末は、閉じるまでそのエージェントの端末として扱われます。そこに自分で入力したコマンドについても同じです。

これらの規則は`gladterm cli`、`gladterm lua`、[`gladterm mcp`](mcp.md)や、`gladterm open`、`gladterm close`などの古いコマンドにも適用されます。

**これはセキュリティ境界ではありません。** これらの規則が防ぐのは、誤操作や単純なプロンプトインジェクションです。ユーザーと同じ権限で動作する悪意あるプログラムは、これらのコマンドを使わずに`settings.json`を編集したり、デスクトップ経由でボタンを押したり、端末にアクセスしたりできます。GladTermがエージェントとして認識できないプログラムについては、確認もできません。エージェントが操作しているサービスの端末の外にいる場合、たとえば別の端末アプリケーションや別のGladTermサービスで動いている場合は、ユーザー自身として扱われます。古い起動用コマンドで確認されるのは既定のサービスについてだけで、`--socket`で選択した別のサービスについては確認されません。エージェントの動作を制限したい場合は、専用のサンドボックス内で実行してください。

### エージェントに使い方を教える

`gladterm skill`を実行すると、コマンドの使い方と、ユーザーの回答に従う必要があることをエージェントに説明する短いテキストが出力されます。それをスキルとして保存するには、次のいずれかを自分で実行してください。エージェントに任せることはできません。

```sh
gladterm skill --install claude
gladterm skill --install codex
```

GladTermを更新した後は、もう一度コマンドを実行して、新しい内容のテキストをインストールしてください。置き換えるのは、GladTermがインストールし、誰も変更していないファイルだけです。自分で編集した場合は、エージェントのフォルダー（通常は`~/.claude`か`~/.codex`）にある`skills/gladterm/SKILL.md`を別の場所に移してください。その後でもう一度インストールし、自分の変更を新しいファイルに加えます。

## ウィンドウとタブ

```sh
gladterm window new --directory ~/work
gladterm window rename "My project"
gladterm tab new --title Logs -- tail -f app.log
gladterm tab new --agent claude --focus
gladterm tab move --tab 2 --new-window
gladterm tab close --tab 2 --keep
gladterm tab new --attach 7
```

- 新しいタブはバックグラウンドで開きます。ダイアログが開いている間も、複数の`tab new`を同時に実行できます。新しいウィンドウを前面に出すかどうかはデスクトップ環境が決めます。
- 閉じる際はウィンドウで確認しません。実行中のセッションをバックグラウンドで維持するには`--keep`、セッションを終了して履歴を削除するには`--end`を選んでください。設定ですでにセッションを維持するよう指定している場合は、両方省略できます。未保存のファイルや下書きがあると、`--discard`を付けない限りコマンドが拒否されます。
- タブやペインをウィンドウ間で移動できるのは、同じGladTermプロセス内だけです。移動先のウィンドウで、ペインに新しい番号が割り当てられます。

## ペイン

```sh
gladterm pane split down --size 12 --env LANG=C -- ./watch.sh
gladterm pane split down --whole-tab --size 25%
gladterm pane resize --pane 3 --cols +5
gladterm pane move --pane 3 --beside 1 --side down
gladterm pane swap --pane 3 --with 5
gladterm pane close --pane 3 --end
```

- `split`の`--size`には列数、行数、または分割するペインの割合を指定します。`--whole-tab`を付けると、新しいペインはほかのすべてのペインと並んでタブの端に配置されます。ドックに置けるのはツールだけなので、下端いっぱいに端末を開くにはこのオプションを使います。`resize`では、パーセントはタブ全体に対する割合です。ペインが小さくなりすぎる場合は、プログラムを起動する前に拒否されます。
- `pane move`、`pane swap`、`dock move`と別のウィンドウへの`tab move`では、フォーカスのあるペインを移動すると入力した文字が別のペインに届いてしまう場合、その移動は拒否されます。`--focus`を付けると、キーボードフォーカスもペインの移動先に移ります。
- `pane close`は閉じる際の設定に従います。設定が「確認する」の場合は、`--keep`または`--end`を選んでください。`--end`だけでは実行中のプログラムやバックグラウンドジョブは停止せず、そのためには`--force`が必要です。変更されたファイルには`--save`または`--discard`が必要です。メッセージの下書きには`--discard`が必要ですが、あとで使うために残す場合は`--keep --save`を指定してください。Gitのコミットメッセージには`--discard`が必要です。

## ドック

`gladterm dock list`には`files:5`のように、各「ファイル」、「エディター」、Git、「セッション」とプラグインのビューの名前が表示されます。ビューを同じウィンドウ内で移動しても名前は変わりません。この番号はファイルを操作するコマンドの`--view N`にも使えます。ウィンドウ内の「ファイル」ビューが1つだけの場合は、`files`だけの指定でもかまいません。

```sh
gladterm dock show files
gladterm dock move files:5 left --split down
gladterm dock move editor tab --beside 3 --split right   # 3 is a pane here
gladterm dock resize left --size 320
gladterm dock hide left
```

選択中のペインに重ねて追加したビューは、`--focus`を指定しないとその背面に残り、応答に`not visible`と表示されます。未保存の変更があるビューは閉じられません。

## レイアウト

```sh
gladterm layout save work
gladterm layout restore work --dry-run
gladterm layout restore work
gladterm layout save > work.json
gladterm layout restore --file work.json --here
```

レイアウトには、タブ、分割、ドック、タブ名、フォルダー、開いているファイル、エージェントとの会話のIDが含まれます。端末のテキスト、下書き、コマンド、引数は一切含まれません。プラグインのビューとほかのホストの端末は保存されず、JSONの`omitted`はその数を表します。`--json`を使うと、レイアウト自体は`layout`フィールドに含まれます。`restore --file`には通常の出力またはそのフィールドの値だけを渡してください。ファイルの上限は4 MiBです。

- `restore`は新しいウィンドウを開き、既存のウィンドウには何もしません。動作中でどこにも開かれていないセッションには接続されます。ほかの端末ではそれぞれのフォルダーでシェルが起動します。エディター、サーバーなどのプログラムは再起動されません。設定が許可していれば、エージェントは[会話を続けます](agents.md#continuing-after-a-restart)。
- `--here`は現在のウィンドウにタブを追加し、そのドックを維持します。`--replace`はタブとドックを置き換えます。ウィンドウから外れた端末は動き続けます。下書きやファイルが保存されていない場合は、置き換えが拒否されます。
- エージェントの操作についての確認は、レイアウト全体で1回です。

## 端末

```sh
gladterm terminal list
gladterm terminal read --session 3 --command          # output of the last command
gladterm terminal run "make test" --session 3 --timeout 600 --json
gladterm terminal new --wait --close -- make test     # its own session, needs no marks for the exit code
gladterm terminal key ctrl-c --session 3
```

`--close`は、応答に長い出力の最後の数行しか含まれていなくても、セッションとその履歴を削除します。出力がすべて必要な場合は付けないでください。

何かを入力してその反応を待つには、応答の`position`を次のコマンドに引き渡してください。これで、その間の出力を取りこぼさずに済みます。カーソルのある行は、入力した文字がそこに表示されるため対象になりません。`wait --text`と`--regex`の後の位置は一致した行の後ろになるので、同じ一致が再び数えられることはありません。プログラムがその行に続けて出力する場合は、位置から1を引いた値を渡してください。

```sh
position=$(gladterm terminal send "npm run dev" --enter --session 3 --json | jq .position)
gladterm terminal wait --text "ready in" --after "$position" --timeout 60 --session 3
```

- **コマンドと終了コード**。`run`は何も入力されていないシェルのプロンプトに文字を入力します。直前のコマンドの出力と`run`の終了コードを取得するには、OSC 133でコマンドにマークを付けるシェルが必要です。新しいBashとZshのタブでは[自動的にマークが付きます](startup.md#marks-of-prompts-and-commands)。マークがなくても`run`は終了を待ちますが、`exit_code`はnullになります。その場合、シェル自体が実行するコマンドで約2秒間出力がないと、早すぎるタイミングで終了したと判定されることがあり、次に入力する内容はそのコマンドへの入力になります。Dashのように行編集機能のないシェルで入力を読み取るコマンドも同様です。
- **単一のプログラム**。シグナルでプログラムが終了した場合や、最後の出力に時間がかかりすぎた場合、`new --wait`の`exit_code`はnullです。
- **位置**。スクロールしても行番号は対応するテキストを指し続けます。履歴の一部がすでに失われている場合は`gap`がtrueになります。幅が変わると行番号は変わりますが、直近の応答で得た位置は引き続き有効です。その場合、`read --wrapped`は前の応答が終わった行を繰り返します。全画面プログラムの画面は常に新しいものとして扱われます。
- **上限**。行数を別途指定しない限り、1回の応答は1,000行または256 KiBまで、`find`では100行までです。これより長い1行は、そのまま全体が返されます。`read --wrapped`はその画面上の行を分けたままにします。`earlier`と`more`は表示されていない部分があることを示します。1回の`send`では128 KiBまでを送信できます。複数行を送るには、ブラケットペーストに対応したプログラムが必要です。
- **拒否される場合**。別のデバイス上のクライアントが端末の操作権を持っている場合、`--shared`を付けない限り何も入力されません。`--program NAME`を指定すると、そのプログラムがフォアグラウンドにあるときだけ入力が行われます。マークの付いたプロンプトに未確定のテキストがある場合や、シェルがまだ別の`run`のコマンドを処理している場合、`run`は拒否されます。何かが実行中の場合、`close`には`--force`が必要です。

## エージェント

```sh
gladterm agent start claude --cwd ~/project --message "Run the tests and fix what fails"
gladterm agent start codex --split right
gladterm agent message --session 4 "Summarize the changes" --wait --timeout 600
gladterm agent read --session 4 --last 6
gladterm agent wait --session 4 --until ready --until failed --timeout 900
gladterm agent interrupt --session 4
gladterm agent view chat --session 4
gladterm agent draft "Also update the docs" --session 4
```

- **メッセージはチャットから送るときと同じ手順で送信されます**。エージェントが承認を待っている場合、未送信の下書きがある場合、またはダイアログが表示されている場合は何も入力されません。Claude Codeは動作中にもメッセージを受け取れますが、ほかのエージェントは拒否します。`--wait`を指定した場合、エージェントは作業中であってはなりません。権限の要求に回答するコマンドはありません。
- **チャットと元のプログラム。**`agent view`はF6と同じように、ペインの表示を切り替えます。プログラムには何も入力せず、下書きも残ります。ペインにキーボードフォーカスがある場合は、`--focus`を追加してください。先に入力メソッドの入力を終える必要がある場合は、`pending`がtrueになり、押すべきキーがペインに表示されます。
- **下書きはユーザーのためのものです。**`agent draft`はチャットの入力欄に文字を入れるだけで、何も送信しません。`--replace`がない場合、既存の下書きの置き換えは拒否されます。入力欄がキーボードフォーカスを持っている間は、欄が空でもすべての下書きを拒否します。次のEnterで、読んでいない文章が送信される可能性があるためです。唯一の例外は、[プラグインのボタン](worker.md#buttons-that-run-a-command)を自分で押した場合で、入力欄に全文が表示されるか、確認画面で許可したときです。送信する前なら、チャットで元に戻すを使って以前の下書きを復元できます。編集が元に戻すための上限である1 MiBを超える場合、GladTermは置き換えを拒否します。
- **終了コード4**は、メッセージが届いた可能性があることを意味します。端末を確認し、もう一度送らないでください。`--wait`が制限時間に達しても、送信済みのメッセージは取り消されません。`agent start`の最初のメッセージの送信に失敗した場合、エージェントは動き続け、エラーには該当するセッションが示されます。
- **状態は結果ではありません**。JSONの`certain`がtrueになるのは、エージェント自体が状態を報告した場合だけです。画面から読み取った状態には`agent list`で疑問符が付き、そこでの`ready`はターンが終了したことの証明にはなりません。[GladTermによる状態の判定方法](agents.md#status-of-agents-without-events)と[待機時の終了コード](#wait-for-a-status)を参照してください。

Claude Code、Codex、OpenCode、Antigravityの保存済みの会話：

```sh
gladterm agent conversations --directory ~/project
gladterm search conversations "cursor offset"
gladterm agent show ID --find "cursor offset"
gladterm agent resume ID
```

`--directory`のフォルダーと`search edits`のファイルには、リンクや`..`を含むパスも指定できます。GladTermは指定されたパスと、リンクを含まないパスの両方を探します。ネットワークフォルダーがリンクの行き先を答えるまでの時間は1秒です。

別のプログラムで開かれている会話については、2つのプログラムで同時に開くと破損するおそれがあるため、`agent resume`は拒否します。GladTermが判断できない場合は、ほかのプログラムを閉じてから`--closed-elsewhere`を付けてください。OpenCodeやAntigravityの会話はACP経由のチャットで続きます。

## ファイル、エディター、Git

```sh
gladterm edit README.md src/main.rs
gladterm file open src/main.rs --line 42
gladterm file set --mode details --sort modified --order descending
gladterm file move notes.txt --to archive
gladterm file compress notes docs --name backup --format tar.gz
gladterm file extract backup.tar.gz --to /tmp
gladterm file extract private.7z --password-stdin < password.txt
gladterm file checksum dist --save dist/SHA256SUMS
gladterm file verify-checksums dist/SHA256SUMS dist
gladterm editor replace colour color --all --word --file notes.md
gladterm editor insert "Done" --end --file notes.md
gladterm editor save notes.md
gladterm git diff --from v1.0 --to HEAD
gladterm git history src/main.rs
```

- **ビュー**。コマンドは、その種類のビューのうち最後に使ったものを対象にします。該当するビューがなければ、何かを開くコマンドは新しいビューを追加します。`--view N`で`file views`、`editor list`または`git views`に表示されるビューを1つ選べます。エディターで作業中にファイルを開くと、新しいファイルは作業中の文書の背面のタブで待機します。非表示の「ファイル」ビューでは、表示するまでフォルダーの内容を読み込まず、その旨が`file entries`に表示されます。
- **ファイルマネージャーと同じように開く**。`gladterm edit PATH...`は「エディター」でファイルを、「ファイル」でフォルダーを開き、そこにキーボードフォーカスを移します。最後にアクティブだったウィンドウを使うか、[新しいウィンドウを起動します](guide/workspace.md#open-files-with-gladterm)。`gladterm /absolute/path`と`gladterm file:///path`でも同じ操作ができます。`gladterm open`は代わりにプログラムを実行します。フォーカスを移したくないスクリプトでは、現在のキーボードフォーカスを維持する`file open`を使ってください。
- **ファイルの変更**。`file rename`、`move`、`copy`、`duplicate`、`trash`は既存のファイルを上書きしません。開いている文書も名前の変更や移動に追随します。ファイルに未保存の編集内容がある場合、移動やゴミ箱への移動は拒否されます。コピーに含まれるのは保存済みの内容だけです。移動後、表示中の「ファイル」ビューには**元に戻す**が表示されます。`Documents`や`.config`などの標準フォルダー、およびそれらを含むフォルダーには`--standard-folders`が必要です。
- **アーカイブ**。`file extract`と`file compress`は[「ファイル」のメニュー](guide/workspace.md#extract-and-compress-archives)と同じ処理をします。処理の終了を待ち、作成したものを表示し、既存のファイルは上書きしません。コマンドを終了すると処理が取り消されます。パスワードがない場合や正しくない場合はエラーとなり、ダイアログは開きません。コマンドラインはほかのプログラムから見える可能性があるため、`--password-stdin`はファイルまたはパイプの最初の1行からパスワードを読み取ります。`--level fast`または`--level smallest`で`file compress`の圧縮レベルを変更できます。エージェントには`file copy`と同じ権限が必要です。
- **プロパティ**。`file properties PATH`は[「ファイル」の**プロパティ**](guide/workspace.md#find-duplicate-and-inspect-entries)に表示される内容を出力します。`--total`でフォルダーの内容の合計サイズを求め、`--checksum`でファイルのSHA-256チェックサムを求めます。
- **チェックサム**。`file checksum PATH...`は、ファイルとフォルダー内のすべてのSHA-256チェックサムの一覧を出力します。`--algorithm md5`で別のアルゴリズムを選べ、このオプションは繰り返し指定できます。出力されるパスは、入力の共通フォルダーからの相対パスです。フォルダーを1つだけ指定した場合は、そのフォルダー自体からの相対パスになります。`--save SHA256SUMS`では、一覧のフォルダーがすべてのファイルを含んでいれば、そのフォルダーからの相対パスになります。そうでなければ出力する一覧と同じ起点を使い、検証の前に一覧をどこへ移すかを知らせます。既存のファイルを置き換えるには`--replace`が必要です。シンボリックリンクを保存先にはできません。エージェントが保存するには入力の権限が必要です。`file verify-checksums SHA256SUMS`はファイルを一覧と照合し、問題を理由とともに出力します。パスを追加すると一覧にないファイルも検出し、`--all`を付けると一致したファイルも表示します。ファイルが一致しない、見つからない、読み取れない、または一覧のフォルダーの外にある場合も、コマンドは結果を出力し、終了コード1で終了します。`file checksum`がファイルを読み取れない場合も同じです。MD5、SHA-1などの古いまたは短いチェックサムは破損を検出できますが、同じ値になる別のファイルは誰でも作れます。公開されている値との照合にだけ使ってください。
- **エディター**。これらのコマンドは開いている文書に対して動作し、文書のテキストは出力しません。テキストを変更するコマンドにはパスまたは`--untitled`が必要です。`editor insert`は、カーソル位置、`--line`で指定した行、または`--end`で末尾にテキストを挿入します。編集内容は`editor save`までエディターに留まります。ほかのプログラムがファイルを変更していた場合、保存は失敗します。未保存の編集内容があると`editor close`は拒否され、`editor revert`で変更を破棄するには`--discard`が必要です。`--focus`を付けなければ、キーボードフォーカスのあるエディターのカーソルは動きません。背面のタブにある文書は、先に`editor show PATH --focus`などで読み込む必要があることがあります。`editor play`と`editor pause`で開いている[音声ファイル](guide/workspace.md#play-a-sound-file)または[動画](guide/workspace.md#play-a-video)を操作でき、`editor show`で現在位置と長さを確認できます。
- **Git**。これらのコマンドは表示するだけです。ステージ、コミット、プッシュは行いません。応答には変更されたファイルの一覧が含まれます。差分のテキストを取得したい場合は、Git自体を使ってください。コマンドで表示するリポジトリを変更したあとは、`git follow auto`までビューはそのリポジトリに留まります。

## 検索

```sh
gladterm search terminals "error" --all --context 2
gladterm search go 1204 --pane 3 --text "error: missing file"
gladterm search files "TODO" --contents --glob "*.rs" --directory ~/project
gladterm search conversations "release notes" --directory ~/project
gladterm search edits src/main.rs
gladterm search window "error" --focus
```

検索ウィンドウと同じ検索なので、GladTermのウィンドウが開いている必要があります。`--case`を付けない限り大文字と小文字を区別せず、さらに結果がある場合は出力にその旨が示されます。テキストやオプションを付けずに`search window --focus`を実行すると、[前回の入力内容](guide/terminal.md#what-search-remembers)が表示されます。端末の古い出力が失われると行の位置が上にずれるため、`--text`を付けた`search go`は行にそのテキストがなくなっていると拒否されます。

1回のコマンドで返される結果は最大10,000件、8 MiBです。各行は2,000バイトで切られ、16 MiBを超えるファイルでは前後の行が含まれません。エージェントは確認なしで自身の端末を検索できます。

## スクリーンショット

```sh
gladterm screenshot pane --pane 3 --all     # the whole history, file or diff
gladterm screenshot tab --tab 2 --focus
gladterm screenshot window shot.png
gladterm screenshot screen                  # you choose in the dialog of the desktop
```

コマンドはPNGファイルを保存し、そのパスを出力します。端末はバックグラウンドのタブにあってもかまいません。ほかの画面は`--all`を指定しない限り表示中である必要があり、ウィンドウは最小化されていてはいけません。既存のファイルには`--replace`が必要です。クリップボードが変更されるのは`--copy`を指定した場合だけです。`screen`、`scroll`、`pick`はユーザーの操作を待ち、取り消すと失敗します。

エージェントは設定で指定したフォルダーに自身のペインの画像を保存できます。それ以外の画像には読み取り、ファイルの選択には入力の権限が必要です。

## 通知

```sh
gladterm notification show "Tests failed" "2 of 40"
gladterm notification show "Deploy finished" --pane 3 --urgency critical
gladterm notification list
gladterm notification mute --session 4
gladterm notification open --focus   # The list under the bell
```

| 緊急度 | デスクトップ環境 | ウィンドウ内 |
|---|---|---|
| `low` | 表示しない | 10秒間 |
| `normal` | ウィンドウがバックグラウンドにあるとき | 10秒間 |
| `critical` | 常に表示 | 閉じるまで |

ユーザーは**設定→ツールと通知**でデスクトップ通知とウィンドウ内の通知を無効にできます。ただし一覧には引き続きすべての通知が届きます。`normal`と`critical`では、そこで選択した音が鳴ります。

クリックするとペインが選択されます。最初の行には必ず送信元が表示され、変更できません。通知から何かに回答したり、承認したりすることはありません。通知を開く、読む、消去する、対象の端末に移動する、またはウィンドウを閉じると、デスクトップから通知が消えます。端末には通知の内容が表示されない場合があるため、ベルの下にある一覧では、通知をクリックするか既読にするまで残ります。一覧を開くだけでは既読になりません。`gladterm notification mark-read`と`clear`はいずれも項目を削除し、番号を指定しなければすべての項目が対象になります。`--focus`を付けない`gladterm notification open`では、キーボードフォーカスが移りません。スクリーンショットの結果など別のものがすでにウィンドウに表示されていれば、通知は一覧にだけ追加されます。

タイトルは最大80文字、本文は最大500文字で、それぞれ1行です。1つのセッションは1分間に10件まで、全セッションの合計では1分間に30件まで送信できます。一覧には最新64件が残ります。ミュート中のセッションの通知は既読扱いになるため、ミュートを解除するかGladTermを閉じるまでどのウィンドウにも表示されません。[イベント](#events)では引き続き報告されます。エージェントは管理の権限がなければ、自分で送信した通知しか既読にしたり消去したりできません。

プログラムはOSC 9、OSC 777、[OSC 99](guide/workspace.md#notifications-from-programs)でも通知を送れます。`gladterm notification show`による通知とは異なり、対象の端末に移動すると既読になります。ただし、OSC 99の緊急通知は除きます。

## イベント

`gladterm events`は、原因にかかわらず、ウィンドウとそのサービス内のセッションで発生した各変更を1行のJSONとして出力します。

```sh
gladterm events tab pane.closed
gladterm events command.finished --session 4 --once --timeout 600
gladterm events agent.status | jq -r 'select(.status == "approval") | .session'
```

- 最初の行は`events.started`です。リスナーに報告させたい操作を行う前に、この行が出るまで待ってください。
- 読み取り側が遅くても、ウィンドウの動作は遅くなりません。待機中のイベントが約1,000件になると、それ以上のイベントは破棄され、`events.dropped`に破棄された件数が表示されます。サービスは1秒間に最大1,000件のイベントを送信します。
- `--all-windows`で同じGladTermプロセス内のほかのウィンドウも対象になります。別のプロセスを扱うには、`--window`を指定して別のリスナーを起動してください。
- `command.started`と`command.finished`を使用するには、[新しいBash、Zsh、PowerShellのタブ](startup.md#marks-of-prompts-and-commands)など、OSC 133でマークを付けるシェルが必要です。
- エージェントの状態は1秒に1回確認されます。その間にターンが終了して次のターンが始まった場合も、`notice`には`completed`と表示されます。
- プログラムが通知に入れたテキストは、`--text`を指定した場合に限り表示されます。ウィンドウまたはサービスが終了するとストリームも終了します。

## 設定、ショートカット、テーマ

```sh
gladterm settings list font --changed
gladterm settings set font_size=16 editor_wrap=false
gladterm settings reset --page terminal
gladterm shortcut set pane.split_right ctrl-shift-l
gladterm shortcut add tab.new ctrl-alt-n
gladterm shortcut remove tab.new ctrl-alt-n
gladterm shortcut conflicts
gladterm theme use catppuccin --for editor
gladterm theme set --for terminal ansi_1=#ff5f5f cursor=#38bdf8 --name "My colors"
gladterm theme import ~/Downloads/dracula.itermcolors --for terminal
gladterm icons import icons.vsix --theme "Magenta"
```

- **設定**。コマンドは設定ウィンドウと同じように値を検証し、同じファイルに保存します。1つでも不正な値があれば、何も変更しません。大半の変更は、そのプロセスのすべてのウィンドウに直ちに適用されます。それ以外はJSONの`applies`に`next_start`が表示されます。`settings import`は、ファイルに含まれない設定を変更しません。`settings reset --all`はショートカットと「ファイル」の表示もリセットし、保存済みのエージェントの権限設定を削除して、フォルダー型プラグインをオフにします。`settings export`にはこれらが含まれないため、インポートしても元に戻せません。ショートカットは`shortcut export`で保存してください。
- **ガイドとスキーマ**。`gladterm guide settings`でインストール済みのバージョンに対応したガイドを表示し、`gladterm guide`でほかのトピックを一覧できます。`settings schema`と`shortcut schema`はエディター向けのJSON Schemaを出力します。いずれにもウィンドウは必要ありません。
- **設定ウィンドウが開いている場合**。未保存の編集内容は維持されます。そのウィンドウで編集中の設定をコマンドで変更しようとすると拒否されます。`settings reset --all`の前にはウィンドウを閉じてください。テーマに未保存の編集内容があると、テーマとアイコンのコマンドは終了コード5で停止します。
- **エージェント**。`settings agents`と`settings set-agent`は[チャットから起動するエージェント](acp-agents.md#custom-acp-launchers)を管理します。`--tui`を付けると[端末で起動するプログラム](agents.md#choose-and-change-agents)を管理します。`--off`を指定すると「**+**」メニューからエージェントを非表示にできます。機密情報らしい引数は一覧で`***`と表示されます。
- **ショートカット**。キーは`ctrl-shift-t`またはウィンドウと同じ`Ctrl+Shift+T`の形式で指定します。プラスキーを使う場合は`ctrl-+`または`ctrl++`と書きます。ショートカットにはCtrlかAltが必要です。`shortcut set`はその操作のすべてのキー割り当てを置き換えます。複数キーを指定できます。`shortcut add`ではほかの割り当てを維持します。`shortcut remove`でキーを省略するとすべての割り当てを削除します。別の操作にキーが割り当てられていた場合は、そちらを先に変更してください。`shortcut conflicts`は、別の操作に割り当てた既定のキーを一覧表示します。`shortcut import`はすべてのショートカットを置き換えます。
- **テーマ**。`theme set`は色を対象部分の[カスタムテーマ](theme.md#save-and-exchange-colors)として保存し、以前のカスタムテーマを置き換えます。代わりに新しいテーマとして保存するには`--name`を付けてください。`theme list`はカスタムテーマを`custom:interface`、`custom:terminal`、`custom:editor`として表示します。**常に配色の背景色を使う**が有効の場合、端末とエディターにはインターフェーステーマの背景が使われます。1つのファイルに複数のテーマがある場合、エラーに`--theme`で指定可能なテーマが一覧表示されます。ファイル形式については[テーマガイド](theme.md)を参照してください。

## プラグイン、SSHホスト、更新

```sh
gladterm plugin status
gladterm plugin open snippets
gladterm plugin press snippets rust
gladterm host connect lab
gladterm host open lab --cwd /srv -- make
gladterm update status
```

- **プラグイン**。`plugin status`にはビュー、フォルダー型プラグイン、アダプター、フック、起動スクリプトが表示され、停止したものについてはエラーも表示されます。`plugin off [NAME]`は、1つの[フォルダー型プラグイン](worker.md#plugins-in-folders-experimental)、またはそのすべてをオフにします。その他のスクリプトを無効にするには、そのファイルをフォルダーの外に移動してください。場所は`plugin folder`で確認できます。`plugin press`はビューのボタンに使えます。フォルダー型プラグインのボタンは、ウィンドウで自分で押すしかありません。`plugin update`は`--yes`を付けるまで、チャットアダプターで変更される内容を表示するだけです。フォルダー型を更新するには、**プラグイン**を開いて**パスを貼り付け**を選んでください。`plugin install`、`list`、`remove`、`replay`はウィンドウを必要としません。`plugin remove`は、フォルダー型プラグインの[保存された状態](worker.md#saved-state)も削除し、そのプラグインに「常に許可」した内容も忘れます。エージェントがプラグインをインストール、更新、削除する場合は毎回確認が行われます。
- **SSHホスト**。ポート、鍵、信頼設定はOpenSSHが管理します。まず`~/.ssh/config`で鍵によるログインを設定してください。ホスト側でGladTermが[動作している必要があります](guide/remote.md)。ログインに失敗した場合、コマンドの応答としてその結果が返され、ダイアログは開きません。ホストの状態は`connected`（接続中）、端末が再接続を待つ間は`lost`、接続終了後は`closed`となります。接続はウィンドウごとに管理され、そのウィンドウで接続先の端末も「セッション」ビューも残っていなければ接続は終了します。ホスト上のプログラムは動作し続けます。`host folders`でSSHFSなどを使ってマウントしたリモートフォルダーを一覧表示できます。
- **ペアリング**。`host pairing`は、スマートフォンやコンピューターが設定でペアリングされ、入力が許可されているかどうかを表示します。コードやアドレスは表示しません。デバイスのペアリングと切断は設定で行ってください。
- **更新**。`update status`は開いているウィンドウ、インストール済みのプログラム、動作中のサービスを比較します。それぞれ再起動するまで自身のバージョンを維持します。開発ビルドから開いたウィンドウは、自身のコミットを認識していません。`update check`は自動確認が無効になっていてもGitHubに問い合わせます。GladTermが更新をダウンロードまたはインストールすることはありません。
- **再起動**。`restart window`は同じウィンドウとセッションを使ってインストール済みのデスクトップアプリを起動します。`restart service`はすべての端末を終了するので、ウィンドウで事前確認が行われます。[何が維持されるか](guide/README.md#restart-after-an-update)を参照してください。

## シェルの補完

Bash、Zsh、Fishでは、**Tab**を押すとGladTermのコマンドを補完できます。どの端末でも動作します。ビルドしたチェックアウトから使う場合は、起動コマンドを`PATH`に追加してください。BashまたはZshでは、リポジトリのルートで次を実行します。

```sh
export PATH="$PWD/target/release:$PATH"
```

**Bash**はリポジトリのルートから[補完関数](../shell/gladterm.bash)を読み込みます。

```bash
source "$PWD/shell/gladterm.bash"
```

**Zsh**は`fpath`内の[補完ファイル](../shell/_gladterm)を見つけます。新しいシェルで、リポジトリのルートから次のコマンドを実行してください。

```zsh
fpath=("$PWD/shell" $fpath)
autoload -Uz compinit
compinit
```

**Fish**は、リポジトリのルートから[補完関数](../shell/gladterm.fish)を読み込みます。

```fish
fish_add_path --path "$PWD/target/release"
source "$PWD/shell/gladterm.fish"
```

今後のセッションでも使うには、シェルの設定で`$PWD`の代わりにチェックアウト先の絶対パスを使います。`~/.bashrc`に`source`の行を追加してください。`~/.zshrc`では、既存の`compinit`やフレームワークの初期化より前に`fpath`の行を記述してください。Fishでは`gladterm.fish`を`~/.config/fish/completions/`に置いてください。インストーラーはこれらのファイルを変更しません。

`gladterm cli split-pane --ri`と入力して**Tab**を押すと、`--right`に補完されます。`pane.balance`については`gladterm cli perform pane.ba`を試してください。コマンドラインが`./gladterm`で始まる場合も、操作名は`PATH`にある`gladterm actions`から取得されます。`gladterm pane`とほかのグループでも、同じようにコマンド、オプション、選択肢が補完されます。カタログにはデスクトップ専用の操作も含まれます。[ウィンドウコマンドの規則](#window-commands)は引き続き適用されます。補完では、ウィンドウやセッションを列挙したり、リモートホストに接続したり、編集中のコマンドを実行したりすることはありません。

## 動作中のデスクトップアプリを操作する

`gladterm cli`は古いウィンドウコマンド群です。出力も以前のままで、引き続き動作します。新しいスクリプトでは、対象を指定でき、端末だけでなくツールも認識できる前述のコマンド群を推奨します。開いているGladTermのペインで、これらのコマンドを1つずつ試してください。最初のコマンドで同じプロジェクト内に新しいシェルを開きます。続きのコマンドは新しいシェル内で実行してください。

```sh
gladterm cli spawn --cwd "$PWD"
gladterm cli set-tab-title "Build and test"
gladterm cli split-pane --right
gladterm cli list
gladterm cli perform pane.balance
```

別の端末からウィンドウを指定するには、まず`gladterm cli list-windows`を実行してください。そこで得たウィンドウIDを`12345`の代わりに使います。1つのプロセスの最初のウィンドウでは、そのプロセスのIDが使われます。メニューやドラッグ操作で開いたウィンドウには別のIDが割り当てられ、最初のウィンドウを閉じたあともアクセスできます。

```sh
gladterm cli --window 12345 list --json
gladterm cli --window 12345 set-window-title "Backend"
gladterm cli --window 12345 split-pane --bottom --cwd "$PWD" -- /bin/bash -i
gladterm cli --window 12345 activate-tab --tab-index 1
```

コマンドの前に`--window ID`を置いてください。明示的な指定は、`GLADTERM_WINDOW`やセッションの情報を示す`GLADTERM_SESSION`より優先されます。ウィンドウを一意に選べない場合は、ウィンドウIDを明示的に指定してください。`list-windows`はローカルのすべてのデスクトップウィンドウを検索し、ウィンドウIDは指定しません。デスクトップのコマンドやスクリプトはローカルで動作します。グローバルオプション`--socket`はセッションサービスを選ぶためのもので、これらには適用されません。

### ウィンドウコマンド

`gladterm cli [--window ID] COMMAND`を使います。方向の指定は`left`、`right`、`up`、`down`です。

| コマンド | 結果 |
|---|---|
| `list-windows [--json]` | ウィンドウとそのペインの一覧。JSONではウィンドウオブジェクトの配列を返します。 |
| `list [--json]` | 1つのウィンドウ。ローカルの端末が選択されている場合は、アクティブな端末に表内で`*`が付けられます。どちらの一覧コマンドにも`--format table`と`--format json`を指定できます。 |
| `chat claude`、`chat codex`または`chat opencode` | 現在のディレクトリで新しいタブに[チャットを開く](agents.md#open-chat-from-your-shell)とともに、ペイン番号を出力します。コマンドを実行するシェルがアクティブなローカルペインを引き続き操作している必要があります。 |
| `spawn [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | タブを開いてペイン番号を出力します。JSONでは新しいペインオブジェクトを返します。 |
| `split-pane [SIDE] [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | アクティブなペインを分割します。`--top`、`--bottom`（既定）、`--left`または`--right`を選んでください。`--horizontal`でも右側に分割します。出力は`spawn`と同じです。 |
| `activate-pane --pane-id N` | 選択したペインにフォーカスを移します。 |
| `activate-tab --tab-index N` | 1から数えてN番目のタブに切り替えます。 |
| `set-tab-title TITLE` | アクティブなタブの名前を変更します。`""`で既定の名前に戻します。 |
| `set-window-title TITLE` | タブやペインを切り替えても変わらないウィンドウ名を付けます。再びアクティブなセッションに追随させるには`""`を使ってください。 |
| `get-pane-direction DIRECTION` | 隣のペインの番号を出力します。隣接するペインがなければ何も出力しません。 |
| `activate-pane-direction DIRECTION` | 隣のペインにフォーカスを移します。 |
| `zoom-pane` | 分割レイアウトでペインの拡大と解除を切り替えます。 |
| `move-pane-to-new-tab` | プログラムを動かしたまま、分割されたペインを独立したタブに移します。 |
| `adjust-pane-size SIZE` | `wider`、`narrower`、`taller`または`shorter`で、その方向に該当する最も近い仕切りを1段階移動します。 |
| `get-text [--pane-id N]` | 表示中の端末グリッドのテキストを出力します。既定はアクティブなペインです。 |
| `send-text --pane-id N TEXT` | 明示的に選択したアクティブなペインに1つの引数を貼り付けます。Enterは追加されません。 |
| `perform ACTION` | `tab.next`や`pane.rotate`など、指定した名前のデスクトップ操作を実行します。 |

`spawn`と`split-pane`では、GladTermのすべてのオプションを`--`の前に置いてください。それ以降の単語はそのまま引数ベクトルとして渡されます。プログラムを省略すると既定のシェルが起動します。CLIは相対パスで指定された`--cwd`を自身の現在のディレクトリを基準に解決します。ペイン番号が返された場合、ペインが作成されたことを意味します。プログラムはまだ起動中かもしれません。

**タイトル。** 最大80文字の1行を指定してください。GladTermは先頭と末尾の空白文字を取り除きます。カスタムウィンドウタイトルは消去するかウィンドウを閉じるまで残ります。GladTermは該当する場合、SSHの接続先や閲覧専用の状態も引き続き表示します。ダイアログには一時的に専用のタイトルが表示されます。タブのラベルとは独立しています。

**JSONフィールド。** 各ウィンドウには`window`（数値のウィンドウID）、`title`（カスタムウィンドウタイトル。自動設定の場合はnull）、`panes`（配列）が含まれます。各ペインには`pane`、`session`、`instance`（サービスの識別子）、`tab`（1から数えた位置）、`title`（タブのラベル）、`active`、`watching`、`rows`、`cols`が含まれます。スクリプトにはJSON形式を使ってください。タイトルは表示用のテキストなので、変更されることがあります。

**操作の範囲。** クリップボードの操作、`terminal.clear_scrollback`、`tab.close`、`tab.close_others`、`tab.close_right`はデスクトップでの操作が必要です。ほかのペインを再配置したり選択したりできる名前付きデスクトップ操作には、ローカル端末だけを含むウィンドウが必要です。SSHを含む混在ウィンドウでは、ローカルペインのIDを明示し、最初にローカルセッションを選択してください。指定方向へのペインの選択に失敗した場合や仕切りを操作できない場合は、エラーを返します。

**入力とプライバシー。** まず元の画面を読み、アクティブなプログラムを確認してください。`get-text`には非公開の情報が含まれる可能性があります。返される内容はグリッドのスナップショットであり、端末のエスケープシーケンス、チャットのカード、会話全体の記録は含まれません。非アクティブなペインには以前のフレームが表示されることがあります。画面のテキストを承認要求に応じるための根拠にしてはいけません。`send-text`にはペインIDが必要で、改行を含む制御文字は拒否され、デスクトップの貼り付け時の検査が適用されます。TUIでは1文字でも何らかの操作が実行されることがあります。コマンドの引数やシェルの履歴に機密情報を含めないでください。

**エラー。** 各エラーの終了コードは1で、ウィンドウからの応答を受け取れなかった場合だけ4になります。ウィンドウがサービスとの接続を失い、`spawn`または`split-pane`にエラーを返した場合も、コードは1です。この場合、プログラムが実行中の可能性があるかどうかはテキストからしか判断できません。応答が届かなかった場合は、何が起こったかを判断する前に`gladterm cli list`と`gladterm list --details`を確認してください。起動や貼り付けを繰り返すと、二重に実行されるおそれがあります。

### 操作

```sh
gladterm actions
gladterm actions --json
gladterm actions --markdown
gladterm cli perform tab.next
```

通常の一覧には識別子、ラベル、既定のショートカットが表示されます。JSONは`action`、`group`、`title`、`detail`、`keys`を持つ配列を返します。Markdownでは同じカタログを読みやすく整形します。操作はコンテキストによって変わります。分割、アクティブな選択範囲、利用可能なデスクトップ機能などに依存することがあります。ダイアログを開く操作には引き続きユーザーの操作が必要です。

### キーボードショートカット

**Ctrl+Shift+P**で操作を名前、ID、ショートカットから検索できます。**Ctrl+Alt+K**でショートカットを編集します。キーの割り当てを記録中に**Delete**を押すと割り当てを解除し、**Backspace**で既定値に戻り、**Esc**で取り消します。「キーボードショートカット」で**すべてのショートカットをリセット**をクリックするか、**Alt+R**を押して確認すると、すべての上書き設定が消去されます。**Ctrl+Alt+H**でヘルプを開きます。

手動で編集するには`~/.config/gladterm/keys.json`を使うか、設定のルートディレクトリを絶対パスで指定した`$XDG_CONFIG_HOME/gladterm/keys.json`を使ってください。項目を既存のオブジェクトに追加または統合してください。保存すると、開いているウィンドウに[ファイルの内容が反映されます](guide/configuration.md#changes-from-other-programs)。

```json
{
  "tab.new": "ctrl-shift-y",
  "pane.zoom": ""
}
```

各項目はその操作のすべての既定ショートカットを置き換えます。複数キーにはリストを使います。空文字列を指定すると割り当てが消去されます。項目そのものを削除すると既定値に戻ります。キーにはCtrlまたはAltを組み合わせてください。Esc、F5、F6、Ctrl+Shift+E、Shiftを付けないAlt+1からAlt+9までは予約されています。保存前にキーの競合を解消してください。GladTermは使えない項目を無視し、[コマンドパレットにその項目を表示します](guide/configuration.md#keyboard-shortcuts)。

## 信頼できるLuaスクリプト

`gladterm lua [--window ID] FILE [ARG ...]`を実行してください。GladTermは起動用プログラム内でファイルをLua 5.4のソースとして読み込みます。`arg[0]`はファイル名で、`arg[1]`は最初の追加引数です。グローバル変数の`gladterm`テーブルは、スクリプト全体を通じて選択された1つのウィンドウを対象にします。ドットを使って呼び出してください。

たとえば下記を`project.lua`として保存し、ローカルウィンドウが開いている状態で`gladterm lua project.lua "$PWD"`を実行してください。

```lua
local g = gladterm
local directory = assert(arg[1], "Pass an absolute project path")
local editor = g.spawn({ cwd = directory, argv = { "vim" } })
g.set_tab_title("Project")
g.split_pane({ direction = "right", cwd = directory })
g.activate_pane(editor.pane)
print("Editing in pane " .. editor.pane)
```

この例ではホストにVimが必要です。[examples/window.lua](../examples/window.lua)はエディターに依存せず、3つのシェルからなるレイアウトを構築します。

| Lua呼び出し | 戻り値または効果 |
|---|---|
| `gladterm.list_windows()` | ローカルウィンドウのテーブルの配列 |
| `gladterm.list()` | `panes`を含む選択したウィンドウのテーブル |
| `gladterm.spawn(opts)` | 新しいタブの新しいペインのテーブル |
| `gladterm.split_pane(opts)` | 分割による新しいペインのテーブル |
| `gladterm.activate_pane(pane)` | ペインID（数値）を指定してフォーカスする |
| `gladterm.activate_tab(tab)` | 1から数えたタブ位置を指定してフォーカスする |
| `gladterm.set_tab_title(title)` | アクティブなタブの名前を変更する |
| `gladterm.set_window_title(title)` | 選択中のウィンドウに名前を付けます。自動設定のタイトルに戻すには`""`を渡してください。 |
| `gladterm.get_pane_direction(direction)` | 隣接するペインの番号または`nil` |
| `gladterm.get_text(pane)` | グリッドのテキストを文字列として返します。アクティブなペインを対象にする場合は引数を省略してください。 |
| `gladterm.send_text(pane, text)` | CLIと同じ検査を経て貼り付ける |
| `gladterm.actions()` | テーブルの配列形式の操作カタログ |
| `gladterm.perform(id)` | デスクトップの操作を実行する |
| `gladterm.command(name, args, options)` | [リファレンス](commands.md)内の任意のコマンドの結果 |

`command`には、`gladterm`を除いたコマンド名、名前付きの引数、対象を渡します。JSONのフィールドをテーブルとして返し、ストリームの場合は配列を返します。

```lua
local panes = gladterm.command("pane list").panes
gladterm.command("pane split", { side = "right", size = "40%" }, { pane = panes[1].pane, focus = true })
```

オプションは`pane`、`session`、`tab`、`current`、`focus`です。[エージェントの権限](#permissions-of-agents)が適用されます。

どちらの起動用関数も、引数なしで呼び出すか、省略可能な`cwd`（絶対パスのディレクトリ）と`argv`（実行ファイルから始まる文字列の配列）を指定したテーブルを渡すことができます。`split_pane`のみ`direction`を受け取ります。値は`"left"`、`"right"`、`"up"`、`"down"`（既定）のいずれかです。ウィンドウとペインのテーブルは上述のJSONフィールドを使います。Luaの配列は1から始まります。JSONのnullは`nil`になります。

セッション番号は実行中のサービスに属します。サービスが再起動すると、古い番号を指定した`terminal`コマンドは、スクリプトが端末の一覧を取得するか新しい端末を開くまで失敗します。呼び出しは順番に実行されます。呼び出しの間に、ほかのユーザーやローカルのキーボード操作によってフォーカスが移る場合があります。ペインを選択するときは、戻り値のペインIDを使ってください。エラーが発生するとLuaエラーが送出され、`pcall`で捕捉しない限りスクリプトが停止します。それまでの変更は維持されます。スクリプトにはユーザーアカウントと同じファイルやプロセスへのアクセス権があります。実行前にコードとインポートするモジュールを確認してください。

### 起動時の処理

デスクトップのレイアウトには`~/.config/gladterm/window.lua`を使ってください。`XDG_CONFIG_HOME`に絶対パスを設定している場合は、その中の`gladterm`サブディレクトリを使います。まず手動でファイルを実行し、動作を確認してください。最小限の例として、次の行を`window.lua`に保存します。

```lua
gladterm.set_tab_title("Work")
```

ローカルの`gladterm open`は、そのGPUIウィンドウについてこのスクリプトを1回実行します。`-- PROGRAM ...`を指定した場合も同じです。引数を付けていない`gladterm`も、新しいローカルシェルを起動するときにこれを実行します。GladTermは新しいウィンドウを対象にするための`GLADTERM_WINDOW`を設定します。セッションへの接続、復元、管理対象のチャットの起動、`--detach`、明示的な`--socket`の指定、追加タブではこのフックは実行されません。無効にするにはファイルを削除してください。1回の起動だけスキップするには`GLADTERM_NO_STARTUP=1 gladterm open`を使います。

[`startup.lua`](extensions/startup.md)はサービスホストでPTYごとに環境やコマンドの変更を処理します。レイアウトスクリプトは複数のPTYを起動でき、それぞれ独自の起動フックを実行できます。動作中のサービスは独自の起動時の環境を使います。`GLADTERM_NO_STARTUP=1`を指定して新しいサービスを起動すると、PTYごとのフックも無効になります。

## ホスト上のセッションを管理する

これらのコマンドはセッションやウィンドウを起動します。セッションを終了させない限り、ウィンドウを閉じたあともセッションは動作し続けます。`gladterm close ID`はセッションを終了し、その履歴を削除します。同じサービスではその番号を二度と使いません。`gladterm list`にセッションが表示されなくなったら、`gladterm stop`でアイドル中のサービスを停止できます。次に起動すると1から数える新しいサービスが起動します。サービスを使わずにバージョンとソースのコミットを表示するには、`gladterm --version`を実行してください。

`gladterm [--socket PATH] COMMAND`を実行します。コマンドを指定しないとGladTermは[最後のウィンドウを復元する](guide/workspace.md#restore-a-window)か、1つのシェルを起動します。明示的に`gladterm open`を指定すると新規に起動し、保存済みのレイアウト、ウィンドウの位置や大きさは変更されません。既定の起動用プログラムやローカルプログラムの起動では必要に応じてサービスが開始されます。`--socket PATH`を指定すると明示的にサービスのソケットを選択し、自動起動が無効になります。SSHの転送やホスト側のパスについては[リモートアクセス](remote.md)を参照してください。

| コマンド | 効果 |
|---|---|
| `serve [--engine ENGINE]` | サービスをフォアグラウンドで実行します。`ENGINE`は`libghostty`（既定）または`alacritty`で、古いウィンドウのセッションなど[**端末エンジン**設定](guide/configuration.md)がないセッションだけに適用されます。[libghosttyを含まないビルド](vt.md)は常にAlacrittyを使います。 |
| `stop` | 維持されているセッションが1つも残っていない場合に限り、既定のローカルサービスを停止します。 |
| `list` | セッションID、PID、終了状態、操作権の状態を一覧表示します。 |
| `list --details` | プログラム、状態、操作権の状態、プロジェクトを表示します。 |
| `list --json` | インスタンスとセッションを含むサービスの概要を出力します。 |
| `open [OPTIONS] [-- PROGRAM ARG ...]` | 新しいセッションを起動します。既定はシェルです。デスクトップアプリを起動する前にIDを出力します。 |
| `attach ID [--watch] [VIEW OPTIONS]` | 維持されていたセッションを開きます。読み取り専用のタブには`--watch`を使ってください。 |
| `explain ID [--screen]` | エージェントの状態の判定に使われたイベントソースや[画面の規則](agents.md#status-of-agents-without-events)を出力します。`--screen`を指定すると規則が読み取ったテキスト、タイトル、進捗状況も出力します。 |
| `wait ID --until STATE[,STATE...] [--timeout SECONDS]` | [特定の状態になるまで待ちます](#wait-for-a-status)。入力の送信は行いません。 |
| `close ID` | ホスト上のセッションを終了し、削除します。先に作業を保存し、サービスとIDを確認してください。 |
| `mobile [--control]` | スマートフォンのクライアント向けのSSH強制コマンド。明示的に操作を有効にしない限り読み取り専用です。 |

`gladterm --no-plugins`、`open --no-plugins`、`attach --no-plugins`は、[フォルダー型プラグイン](worker.md#plugins-in-folders-experimental)なしでウィンドウを起動します。新しいセッションには`--cd DIR`、`--workspace NAME`、`--detach`を指定できます。ローカルセッションは既定では呼び出し元のディレクトリで起動します。`--socket`を使う場合は`open --cd`でホスト側の絶対パスのディレクトリを指定するか、省略してホストの既定値を使います。ワークスペースは、異なるディレクトリから起動したセッションをまとめます。`--detach`はセッションIDを出力し、ウィンドウを開かずに戻ります。あとから接続してビューを選んでください。

```sh
id=$(gladterm open --workspace Build --cd "$PWD" --detach -- /bin/bash)
gladterm list --details
gladterm attach "$id"
```

デスクトップアプリには`--ui gpui`、参照用グリッドには`--ui gtk`を使います。操作権を取得せずにセッションを閲覧するには`--watch`を使ってください。

### 状態を待つ

`gladterm wait`は、セッションが指定された状態のいずれかになると直ちに戻り、その状態を出力します。

```sh
gladterm wait 5 --until ready,approval --timeout 600
```

| 状態 | 意味 |
|---|---|
| `approval` | エージェントが承認または回答を求めています。`approval`または`blocked`を出力します。 |
| `ready` | エージェントがメッセージを待っています。`ready`または`completed`を出力します。 |
| `working` | エージェントが作業中です。 |
| `failed` | 状態を報告するエージェントで、ターンが失敗または中断されました。`failed`または`interrupted`を出力します。 |
| `exited` | プログラムが終了しています。セッションはまだ存在します。 |

| 終了コード | 意味 |
|---|---|
| 0 | セッションが指定の状態に達した。 |
| 1 | 引数が無効、またはサービスに接続されていない。 |
| 2 | 制限時間を超過した。 |
| 3 | セッションが閉じられたか不明である、またはほかの状態を待っている間に終了した。エージェントが約5秒前に終了した、フォアグラウンドから外れた、または置き換えられた場合も同様です（`exited`も待っている場合を除きます）。 |
| 4 | 5秒間状態を取得できなかった。たとえば、プログラムが既知のエージェントでない場合や、規則が認識する内容が何も表示されていない場合です。`exited`も待っているときはこの確認が無効になります。 |

`gladterm agent wait`はペインまたは呼び出し元の端末について同じ処理を行います。

コマンドはサービスに1秒間に2回問い合わせます。待機している人が誰もいなければ負荷はかかりません。約1秒未満しか続かない状態は見逃すことがあります。**画面から得られた`ready`はプロンプトの存在を示すものであって、作業が完了していることや正しいことを示すものではありません。** 結果そのものを確認してください。

### エージェントとプラグイン

| コマンド | 効果 |
|---|---|
| `gladterm claude`、`gladterm codex` | 非公開のローカルイベント経由でチャットに対応する元のプログラムを起動します。 |
| `gladterm inline claude`、`gladterm inline codex`または`gladterm inline opencode` | [現在のシェルでチャットを開く](agents.md#bash-and-zsh-shortcuts)。シェルはプログラムが終了するまで待機します。CodexとOpenCodeは`--`の後ろに対話操作用のオプションを指定できます。例：`gladterm inline codex -- --sandbox read-only`。 |
| `gladterm inline NAME --acp [--resume ID] [-- ARG ...]` | 現在のペインでローカルのACPサーバーを起動します。シェルに戻るには**ACPを終了**を使ってください。 |
| `gladterm run NAME [-- ARG ...]` | インストール済みの`NAME.chat.lua`を実行します。 |
| `gladterm run NAME --native [-- ARG ...]` | `claude`、`codex`または[`opencode`](agents.md#opencode-in-chat)用の組み込み連携を選びます。ほかの名前にはインストール済みのLuaアダプターを使います。Claude CodeとCodex用の組み込み連携では追加引数は受け付けません。 |
| `gladterm run NAME --acp [-- ARG ...]` | ローカルの`opencode acp`、`claude-agent-acp`、`codex-acp`、またはPATH内の絶対パスで指定されたディレクトリから見つかった別の名前付きstdioエージェントを実行します。 |
| `gladterm run NAME --acp --list-sessions [TEXT] [--cd DIR] [-- ARG ...]` | PTYを使わずにディレクトリ内の保存済みの会話を一覧表示します。テキストを指定すると、表示されるタイトルとIDを、大文字と小文字を区別せずに絞り込めます。 |
| `gladterm run NAME --acp --resume ID [--cd DIR] [--detach] [-- ARG ...]` | エージェントのセッションIDを使って[保存済みのACP会話を続ける](agents.md#continuing-a-saved-acp-conversation)。 |
| `gladterm plugin list` | インストール済みのプラグインを表示します。 |
| `gladterm plugin install NAME.chat.lua` | 信頼できる[チャットアダプター](extensions/chat.md)を、コマンド開始時の内容でインストールします。更新前に既存のコピーを確認してください。 |
| `gladterm plugin install FOLDER` | [フォルダー型プラグイン](worker.md#plugins-in-folders-experimental)をインストールします。オフのままです。 |
| `gladterm plugin remove NAME` | インストール済みのファイルを`length.chat.lua`などの拡張子を含むファイル名で指定して削除するか、オフになっているフォルダー型プラグインをIDで指定して削除します。 |
| `gladterm plugin replay NAME EVENTS.jsonl` | ローカルの記録を使い、インストール済みのチャットアダプターをオフラインでプレビューします。 |

エージェントの起動には上述の新規セッション用のオプションを使用できます。通常のプロセスとして起動するには`gladterm open -- claude`または`gladterm open -- codex`を使ってください。イベントの処理については[エージェント連携](agents.md)、アダプター、スクリプト、プラグインの開発については[拡張機能ガイド](extensions/README.md)を参照してください。
