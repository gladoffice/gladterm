# Interface languages

Open **Settings** with **Ctrl+,**. Select **Language** (**Ctrl+2**) and choose **System** or one of 42 interface languages. Open the [Language dropdown](images/native-language-dropdown.png) and search by native name, English name or ISO code. Try `Français`, `French`, `fr` or `fra`. Use the arrow keys and **Enter** to choose, or **Esc** to dismiss the list. After you pick a language, the closed field keeps the same name as the list item, including the English name when it differs. Save with **Ctrl+S**. Cancel leaves the language unchanged. The current window and new windows use the saved choice. Other running windows keep their current language. The [Settings guide](theme.md) covers the other display options.

Selecting Arabic, Hebrew or Persian shows a [notice before saving](images/native-language-rtl.png). This also applies when **System** resolves to one of these languages. Right-to-left layout is still limited, and text or controls can appear out of order.

Click [Help](images/native-language-help.png) on the Language page to see how GladTerm chooses a font for each character and when Chinese punctuation bypasses that order. Use [CJK form](theme.md#language) on the same page to preview regional character forms and override automatic selection. **Use Chinese quotes and ellipses** controls spacing in input fields independently of the region. **Reset** on this page turns it off and restores **System** and **Auto** without changing fonts or colors.

[French screenshot](images/native-settings-fr.png) · [Simplified Chinese screenshot](images/native-settings-zh-CN.png) · [Traditional Chinese screenshot](images/native-settings-zh-TW.png)

The GPUI desktop follows the first nonempty value of `LC_ALL`, `LC_MESSAGES` and `LANG` when set to System. Unrecognized languages fall back to English. Chinese locales with Hant, TW, HK or MO select Traditional Chinese. Portuguese locales use Brazilian Portuguese unless the region is Portugal. To edit the `language` field of `ui.json` manually, use `system` or a locale tag from this table.

| Language | Native name | Locale |
| --- | --- | --- |
| English | English | en |
| Simplified Chinese | 简体中文 | zh-CN |
| Traditional Chinese | 繁體中文 | zh-TW |
| French | Français | fr |
| Arabic | العربية | ar |
| Bengali | বাংলা | bn |
| Bulgarian | Български | bg |
| Catalan | Català | ca |
| Croatian | Hrvatski | hr |
| Czech | Čeština | cs |
| Danish | Dansk | da |
| Dutch | Nederlands | nl |
| Estonian | Eesti | et |
| Finnish | Suomi | fi |
| German | Deutsch | de |
| Greek | Ελληνικά | el |
| Hebrew | עברית | he |
| Hindi | हिन्दी | hi |
| Hungarian | Magyar | hu |
| Indonesian | Bahasa Indonesia | id |
| Italian | Italiano | it |
| Japanese | 日本語 | ja |
| Korean | 한국어 | ko |
| Latvian | Latviešu | lv |
| Lithuanian | Lietuvių | lt |
| Malay | Bahasa Melayu | ms |
| Norwegian Bokmål | Norsk bokmål | nb |
| Persian | فارسی | fa |
| Polish | Polski | pl |
| Portuguese (Brazil) | Português (Brasil) | pt-BR |
| Portuguese (Portugal) | Português (Portugal) | pt-PT |
| Romanian | Română | ro |
| Russian | Русский | ru |
| Serbian (Cyrillic) | Српски | sr |
| Slovak | Slovenčina | sk |
| Slovenian | Slovenščina | sl |
| Spanish | Español | es |
| Swedish | Svenska | sv |
| Thai | ไทย | th |
| Turkish | Türkçe | tr |
| Ukrainian | Українська | uk |
| Vietnamese | Tiếng Việt | vi |

Search the [command palette](images/native-commands.png) in the selected language. An action ID such as `tab.new` works across languages. Scripts, key bindings, PTY bytes, program output, model replies, paths and user labels retain their original values. An already open form can retain the original prompt until reopened. Generated event labels refresh on the next event or reload. External plugins supply their own text. Some service diagnostics and developer tools remain in English.

The [mobile clients](../mobile/README.md) use the phone's language preferences. The [Android app](../mobile/android/app/src/main/res/) uses Android resources. The [iOS app](../mobile/ios/README.md) uses localized strings for the interface and the local network permission prompt. Both translate known connection errors and host messages. The phone and desktop can use different languages.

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
