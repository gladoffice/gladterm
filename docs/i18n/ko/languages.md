# 인터페이스 언어

**Ctrl+,** 키를 눌러 **설정**을 여세요. **언어**(**Ctrl+5**)를 선택하고 42개 인터페이스 언어 중 하나를 선택하세요. 언어 드롭다운 목록을 열고 해당 언어의 이름, 영어 이름 또는 ISO 코드로 검색하세요. `Français`, `French`, `fr` 또는 `fra`를 입력해 보세요. 방향키와 **Enter**로 선택하거나 **Esc**를 눌러 목록을 닫을 수 있습니다. 언어를 선택한 후 목록을 닫으면 선택 입력란에는 목록 항목과 같은 이름이 표시됩니다. 영어 이름이 다른 경우에는 영어 이름도 함께 표시됩니다. **Ctrl+S**로 저장하세요. 취소하면 언어는 바뀌지 않습니다. 모든 창에서 저장한 언어를 사용합니다. 다른 표시 옵션은 [설정 안내](theme.md)를 참조하세요.

아랍어, 히브리어, 페르시아어를 선택하면 저장 전에 안내가 표시됩니다. 오른쪽에서 왼쪽으로 쓰는 레이아웃에 대한 지원은 아직 제한적이며 텍스트 또는 컨트롤이 올바르지 않은 순서로 나타날 수 있습니다.

언어 페이지의 도움말을 클릭하여 GladTerm이 문자별로 글꼴을 선택하는 방식과 중국어 문장 부호에 이 순서가 적용되지 않는 경우를 확인하세요. 같은 페이지의 [CJK 글자 모양](theme.md#language)에서 지역별 글자체를 미리 보고 자동 선택을 변경할 수 있습니다. **중국어 따옴표와 줄임표 사용**은 지역 설정과 별도로 입력란의 간격을 제어합니다. 같은 페이지에서 [혼합 문자 간격 및 편집기 열 정렬](theme.md#language)을 설정하세요. **초기화**를 누르면 시스템 언어와 CJK 글자 모양의 **자동**이 선택되며, 중국어 문장 부호와 두 열 맞춤은 꺼지고 두 가지 자동 간격 옵션은 켜집니다. 글꼴과 색상은 바뀌지 않습니다.

GladTerm을 처음 실행할 때 `LC_ALL`, `LC_MESSAGES`, `LANG` 중 최초로 값이 비어 있지 않은 것을 기준으로 언어를 저장합니다. 이후 시스템 로캘을 변경하더라도 언어 페이지를 초기화하고 저장하기 전까지는 저장된 언어가 바뀌지 않습니다. 인식하지 못하는 언어의 경우 영어를 사용합니다. 중국어 로캘에 Hant, TW, HK 또는 MO가 포함되면 중국어 번체를 선택합니다. 포르투갈어 로캘의 경우 지역이 포르투갈이 아니면 브라질 포르투갈어를 사용합니다. `settings.json`의 `language` 필드를 수동으로 편집하려면 이 표의 로캘 태그를 사용하세요. 처음 10개의 언어는 표에 나열된 순서대로, 나머지 언어는 두 글자 코드에 따라 정렬하여 표시합니다.

| 언어 | 해당 언어의 이름 | 로캘 |
| --- | --- | --- |
| 영어 | English | en |
| 프랑스어 | Français | fr |
| 독일어 | Deutsch | de |
| 스페인어 | Español | es |
| 중국어 간체 | 简体中文 | zh-CN |
| 중국어 번체 | 繁體中文 | zh-TW |
| 일본어 | 日本語 | ja |
| 한국어 | 한국어 | ko |
| 포르투갈어(브라질) | Português (Brasil) | pt-BR |
| 포르투갈어(포르투갈) | Português (Portugal) | pt-PT |
| 아랍어 | العربية | ar |
| 불가리아어 | Български | bg |
| 벵골어 | বাংলা | bn |
| 카탈루냐어 | Català | ca |
| 체코어 | Čeština | cs |
| 덴마크어 | Dansk | da |
| 그리스어 | Ελληνικά | el |
| 에스토니아어 | Eesti | et |
| 페르시아어 | فارسی | fa |
| 핀란드어 | Suomi | fi |
| 히브리어 | עברית | he |
| 힌디어 | हिन्दी | hi |
| 크로아티아어 | Hrvatski | hr |
| 헝가리어 | Magyar | hu |
| 인도네시아어 | Bahasa Indonesia | id |
| 이탈리아어 | Italiano | it |
| 리투아니아어 | Lietuvių | lt |
| 라트비아어 | Latviešu | lv |
| 말레이어 | Bahasa Melayu | ms |
| 노르웨이어 보크몰 | Norsk bokmål | nb |
| 네덜란드어 | Nederlands | nl |
| 폴란드어 | Polski | pl |
| 루마니아어 | Română | ro |
| 러시아어 | Русский | ru |
| 슬로바키아어 | Slovenčina | sk |
| 슬로베니아어 | Slovenščina | sl |
| 세르비아어(키릴 문자) | Српски | sr |
| 스웨덴어 | Svenska | sv |
| 태국어 | ไทย | th |
| 튀르키예어 | Türkçe | tr |
| 우크라이나어 | Українська | uk |
| 베트남어 | Tiếng Việt | vi |

선택한 언어로 명령 팔레트에서 검색하세요. `tab.new`와 같은 동작 ID는 언어와 무관하게 작동합니다. 스크립트, 키 바인딩, PTY 바이트, 프로그램 출력, 모델 응답, 경로 및 사용자 지정 레이블은 원래 값을 유지합니다. 이미 열린 양식에는 다시 열기 전까지 기존 안내 문구가 유지될 수 있습니다. 생성된 이벤트 레이블은 다음 이벤트가 발생하거나 다시 로드할 때 새로 고쳐집니다. 외부 플러그인은 자체 텍스트를 제공합니다. 일부 서비스 진단 정보와 개발자 도구는 영어로 남아 있습니다.

[모바일 클라이언트](../mobile/README.md)는 휴대전화의 언어 설정을 사용합니다. [Android 앱](../mobile/android/app/src/main/res/)은 Android 리소스를 사용합니다. [iOS 앱](../mobile/ios/README.md)은 인터페이스와 로컬 네트워크 권한 요청에 현지화된 문자열을 사용합니다. 두 앱 모두 알려진 연결 오류 및 호스트 메시지를 번역합니다. 휴대전화와 데스크톱 애플리케이션에서 서로 다른 언어를 사용할 수 있습니다.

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
