# 界面语言

按“**Ctrl+,**”打开**设置**。选择**语言**（**Ctrl+5**），从42种界面语言中任选一种。打开语言下拉列表，按语言自身的名称、英文名或ISO代码搜索。试试`Français`、`French`、`fr`或`fra`。用方向键和**回车**选择，或用**Esc**关闭列表。选好语言后，下拉列表收起时，字段仍显示对应列表条目的名称；如果英文名与自身名称不同，也保留英文名。按**Ctrl+S**保存。取消时语言保持不变。所有窗口采用已保存的选择。[设置指南](theme.md)介绍其他显示选项。

选择阿拉伯语、希伯来语或波斯语时，会在保存前显示提示。目前对从右向左布局的支持仍有限，文本或控件的顺序可能有误。

点击语言页面的帮助，了解GladTerm如何为每个字符选择字体，以及中文标点在何时不遵循该顺序。使用同一页面上的[CJK字形](theme.md#language)，可以预览不同地区的字形并覆盖自动选择结果。**使用中文引号和省略号**独立于地区设置，控制输入字段的字符间距。在同一页面设置[混排间距和编辑器的列数](theme.md#language)。**重置**将语言恢复为系统语言，并将CJK字形设为**自动**，关闭中文标点和双列对齐，并启用两项自动间距设置。字体和颜色不变。

首次启动时，GladTerm根据`LC_ALL`、`LC_MESSAGES`和`LANG`中的第一个非空值确定并保存语言。之后更改系统区域设置时，已保存的语言保持不变，直到你重置语言页面并保存。无法识别的语言使用英语作为后备。中文区域设置中含有Hant、TW、HK或MO时会选择繁体中文。葡萄牙语区域设置使用巴西葡萄牙语，地区为葡萄牙时除外。如需手动编辑`settings.json`中的`language`字段，请使用下表中的区域设置标签。前十种语言按所示顺序显示，其后的语言按两字母代码排序。

| 语言 | 自身名称 | 区域设置 |
| --- | --- | --- |
| 英语 | English | en |
| 法语 | Français | fr |
| 德语 | Deutsch | de |
| 西班牙语 | Español | es |
| 简体中文 | 简体中文 | zh-CN |
| 繁体中文 | 繁體中文 | zh-TW |
| 日语 | 日本語 | ja |
| 韩语 | 한국어 | ko |
| 葡萄牙语（巴西） | Português (Brasil) | pt-BR |
| 葡萄牙语（葡萄牙） | Português (Portugal) | pt-PT |
| 阿拉伯语 | العربية | ar |
| 保加利亚语 | Български | bg |
| 孟加拉语 | বাংলা | bn |
| 加泰罗尼亚语 | Català | ca |
| 捷克语 | Čeština | cs |
| 丹麦语 | Dansk | da |
| 希腊语 | Ελληνικά | el |
| 爱沙尼亚语 | Eesti | et |
| 波斯语 | فارسی | fa |
| 芬兰语 | Suomi | fi |
| 希伯来语 | עברית | he |
| 印地语 | हिन्दी | hi |
| 克罗地亚语 | Hrvatski | hr |
| 匈牙利语 | Magyar | hu |
| 印度尼西亚语 | Bahasa Indonesia | id |
| 意大利语 | Italiano | it |
| 立陶宛语 | Lietuvių | lt |
| 拉脱维亚语 | Latviešu | lv |
| 马来语 | Bahasa Melayu | ms |
| 挪威语（书面挪威语） | Norsk bokmål | nb |
| 荷兰语 | Nederlands | nl |
| 波兰语 | Polski | pl |
| 罗马尼亚语 | Română | ro |
| 俄语 | Русский | ru |
| 斯洛伐克语 | Slovenčina | sk |
| 斯洛文尼亚语 | Slovenščina | sl |
| 塞尔维亚语（西里尔字母） | Српски | sr |
| 瑞典语 | Svenska | sv |
| 泰语 | ไทย | th |
| 土耳其语 | Türkçe | tr |
| 乌克兰语 | Українська | uk |
| 越南语 | Tiếng Việt | vi |

使用选定的语言在命令面板中搜索。`tab.new`之类的操作ID适用于所有语言。脚本、按键绑定、PTY字节、程序输出、模型回复、路径及用户设置的标签都保留原值。已经打开的表单可能保留原先的提示文字，直到重新打开。生成的事件标签会在下一个事件发生或重新加载时刷新。外部插件提供自身的文本。部分服务诊断信息和开发者工具仍为英文。

[移动客户端](../mobile/README.md)使用手机的语言偏好。[Android应用](../mobile/android/app/src/main/res/)使用Android资源，[iOS应用](../mobile/ios/README.md)使用本地化字符串显示界面和本地网络权限提示。两者都会翻译已知的连接错误和主机消息。手机和桌面端可以使用不同的语言。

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
