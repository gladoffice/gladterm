# GladTerm 확장하기

## 확장 지점

[채팅 어댑터](chat-adapters.md)를 사용하면 프로그램을 시작하고 그 메시지를 렌더링할 수 있습니다. [확장 가이드](extensions/README.md)에서는 채팅 훅, 시작 스크립트 및 도크 보기를 설명합니다.

### 내장 채팅 및 원래 프로그램

관리형 Claude Code 및 Codex 세션은 내장 Rust 어댑터를 사용합니다. 세션의 소유권, 권한 요청, 이벤트 처리에 대한 설명은 [에이전트 통합](agents.md)을 참조하세요. 에이전트가 명령줄로 수행할 수 있는 작업에는 [별도의 규칙](cli.md#permissions-of-agents)이 적용됩니다.

### 내장 채팅에 Lua 훅 추가하기

로컬 채팅에서 예제를 사용해 보려면 저장소 루트에서 다음 명령을 실행하세요. GladTerm은 기본적으로 예제를 비활성화해 둡니다.

```sh
dir="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/chat-hooks"
mkdir -p "$dir"
cp -i plugins/chat-hooks/10-privacy.lua "$dir/"
cp -i plugins/chat-hooks/20-language.lua "$dir/"
```

관리형 채팅으로 돌아가 **F5**를 누르세요. `你好`, 공백, `private@example.com`을 입력한 후 Enter를 누르세요. 이제 초안의 첫 줄에는 `请用中文回答。`, 다음 줄에는 `你好 [email]`가 표시되어야 합니다. 내용을 검토한 후 다시 보내세요. 훅은 `PRIVATE:`를 포함한 프롬프트를 차단합니다. 훅을 비활성화하려면 디렉터리에서 스크립트를 다른 곳으로 옮기고 열려 있는 각 채팅에서 F5를 누르세요. [이메일 예제](../plugins/chat-hooks/10-privacy.lua)는 특정 이메일 주소 하나를 대체합니다. [언어 예제](../plugins/chat-hooks/20-language.lua)는 일반적인 한자 범위를 검사하므로 일본어 텍스트나 코드를 중국어로 잘못 판별할 수 있습니다.

이 디렉터리의 일반 `.lua` 파일은 파일 이름 순서대로 실행됩니다. 각 스크립트는 이전 스크립트의 출력을 입력으로 받습니다. 각각 현재 채팅의 워커 스레드에서 별도의 Lua 상태를 사용합니다. 다시 로드하면 상태가 새로 생성되며 해당 보기에서 나가면 해제됩니다. 진입점은 `function handle(event)`입니다. `event.harness` 값은 `claude`, `codex` 또는 서드파티 채팅 어댑터의 파일 이름에서 `.chat.lua` 접미사를 뺀 이름입니다. [ACP 모드](agents.md#two-way-acp)에서는 시작 시 지정한 NAME을 사용합니다. 이름이 같으면 두 모드에서 동일한 훅을 사용합니다. 초안 전용 채팅에는 전송 동작이 없습니다.

| event.kind | event.text | 훅이 실행되는 시점 |
| --- | --- | --- |
| `before_prompt_send` | 현재 초안 | 전송을 클릭하거나 Enter를 누를 때 실행됩니다. 훅이 초안을 변경하면 채팅이 변경된 텍스트를 표시하며 사용자가 확인할 때 전체 훅 체인을 다시 실행합니다. 같은 내용을 재처리할 때는 내용이 더 이상 바뀌지 않아야 합니다. |
| `before_message_display` | 지금까지 누적된 어시스턴트 메시지 전체 텍스트 | 각각의 이벤트 배치에서 메시지마다 변경되었을 경우 한 번 실행되며 Markdown 레이아웃을 적용하기 전입니다. 다시 로드할 때는 기존 레코드도 처리합니다. |

`event.initial`은 채팅이 초기 레코드를 읽고 있는지 나타냅니다. `event.complete`는 어댑터가 메시지를 완료 상태로 표시했는지 나타냅니다. 초안을 전송할 때는 각각 `false` 및 `true`입니다. 원래 텍스트를 유지하려면 `{}`, 대체하려면 `{text = "…"}`, 처리를 중지하려면 `{block = "reason"}`을 반환하세요. 훅은 최대 64 KiB의 텍스트를 반환할 수 있습니다. 전송 시에는 여전히 초안이 최대 64 KiB여야 하고 원래 화면 상태가 적합해야 합니다. 입력 스크립트가 실패하면 채팅은 초안을 유지합니다. 출력 처리에 실패하면 F6을 눌러 원래 화면을 확인하세요. 스크립트는 도구, 승인 또는 전송 조건을 변경할 수 없습니다.

훅은 상태별 메모리가 8 MiB인 [제한된 Lua 환경](../shared/lua_script.rs)에서 작동합니다. 개별 호출의 예산은 약 200만 개의 명령 또는 100 ms의 프로세서 시간이며, 명령 사이의 일정 간격마다 확인합니다. 스크립트는 파일이나 네트워크에 접근할 수 없습니다. 하지만 프롬프트와 응답을 읽을 수 있으므로 신뢰하는 스크립트만 로드하세요. 원래 화면과 이벤트 파일에는 필터링되지 않은 응답이 계속 포함될 수 있고, 필터링하기 전에 스트리밍된 일부 텍스트에 민감한 내용이 나타날 수도 있습니다. 표시 필터는 보안 경계를 제공하지 않습니다.

### 번역 또는 민감 정보 가리기 추가하기

훅을 확장하려면 먼저 사용자가 선호하는 언어를 선택할 수 있게 하세요. 자동 감지 시에는 코드, 경로, 인용을 제외하고 자연어 텍스트만 집계하세요. 짧거나 여러 언어가 섞인 프롬프트에서는 세션의 선호 언어를 우선하세요. 원래 모델이 특정 언어로 답하도록 하려면 원래 프로그램의 전송 훅을 통해 선호 언어 설정을 추가하세요. 원래 대화를 보존하려면 완성된 일반 서술문을 한 단락씩 비동기로 번역하세요. 원문, 코드, 링크 대상, 승인 요청의 정확한 표현을 유지하세요. 기록을 재생하는 과정에서 원래 모델에 또 다른 프롬프트를 보내서는 안 됩니다.

전송할 텍스트의 변경 사항을 보내기 전에 확인하세요.

## 사용자 지정 도크 보기 추가하기

도크에 고정된 보기에는 체크리스트 또는 자주 사용하는 명령 목록을 표시할 수 있습니다. 이 보기는 자체 Lua 상태를 사용합니다.

```sh
views="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/views"
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

**Ctrl+Shift+P**를 누르고 **snippets**를 검색한 후 **Enter**를 누르세요. **Show Rust checks**를 클릭해 명령 목록을 전환한 뒤 원하는 행에서 **복사**를 클릭해 해당 명령을 복사하세요. 명령을 복사해도 터미널은 변경되지 않습니다. 설치된 복사본을 편집한 후에는 **다시 불러오기**를 클릭해 다시 로드하고 보기의 임시 상태를 초기화하세요. 보기의 제목 표시줄에서 닫기 버튼을 클릭하면 인스턴스를 해제합니다. 보기를 제거하려면 닫은 후 설치된 복사본을 삭제하세요.

명령 팔레트 또는 `gladterm plugin open snippets`로 보기를 여세요. `gladterm plugin reload snippets`는 파일에 오류가 있으면 출력합니다. [플러그인 명령](cli.md#plugins-ssh-hosts-and-updates)을 참조하세요.

예를 들어 다음 파일을 같은 디렉터리에 `review.lua`로 저장한 후 명령 팔레트를 다시 열어 **review**를 선택하세요.

```lua
local checked = false
function view(event)
    if event.id == "check" then checked = not checked end
    return {
        {kind = "heading", text = "Pre-commit checks"},
        {kind = "text", text = event.root},
        {kind = "copy", text = "git diff --cached --check"},
        {kind = "button", id = "check", text = checked and "Checked, click to undo" or "Mark as checked"},
    }
end
```

최초의 `view(event)` 호출은 `kind = "open"`을 받습니다. 일반 버튼을 클릭하면 `kind = "click"`과 버튼의 `id`가 포함된 호출이 이루어집니다. 매번 새 레이아웃 전체를 반환하세요. 행은 배열 순서대로 위에서 아래로 표시되며 공간을 넘으면 스크롤할 수 있습니다. 호스트는 복사 버튼을 직접 그리고 처리하므로 Lua 콜백을 사용하거나 숨겨진 값을 복사하지 않습니다.

- 행 1~64개를 반환하세요. 각 행의 `kind`는 `heading`, `text`, `copy`, `button` 중 하나로 설정하세요. `text`는 인쇄 가능한 문자 최대 1024개로 이루어진 비어 있지 않은 한 줄이어야 합니다. 각 버튼에는 레이아웃 안에서 고유한 `id`도 필요합니다. 이 값은 ASCII 영문자, 숫자, 하이픈 또는 밑줄 1~32개로 구성됩니다.
- `event.root`는 로컬 제어 쪽의 프로젝트 경로입니다.
- 열려 있는 각 보기에는 자체 Lua 워커 스레드가 있습니다. 스크립트는 최대 256 KiB이며 Lua 힙은 8 MiB로 제한됩니다. 로드 및 개별 콜백의 예산은 따로 주어집니다. 약 200만 개의 명령이나 100 ms의 프로세서 시간 중 먼저 한도에 도달하는 쪽을 적용합니다. 한도에 도달하거나 다른 오류가 발생하면 보기에 그 원인이 표시됩니다. 문제를 고친 후 **다시 불러오기**를 클릭하세요. 셸은 계속 사용할 수 있습니다. 신뢰할 수 있는 스크립트만 설치하세요. Lua 훅은 실행 중인 C 함수를 중단시킬 수 없으며 가상 머신이 비정상 종료되면 프로세스 전체에 영향을 미칠 수 있습니다.

빌드한 뒤 `native-ui/tests/run.sh native-ui/tests/dock_plugin.py`를 실행하면 Xvfb에서 격리된 HOME을 사용해 설치, 명령 목록 전환, 복사, 시간 초과, 수정 후 다시 로드, 보기 닫기 등을 검증할 수 있습니다.

## 폴더 플러그인(실험적)

폴더 플러그인은 자체 이미지를 가지며 여러 위치에 그릴 수 있습니다. 이 인터페이스는 실험적입니다. 버전은 `api = 0`이며 어느 릴리스에서든 전환 과정 없이 바뀔 수 있습니다.

```sh
plugins="${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/plugins"
mkdir -p "$plugins"
cp -ri plugins/blob "$plugins/"
```

**Ctrl+Shift+X**로 **플러그인**을 열고 **Blob**을 켜세요. 이 [예제](../plugins/blob/main.lua)는 채팅의 메시지 상자 위와 창 영역의 상태 표시줄에 자리 잡고, 에이전트가 작업하는 동안 움직입니다. 패널은 명령 팔레트에서 **blob**으로 찾을 수 있습니다. 새 폴더는 항상 꺼져 있습니다. 플러그인을 켜기 전에 설정에서 그 플러그인의 표시 위치와 파일을 보여 줍니다.

플러그인을 끄려면 해당 스위치, 플러그인이 그린 항목의 오른쪽 클릭 메뉴에 있는 **이 플러그인 끄기**, 또는 `gladterm plugin off blob`을 사용하세요. 명령 팔레트의 **모든 플러그인 끄기**는 전부 중지합니다. `gladterm --no-plugins`와 `GLADTERM_NO_STARTUP=1`은 플러그인 없이 데스크톱을 시작합니다.

### 파일

`plugins/ID/`에는 `plugin.toml`, `main.lua`와 이미지가 있습니다. ID는 폴더 이름이며 ASCII 영문자, 숫자, 하이픈 또는 밑줄 1~32개로 구성됩니다.

```toml
id = "blob"
name = "Blob"
version = "1.0"
api = 0
places = ["composer", "status", "dock"]
```

다섯 필드는 모두 필수이며, 알 수 없는 필드나 위치는 오류입니다. 폴더에는 네 단계까지 파일을 최대 256개 넣을 수 있습니다. 링크와 다른 시스템에 저장할 수 없는 이름은 오류입니다.

| 위치 | 표시되는 곳 |
| --- | --- |
| `composer` | 채팅의 메시지 상자 위, 높이 최대 96픽셀. 창 영역이 승인이나 답변을 기다리는 동안에는 사라집니다. |
| `status` | 창 영역의 상태 표시줄. 폭이 좁은 창 영역에서는 생략됩니다. |
| `dock` | 명령 팔레트 또는 `gladterm plugin open ID`로 여는 패널 |

`composer`와 `status`는 각각 최대 세 개의 플러그인이 `enabled_plugins` 순서대로 함께 씁니다.

### `view(ctx)`와 `on(event)`

`view(ctx)`는 한 위치에 그릴 내용을 반환하며, 아무것도 없으면 `nil`을 반환합니다. GladTerm은 보이는 위치에 새 화면이 필요할 때 호출하며, 이미지를 움직이기 위해 호출하지는 않습니다.

| 필드 | 값 |
| --- | --- |
| `place` | `composer`, `status` 또는 `dock` |
| `width`, `height` | 사용할 수 있는 공간(픽셀) |
| `dark`, `language` | 창의 모양과 언어 |
| `pane`, `session` | 숫자 또는 `nil` |
| `agent` | `claude` 등 또는 `nil` |
| `status` | `ready`, `working`, `approval`, `blocked`, 턴이 끝난 뒤 5초 동안의 `completed`, `failed`, `interrupted`, `running`, `exited`, `unavailable` 또는 `unknown` |
| `certain` | 에이전트가 이 상태를 직접 보고했는지 여부. 아니면 GladTerm이 화면에서 읽은 것입니다. |
| `tool` | 실행 중인 도구의 종류(`command`, `read`, `edit`, `search`, `agent` 또는 `other`) 또는 `nil`. 채팅만 알 수 있으며, 모든 에이전트에서 알 수 있는 것은 아닙니다. |

플러그인은 명령, 경로, 메시지 또는 터미널 내용을 절대 받지 않습니다.

`on(event)`는 선택 사항입니다. 버튼을 누르면 `kind = "click"`과 버튼의 `id`로 호출됩니다. 그 뒤 보이는 모든 위치를 다시 그립니다.

### 플러그인이 그릴 수 있는 것

| `kind` | 필드 |
| --- | --- |
| `row`, `column` | `children`, `gap`, `align`(`start`, `center`, `end`) |
| `text` | `text`, `style`(`body`, `heading`, `muted`, `code`), `color` |
| `image` | `file`, `label`, `width`, `height` |
| `icon` | `file`(SVG), `label`, `size`, `color` |
| `button` | `id`, `text` 또는 `label`이 있는 `icon` |
| `copy` | `text` |
| `progress` | 0부터 1까지의 `value` |

`color`는 `text`, `muted`, `accent`, `warning` 또는 `error`입니다. 이미지에는 화면 읽기 프로그램을 위한 `label`이 필요합니다. 움직이는 이미지는 상태가 `working`인 동안 반복되고, 그 외에는 한 번만 재생됩니다. 시스템이 동작 줄이기를 요청하면 정지해 있습니다.

### 제한

- 트리는 부품 200개, 8단계, 텍스트 16 KiB까지입니다.
- `view`와 `on`은 초당 최대 열 번 실행됩니다. 최신 상태만 반영됩니다. 모든 이미지는 초당 최대 다섯 번 함께 진행됩니다. 보이는 위치가 없으면 GladTerm은 새 내용을 요청하지 않습니다.
- 각 호출에는 [도크 보기](#add-a-custom-docked-view)와 같은 제한이 적용됩니다. 또한 플러그인은 10초 동안 프로세서 시간을 최대 1초 사용할 수 있습니다.
- 이미지 파일은 최대 1 MiB, 한 플러그인의 디코딩된 이미지는 모두 합쳐 최대 16 MiB입니다. SVG 파일은 최대 64 KiB, 전체 합계는 256 KiB입니다.
- 어떤 오류든 플러그인을 중지합니다. 설정과 패널에 이유와 **다시 불러오기**가 표시됩니다. GladTerm이 스스로 다시 시작하는 일은 없습니다.

플러그인은 메시지를 보내거나, 입력하거나, 승인에 답하거나, 프로그램을 실행할 수 없습니다. 플러그인을 눌러도 키보드 위치는 그대로입니다. 다만 다른 창 영역에서 누르면, 그 영역의 다른 곳을 누를 때처럼 해당 창 영역이 선택됩니다. 그래도 Lua는 데스크톱 프로세스에서 실행되므로 신뢰하는 플러그인만 설치하세요.

`native-ui/tests/run.sh native-ui/tests/plugin_packages.py`는 스위치, 예제, 그리고 승인 옆에서 모든 위치를 채우는 플러그인을 테스트합니다.
