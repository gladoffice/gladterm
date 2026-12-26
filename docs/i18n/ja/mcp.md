# GladTermのMCPサーバー

MCPクライアントから、ローカルのGladTermウィンドウの状態を調べられます。また、信頼できるクライアントには、**1つ**のウィンドウに限り、既存のペインへのフォーカス移動や並べ替えを許可できます。サーバーはデスクトップホスト上で、GladTermを実行しているユーザーとして起動してください。通信には標準入力と標準出力を使い、ネットワークポートは開きません。

レイアウトの変更には、ローカルのペインだけで構成されたウィンドウが必要です。SSHのペインが混在するウィンドウでは、ローカルのペインのIDを明示してください。

## クライアントを接続する

クライアントが`mcpServers`を使用する場合は、設定に次の項目を追加してください。クライアントのPATH上で実行ファイルが見つからない場合は、`gladterm`を実行ファイルの絶対パスに置き換えてください。

```json
{
  "mcpServers": {
    "gladterm": { "command": "gladterm", "args": ["mcp"] }
  }
}
```

クライアントに、ウィンドウを一覧にして、それぞれでアクティブなペインを表示するように依頼してください。既定の設定で利用できるのは読み取り専用ツール1つです。チェックアウトしたソースから結果を直接確認するには、GladTermのウィンドウを開き、別の端末で次のコマンドを実行してください。

```sh
./gladterm mcp <<'MCP'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"check","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"gladterm_list_windows","arguments":{}}}
MCP
```

応答3の`result.structuredContent.windows`を確認してください。各`window`はローカルのワークスペースを表す数値IDです。同じプロセス内でも、ワークスペースが2つあればIDは異なります。`panes`の各項目には、そのウィンドウ内での`pane`のID、1から数えた現在の`tab`の位置（タブの外にある場合は`null`）、および`active`、`watching`、`rows`、`cols`が含まれます。`content`しか表示しないクライアントのために、同じJSONをテキストとしても返します。ウィンドウとペインのIDは一時的なものです。タブを並べ替えたら一覧を更新してください。

## レイアウト変更を許可する

`12345`を現在のウィンドウIDに置き換え、クライアントからMCPサーバーを再起動してください。

| サーバーの引数 | 許可される操作 |
| --- | --- |
| `["mcp"]` | ローカルの全ウィンドウのメタデータを読み取る |
| `["mcp","--window","12345"]` | 指定のウィンドウのメタデータだけを読み取る |
| `["mcp","--window","12345","--layout"]` | 指定のウィンドウに限り、メタデータを読み取り、レイアウトを調整する |

クライアントからツールの呼び出し時にアクセス範囲を変更することはできません。ウィンドウを開き直したら、現在のIDを調べてください。プロセスの終了後、同じ番号が再利用されることがあります。**フォーカスを変えると、次に押すキーの入力先が変わります**。人が同じウィンドウで入力する場合は、クライアント側の確認を有効にしてください。レイアウトを変えると、実行中のTUIの表示サイズが変わる場合もあります。

| ツール | 引数の例 | 動作 |
| --- | --- | --- |
| `gladterm_list_windows` | `{}` | 上記のメタデータを返します |
| `gladterm_activate_pane` | `{"pane":3}` | 一覧の指定したペインにフォーカスを移します |
| `gladterm_activate_tab` | `{"tab":2}` | 2番目のタブを選択します |
| `gladterm_layout` | `{"action":"pane.balance"}` | アクティブなタブの分割を均等な大きさに戻します |

`--layout`を付けない場合は、最初のツールだけを利用できます。レイアウトツールには、次の一覧から操作を1つ指定してください。

| 目的 | 操作 |
| --- | --- |
| タブを切り替える | `tab.next`、`tab.previous`、`tab.last` |
| タブを並べ替える | `tab.move_left`、`tab.move_right` |
| ペインにフォーカスを移す | `pane.next`、`pane.left`、`pane.right`、`pane.up`、`pane.down` |
| ペインのサイズを変える | `pane.widen`、`pane.narrow`、`pane.taller`、`pane.shorter`、`pane.zoom`、`pane.balance` |
| ペインを再配置する | `pane.rotate`、`pane.to_tab`（既存のペインを独立したタブに移す） |

どのツールも、タイトル、端末のテキスト、サービスのインスタンスID、セッションID、クリップボードの内容を公開しません。PTYの起動、シェルコマンドの実行、入力の送信、確認要求の承認もできません。これらの制限は、このMCPサーバーに対するものです。シェルでコマンドを実行できるエージェントは、代わりに[コマンドライン](cli.md)を使用できます。その場合は[エージェントの権限](cli.md#permissions-of-agents)が適用されます。この権限の設定は、サーバーを起動するエージェントにも適用されます。

## プロトコルとトラブルシューティング

- [標準入出力による通信](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio)では、UTF-8のJSON-RPC 2.0メッセージを1行につき1件受け付けます。上限は改行込みで1 MiBです。上限を超えた行は、次の改行まで破棄します。サーバーを停止するには標準入力を閉じてください。呼び出しは順番に実行されます。通知には応答せず、通知によって操作が実行されることもありません。すでにウィンドウに送信した操作は、キャンセルしても取り消せません。
- [リクエスト単位で通信するクライアント](https://modelcontextprotocol.io/specification/2026-07-28/basic/index)は、[server/discover](https://modelcontextprotocol.io/specification/2026-07-28/server/discover)、`ping`、`tools/list`、`tools/call`を使用できます。リクエストごとに`params._meta`に`"io.modelcontextprotocol/protocolVersion":"2026-07-28"`と`"io.modelcontextprotocol/clientCapabilities":{}`を指定してください。対応していないバージョンを指定すると`-32022`が返ります。
- [ハンドシェイクを行うクライアント](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle)は、例のように`initialize`で`2025-11-25`、`2025-06-18`、`2025-03-26`のいずれかをネゴシエーションしたうえで、`notifications/initialized`を送信できます。
- 不明なツールのエラー（`-32602`）が出る場合は、`tools/list`と起動時のフラグを確認してください。`result.isError: true`の場合は、引数がツールのスキーマと合っているか確認し、ウィンドウの状態をもう一度調べてください。ペインやタブが複数ないと実行できない操作もあります。失敗した呼び出しは、状態を確認せずに繰り返さないでください。特に、状態の切り替えやペインの回転には注意してください。
