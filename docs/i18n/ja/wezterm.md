# WezTermからGladTermへの移行

まずは[Linux上にローカルウィンドウを1つ開いて](guide/README.md#first-launch)始めてください。シェルの設定はそのまま使えます。キー割り当てはGladTermで設定し直し、スクリプトはその目的に合わせて移植します。GladTermは`wezterm.lua`を読み込まず、WezTermのマルチプレクサーからの接続も受け付けません。ほかの端末と実行中のPTYを共有することもできません。

- **コマンドを探す**にはCtrl+Shift+Pを押します。ラベル、操作ID、ショートカットで検索できます。Ctrl+Shift+Xは「プラグイン」を開きます。
- **キー割り当てを変更する**にはCtrl+Alt+Kを押します。ヘルプはCtrl+Alt+Hです。インストール済みビルドで使える操作IDは`gladterm actions`で確認できます。
- **プログラムの実行を続ける**には、Ctrl+Shift+Wを押して**実行を続ける**を選ぶか、コマンドパレットで**ペインを切り離す**を選んでください。Ctrl+Shift+Oで現在のホストのセッション一覧を開いて再接続できます。
- 管理対象のTUIセッションで**元の画面に戻る**にはF6を押してください。[ライブACPセッション](extensions/chat.md#live-acp)では、代わりに診断画面が開きます。実行中のTUIから別のACPの会話を始めた場合は、元のタブに戻ってください。

[スクリプト](#port-a-script)・[キー](#move-your-key-bindings)・[CLI](#control-a-window-from-the-shell)・[イベント](#replace-window-event-handlers)・[リモートセッション](#move-between-machines)・[端末の動作](#check-terminal-behavior)へ移動できます。

## スクリプトを移植する

まず、何に対して変更を加えるかを決めてください。**セッション**はホスト上で動きます。**ペイン**には端末セッションまたはツールを表示できます。**タブ**には[分割と重ね合わせを使ったレイアウト](guide/workspace.md#arrange-existing-views)が入ります。同じセッションを開き直しても、以前とは別のペインやタブに表示されることがあります。ホストのセッション番号が有効なのは、番号を発行したサービスのインスタンス内だけです。ペイン番号はウィンドウごとの番号で、タブのインデックスは並べ替えで変わりうる表示位置です。

| WezTermの機能 | GladTermでの方法 |
|---|---|
| [Mux](https://wezterm.org/config/lua/wezterm.mux/index.html)でジョブを実行し続ける | `gladterm open --detach -- top`は、ウィンドウを開かずPTYを起動します。`gladterm list --json`で、切り離されたものを含めてホストのセッションを一覧表示します。`gladterm attach ID --watch`は読み取り専用のビューを開きます。 |
| [MuxWindow](https://wezterm.org/config/lua/mux-window/index.html)と[MuxTab](https://wezterm.org/config/lua/MuxTab/index.html)でプロジェクトの画面を配置する | [`gladterm cli`](cli.md#control-a-running-desktop)を使うか、開いているウィンドウを対象にLuaファイルを実行してください。GladTermは分割の配置とサイズをデスクトップ側に保存します。切り離したセッションを2つ作成しただけでは、並べて表示されません。 |
| [Window](https://wezterm.org/config/lua/window/index.html)で操作を実行する | ウィンドウ用のスクリプトで`gladterm.perform("pane.balance")`を使ってください。ウィンドウの配置、キーテーブル、IMEの状態、ウィンドウごとの任意の設定上書きに相当するLuaオブジェクトはありません。 |
| [Pane](https://wezterm.org/config/lua/pane/index.html)でプログラムを調べる | ペインを一覧表示し、端末のテキストを明示的に読み取ります。ホストのプロセス情報は`gladterm list --details`で調べてください。完全なセマンティックゾーンAPI、エスケープシーケンスを保持する選択、出力の注入に対応するAPIはありません。 |
| [GUIの起動時](https://wezterm.org/config/lua/gui-events/gui-startup.html)にタブを配置する | `gladterm lua FILE`で[ウィンドウ用のスクリプト](cli.md#trusted-lua-scripts)を手動実行します。自動化する前に[起動時の規則](cli.md#on-startup)を参照してください。そのスクリプトで作成する新しいPTYごとに、個別の起動フックが実行されます。 |
| 子プロセスの環境を設定する | [ホストの起動スクリプト](extensions/startup.md#global-startup)は分割した場合も含め、**新しいPTY**ごとに1回実行されます。`argv`、`cwd`、`env`を変更できます。再接続時にはこのスクリプトは実行されません。スクリプトの中から新しい端末を起動するのは避けてください。 |
| 内容に応じて操作する | [チャットアダプター](extensions/chat.md#write-an-adapter)でエージェントが明示的に送るイベントを処理します。 |

### タブを開いて分割する

GladTermのローカルウィンドウを1つ開きます。GladTermがフォーカスを移動しても次のコマンドを入力できるように、次のコマンドは別の端末で実行してください。ソースをチェックアウトして使う場合は、リポジトリのルートで`./gladterm`を使います。

```sh
gladterm cli list-windows
gladterm cli spawn --cwd "$PWD"
gladterm cli set-tab-title "Build"
gladterm cli split-pane --right --cwd "$PWD" -- top
gladterm cli perform pane.balance
gladterm cli list --json
```

**Build**タブにシェルと`top`が並んで表示されます。`top`を終了するには`q`を押してください。ウィンドウが複数ある場合は、`list-windows`でウィンドウIDを選び、残りのコマンドでは`cli`の直後に`--window ID`を追加してください。各コマンドは実行時にフォーカスのあるペインを使います。スクリプトの途中でペインを切り替えないでください。

一連の操作をまとめるには、次の内容を`layout.lua`として保存し、ローカルウィンドウを開いた状態で`gladterm lua layout.lua`を1回実行してください。[シェルを3つ使う例](../examples/window.lua)では、`top`を起動せずに同じAPIを使います。

```lua
local shell = gladterm.spawn({cwd = "/tmp"})
gladterm.set_tab_title("Monitor")
gladterm.split_pane({direction = "right", cwd = "/tmp", argv = {"top"}})
gladterm.perform("pane.balance")
gladterm.activate_pane(shell.pane)
```

プログラムを起動するときは引数の配列として渡してください。これなら、その時点でたまたまPTYから入力を読み取っているプログラムにシェルコマンドを送り込まずに済みます。信頼できるスクリプトだけを実行してください。

Rustに組み込むときは、同じ操作IDを[共通のRustカタログ](../control/src/lib.rs)に対応付けます。たとえば、`pane.balance`は`Action::Balance`です。`Action::ALL`を列挙すれば、ラベル、既定のショートカット、説明を使って操作の選択画面を作れます。

## キー割り当てを移す

[WezTermのキー割り当て一覧](https://wezterm.org/config/lua/keyassignment/index.html)には、別名や特定バージョンに固有の項目も含めて84の名前があります。次の表の左列では用途別に名前をまとめ、右列ではGladTermで近い操作とその違いを説明します。キーを割り当てられるコマンドは[デスクトップの操作カタログ](cli.md#actions)を参照してください。以下のマウス操作やシェルコマンドは、キーの代わりに使える方法です。

[WezTermの既定キー](https://wezterm.org/config/default-keys.html)から移行するときは、とくに次の違いに注意してください。

- プラス記号（**+**）にポインターを合わせ、分割方向を選んでから**端末**を選ぶとシェルが起動します。フォーカス移動には方向キーとの組み合わせ（**Ctrl+Alt+arrow**）を使います。
- **Ctrl+Shift+K**は[エディター](guide/workspace.md#edit-a-local-file)を開くか、既存のエディターにフォーカスを移します。スクロール履歴は消えません。**Ctrl+Shift+R**は名前の変更を開きます。
- **Ctrl+Shift+Space**でペインを順に切り替えます。**Ctrl+Shift+P**でコマンドパレットを開きます。
- **Ctrl+Alt+9**は10個以上のタブがあっても9番目を選びます。最後のタブを名前で探すには、Ctrl+Alt+Pを押して一致するタブを選んでください。`tab.last`が指すのは直前に使っていたタブです。

### タブ、ペイン、ワークスペース

| WezTermのキー割り当て | GladTermでの操作 |
|---|---|
| [`SpawnTab`](https://wezterm.org/config/lua/keyassignment/SpawnTab.html), [`SpawnCommandInNewTab`](https://wezterm.org/config/lua/keyassignment/SpawnCommandInNewTab.html) | `tab.new`（Ctrl+Shift+T）で、選択中の端末のカレントディレクトリにシェルを起動します。ディレクトリとプログラムを指定するには`cli spawn`を使ってください。 |
| [`SpawnWindow`](https://wezterm.org/config/lua/keyassignment/SpawnWindow.html), [`SpawnCommandInNewWindow`](https://wezterm.org/config/lua/keyassignment/SpawnCommandInNewWindow.html) | `window.new`（Ctrl+Shift+N）でシェル付きのウィンドウを開きます。別のプログラムを起動するには`gladterm open -- top`を使います。 |
| [`ShowTabNavigator`](https://wezterm.org/config/lua/keyassignment/ShowTabNavigator.html), [`ActivateTab`](https://wezterm.org/config/lua/keyassignment/ActivateTab.html) | `terminal.search_window`（Ctrl+Alt+P）でタブ、ペイン、端末の出力を検索します。Ctrl+Alt+1から9で、位置を指定して移動します。GladTermでは1から数えます。 |
| [`ActivateTabRelative`](https://wezterm.org/config/lua/keyassignment/ActivateTabRelative.html), [`ActivateTabRelativeNoWrap`](https://wezterm.org/config/lua/keyassignment/ActivateTabRelativeNoWrap.html), [`ActivateLastTab`](https://wezterm.org/config/lua/keyassignment/ActivateLastTab.html) | `tab.next`と`tab.previous`は端まで行くと反対側に戻ります。`tab.last`は直前にアクティブだったタブに戻ります。端で止まる専用の割り当てはありません。 |
| [`MoveTab`](https://wezterm.org/config/lua/keyassignment/MoveTab.html), [`MoveTabRelative`](https://wezterm.org/config/lua/keyassignment/MoveTabRelative.html) | タブを目的の挿入位置の線までドラッグします。`tab.move_left`と`tab.move_right`は1つ隣へ移動します。絶対位置を指定する引数はありません。 |
| [`SplitHorizontal`](https://wezterm.org/config/lua/keyassignment/SplitHorizontal.html), [`SplitVertical`](https://wezterm.org/config/lua/keyassignment/SplitVertical.html), [`SplitPane`](https://wezterm.org/config/lua/keyassignment/SplitPane.html) | `pane.split_right`、`pane.split_down`、`pane.split_left`、`pane.split_up`を使います。コマンドを指定するには`cli split-pane`を使ってください。 |
| [`ActivatePaneDirection`](https://wezterm.org/config/lua/keyassignment/ActivatePaneDirection.html), [`ActivatePaneByIndex`](https://wezterm.org/config/lua/keyassignment/ActivatePaneByIndex.html), [`PaneSelect`](https://wezterm.org/config/lua/keyassignment/PaneSelect.html) | Ctrl+Alt+arrowで隣のペインにフォーカスが移ります。`pane.next`と`pane.previous`は配置順にペインを切り替えます。`cli activate-pane`には**ペインID**を渡します。番号を重ねて表示する選択画面はありません。 |
| [`AdjustPaneSize`](https://wezterm.org/config/lua/keyassignment/AdjustPaneSize.html) | 分割線をドラッグするか、`pane.widen`、`pane.narrow`、`pane.taller`、`pane.shorter`を使います。これらの操作はサイズ制限の範囲で、該当する最も近い分割線を5パーセントポイント刻みで動かします。`pane.balance`は各分割を半分ずつにします。 |
| [`RotatePanes`](https://wezterm.org/config/lua/keyassignment/RotatePanes.html) | `pane.rotate`は各端末をレイアウト内の次の位置に移します。方向を指定する引数はありません。 |
| [`TogglePaneZoomState`](https://wezterm.org/config/lua/keyassignment/TogglePaneZoomState.html), [`SetPaneZoomState`](https://wezterm.org/config/lua/keyassignment/SetPaneZoomState.html) | `pane.zoom`（Ctrl+Shift+Z）で拡大表示を切り替えます。現在の状態を確かめずに切り替えを繰り返さないでください。 |
| [`CloseCurrentPane`](https://wezterm.org/config/lua/keyassignment/CloseCurrentPane.html), [`CloseCurrentTab`](https://wezterm.org/config/lua/keyassignment/CloseCurrentTab.html) | ペイン1つなら`pane.close`、タブ全体なら`tab.close`を使います。[タブのメニュー](guide/workspace.md#close-panes-and-tabs)には`tab.close_others`と`tab.close_right`もあります。これらは[閉じるときの設定](guide/configuration.md#closing)に従います。常にセッションを実行したままにするには`pane.detach`を使ってください。 |
| [`SwitchToWorkspace`](https://wezterm.org/config/lua/keyassignment/SwitchToWorkspace.html), [`SwitchWorkspaceRelative`](https://wezterm.org/config/lua/keyassignment/SwitchWorkspaceRelative.html) | `session.list`（Ctrl+Shift+O）を開いてGを押し、プロジェクト、ディレクトリ、またはワークスペース名（`--workspace NAME`）でグループ化します。接続するセッションを選んでください。グループはウィンドウ全体の非表示や順送りに使うものではありません。 |
| [`AttachDomain`](https://wezterm.org/config/lua/keyassignment/AttachDomain.html), [`DetachDomain`](https://wezterm.org/config/lua/keyassignment/DetachDomain.html) | `host.connect`（Ctrl+Shift+H）で「ホスト」を開きます。切り離しはビューごとに行ってください。[リモートセッション](#move-between-machines)を参照してください。 |

### 選択、入力、履歴

| WezTermのキー割り当て | GladTermでの操作 |
|---|---|
| [`SelectTextAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/SelectTextAtMouseCursor.html), [`ExtendSelectionToMouseCursor`](https://wezterm.org/config/lua/keyassignment/ExtendSelectionToMouseCursor.html), [`ClearSelection`](https://wezterm.org/config/lua/keyassignment/ClearSelection.html) | ドラッグで範囲を、ダブルクリックでトークンを、トリプルクリックで画面に見えている論理行を選択し、シングルクリックで選択を解除します。アプリケーションがマウス入力を処理する場合は、Shiftを押したまま選択してください。 |
| [`CompleteSelection`](https://wezterm.org/config/lua/keyassignment/CompleteSelection.html), [`Copy`](https://wezterm.org/config/lua/keyassignment/Copy.html), [`CopyTo`](https://wezterm.org/config/lua/keyassignment/CopyTo.html) | マウスボタンを離すとLinuxのプライマリ選択に反映されます。`terminal.copy`（Ctrl+Shift+CまたはCtrl+Insert）でクリップボードに書き込みます。選択したテキストは、ほかのデスクトップアプリから読み取れる場合があります。 |
| [`Paste`](https://wezterm.org/config/lua/keyassignment/Paste.html), [`PasteFrom`](https://wezterm.org/config/lua/keyassignment/PasteFrom.html), [`PastePrimarySelection`](https://wezterm.org/config/lua/keyassignment/PastePrimarySelection.html) | `terminal.paste`（Ctrl+Shift+V）はクリップボードから、`terminal.primary`（Shift+Insert）はプライマリ選択から貼り付けます。貼り付けの確認が表示されたら内容を確かめてください。 |
| [`OpenLinkAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/OpenLinkAtMouseCursor.html), [`CompleteSelectionOrOpenLinkAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/CompleteSelectionOrOpenLinkAtMouseCursor.html) | WebページまたはこのコンピューターのファイルへのOSC 8リンクや、`src/main.rs:12`などの行番号付きのパスは、Ctrlを押しながらクリック（macOSではCmdを押しながらクリック）すると開きます。全画面のプログラムではWebページだけが開きます。ポインターを合わせるとリンク先を確認できます。 |
| [`ActivateCopyMode`](https://wezterm.org/config/lua/keyassignment/ActivateCopyMode.html) | マウスで選択するか、**端末内を検索**で見つけた結果をコピーします。モードを切り替えてキーボードで範囲選択するカーソルはありません。 |
| [`QuickSelect`](https://wezterm.org/config/lua/keyassignment/QuickSelect.html), [`QuickSelectArgs`](https://wezterm.org/config/lua/keyassignment/QuickSelectArgs.html) | 相当する機能はありません。`terminal.find`で出力を検索して行をコピーするか、端末画面上でテキストを選択します。 |
| [`Search`](https://wezterm.org/config/lua/keyassignment/Search.html) | 端末では`terminal.find`（Ctrl+Shift+F）を使うと、別のウィンドウで現在の端末内の文字列をそのまま検索できます。複数のペインを横断して探すには、[検索対象のセッションを追加](guide/terminal.md#choose-sessions)してください。Alt+Cで大文字と小文字の区別、Alt+Rで正規表現の使用を切り替えます。Ctrl+Shift+Cで結果の行をコピーします。操作権のあるセッションでは、Enterを押すと検索ウィンドウを開いたまま該当箇所に移動します。 |
| [`ScrollByPage`](https://wezterm.org/config/lua/keyassignment/ScrollByPage.html), [`ScrollToTop`](https://wezterm.org/config/lua/keyassignment/ScrollToTop.html), [`ScrollToBottom`](https://wezterm.org/config/lua/keyassignment/ScrollToBottom.html) | Shift+PageUpまたはShift+PageDown、Shift+HomeまたはShift+Endを使います。これらの操作は通常のスクロール履歴が対象です。代替画面を使うプログラムは自分でスクロールを管理します。 |
| [`ScrollByCurrentEventWheelDelta`](https://wezterm.org/config/lua/keyassignment/ScrollByCurrentEventWheelDelta.html), [`ScrollByLine`](https://wezterm.org/config/lua/keyassignment/ScrollByLine.html) | `scroll.line_up`と`scroll.line_down`を割り当てると1行ずつ移動できます。ホイールの移動量は設定で変更してください。 |
| [`ScrollToPrompt`](https://wezterm.org/config/lua/keyassignment/ScrollToPrompt.html) | Ctrl+Shift+UpとCtrl+Shift+Downでプロンプト間を移動します。新しく開くBashとZshのタブでは[プロンプトにマーカーが付きます](startup.md#marks-of-prompts-and-commands)。 |
| [`ClearScrollback`](https://wezterm.org/config/lua/keyassignment/ClearScrollback.html), [`ResetTerminal`](https://wezterm.org/config/lua/keyassignment/ResetTerminal.html) | コマンドパレットで**スクロール履歴を消去**を選ぶか、`terminal.clear_scrollback`を割り当てます。表示中の画面は変えず、ホストのセッションにある過去の行をすべての利用者に対して消去します。端末のリセットに対応するデスクトップの操作はありません。`gladterm terminal reset --session N`を実行すると、画面とスクロール履歴が消去され、プログラムは動き続けます。 |
| [`SendKey`](https://wezterm.org/config/lua/keyassignment/SendKey.html), [`SendString`](https://wezterm.org/config/lua/keyassignment/SendString.html) | アプリケーションにキーを送るには実際にキーボードで入力します。`cli send-text`を使うと、別途入力条件を確認したうえで、ペインを指定してテキストを送れます。任意のキー入力を疑似生成する割り当てはありません。 |
| [`CharSelect`](https://wezterm.org/config/lua/keyassignment/CharSelect.html) | デスクトップの入力メソッドを使うか、システムの文字選択画面から貼り付けてください。 |

### コマンドパレット、キーマップ、入力ダイアログ

| WezTermのキー割り当て | GladTermでの操作 |
|---|---|
| [`ActivateCommandPalette`](https://wezterm.org/config/lua/keyassignment/ActivateCommandPalette.html) | `commands.open`（Ctrl+Shift+P）を使います。端末、アクティブな接続、または分割ペインが必要な操作もあります。 |
| [`ShowLauncher`](https://wezterm.org/config/lua/keyassignment/ShowLauncher.html), [`ShowLauncherArgs`](https://wezterm.org/config/lua/keyassignment/ShowLauncherArgs.html) | 登録済みコマンドはコマンドパレットから、セッションへの接続は`session.list`から、ローカルエージェントの起動は`chat.claude`や`chat.codex`から行います。ランチャー用のフラグを設定することはできません。 |
| [`DisableDefaultAssignment`](https://wezterm.org/config/lua/keyassignment/DisableDefaultAssignment.html), [`Nop`](https://wezterm.org/config/lua/keyassignment/Nop.html) | `keys.open`でショートカットを削除して、キーの割り当てを解除してください。するとアプリケーション側がそのキーを受け取る場合があります。キー入力を破棄する操作が作られるわけではありません。 |
| [`ActivateKeyTable`](https://wezterm.org/config/lua/keyassignment/ActivateKeyTable.html), [`PopKeyTable`](https://wezterm.org/config/lua/keyassignment/PopKeyTable.html), [`ClearKeyTableStack`](https://wezterm.org/config/lua/keyassignment/ClearKeyTableStack.html) | 操作ごとに個別に割り当ててください。ユーザー定義のモードのスタック、リーダーキーで始まるシーケンス、タイムアウトはありません。 |
| [`Multiple`](https://wezterm.org/config/lua/keyassignment/Multiple.html), [`EmitEvent`](https://wezterm.org/config/lua/keyassignment/EmitEvent.html) | Luaスクリプトに複数の操作を明記して呼び出してください。各呼び出しは個別の操作です。汎用のユーザーイベントバスや、1つのショートカットに複数の操作を割り当てる機能はありません。 |
| [`PromptInputLine`](https://wezterm.org/config/lua/keyassignment/PromptInputLine.html), [`InputSelector`](https://wezterm.org/config/lua/keyassignment/InputSelector.html), [`Confirmation`](https://wezterm.org/config/lua/keyassignment/Confirmation.html) | 名前の変更、検索、確認には、それぞれの目的に応じた組み込みダイアログがあります。任意のキーからダイアログのコールバックを呼び出す仕組みはありません。 |
| [`ReloadConfiguration`](https://wezterm.org/config/lua/keyassignment/ReloadConfiguration.html) | 設定、キー、テーマの変更は、開いているウィンドウにすぐに反映されます。F5ではチャットのフックを再読み込みします。ホストの起動ファイルは今後作成するPTYから適用されます。Luaをすべて一括で再読み込みする操作はありません。 |
| [`ShowDebugOverlay`](https://wezterm.org/config/lua/keyassignment/ShowDebugOverlay.html) | 診断情報を見るにはシェルからGladTermを起動してください。ウィンドウ内で対話操作できるLuaコンソールはありません。 |

### デスクトップウィンドウとフォント

| WezTermのキー割り当て | GladTermでの操作 |
|---|---|
| [`ActivateWindow`](https://wezterm.org/config/lua/keyassignment/ActivateWindow.html), [`ActivateWindowRelative`](https://wezterm.org/config/lua/keyassignment/ActivateWindowRelative.html), [`ActivateWindowRelativeNoWrap`](https://wezterm.org/config/lua/keyassignment/ActivateWindowRelativeNoWrap.html) | ウィンドウの切り替えにはデスクトップの機能を使います。`cli --window ID`は操作対象を選ぶもので、デスクトップ上のフォーカスを移すショートカットではありません。 |
| [`ToggleFullScreen`](https://wezterm.org/config/lua/keyassignment/ToggleFullScreen.html), [`StartWindowDrag`](https://wezterm.org/config/lua/keyassignment/StartWindowDrag.html) | 全画面表示には`window.fullscreen`を使います。ウィンドウを移動するには、タイトルバーの何もない部分をドラッグします。 |
| [`SetWindowLevel`](https://wezterm.org/config/lua/keyassignment/SetWindowLevel.html), [`ToggleAlwaysOnBottom`](https://wezterm.org/config/lua/keyassignment/ToggleAlwaysOnBottom.html), [`ToggleAlwaysOnTop`](https://wezterm.org/config/lua/keyassignment/ToggleAlwaysOnTop.html) | ウィンドウマネージャーが対応していれば、その重なり順の設定を使ってください。 |
| [`Hide`](https://wezterm.org/config/lua/keyassignment/Hide.html), [`HideApplication`](https://wezterm.org/config/lua/keyassignment/HideApplication.html), [`Show`](https://wezterm.org/config/lua/keyassignment/Show.html), [`QuitApplication`](https://wezterm.org/config/lua/keyassignment/QuitApplication.html) | 現在のデスクトップウィンドウには`window.minimize`または`window.maximize`を使います。ウィンドウを閉じると、[セッションをどう処理するか確認画面が表示されます](guide/configuration.md#closing)。アプリ全体を隠す、または終了するためのショートカットはありません。 |
| [`IncreaseFontSize`](https://wezterm.org/config/lua/keyassignment/IncreaseFontSize.html), [`DecreaseFontSize`](https://wezterm.org/config/lua/keyassignment/DecreaseFontSize.html), [`ResetFontSize`](https://wezterm.org/config/lua/keyassignment/ResetFontSize.html) | Ctrl+=、Ctrl+-、Ctrl+0でアクティブな端末画面の文字サイズを変更したり元に戻したりできます。既定値は`settings.open`（Ctrl+,）で設定します。 |
| [`ResetFontAndWindowSize`](https://wezterm.org/config/lua/keyassignment/ResetFontAndWindowSize.html) | `font.reset`は設定済みの文字サイズに戻します。ウィンドウのサイズは別に変更してください。 |

## シェルからウィンドウを操作する

[WezTermのCLI一覧](https://wezterm.org/cli/cli/index.html)には`wezterm cli`のサブコマンドが17個記載されています。下表のコードのうち、サブコマンドで始まるものは`gladterm cli --window ID`に続けて入力してください。`gladterm`で始まるものは単独で実行します。ウィンドウをまたいでスクリプトを流用する前に、`gladterm cli list-windows --json`で対象を確認してください。

| WezTermのサブコマンド | GladTermで相当する操作または代わりの方法 |
|---|---|
| [`list`](https://wezterm.org/cli/cli/list.html) | `list --json`は1つのウィンドウとそのペインを返します。ホストのセッションを別途一覧にするには`gladterm list --json`を使います。 |
| [`list-clients`](https://wezterm.org/cli/cli/list-clients.html) | `gladterm cli list-windows --json`はローカルウィンドウを表示します。ほかのマシンのクライアントは含まれません。 |
| [`spawn`](https://wezterm.org/cli/cli/spawn.html) | `spawn --cwd /tmp -- top`はタブを開きます。別のウィンドウにするには`gladterm open --cd /tmp -- top`を使います。 |
| [`split-pane`](https://wezterm.org/cli/cli/split-pane.html) | `split-pane --right --cwd /tmp -- top`はアクティブなペインを分割します。ほかの方向は`--left`、`--top`、`--bottom`（既定）です。新規作成と分割のどちらもペイン番号を返します。 |
| [`activate-tab`](https://wezterm.org/cli/cli/activate-tab.html) | `activate-tab --tab-index 1`は最初のタブを選択します。WezTermの0から始まる位置を変換してください。相対的に移動するには`perform tab.next`または`perform tab.previous`を使います。 |
| [`activate-pane`](https://wezterm.org/cli/cli/activate-pane.html) | `activate-pane --pane-id N`には、ウィンドウ内のペイン番号を指定します。切り離しや復元の後は番号を確認し直してください。 |
| [`get-pane-direction`](https://wezterm.org/cli/cli/get-pane-direction.html) | `get-pane-direction left`はアクティブなペインの左隣を調べます。 |
| [`activate-pane-direction`](https://wezterm.org/cli/cli/activate-pane-direction.html) | `activate-pane-direction right`は右隣のペインにフォーカスを移します。 |
| [`adjust-pane-size`](https://wezterm.org/cli/cli/adjust-pane-size.html) | `adjust-pane-size wider`で幅を広げます。ほかに`narrower`、`taller`、`shorter`を指定できます。いずれも一定の割合ずつ大きさを変えます。 |
| [`zoom-pane`](https://wezterm.org/cli/cli/zoom-pane.html) | `zoom-pane`はフォーカスのあるペインの拡大状態を切り替えます。 |
| [`move-pane-to-new-tab`](https://wezterm.org/cli/cli/move-pane-to-new-tab.html) | `move-pane-to-new-tab`はプログラムを再起動せず、分割内のペインを独立したタブに移します。 |
| [`set-tab-title`](https://wezterm.org/cli/cli/set-tab-title.html) | `set-tab-title "Tests"`でアクティブなタブの名前を設定します。 |
| [`set-window-title`](https://wezterm.org/cli/cli/set-window-title.html) | このウィンドウには`gladterm cli set-window-title "Build"`を使ってください。自動タイトルに戻すには`""`を指定します。 |
| [`rename-workspace`](https://wezterm.org/cli/cli/rename-workspace.html) | `gladterm open --workspace Web`でセッションを作成するときにグループ名を選んでください。一括での名前変更はできません。 |
| [`get-text`](https://wezterm.org/cli/cli/get-text.html) | `get-text --pane-id N`は、最後に取得した表示画面のスナップショットを読み出します。非アクティブなペインでは古い場合があります。履歴、範囲の指定、`--ansi`には`gladterm terminal read`を使ってください。 |
| [`send-text`](https://wezterm.org/cli/cli/send-text.html) | `send-text --pane-id N "hello"`はアクティブなペインを対象にします。改行は受け付けず、末尾にEnterも追加しません。ほかのペインに送る場合や、複数行やキーを送る場合は[`gladterm terminal send`](cli.md#terminals)を使ってください。TUIでは1文字でもコマンドが実行されることがあります。送る前に宛先を確認してください。 |
| [`kill-pane`](https://wezterm.org/cli/cli/kill-pane.html) | `gladterm pane close --pane N --keep`ではプログラムが実行を続けます。`--end`は接続中のすべてのクライアントに対してセッションを終了します。 |

ローカルのAIクライアントには、機能を限定した[`gladterm mcp`](mcp.md)の標準入出力インターフェースがあります。既定のツールはタイトルや端末のテキストを含めずに、ウィンドウとペインのメタデータを一覧表示します。`gladterm mcp --window ID --layout`を使うと、一部のレイアウト変更とフォーカス移動も許可されます。これらのツールで入力の送信、プログラムの起動、セッションの終了はできません。

## ウィンドウイベントのハンドラーを置き換える

[WezTermの12種類のウィンドウイベント](https://wezterm.org/config/lua/window-events/index.html)は[GUIイベント](https://wezterm.org/config/lua/gui-events/index.html)とは別のものです。[GladTermのウィンドウコールバック](automation.md#format-a-running-window-with-lua)には表示状態が変わるとスナップショットが渡されます。表示形式を整える処理は`function window(e)`に移植してください。GladTermは`wezterm.on`のハンドラーを読み込みません。

| WezTermのイベント | GladTermで使う方法と対応していない機能 |
|---|---|
| [`augment-command-palette`](https://wezterm.org/config/lua/window-events/augment-command-palette.html) | コマンドパレットはデスクトップの共通の操作カタログを読み取ります。ユーザースクリプトでここにコマンドを追加することはできません。 |
| [`format-tab-title`](https://wezterm.org/config/lua/window-events/format-tab-title.html) | アクティブなローカルタブのコールバックで`tab_title`を返します。保存済みの名前を変えるにはCtrl+Shift+Rか`gladterm.set_tab_title`を使ってください。 |
| [`format-window-title`](https://wezterm.org/config/lua/window-events/format-window-title.html) | `title`を返してください。`gladterm.set_window_title`で設定した固定の名前を含めるには`e.title`を使います。閲覧中やSSH接続中であることを示す表示はデスクトップ側が管理します。 |
| [`new-tab-button-click`](https://wezterm.org/config/lua/window-events/new-tab-button-click.html) | `tab.new`を割り当てるか、起動スクリプトを使います。クリックを横取りすることはできません。 |
| [`update-status`](https://wezterm.org/config/lua/window-events/update-status.html), [`update-right-status`](https://wezterm.org/config/lua/window-events/update-right-status.html) | 横幅の広いウィンドウに短いラベルを表示するには`status`を返してください。一定間隔のタイマーはなく、イベントに合わせて更新されます。 |
| [`open-uri`](https://wezterm.org/config/lua/window-events/open-uri.html) | Ctrlを押しながら（macOSではCmdを押しながら）[リンク](guide/terminal.md)をクリックしてください。URIを開く動作を全体で上書きする機能はありません。 |
| [`bell`](https://wezterm.org/config/lua/window-events/bell.html) | 端末のベルに対するユーザーコールバックはありません。[通知](guide/workspace.md#read-notifications)は別の機能です。 |
| [`user-var-changed`](https://wezterm.org/config/lua/window-events/user-var-changed.html) | 対応するプログラムではチャットの[意味別のイベント](extensions/chat.md#semantic-events)を使ってください。ペイン変数の変更を購読する仕組みはありません。 |
| [`window-config-reloaded`](https://wezterm.org/config/lua/window-events/window-config-reloaded.html) | 設定を保存するか、`gladterm plugin reload window-events`を実行するとLuaファイルが再読み込みされます。新しい状態には`window-config-reloaded`が届きます。 |
| [`window-focus-changed`](https://wezterm.org/config/lua/window-events/window-focus-changed.html) | `window-focus-changed`またはほかの更新があったときに`e.focused`を確認します。 |
| [`window-resized`](https://wezterm.org/config/lua/window-events/window-resized.html) | 論理ピクセル単位の大きさには`e.width`と`e.height`を使います。PTYの行数と列数は`cli list --json`で取得します。 |

## 複数のマシンを行き来する

WezTermには[マルチプレクサードメイン](https://wezterm.org/multiplexing.html)と[SSHクライアント](https://wezterm.org/ssh.html)があります。通常のリモートシェルを使うだけなら、端末で引き続き`ssh host`を実行できます。その接続を閉じた後もセッションを維持するには、GladTermの[リモートホストの設定](guide/remote.md)を使ってください。

1. 信頼できる2台のコンピューターで同じバージョンのGladTermを使ってください。[どのシステムがホストやデスクトップになれるか](guide/remote.md)を参照してください。必要に応じて、ホスト上で`gladterm open --detach`を使ってサービスとセッションを起動します。PTY、スクロール履歴、シェル、アプリケーションはホストが管理します。
2. ホスト鍵を検証し、デスクトップ側でOpenSSHの別名を設定します。Ctrl+Shift+Hで「ホスト」を開き、その別名とホストの制御ソケットのパスを指定してください。接続にはUnixソケット転送を使用します。
3. 「セッション」から接続するか、閲覧してください。複数のクライアントで同じ画面を見られますが、入力と端末のサイズを操作できるのは1つだけです。操作権を移すには、そのクライアントで**解放**を選び、別のクライアントで**操作権を取得**を選びます。新しいタブはアクティブなホストで開きます。「ファイル」とGitのビューは、引き続きデスクトップ側のプロジェクトを参照します。
4. 接続が切れたら、そのペインでF5を押すと再接続できます。入力を再開する前に画面の状態を確認してください。応答が届かなかったというだけで、前のコマンドを再実行しないでください。

ホストのサービスが動作し続けていれば、クライアントは切断しても戻れます。[レイアウトを保存](guide/workspace.md#restore-a-window)するには、各タブを開いた状態でウィンドウ全体を閉じてください。`gladterm`を実行すると自動的に復元されます。追加のSSH接続先には別途再接続してください。デーモンを再起動しても、以前のプロセスは復活しません。デスクトップのウィンドウ操作インターフェースはローカルに限定してください。ホストのソケットを転送するとセッションへのアクセスを許すことになるため、転送は信頼できるアカウントに限ってください。

## 端末の動作を確認する

**描画**：GladTermはGPUIで描画し、端末とチャットを別々にレイアウトします。実行中のアプリケーションが扱うのは端末の行と列です。チャットのカードは折り返してもアプリケーションのカーソルを移動させません。[設定](guide/configuration.md)では、インストール済みの等幅フォントファミリー、文字サイズ、ホイールの動作、色を選べます。WezTermをはじめとするさまざまな端末から[配色をインポート](theme.md#save-and-exchange-colors)することもできます。WezTermの[フォント設定](https://wezterm.org/config/lua/config/font.html)と[レンダラーのオプション](https://wezterm.org/config/lua/config/front_end.html)は同製品のエンジン専用です。

**プロトコル**：[端末のグリッド](../src/screen.rs)は[セッションのランチャー](../src/session.rs)を通じて`TERM=xterm-256color`を通知します。アプリケーションカーソルキー、SGRマウスレポート、フォーカス通知、ブラケットペーストは、実際に使うプログラムで試してください。フォーカスのあるペインのプログラムはOSC 52でクリップボードにコピーできますが、クリップボードを読み取ることはできません。GladTermはSIXEL、アニメーションを含む端末経由のKittyグラフィックス、iTerm2のインラインPNG、Kittyキーボードプロトコルのネゴシエーション、xtermのmodifyOtherKeysに対応します。`TERM`の値が一致するだけで互換性を判断することはできません。

**履歴とシェル統合**：端末のグリッドには4,000行の履歴が残り、検索用スナップショットは端末ごとに4 MiBまでです。検索時には表示上折り返した行をつなぎます。もっと長い[スクロール履歴](https://wezterm.org/config/lua/config/scrollback_lines.html)が必要なら、重要な出力は明示的に記録してください。[WezTermのシェル統合](https://wezterm.org/shell-integration.html)は、作業ディレクトリにOSC 7、プロンプトの境界にOSC 133、ペイン変数にOSC 1337を使います。GladTermは、プロンプト間の移動と[`gladterm events`](cli.md#events)にOSC 133を使います。フォルダーの選択にOSC 7は使わず、ペイン変数もありません。セッションは[プロジェクト、現在のフォルダー、ワークスペースでグループ化](guide/workspace.md#how-groups-work)できます。`cd`すると、次の更新でセッションは新しいプロジェクトやフォルダーに移ります。現在のディレクトリを明示的に渡すには、ローカルのシェルから`gladterm cli spawn --cwd "$PWD"`を使います。
