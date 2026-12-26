# インターフェースの言語

**設定**を開きます（**Ctrl+,**）。**言語**（**Ctrl+5**）を選択し、42種類のインターフェース言語から選んでください。言語のドロップダウンを開き、その言語での名称、英語名、ISOコードで検索します。`Français`、`French`、`fr`、`fra`などを試してください。矢印キーと**Enter**で選択し、**Esc**でリストを閉じます。言語を選んだ後、ドロップダウンを閉じた状態のフィールドにもリスト項目と同じ名前が表示されます。英語名が異なる場合は、その英語名も含まれます。**Ctrl+S**で保存します。キャンセルしても言語は変わりません。すべてのウィンドウで保存済みの選択が使用されます。他の表示オプションについては[設定ガイド](theme.md)を参照してください。

アラビア語、ヘブライ語、ペルシャ語を選択すると保存前に通知が表示されます。右から左へのレイアウトの対応はまだ限定的で、テキストやコントロールが正しい順序で表示されない場合があります。

言語ページのヘルプをクリックすると、GladTermが文字ごとにどのようにフォントを選び、中国語の句読点がその順序を適用せずに処理されるのはどのような場合かを確認できます。同じページの[CJK字形](theme.md#language)で地域別の文字の字形をプレビューし、自動選択を上書きできます。**中国語の引用符と三点リーダーを使う**は、地域とは独立して入力欄の間隔を制御します。同じページで[異なる文字体系間の間隔とエディターの列](theme.md#language)を設定してください。**リセット**はシステム言語とCJK字形の**自動**を選択し、中国語の句読点と2列幅への整列をオフにして、自動間隔の両方のオプションを有効にします。フォントと色は変わりません。

初回起動時に、GladTermは`LC_ALL`、`LC_MESSAGES`、`LANG`のうち空でない最初の値から言語を保存します。その後システムのロケールが変わっても、言語ページをリセットして保存するまで保存済みの言語は変わりません。認識できない言語の場合は英語を使用します。Hant、TW、HK、MOを含む中国語ロケールでは繁体字中国語を選択します。ポルトガル語のロケールは、地域がポルトガルの場合を除き、ブラジルのポルトガル語を使用します。`settings.json`の`language`フィールドを手動で編集する場合は、次の表のロケールタグを使用してください。最初の10言語は表の順序で表示され、残りの言語は2文字のコード順に並びます。

| 言語 | その言語での名称 | ロケール |
| --- | --- | --- |
| 英語 | English | en |
| フランス語 | Français | fr |
| ドイツ語 | Deutsch | de |
| スペイン語 | Español | es |
| 中国語（簡体字） | 简体中文 | zh-CN |
| 中国語（繁体字） | 繁體中文 | zh-TW |
| 日本語 | 日本語 | ja |
| 韓国語 | 한국어 | ko |
| ポルトガル語（ブラジル） | Português (Brasil) | pt-BR |
| ポルトガル語（ポルトガル） | Português (Portugal) | pt-PT |
| アラビア語 | العربية | ar |
| ブルガリア語 | Български | bg |
| ベンガル語 | বাংলা | bn |
| カタルーニャ語 | Català | ca |
| チェコ語 | Čeština | cs |
| デンマーク語 | Dansk | da |
| ギリシャ語 | Ελληνικά | el |
| エストニア語 | Eesti | et |
| ペルシャ語 | فارسی | fa |
| フィンランド語 | Suomi | fi |
| ヘブライ語 | עברית | he |
| ヒンディー語 | हिन्दी | hi |
| クロアチア語 | Hrvatski | hr |
| ハンガリー語 | Magyar | hu |
| インドネシア語 | Bahasa Indonesia | id |
| イタリア語 | Italiano | it |
| リトアニア語 | Lietuvių | lt |
| ラトビア語 | Latviešu | lv |
| マレー語 | Bahasa Melayu | ms |
| ノルウェー語（ブークモール） | Norsk bokmål | nb |
| オランダ語 | Nederlands | nl |
| ポーランド語 | Polski | pl |
| ルーマニア語 | Română | ro |
| ロシア語 | Русский | ru |
| スロバキア語 | Slovenčina | sk |
| スロベニア語 | Slovenščina | sl |
| セルビア語（キリル文字） | Српски | sr |
| スウェーデン語 | Svenska | sv |
| タイ語 | ไทย | th |
| トルコ語 | Türkçe | tr |
| ウクライナ語 | Українська | uk |
| ベトナム語 | Tiếng Việt | vi |

コマンドパレットは選択した言語で検索できます。`tab.new`のようなアクションIDは言語を問わず使用できます。スクリプト、キー割り当て、PTYのバイト列、プログラムの出力、モデルの応答、パス、ユーザーが設定したラベルは元の値を維持します。すでに開いているフォームでは、開き直すまで元の入力案内が残ることがあります。生成されたイベントラベルは、次のイベントや再読み込みで更新されます。外部プラグインは独自のテキストを提供します。一部のサービス診断情報や開発者向けツールは英語のままです。

[モバイルクライアント](../mobile/README.md)はスマートフォンの言語設定に従います。[Androidアプリ](../mobile/android/app/src/main/res/)はAndroidのリソースを使います。[iOSアプリ](../mobile/ios/README.md)では、インターフェースとローカルネットワークの権限要求にローカライズ済みの文字列を使います。どちらも既知の接続エラーとホストからのメッセージを翻訳します。スマートフォンとデスクトップで異なる言語を使うことができます。

## Updating translations

1. On the desktop, keep the English source text next to the control. Use `tr("Settings")` for static text and `msg("Font size {} px", &[&size])` for a message with values. Preserve the count and order of substitutions. Update each desktop source catalog, including [French](../native-ui/locales/fr.json) and [Simplified Chinese](../native-ui/locales/zh-CN.json) using the same English keys. Use the platform resource systems for mobile.
2. Run the generator below. It generates Traditional Chinese resources from the Simplified Chinese sources **only**. Change the Simplified Chinese source to clarify ambiguous terms. Keep generated files under version control. Never edit them by hand.
3. Review the rendered result. Check long French text, terminal and editor focus, compact windows and untranslated application data. Add a language by registering its locale and its catalog in [i18n.rs](../native-ui/src/i18n.rs) and adding the platform resources.

```bash
python3 -m pip install OpenCC==1.4.1
python3 scripts/localize.py
python3 scripts/localize.py --check
```

The [generator](../scripts/localize.py) runs upstream [OpenCC](https://github.com/BYVoid/OpenCC) with the [s2twp profile](https://github.com/BYVoid/OpenCC/blob/master/data/config/s2twp.json). It checks the conversion of the font term before writing files. This profile includes Taiwan regional vocabulary. Conversion can still depend on word segmentation and context. There is no AI translation stage. The applications load the resulting resources directly, so OpenCC and its dictionaries add no runtime dependencies. The build scripts refresh the relevant files when the source has a newer timestamp. Use `--check` to check the contents independently of timestamps, or `--platform desktop`, `android` or `ios` to update just one platform.

The desktop [language test](../native-ui/tests/language.py) changes the live language, searches for a translated action, creates a tab, submits a real Bash command and checks persistence on reopen. Run it from a built Linux checkout.

```bash
native-ui/tests/run.sh native-ui/tests/language.py
```
