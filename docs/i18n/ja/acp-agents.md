# ほかのACPエージェントを起動する

[現在の端末ペイン](agents.md#bash-and-zsh-shortcuts)を使う場合は、以下の例の`gladterm run`を`gladterm inline`に置き換えてください。元のACP対応CLIを端末で起動すると、そのTUIは開いたままです。タブを右クリックして**新しいACPの会話**を選ぶと、新しいタブで別の会話を始められます。

ローカルのデスクトップウィンドウでプラスボタン（**+**）にポインターを合わせます。ランチャーは開くたびに、Claude Code、Codex、OpenCodeを含むインストール済みのプログラムを探します。表示されるのは実行可能なファイルだけです。起動先を選び、エージェントをクリックします。[端末用プログラムをGladTermが認識する](agents.md#launch-from-the-desktop)エージェントは、その端末で起動します。ACP経由でチャットするには、アイコンを右クリックして名前が**ACP**で終わる項目を選んでください。ACPコマンドだけがある場合はすぐにチャットが開きます。ポインターを合わせるとクリック時のコマンドを確認できます。メニューでは実行ファイルのパスを調べるだけで、エージェントを起動したり、サインインしたりしません。VS CodeのCopilotインストーラー用の中継コマンドは対象外です。実行ファイル名だけで互換性を確認することはできません。

GladTermはデスクトップのPATHにある絶対パスのディレクトリ、`~/.local/bin`、`$NVM_DIR`または`~/.nvm`の下にあるNVMの既定のNode.js環境の順に調べます。既定値が`24`、`24.21`、`v24.21.0`などの数値を含む指定なら、該当するインストール済みバージョンのうち最新のものを選びます。別名`node`と`stable`はインストール済みの最新バージョンを選びます。それ以外の別名を使うには、希望するバージョンにPATHを通したシェルからGladTermを起動してください。その後は`~/.cargo/bin`、`~/.bun/bin`、`~/.local/share/pnpm`、`~/.npm-global/bin`を探します。OpenCode、Kimi Code、Grokでは、それぞれ独自のディレクトリ`~/.opencode/bin`、`~/.kimi-code/bin`、`~/.grok/bin`も調べます。メニューから起動するとプログラムの絶対パスがサービスに渡るので、`codebuddy --acp`などのnpmランチャーは自身のNode.js環境を使えます。

[デスクトップのプリセット](../native-ui/src/tabs/launcher/acp.rs)は実行ファイル名46種類に対応しています。KimiとOpenCodeはレジストリ内の重複項目をまとめています。Google Antigravityには[公式の`agy acp`コマンド](https://antigravity.google/docs/cli/acp/)を使います。インストール済みなら先頭行の末尾にAntigravity、OpenCodeの順で表示されます。OpenCodeにポインターを合わせると`OpenCode TUI    opencode`と表示されます。クリックするとこの端末プログラムが起動します。右クリックメニューの**OpenCode ACP**は`opencode acp`を実行します。Claude AgentとCodex ACPにはそれぞれ別のアダプターが必要です。Claude CodeやCodexもインストール済みなら、それぞれのアイコンの右クリックメニューにあります。通常のClaude CodeとCodexのショートカットは従来どおり元のTUIを起動します。既にPATHに含まれるディレクトリにプログラムを追加した場合はランチャーを開き直します。PATHを変えた場合は、新しい環境からデスクトップを起動し直してください。シェルの別名や関数はそのシェル内でのみ有効です。独自の実行ファイルや別の引数を使うにはコマンドラインを使います。

まず信頼できるエージェントをその説明に従ってインストールし、サインインしてください。プロジェクトのディレクトリで、インストールした実行ファイルを指定して新しい会話を始めます。ACP用の引数は2つ目の区切り`--`の後ろに置きます。

```sh
gladterm run freehand --acp -- acp
gladterm run kimi --acp -- acp
gladterm run qodercli --acp -- --acp
gladterm run gemini --acp -- --acp
gladterm run qwen --acp -- --acp --experimental-skills
```

OpenCode、Claude Agent、Codexには[組み込みのコマンド](agents.md#two-way-acp)を使います。この3つには統合テストがあります。別のプログラムを起動しても、実行中のTUIを新しいACPセッションに移すことはできません。

[Freehand 0.1.4以降](https://github.com/microsoft/FreeHand/blob/main/docs/acp.md)のコマンドは`freehand acp`です。先に`freehand login`でサインインしてください。FreehandはACP経由の許可を求めずにローカルコマンドを実行できるため、信頼できる環境でのみ使ってください。プロジェクトを分離するにはコンテナまたは仮想マシンを使います。

## 独自のACPランチャー

**設定→エージェント**を開いて**ACP**を選ぶか、**Ctrl+,**、**Ctrl+4**、**Alt+2**の順に押してください。インストール済みのエージェントが先に並び、そのほかのプログラムのプリセットは**未インストール**にあります。各エージェントのスイッチをオフにすると、[プラスメニュー（**+**）からそのエージェントを非表示にできます](agents.md#choose-and-change-agents)。別のコマンドを追加するには**作成**を選びます。既存のプリセットを選択すれば、そのコマンドや表示名・アイコンを変更できます。信頼するプログラムだけを設定してください。アダプターの確認では、選択した実行ファイルが自分のアカウントの権限で実行されます。

| 項目 | 例 | 動作 |
|---|---|---|
| ID | `my-agent` | 端末でチャット操作を使えるようにするには、フォアグラウンドのCLIコマンド名を使います。新規IDを空欄にすると実行ファイル名が使われます（Windowsでは拡張子を除きます）。プリセットのIDは変更できません。 |
| 名前 | `My Agent` | 新規メニュー、タブ、チャットに表示されます。 |
| ファイルパス | `/opt/My Agent/bin/my-agent` | 実行ファイル名または絶対パスを引用符なしで入力します。 |
| argv | `serve --stdio --profile 'Local work'` | スペースを含む引数を引用符で囲みます。Windowsではバックスラッシュは通常の文字です。ただし二重引用符の直前にある場合は除きます。シェルは呼び出されず、変数、ワイルドカード、パイプは文字どおりに渡されます。認証はエージェント自身の設定を使ってください。引数はツールチップに表示され、平文で保存されます。 |
| SVG | `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="7" fill="teal"/></svg>` | 必要に応じて256 KiB以内のベクター画像を貼り付け、プレビューを確認してください。外部ファイルと埋め込みラスター画像は無効です。 |

**アダプターを確認**または**Ctrl+Enter**は、タイムアウト90秒でACP v1の初期化だけを要求します。セッションの作成やプロンプトの送信は行いません。応答が正常でも、ログインやモデルへのアクセスを確認できたわけではありません。**保存**または**Ctrl+S**でランチャーが全ウィンドウで使えるようになります。**破棄**はフォームの未保存の変更を破棄します。変更を保存するか破棄した後は、**Esc**で設定を閉じます。プラスボタン（**+**）にポインターを合わせ、ロゴをクリックして新しい会話を始めます。端末プログラムもあるエージェントでは、ロゴを右クリックして名前が**ACP**で終わる項目を選んでください。この上書きで変更されるのはACPコマンドだけです。端末プログラムは**TUI**タブにあります。

保存済みの項目を選び、組み込みランチャーを元に戻すには**リセット**、独自のランチャーを削除するには**削除**を選んで変更を確定します。リセットしてもオン・オフの状態は変わりません。既に起動したプロセスの起動引数は変わりません。プリセットと異なる項目だけが[プロファイルの設定ディレクトリ](guide/configuration.md)の`acp.json`に保存されます。コマンドラインから明示的に起動する場合は、そのとき指定した引数を使います。

## 起動コマンドを探す

以下は2026年12月16日時点の[ACPレジストリ](https://github.com/agentclientprotocol/registry)と[配布用メタデータ](https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json)に基づく候補一覧です。コミュニティ製ブリッジや旧IDも含みます。掲載されているだけで互換性、提供元の推奨、ロゴの再配布権が保証されるわけではありません。

識別のため、エージェント名からレジストリの画像にリンクしています。[レジストリは単色のアイコンを要求します](https://github.com/agentclientprotocol/registry/blob/main/CONTRIBUTING.md)。どのビルドでも、新規メニュー、タブ、チャットでは、用意されている場合は同じ[同梱のカラーロゴ](../NOTICE.md#product-names-trademarks-and-fair-use)を使います。一部は製品系列のロゴを使います。たとえばKimi CodeはKimi、Cortex CodeはSnowflake、DeepAgentsはLangChainのロゴです。表にはLinux x86-64の実行ファイル名があればそれを、なければパッケージ名を記載しました。パッケージの場合、インストールされるコマンドはそのドキュメントで確認してください。パッケージ名やレジストリIDがコマンド名とは限りません。引数を使う前に手元のバージョンのヘルプを確認し、引数のない項目では区切りも省いてください。GladTermが接続するのは、標準入出力経由で動作するACP v1サーバーです。モデル、使用量、タスクのデータはサーバーから提供されない場合があります。

| エージェント | レジストリID | 実行ファイルまたはパッケージ | 引数 |
|---|---|---|---|
| [Amp](https://cdn.agentclientprotocol.com/registry/v1/latest/amp-acp.svg) | `amp-acp` | `amp-acp` | — |
| [Antigravity](https://cdn.agentclientprotocol.com/registry/v1/latest/antigravity-acp.svg) | `antigravity-acp` | `agy` | `acp --process-per-session` |
| [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/cli-help.md) | ローカルプリセット | `dsh` | `--profile acp` |
| [Auggie CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/auggie.svg) | `auggie` | `@augmentcode/auggie`（パッケージ） | `--acp` |
| [Autohand Code](https://cdn.agentclientprotocol.com/registry/v1/latest/autohand.svg) | `autohand` | `autohand` | `--acp` |
| [Bob](https://cdn.agentclientprotocol.com/registry/v1/latest/bob.svg) | `bob` | `@ibm/bob`（パッケージ） | `acp` |
| [Claude Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/claude-acp.svg) | `claude-acp` | `claude-agent-acp` | — |
| [Cline](https://cdn.agentclientprotocol.com/registry/v1/latest/cline.svg) | `cline` | `cline`（パッケージ） | `--acp` |
| [CodeBuddy Code](https://cdn.agentclientprotocol.com/registry/v1/latest/codebuddy-code.svg) | `codebuddy-code` | `@tencent-ai/codebuddy-code`（パッケージ） | `--acp` |
| [Codex](https://cdn.agentclientprotocol.com/registry/v1/latest/codex-acp.svg) | `codex-acp` | `@agentclientprotocol/codex-acp`（パッケージ） | — |
| [Cortex Code](https://cdn.agentclientprotocol.com/registry/v1/latest/cortex-code.svg) | `cortex-code` | `cortex` | `acp serve` |
| [Corust Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/corust-agent.svg) | `corust-agent` | `corust-agent-acp` | — |
| [crow-cli](https://cdn.agentclientprotocol.com/registry/v1/latest/crow-cli.svg) | `crow-cli` | `crow-cli` | `acp` |
| [Cursor](https://cdn.agentclientprotocol.com/registry/v1/latest/cursor.svg) | `cursor` | `cursor-agent` | `acp` |
| [DeepAgents](https://cdn.agentclientprotocol.com/registry/v1/latest/deepagents.svg) | `deepagents` | `deepagents-acp`（パッケージ） | — |
| [Devin](https://cdn.agentclientprotocol.com/registry/v1/latest/devin.svg) | `devin` | `devin` | `acp` |
| [DimCode](https://cdn.agentclientprotocol.com/registry/v1/latest/dimcode.svg) | `dimcode` | `dimcode`（パッケージ） | `acp` |
| [Dirac](https://cdn.agentclientprotocol.com/registry/v1/latest/dirac.svg) | `dirac` | `dirac-cli`（パッケージ） | `--acp` |
| [Factory Droid](https://cdn.agentclientprotocol.com/registry/v1/latest/factory-droid.svg) | `factory-droid` | `droid`（パッケージ） | `exec --output-format acp-daemon` |
| [fast-agent](https://cdn.agentclientprotocol.com/registry/v1/latest/fast-agent.svg) | `fast-agent` | `fast-agent-acp`（パッケージ） | `-x` |
| [Freehand](https://github.com/microsoft/FreeHand/blob/main/docs/acp.md) | ローカルプリセット | `freehand` | `acp` |
| [Gemini CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/gemini.svg) | `gemini` | `@google/gemini-cli`（パッケージ） | `--acp` |
| [GitHub Copilot](https://cdn.agentclientprotocol.com/registry/v1/latest/github-copilot-cli.svg) | `github-copilot-cli` | `@github/copilot`（パッケージ） | `--acp` |
| [GitLab Duo](https://cdn.agentclientprotocol.com/registry/v1/latest/gitlab-duo.svg) | `gitlab-duo` | `duo-linux-x64` | `acp` |
| [GLM Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/glm-acp-agent.svg) | `glm-acp-agent` | `glm-acp-agent`（パッケージ） | — |
| [goose](https://cdn.agentclientprotocol.com/registry/v1/latest/goose.svg) | `goose` | `goose` | `acp` |
| [Grok Build](https://cdn.agentclientprotocol.com/registry/v1/latest/grok-build.svg) | `grok-build` | `@xai-official/grok`（パッケージ） | `agent stdio` |
| [Harn](https://cdn.agentclientprotocol.com/registry/v1/latest/harn.svg) | `harn` | `harn` | `serve acp` |
| [Junie](https://cdn.agentclientprotocol.com/registry/v1/latest/junie.svg) | `junie` | `junie` | `--acp=true` |
| [Kilo](https://cdn.agentclientprotocol.com/registry/v1/latest/kilo.svg) | `kilo` | `kilo` | `acp` |
| [Kimchi](https://cdn.agentclientprotocol.com/registry/v1/latest/kimchi.svg) | `kimchi` | `kimchi` | `--mode acp` |
| [Kimi CLI（旧版）](https://cdn.agentclientprotocol.com/registry/v1/latest/kimi.svg) | `kimi` | `kimi` | `acp` |
| [Kimi Code](https://cdn.agentclientprotocol.com/registry/v1/latest/kimi-code.svg) | `kimi-code` | `@moonshot-ai/kimi-code`（パッケージ） | `acp` |
| [Kiro CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/kiro.svg) | `kiro` | `kiro-cli` | `acp` |
| [MiniMax Code](https://cdn.agentclientprotocol.com/registry/v1/latest/minimax-code.svg) | `minimax-code` | `@minimax-ai/code-acp`（パッケージ） | `acp` |
| [Minion Code](https://cdn.agentclientprotocol.com/registry/v1/latest/minion-code.svg) | `minion-code` | `minion-code`（パッケージ） | `acp` |
| [Mistral Vibe](https://cdn.agentclientprotocol.com/registry/v1/latest/mistral-vibe.svg) | `mistral-vibe` | `vibe-acp` | — |
| [Muse Code](https://cdn.agentclientprotocol.com/registry/v1/latest/muse-code.svg) | `muse-code` | `muse` | `acp` |
| [Nova](https://cdn.agentclientprotocol.com/registry/v1/latest/nova.svg) | `nova` | `@compass-ai/nova`（パッケージ） | `acp` |
| [OpenCode](https://cdn.agentclientprotocol.com/registry/v1/latest/opencode.svg) | `opencode` | `opencode` | `acp` |
| [OpenCode（旧ID）](https://cdn.agentclientprotocol.com/registry/v1/latest/opencode-v2.svg) | `opencode-v2` | `opencode` | `acp` |
| [pi ACP](https://cdn.agentclientprotocol.com/registry/v1/latest/pi-acp.svg) | `pi-acp` | `pi-acp`（パッケージ） | — |
| [Poolside](https://cdn.agentclientprotocol.com/registry/v1/latest/poolside.svg) | `poolside` | `pool-linux-amd64` | `acp` |
| [Qoder CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/qoder.svg) | `qoder` | `@qoder-ai/qodercli`（パッケージ） | `--acp` |
| [Qwen Code](https://cdn.agentclientprotocol.com/registry/v1/latest/qwen-code.svg) | `qwen-code` | `@qwen-code/qwen-code`（パッケージ） | `--acp --experimental-skills` |
| [siGit Code](https://cdn.agentclientprotocol.com/registry/v1/latest/sigit.svg) | `sigit` | `sigit-linux-amd64` | — |
| [Stakpak](https://cdn.agentclientprotocol.com/registry/v1/latest/stakpak.svg) | `stakpak` | `stakpak` | `acp` |
| [VT Code](https://cdn.agentclientprotocol.com/registry/v1/latest/vtcode.svg) | `vtcode` | `vtcode` | `acp` |
