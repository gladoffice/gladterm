# LinuxでGladTermをカスタマイズする

GladTermを開き、ローカルシェルを使用します。各例は、
`examples/`と`plugins/`が見えるGladTermのソースディレクトリで開始してください。
シェルから`gladterm`が見つからない場合は`~/.local/bin/gladterm`を使用するか、
ビルド済みのチェックアウトであれば`./gladterm`を使用します。[GladTerm Daily](daily.md#what-stays-separate)には、
専用のコマンドとフォルダーがあります。信頼できるスクリプトだけを実行してください。

## 1つのスクリプトで3つのシェルを開く

```sh
gladterm lua examples/window.lua "$PWD"
```

新しい**Development**タブでは、左側に1つ、右側に2つの
シェルが開きます。3つとも現在のディレクトリで起動します。**Ctrl+Shift+Space**を押して
移動してください。元のタブは開いたままです。

どのように動くかは[window.lua](../examples/window.lua)を開いて確認してください。
最初の引数は`arg[1]`になり、各シェルにディレクトリとして渡されます。
独自の2ペイン構成を作るには、コピーを`my-layout.lua`として保存し、`"Development"`を
プロジェクト名に変更し、`direction = "down"`を含む行を削除してください。
試すには`gladterm lua my-layout.lua "$PWD"`を実行します。実行するたびに新しい
タブが作成されます。他のアクションについては[ウィンドウのスクリプト](cli.md#trusted-lua-scripts)を参照してください。

### スクリプトを自動実行する

通常、GladTermは`~/.config/gladterm/`を検索します。`XDG_CONFIG_HOME`に
絶対パスを設定している場合は、その`gladterm`サブディレクトリを使用してください。
変更したい内容に応じてフックを選択します。

- 新しいローカルウィンドウの最初のタブに名前を付けるには、`window.lua`に`gladterm.set_tab_title("Work")`を
  記述します。`gladterm open`を試してください。保存済みのレイアウトの復元時は、
  この[ウィンドウフック](cli.md#on-startup)がスキップされます。
- 新しいセッションごとに環境を変更するには、`startup.lua`に`env.MY_PROJECT = "demo"`を
  記述します。新しいシェルタブを開いて`echo "$MY_PROJECT"`を実行してください。
  実行中のシェルへの再接続時には、この[セッションフック](startup.md)がスキップされます。

他の設定を保持するため、既存ファイルがあればその場で編集してください。
今後のウィンドウやセッションへの変更を取り消すには、例の行を削除してください。

## サイドパネルに独自のコマンドを置く

ドックに固定したビューはタブを切り替えても表示され続けます。まずは
[スニペットビュー](../plugins/views/snippets.lua)を試してください。このビューはコマンドを実行せずに
コピーします。

```sh
case "$XDG_CONFIG_HOME" in
  /*) views="$XDG_CONFIG_HOME/gladterm/views" ;;
  *)  views="$HOME/.config/gladterm/views" ;;
esac
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

既存ファイルを置き換えるかどうか尋ねられた場合は、**n**と答えると変更を保持できます。
**Ctrl+Shift+P**を押し、**snippets**を検索して**Enter**を押してください。
**Show Rust checks**をクリックし、続いて最初の行の**コピー**をクリックします。
テキストエディターに貼り付けると`cargo check --workspace`が表示されます。

**snippets**のヘッダーを端末の右端へドラッグすると、ペインが分割されます。
もう一度**コピー**をクリックします。同じRustリストが開いたままです。タブを切り替えても
表示されるように戻すには、**snippets**を選択して最上位のタブを右クリックし、
**ビューを右ドックに移動**を選択してください。[ペインのその他の操作](guide/workspace.md#launch-a-tab-or-split)

カスタマイズするには、`echo "$views/snippets.lua"`を実行してファイルのパスを取得します。
そのファイルをエディターで開き、
`"git status --short --branch"`を`"pwd"`に置き換えます。保存して
パネルの**再読み込み**をクリックしてください。Gitリストが開き直され、先頭に`pwd`が表示されます。ビューを削除するには、
閉じてそのコピーを削除します。[その他のビューの例](worker.md#add-a-custom-docked-view)

## チャットアダプターを起動する

インストールする前に[例](../plugins/length.chat.lua)を確認してください。

```sh
gladterm plugin install plugins/length.chat.lua
gladterm run length
```

メッセージを送信し、返された長さを確認します。インストール済みのコピーは`gladterm plugin remove length.chat.lua`で削除できます。インターフェースについては[チャットアダプター](chat-adapters.md)を参照してください。
