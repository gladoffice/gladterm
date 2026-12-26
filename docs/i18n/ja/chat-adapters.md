# プログラムにGladTermのチャットを追加する

`NAME.chat.lua`ファイルをインストールすると、組み込みの会話一覧、Markdown表示、ツールカード、下書き、引用、履歴、[チャットフック](worker.md#add-lua-hooks-to-built-in-chat)を使えます。GPUIの再ビルドは不要です。プログラムは元のPTYで動き続けます。**F6**でチャットと端末を切り替えてください。

| 手元にあるもの・必要な機能 | 始め方 |
|---|---|
| 画面に出るテキストだけ | プログラムが信頼できる[イベントの取得元](#minimal-interface)を公開するまでは端末を使ってください。 |
| セッションごとに独立したイベントの取得元があり、既成の会話ビューを使いたい | 以下の手順で`NAME.chat.lua`を使ってください。 |
| 既存のチャットでプロンプトや応答を書き換えたい | [送信・表示フック](worker.md#add-lua-hooks-to-built-in-chat)を使います。 |

プログラムに動作するACP v1サーバーが既にある場合は、Luaアダプターを作らずに[双方向ACPセッションを開始](agents.md#two-way-acp)できます。以下の`source = "acp"`オプションは、既存ファイルの通知を読み取るだけです。

## モデルなしでチャットを試す

[length.chat.lua](../plugins/length.chat.lua)の内容を確認し、リポジトリのルートから次のコマンドを実行してください。

```bash
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

入力欄に`hello`と入力して**Enter**を押してください。この例ではBash Readlineで1行を読み取り、文字数を数えます。応答には**5**が太字で表示されます。**F6**を押し、端末で数文字入力してからもう一度**F6**を押します。端末に戻って入力行を消すまで、チャットからの送信は一時停止されます。この例が入力内容をコマンドとして実行することはありません。

ローカルのウィンドウで**Ctrl+Shift+X**を押し、`length.chat.lua`を選んで**チャットタブを開く**をクリックしてもかまいません。キーボードでは、矢印キーで移動し、**Space**で選び、**Enter**で起動します。新しいタブには専用のPTYが作られ、元のタブのプロセスと下書きは変わりません。`--socket`で開いたウィンドウでは、ローカルで起動する選択肢は表示されません。

[OpenCode 2の例](../plugins/opencode/README.md)は、元のTUIとサーバー側のプラグインを組み合わせます。利用できるイベントはアプリケーションによって異なります。この例では付属のJavaScriptファイルをOpenCode自身が読み込みます。通常使う分には[OpenCodeにチャットが組み込まれている](agents.md#opencode-in-chat)ため、この例は不要です。

## 最小限のインターフェース

この例では、プログラムが`--events FILE`を受け取り、指定ファイルにUTF-8のJSONL形式でレコードを追記することを想定しています。引数とイベントの対応付けは自分のCLIに合わせてください。プログラムにイベント用のインターフェースがなければ、別の信頼できる公開データソースを探してください。

```lua
chat = { title = "My Agent", program = "my-agent" }

function launch(ctx)
    return { argv = { "my-agent", "--events", ctx.events } }
end

function handle(row)
    if row.kind == "answer" then
        return { session = row.session, type = "message",
                 id = row.id, text = row.body }
    end
    return { type = "skip" }
end
```

- `NAME`はファイル名から`.chat.lua`を除いた部分です。先頭がASCIIの英字または数字の、一意の名前を使います。
- `launch(ctx)`は新しいPTYで1回だけ実行され、`ctx.cwd`、`ctx.args`、`ctx.events`、`ctx.plugin_dir`を読み取れます。空でない引数配列`argv`を返します。必要に応じて、環境変数名と文字列値のテーブル`env`も返せます。ランチャーは引数配列からプログラムを直接起動します。**自分の権限でコマンドを実行できるため、信頼できるコードだけをインストールしてください**。
- `handle(row)`は別のワーカースレッドで動作します。元のレコード1件につきイベント1件または`{type="skip"}`を返します。無関係だと判断できたレコードだけを飛ばしてください。画面のテキストから承認や待機状態を推測しないでください。送信を制御するアダプターが未知の状態に出会ったら、`busy`イベントを返すか`error("…")`を呼び出します。
- **F5**でインストール済みのファイルを再読み込みし、新しいLuaステートを作成してイベントファイルを先頭行から再生します。履歴とライブ更新で同じ入力が常に同じ結果になるように対応付けてください。端末に切り替えるとワーカースレッドは解放されます。起動コマンドやプログラムのイベント監視機構を変えた場合は、新しいセッションを開始してください。
- GladTermはプラグインを`${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/plugins`にインストールします。ローカルのコピーを削除するには`gladterm plugin remove NAME.chat.lua`を実行してください。開いているビューは、次のビュー切り替え時か再読み込み時にそのコピーの参照を解放します。**通常のシェルでプログラム名を入力して起動しただけでは、イベントの取得元は設定されません**。

## イベント

入れ子のないテーブルを返してください。`skip`以外のすべてのレコードでは、`session`と`type`に空でない文字列が必要です。1つのイベントファイルに含めるのは1つのセッションだけです。IDにも空でない文字列を使います。Rustプログラムでは[`Record`と`Event`](../native-ui/plugin-api/src/harness.rs)をシリアライズし、`function handle(row) return row end`で各行をそのままLuaに通せます。

| `type` | その他のフィールド | 動作 |
|---|---|---|
| `submitted` | `text`（任意） | ユーザーからの送信を1件受け取ったことを示します。既定ではマーカーだけを記録してください。GladTermがこのタブから送った本文を補います。 |
| `message.delta` | `id`、`text` | このIDのメッセージにテキストを追加します。 |
| `message.end` | `id` | ストリーミング中のメッセージを終了し、それまでに届いたテキストを保持します。 |
| `message` | `id`、`text` | 完成したメッセージ全文を単独で渡すか、それまでの差分を置き換えます。ストリームの最後は`message`か`message.end`で閉じます。 |
| `tool` | `id`、`name`、`phase` | 対応するツール呼び出しをその場で更新します。有効なフェーズは`pending`、`in_progress`、`completed`、`failed`です。 |
| `permission`、`resolved` | `id` | 権限要求を開くか、解決済みにします。GladTermは同時に届いた要求をIDで区別します。 |
| `idle`、`busy`、`failed`、`interrupted` | なし | プログラムの状態を更新します。送信できるのは、明示的な`idle`イベントがあり、保留中の権限要求がない場合だけです。 |

既定ではツール引数、認証情報、推論、ユーザーが入力した原文をイベントファイルに記録しないでください。Luaで処理される前の生ログは平文で存在します。セッションが閉じると、サービスが一時ディレクトリを削除します。

各Luaアダプターの元ログは最大1 MiBです。Luaから一度に返せるテーブルは256 KiB、対応付け後のデータの合計は4 MiBまでです。上限に達した場合は端末で続けてください。個々のLua呼び出しの制限については[ワーカーのドキュメント](worker.md#add-lua-hooks-to-built-in-chat)を参照してください。ワーカーは各レコードの処理を始める前に、そのバッチの残り時間を確認します。初回の再生では1秒、ライブ更新では1バッチにつき350 msまでです。

## 入力方法

1. **下書き専用**：`title`と`program`だけを設定します。**Enter**で改行します。下書きをコピーし、**F6**を押して元の入力画面を確認してから貼り付けてください。チャットの閲覧やビューの切り替えはPTYの入力に影響しません。
2. **固定の1行プロンプト**：`chat.prompt`に、たとえば`"Text> "`を指定します。1行ずつ読み込み、ブラケットペーストを有効にし、固定のプロンプトを使うプログラムでのみ使ってください。プロンプトは表示可能なASCIIで1～128バイトとし、末尾のスペースもすべて含めます。入力が受理されるたびに`submitted`を、処理が終わると`idle`を発行します。受理を確認できなければGladTermは下書きを保持し、自動再送しません。再送する前に端末を確認してください。
3. **組み込みのイベント形式**：`chat`に`source = "acp"`を設定すると、1つのセッションのACP `session/update`通知を読み取ります。この方式で下書きはコピー専用となり、双方向ACP接続は開きません。`source = "claude"`または`source = "codex"`ではプログラム名が取得元と一致し、ファイルがGladTermの[Claude](../src/bin/gladterm-claude.rs)または[Codex](../src/bin/gladterm-codex/events.rs)監視機構の形式に従っている必要があります。3つの形式ではいずれも`prompt`を省略します。`handle`は不要です。イベントの取得元は引き続きランチャーが用意し、CLIは該当のプロトコルに対応している必要があります。

操作権を持つローカルタブでは、チャットを自動で開けます。Luaアダプターはアプリケーションでブラケットペーストが有効になると切り替えを試みます。端末表示のままなら**F6**を押してください。チャットが空なら**F6**でログイン画面、信頼の確認、CLIのエラーを調べてください。直接送信を要求できるのは、インストール済みでGladTermが自動的に関連付けたチャットアダプターだけです。ログを手動で接続しても入力権限は付きません。

固定プロンプトを使う場合、GladTermはフォアグラウンドのプログラム、アクティブなウィンドウ、編集中・文字変換中かどうか、元の端末画面のプロンプト行が空かどうか、カーソル位置、その下の空行、イベントファイルと画面のリビジョンを確認します。全画面モード、マウス入力を取得中、入力に改行がある場合、またはプログラムを特定できない場合は送信を一時停止します。送信フックがテキストを書き換えたら、内容を確認し、もう一度確定してください。GladTermはブラケットペーストと**Enter**をまとめ、条件を確認したうえで一度だけ書き込みます。

プログラムが画面にもイベントストリームにも出さない状態は、これらの確認では検出できません。PTYへの書き込みとログの更新が別々のタイミングで起こる場合もあります。非表示の下書きを持つプログラム、承認画面が通常のプロンプトと似ているプログラム、入力モードが複数あるプログラムには、汎用的なプロンプト照合を使わないでください。複雑なTUIに新しいカーソルやスタイルの検出処理を追加するには、引き続きRustが必要です。

## オフラインで再生する

```bash
file=$(mktemp)
printf '%s\n' '{"event":"input"}' '{"event":"length","n":1,"size":5}' '{"event":"ready"}' > "$file"
./gladterm plugin replay length "$file"
rm "$file"
```

このコマンドはインストール済みのチャットプラグインと現在の表示フックを読み込み、状態、段落、グループをJSONで出力します。`launch`を実行せず、ウィンドウもPTY接続も開かず、入力も送りません。テストファイルの最終行を改行で終えてください。

再生では、メッセージ、ツールの更新、権限の状態を確認できます。フォアグラウンドプロセスの検出、画面認識、入力は実際の端末でテストしてください。[GUIテスト](../native-ui/tests/harness.py)も参照してください。

### Replay Claude Code and Codex

The [desktop samples](../native-ui/tests/chat_samples/) come from stock Claude Code 2.1.353 and Codex 0.179.0 running under GladTerm on Linux. A loopback test server supplied a simulated request to write a file in a temporary project. The installed CLIs displayed the prompts and permission choices. GladTerm recorded the styled terminal rows and its own projected event stream. No signed-in sessions or production model responses are involved.

Run the offline checks from the repository root with the [desktop build dependencies](../native-ui/README.md) installed. They work without either CLI.

```bash
(cd native-ui && cargo test --release --locked recorded_cli_)
```

The tests distinguish an empty prompt from a real draft containing the exact Codex placeholder. Pressing **Home** can make them look identical. In this case Chat pauses sending and leaves the draft in the terminal. The tests also check that the permission request blocks input and that rejecting it leaves the same interrupted state after reopening Chat.

To capture a new CLI version, first build GladTerm and its desktop client. Run each command separately in a checkout with the indicated CLI on your path.

```bash
native-ui/tests/run.sh native-ui/tests/chat_capture.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/chat_capture.py codex "$(command -v codex)"
```

[The capture script](../native-ui/tests/chat_capture.py) uses a fresh home directory, control socket and X display. It checks that pressing **Enter** in Chat leaves the request pending. It then opens the full terminal, presses **Escape** and checks that no file was created. Each command writes or replaces the JSON sample for that version. Only three rows per state are retained. Row numbers are relative to that strip, uniform divider cells are combined, and event IDs are replaced with local identifiers. Review the saved data for identifying details before adding a sample to `CAPTURES` in [chat.rs](../native-ui/src/chat.rs).

#### Recorded conversations

The [recordings](../native-ui/tests/chat_replay/) are written by hand after the formats of the versions below. Each step holds one hook of Claude Code or one app-server message of Codex, and says when a dialog opens or closes and when the program can take a prompt. The launchers turn the steps into journals, and the desktop compares what Chat shows with what the program showed. For Claude Code it also reads the transcript, as Chat does when `claude` was typed in a shell. A test fails if Chat or **Sessions** looks free while a dialog waits or the program works, or if Chat shows text marked as private.

```bash
cargo test --release --locked replay
(cd native-ui && cargo test --release --locked replay::)
```

After a deliberate change to a launcher, set `GLADTERM_UPDATE_REPLAY=1` for the first command to write the journals again. Review the difference.

#### Orders of arrival

Events and screens reach Chat separately. The desktop tests replay each recording against the captured screens of every CLI version in `CAPTURES` and vary the order without any randomness:

- After every event, Chat meets every screen: the empty prompt, a permission request, a command to approve, a question, a plan, a draft, a draft with the cursor at its start, earlier output, a half drawn prompt, an unknown screen and an ended program. This covers all delays between the two.
- Each event is lost once and repeated once. Replies and results of Claude Code also arrive late, because it does not wait for those hooks.
- Chat reopens after each event.

A test fails if Chat can send into anything but an empty prompt, can send between a request and its dialog, offers an answer that the program did not ask for, or would send a message into another conversation. It also fails if a turn, a reply or the outcome of a call is lost, repeated or out of order. In the recorded order, the status must match the program after every step: ready, working, waiting, interrupted or failed. The checks call the same functions as the window. A failure names the CLI versions and prints the shortest list of events that still shows the problem.

Chat stops and leaves the conversation in Terminal if an event is repeated that must not be, such as a part of a reply, or if the start of a turn or a conversation is lost. The tests accept that only for these events.

To cover a new kind of dialog, add its screen to `screens` in [replay.rs](../native-ui/src/worker/replay.rs) and name it in `dialog_of`. A step can say `answered` when the dialog closed before any event reports it.

To compare versions, stock CLIs ran the same script against a loopback test server in temporary home directories on Linux. No model was paid for. Claude Code sent the same 77 hooks with the same fields in all four versions.

| Recorded behavior | Claude Code 2.1.354–2.1.357 | Codex 0.179.0 |
| --- | --- | --- |
| Replies, calls and failed calls in the order of the program | Yes, even when hooks finish out of order | Yes |
| Messages typed during a turn | Yes | Yes |
| **Esc** during a call or a reply | Yes | Yes. Chat can send again at once. A command that ends during the next turn keeps its place. |
| Approval, rejection, questions | Yes, with the question and answer | Yes. A question blocks sending. Chat shows it only as a [form](agents.md#answer-questions-and-permission-requests-in-chat) while it is open. |
| Plans | Full plan below the call | Checklist and proposed plan |
| Failed requests | Error of the program | Error of the program. Retries stay **Working**. |
| Compaction | Yes | Yes |
| Subagents and background tasks | One line for each result. Stopping a subagent also ends its request. | Start of each agent |
| Pictures and long output | Name of the call. Output stays in the program. | Same |
| Resumed conversation | New messages. Earlier ones only if `claude` was typed in a shell. | New messages |
| `/compact`, `/init` and `/review` | Yes. Local commands such as `/status` stay in the program. | Yes |
| `!` shell commands | Only if `claude` was typed in a shell | Yes |
| Journal rotation and partial records | Yes | Yes |

Claude Code 2.1.353 has only the drafts and approval sample above. Claude Code runs no hook for a call that it refuses before asking, so a managed session leaves out that call. Codex reports `sleep` and calls between agents that Chat leaves out too.

The orders of arrival leave out OpenCode, whose log has one writer, and Antigravity, which has no log. For OpenCode only the recorded order is checked. The recordings do not cover the keys that answer a dialog, a dialog that opens more than a second after its event, or a program that changes its conversation on screen before it reports the change. When `claude` was typed in a shell, only the transcript is replayed. Separate tests check prompts that wrap, or that a resized program has not drawn again. Sending waits in both cases.
