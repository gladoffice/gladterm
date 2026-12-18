# Interface languages

Open **Settings** with **Ctrl+,**. Select **Language** (**Ctrl+2**) and choose one of 42 interface languages. Open the [Language dropdown](images/native-language-dropdown.png) and search by native name, English name or ISO code. Try `Français`, `French`, `fr` or `fra`. Use the arrow keys and **Enter** to choose, or **Esc** to dismiss the list. After you pick a language, the closed field keeps the same name as the list item, including the English name when it differs. Save with **Ctrl+S**. Cancel leaves the language unchanged. The current window and new windows use the saved choice. Other running windows keep their current language. The [Settings guide](theme.md) covers the other display options.

Selecting Arabic, Hebrew or Persian shows a [notice before saving](images/native-language-rtl.png). Right-to-left layout is still limited, and text or controls can appear out of order.

Click [Help](images/native-language-help.png) on the Language page to see how GladTerm chooses a font for each character and when Chinese punctuation bypasses that order. Use [CJK form](theme.md#language) on the same page to preview regional character forms and override automatic selection. **Use Chinese quotes and ellipses** controls spacing in input fields independently of the region. Set [mixed-script spacing and editor columns](theme.md#language) on the same page. **Reset** selects the system language and **Auto** for CJK form, turns off Chinese punctuation and two-column alignment, and enables both automatic spacing options. Fonts and colors stay unchanged.

[French screenshot](images/native-settings-fr.png) · [Simplified Chinese screenshot](images/native-settings-zh-CN.png) · [Traditional Chinese screenshot](images/native-settings-zh-TW.png)

On first launch, GladTerm saves the language from the first nonempty value of `LC_ALL`, `LC_MESSAGES` and `LANG`. Later changes to the system locale leave the saved language unchanged until you reset the Language page and save. Unrecognized languages fall back to English. Chinese locales with Hant, TW, HK or MO select Traditional Chinese. Portuguese locales use Brazilian Portuguese unless the region is Portugal. To edit the `language` field of `settings.json` manually, use a locale tag from this table. The first ten languages appear in the order shown, followed by the remaining languages sorted by two-letter code.

| Language | Native name | Locale |
| --- | --- | --- |
| English | English | en |
| French | Français | fr |
| German | Deutsch | de |
| Spanish | Español | es |
| Simplified Chinese | 简体中文 | zh-CN |
| Traditional Chinese | 繁體中文 | zh-TW |
| Japanese | 日本語 | ja |
| Korean | 한국어 | ko |
| Portuguese (Brazil) | Português (Brasil) | pt-BR |
| Portuguese (Portugal) | Português (Portugal) | pt-PT |
| Arabic | العربية | ar |
| Bulgarian | Български | bg |
| Bengali | বাংলা | bn |
| Catalan | Català | ca |
| Czech | Čeština | cs |
| Danish | Dansk | da |
| Greek | Ελληνικά | el |
| Estonian | Eesti | et |
| Persian | فارسی | fa |
| Finnish | Suomi | fi |
| Hebrew | עברית | he |
| Hindi | हिन्दी | hi |
| Croatian | Hrvatski | hr |
| Hungarian | Magyar | hu |
| Indonesian | Bahasa Indonesia | id |
| Italian | Italiano | it |
| Lithuanian | Lietuvių | lt |
| Latvian | Latviešu | lv |
| Malay | Bahasa Melayu | ms |
| Norwegian Bokmål | Norsk bokmål | nb |
| Dutch | Nederlands | nl |
| Polish | Polski | pl |
| Romanian | Română | ro |
| Russian | Русский | ru |
| Slovak | Slovenčina | sk |
| Slovenian | Slovenščina | sl |
| Serbian (Cyrillic) | Српски | sr |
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
