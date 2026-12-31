# 채팅 어댑터와 훅

[플러그인 가이드](README.md) · [시작](startup.md)

채팅은 구조화된 소스의 메시지, 로컬 편집기, 어댑터가 제공하는 상태를 결합합니다. 원래 CLI가 인증, 도구, 대화 상태를 유지합니다. **어댑터**에는 이벤트 소스, 포그라운드 프로그램, 전송 방식, 불러온 훅, 입력이 일시 중지된 이유가 표시됩니다. **세부 정보 복사**는 초안과 메시지 본문을 제외합니다.

| 시작점 | GladTerm에서 할 수 있는 작업 |
|---|---|
| 기존 셸 안에서 실행한 CLI | [셸 단축키 및 포그라운드 프로그램](../agents.md#bash-and-zsh-shortcuts) |
| 새로 시작한 관리형 Claude Code 또는 Codex 세션 | 원래 TUI에서 문서화된 이벤트를 관찰하고 앱별 화면 확인을 거쳐 채팅 전송을 허용 |
| 자체 JSONL 또는 이벤트 관찰 기능이 있는 프로그램 | [Lua](#write-an-adapter)에서 레코드를 매핑하고 필요하면 고정된 줄 프롬프트 지정 |
| 저장된 ACP 알림 로그 | 업데이트 표시 및 초안 복사 |
| 신뢰하는 ACP stdio 서버 | 프롬프트, 취소, 권한 요청을 지원하는 새 [실시간 ACP](#live-acp) 세션 시작 |

채팅을 연다고 실행 중인 프로세스에 이벤트 소스를 소급해서 설치할 수는 없습니다. 파일의 이벤트로 동작을 승인할 수는 없습니다. 원래 프로그램 또는 ACP 모드의 진단 터미널을 보려면 **F6**을 사용하세요.

## 모델 없이 첫 어댑터 실행하기

[length.chat.lua](../../plugins/length.chat.lua)를 살펴보세요. Bash Readline을 시작해 글자 수를 세고 길이를 로그에 기록합니다. 입력한 줄을 명령으로 실행하는 일은 없습니다.

```sh
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

`hello`를 입력하고 Enter를 누르세요. 굵은 글씨의 **5**가 있는 답변을 확인하세요. **F6**을 누르고 원래 프롬프트에 몇 글자 입력한 다음 채팅으로 돌아오세요. 전송이 일시 중지되어야 합니다. 원래 화면에서 줄을 지우면 다시 전송할 수 있습니다. 다른 로컬 탭을 열려면 **Ctrl+Shift+X**를 누르고 `length.chat.lua`를 선택한 뒤 **채팅 탭 열기**를 선택하세요. `--socket`을 명시적으로 지정하면 로컬 실행 단축키는 숨겨집니다.

### 오프라인 재생

어댑터는 설치한 상태로 두세요. 이 명령은 테스트 파일, 설치한 매핑 및 표시 훅만 사용합니다. 상태, 문단 및 그룹을 포함하는 JSON을 출력합니다. `launch`를 호출하거나 PTY에 연결하거나 입력을 보내지 않습니다.

```sh
file=$(mktemp)
printf '%s\n' '{"event":"input"}' '{"event":"length","n":1,"size":5}' '{"event":"ready"}' > "$file"
./gladterm plugin replay length "$file"
rm "$file"
```

마지막 줄은 줄바꿈 문자로 끝내세요. 최종 스냅샷이 뒤따르는 델타, 중간에 섞인 도구 이벤트, 남아 있는 승인 요청, 중단된 턴, 서로 섞인 세션 ID를 시험하세요. 기록 재생으로 화면 인식이나 전송을 검증할 수는 없습니다. 이를 위해서는 [GUI 테스트](../../native-ui/tests/harness.py)를 사용하세요. 완료한 뒤 `./gladterm plugin remove length.chat.lua`로 설치한 예제를 제거하세요.

## 어댑터 작성하기

[플러그인 명명 규칙](README.md#installation-and-recovery)에 따라 파일 이름을 `NAME.chat.lua`로 지정하세요. `claude`와 `codex`는 내장 식별자용으로 남겨 두세요. 비어 있지 않은 최대 48자의 한 줄 제목 `chat.title`과 최대 128바이트의 실행 파일 기본 이름 `chat.program`을 동일한 명명 규칙에 따라 지정하세요.

다음 예시는 **직접 작성한** 프로그램에 `--events PATH`가 구현되어 있으며 예시의 소스 필드를 내보낸다고 가정합니다. 실행 파일과 매핑을 실제 API에 맞게 바꾸세요. [length 예제](../../plugins/length.chat.lua)는 외부 구현 없이 독립적으로 작동합니다.

```lua
chat = {title = "My agent", program = "my-agent"}

function launch(ctx)
    return {argv = {"my-agent", "--events", ctx.events}}
end

function handle(row)
    if row.kind == "answer" then
        return {type = "message", session = row.session, id = row.id, text = row.body}
    end
    if row.kind == "heartbeat" then return {type = "skip"} end
    error("Unknown event. Check the original program and update this mapping.")
end
```

`./gladterm plugin install /path/to/NAME.chat.lua`로 설치하고 `./gladterm run NAME`을 사용하세요. [실행 계약](../chat-adapters.md#minimal-interface)에는 `ctx.cwd`, `ctx.args`, `ctx.events`, `ctx.plugin_dir`가 포함됩니다. 매핑 함수는 자체 [제한된 Lua](README.md#lua-environment-and-trust) 상태에서 실행되며 호출당 **소스 레코드 하나**를 받습니다. **F5**로 매핑을 다시 불러오고 첫 줄부터 파일을 재생합니다. 실행 방식이나 상위 이벤트 관찰 기능을 변경했다면 새 세션을 사용하세요. 채팅으로 자동 진입하려면 제어 중인 로컬 탭이어야 하며 Lua TUI는 브래킷 붙여넣기를 기다릴 수도 있습니다. 보기가 비어 있다면 그리드에서 시작 또는 로그인 상태를 확인하세요.

### 의미 이벤트

레코드마다 평면 테이블 하나를 반환하세요. `type`과 비어 있지 않은 문자열 `session`을 포함합니다. 한 파일에는 세션 하나만 유지하세요. ID는 비어 있지 않은 문자열을 사용하세요. 메시지 텍스트를 제외한 값은 빈 값이 아닌 최대 256자의 한 줄이어야 하며 제어 문자와 문자의 방향을 강제로 변경하는 문자가 없어야 합니다. 예외는 무관하다고 확인된 행에 사용하는 `{type = "skip"}`뿐입니다. 이벤트 순서와 ID를 일정하게 유지하고 알 수 없는 상태에서는 중지하세요. Rust 이벤트 생성기는 [Record와 Event](../../native-ui/plugin-api/src/harness.rs)를 바로 직렬화한 뒤 `function handle(row) return row end`를 사용할 수 있습니다.

| `type` | 추가 필드 | 의미 |
|---|---|---|
| `submitted` | 선택적 `text` | 애플리케이션이 사용자 전송을 관찰했습니다. 전송하는 탭이 로컬 사본을 제공할 수 있도록 표시자를 사용하는 편이 좋습니다. |
| `message.delta` | `id`, `text` | 이 어시스턴트 메시지에 조각을 덧붙입니다. |
| `message.end` | `id` | 기존 스트림을 닫고 누적된 텍스트를 유지합니다. |
| `message` | `id`, `text` | 이전 델타를 대체하는 완전한 스냅샷입니다. `message.end` 대신 사용합니다. |
| `tool` | `id`, `name`, `phase` | ID를 기준으로 도구 카드 하나를 갱신합니다. 예를 들어 `pending`, `in_progress`, `completed`, `failed`가 있습니다. |
| `permission` | `id` | 대기 중인 권한 요청 하나를 추가합니다. |
| `resolved` | `id` | 일치하는 요청만 해결합니다. |
| `idle`, `busy`, `failed`, `interrupted` | 없음 | 프로그램의 명시적인 상태를 보고합니다. 대기 중인 승인 요청 없이 유휴 상태일 때만 전송을 허용할 수 있습니다. |

Lua 어댑터의 소스 로그는 최대 1 MiB입니다. Lua 결과는 256 KiB, 누적 매핑 데이터는 4 MiB까지 허용합니다. 매 호출의 Lua 제한과 별도로 매핑 작업은 건너뛰는 레코드를 포함해 각 행을 처리하기 전에 경과 시간을 확인합니다. 첫 배치에는 1초, 이후 배치에는 350 ms를 할당합니다. 생성 단계에서 로그 크기를 작게 유지하세요. 필요한 필드만 저장하고 사용자 프롬프트, 도구 인자, 인증 데이터, 비공개 추론 내용은 피하세요. 매핑 함수가 필드를 버리더라도 소스 로그는 일반 텍스트로 남습니다.

### 입력 정책 선택하기

1. **초안만 작성.** 사용자 지정 매핑 함수의 기본입니다. Enter는 줄바꿈을 삽입합니다. 초안을 복사하고 **F6**으로 전환한 다음 대상을 확인하고 수동으로 붙여 넣으세요. 전체 화면 TUI, 숨겨진 입력, 모호한 프롬프트에는 이 방식을 권장합니다.
2. **정확한 줄 프롬프트.** 단순한 줄 편집기에서는 파일 범위에 `chat.prompt = "Text> "`를 추가하세요. 공백이 아닌 문자를 적어도 하나 포함한 인쇄 가능한 ASCII 1–128바이트를 사용하며 끝의 공백도 포함하세요. 실제로 수신했을 때 `submitted`를, 준비된 경우에만 `idle`을 내보내세요. 호스트는 인쇄 가능한 최대 64 KiB의 단일 줄, 올바른 포그라운드 프로세스, 화면에 보이는 빈 프롬프트와 커서, 아래쪽의 빈 줄, 최신 기본 그리드, 브래킷 붙여넣기, 마우스 캡처 및 보류 중인 승인 요청 없음, 안정된 입력 상태, 일치하는 이벤트 및 화면 리비전을 요구합니다. 확인하면 검증된 브래킷 붙여넣기 한 번과 Return을 보냅니다. 호스트는 응답 확인이 오지 않더라도 재시도하지 않습니다. 먼저 원래 프로그램을 확인하세요. 이 방식은 숨겨진 초안을 감지하거나 이벤트 파일과 PTY를 원자적으로 처리할 수는 없습니다. 복잡한 화면 감지기는 여전히 Rust가 필요합니다.
3. **내장 소스.** `chat.source`를 지정할 때는 `handle`과 `prompt`를 생략하세요. `"acp"`는 세션 하나의 기존 `session/update` 알림을 읽고 초안 복사를 지원합니다. `"claude"` 또는 `"codex"`는 일치하는 `program`과 실제 [Claude](../../src/bin/gladterm-claude.rs) 또는 [Codex](../../src/bin/gladterm-codex/events.rs) 관찰기 형식이 필요합니다. 실행기는 여전히 그 데이터를 공급해야 합니다. 파일을 수동으로 연결한다고 직접 전송 권한을 얻을 수 있는 것은 아닙니다.

### 원래 TUI가 있는 OpenCode

[Lua 실행기와 매핑 함수](../../plugins/opencode.chat.lua)는 [OpenCode 서버 플러그인](../../plugins/opencode/index.js)으로 세션 하나를 관찰합니다. 두 파일을 검토하세요. `config`가 데스크톱 [설정 루트](README.md#installation-and-recovery)를 가리키고 대상 위치가 새 위치라는 가정하에 다음을 실행하세요.

```sh
./gladterm plugin install plugins/opencode.chat.lua
mkdir -p "${config:?}/plugins/opencode"
cp -i plugins/opencode/index.js "$config/plugins/opencode/"
./gladterm run opencode
```

실행기는 이 프로세스에 `OPENCODE_CONFIG_CONTENT`를 설정하고 비공개 독립 세션을 시작합니다. OpenCode 안에서 세션을 전환해도 채팅은 원래 세션에 연결된 채로 남습니다. 초안을 복사하고 **F6**을 사용해 OpenCode에 붙여 넣은 뒤 확인하고 전송하세요. 승인 요청도 그곳에서 처리하세요. 플러그인을 제거하려면 플러그인 명령으로 `opencode.chat.lua`를 제거하고 함께 설치했던 `index.js`를 삭제하세요. [통합 예시](../../tests/opencode_live.py)

## 관리형 Claude Code와 Codex

`./gladterm claude` 또는 `./gladterm codex`를 사용하세요. 로컬 탭에서 **+** 버튼에 포인터를 올려 [열 위치를 선택](../guide/workspace.md#launch-a-tab-or-split)한 뒤 **Claude Code** 또는 **Codex**를 클릭하세요. 단축키 **Ctrl+Shift+A**와 **Ctrl+Shift+D**는 해당 에이전트를 새 탭에 시작합니다. 이러한 실행은 소스 탭의 현재 디렉터리를 사용해 별도의 PTY를 만듭니다. 디렉터리를 정확히 지정하려면 명령줄에 `--cd DIR`을 전달하세요. 데몬은 PATH에서 원본 CLI를 찾을 수 있어야 합니다. 원래 UI에서 설정, 신뢰 여부 확인, 로그인을 완료하세요. 호스트가 입력 가능한 빈 프롬프트를 인식하면 채팅이 자동으로 열릴 수 있습니다.

- **Claude Code**는 세션별로 임시 `--settings` 명령 훅을 사용합니다. 어시스턴트 내용에는 `MessageDisplay` 및 훅 실행 권한이 필요합니다. [관찰기](../../src/bin/gladterm-claude.rs)는 하위 에이전트 레코드를 건너뛰고 선택된 이벤트를 기록합니다. `UserPromptSubmit` 표시는 프로그램의 수신을 나타냅니다. 모델의 작업 완료 여부와는 관계가 없습니다. 채팅은 [명령](../agents.md#native-commands-in-chat)을 원래 CLI로 전달하고 대화형 선택에는 터미널을 표시합니다. 질문과 권한 요청에는 [채팅의 양식](../agents.md#answer-questions-and-permission-requests-in-chat)이나 원래 프로그램에서 응답하세요. 채팅에서 [턴을 중지](../agents.md#stop-a-turn-or-change-the-mode-in-chat)할 수도 있습니다.
- **Codex**는 세션별 비공개 app-server와 관찰기를 사용합니다. 원래 실행 파일은 `app-server --listen`과 `--remote`용 Unix 소켓을 지원해야 합니다. [어댑터](../../native-ui/src/worker/adapters.rs)는 주 대화 하나를 추적합니다. 대화 전환, 연결 해제 또는 예기치 않은 이벤트 순서는 채팅에 내용을 표시하는 동작을 중단시킬 수 있습니다. 대화가 바뀌면 새 관리형 세션을 시작하세요. 자리 표시자 텍스트와 실제 초안을 구분하려면 희미한 스타일 정보가 필요할 수 있는데 오래된 데몬에는 없을 수도 있습니다.
- **전송.** 소스가 준비되어 있어야 하고 포그라운드 프로그램이 일치해야 하며, 활성 그리드, 커서, 스타일, 브래킷 붙여넣기를 앱별로 확인해야 합니다. 일반 프롬프트는 **Enter** 또는 **전송**, 줄바꿈은 **Shift+Enter**를 누르세요. 최대 64 KiB까지 사용할 수 있습니다. 채팅은 끝의 줄바꿈과 보이지 않는 문자를 먼저 제거하지만 이모지와 아이콘 글꼴 기호는 보존합니다. 호스트는 쓰기 전에 충돌 여부를 다시 확인합니다. 채팅은 승인에 스스로 응답하지 않습니다. 채팅의 양식이나 원래 TUI에서 결정하세요. 버전, 테마, 모드가 바뀌면 전송이 일시 중지될 수 있습니다.
- **초안 충돌.** 호스트가 커서가 끝에 있는 가시적인 한 줄을 읽을 수 있다면 **터미널의 초안**에서 **채팅에 추가**를 제공합니다. 표시된 텍스트를 로컬에서 덧붙인 뒤 검증한 터미널에 **Ctrl+U** 한 번을 요청합니다. 원래 내용이 남으면 **터미널에서 편집**으로 내용을 검토하고 전송 전에 지우세요. 여러 줄 또는 접힌 텍스트, 첨부 파일, 숨겨진 값은 복원할 수 없을 수도 있습니다.
- **수명 주기.** `--detach`로 ID를 얻고 `./gladterm attach ID`로 연결하세요.

[Claude GUI 테스트](../../native-ui/tests/claude_chat.py) · [Codex GUI 테스트](../../native-ui/tests/codex_chat.py) · [화면 확인](../../native-ui/src/chat.rs)

## 채팅 훅

신뢰하는 UTF-8 Lua 파일을 데스크톱 설정 루트의 `chat-hooks/` 바로 아래에 설치하세요. 파일 이름 정렬 순서대로 실행되며 활성 채팅별로 각 스크립트에 상태 하나를 할당합니다. 한 스크립트의 출력은 다음 스크립트의 입력이 됩니다. 예시를 시험하려면 [개인 정보 보호](../../plugins/chat-hooks/10-privacy.lua)와 [언어](../../plugins/chat-hooks/20-language.lua)를 검토하고 복사하세요.

```sh
case "$XDG_CONFIG_HOME" in
  /*) config="$XDG_CONFIG_HOME/gladterm" ;;
  *)  config="$HOME/.config/gladterm" ;;
esac
mkdir -p "$config/chat-hooks"
cp -i plugins/chat-hooks/10-privacy.lua plugins/chat-hooks/20-language.lua "$config/chat-hooks/"
```

각 관리형 채팅에서 **F5**를 누르세요. 보내려는 초안에 `private@example.com`이 있으면 `[email]`로 표시되도록 바뀝니다. 한자 문자가 있는 초안에는 중국어로 답해 달라는 요청이 추가됩니다. 수정된 텍스트를 확인하고 승인하세요. `PRIVATE:`는 초안 전송을 차단합니다. 이 예제는 문자 그대로의 주소 하나를 대체하고 대략적인 문자 판별 규칙을 사용합니다. 비활성화하려면 설치한 파일을 디렉터리 밖으로 옮기고 다시 불러오세요.

```lua
function handle(event)
    if event.harness ~= "length" then return {} end
    if event.kind == "before_prompt_send" and event.text:find("PRIVATE:") then
        return {block = "Remove private details and send again."}
    end
    if event.kind == "before_message_display" and event.complete then
        return {text = "**Result**\n" .. event.text}
    end
    return {}
end
```

| `event.kind` | 전달 데이터 및 실행 시점 |
|---|---|
| `before_prompt_send` | `text`는 제출된 초안입니다. `initial = false` 및 `complete = true`입니다. 네이티브 명령과 터미널 제안 요청도 이 훅을 거칩니다. 재작성으로 새로운 명령 접두사(`!` 또는 `/`)를 만들 수는 없습니다. 다른 재작성은 검토할 새 초안을 표시합니다. 다음에 전송할 때 전체 훅 체인이 다시 실행되므로 접두사가 반복 추가되지 않도록 하세요. 초안 전용 채팅에는 전송 동작이 없습니다. |
| `before_message_display` | `text`는 변경된 어시스턴트 메시지의 누적 본문으로 배치마다 Markdown 배치 전에 한 번 전달됩니다. `initial`은 최초 읽기, `complete`는 완성된 메시지를 나타냅니다. 다시 불러오기는 기록을 다시 처리합니다. |

`event.harness` 값은 에이전트를 나타냅니다.

- `claude`, `codex`, `opencode` 또는 `agy`(Antigravity): 해당 프로그램의 내장 채팅
- `.chat.lua`를 뺀 파일 이름: 채팅 어댑터
- [실시간 ACP](#live-acp)를 시작할 때 지정한 NAME(예: `claude-agent-acp`). **+** 메뉴에서 시작하면 항목의 ID이며, 내장 항목의 ID는 실행 파일 이름입니다.

모드가 달라도 이름이 같으면 훅을 공유합니다. OpenCode는 터미널에서도 ACP에서도 `opencode`입니다. 비공개 텍스트를 보호하는 훅은 `event.harness`를 아예 검사하지 않아야 합니다. 이름 목록에는 나중에 추가하는 에이전트가 모두 빠지기 때문입니다.

텍스트를 유지하려면 `{}`, 최대 64 KiB의 텍스트로 대체하려면 `{text = "..."}`, 처리를 중단하려면 `{block = "reason"}`을 반환하세요. 알 수 없는 키는 실패합니다. 전송 오류가 발생하면 초안이 보존됩니다. 표시 오류가 발생하면 F6으로 원래 화면을 확인하세요. 훅은 들어오는 텍스트와 나가는 텍스트를 볼 수 있습니다. 도구, 권한 또는 전송 검증을 바꿀 수는 없습니다. 화면 내용, 원시 이벤트 파일, 스트리밍 초반의 조각에는 여전히 비공개 텍스트가 포함될 수 있습니다. [훅 구현](../../native-ui/src/worker/hooks.rs)

## 실시간 ACP

로컬 탭에서 **+** 버튼을 가리키고 **OpenCode**를 마우스 오른쪽 버튼으로 클릭한 뒤 **OpenCode ACP**를 선택하세요. 명령 팔레트에서 **새 OpenCode**를 찾거나 `gladterm cli chat opencode`를 실행해도 됩니다. [상태 표시줄](../agents.md#reading-live-acp-status)을 선택하면 보고된 모델, 추론 강도, 컨텍스트, 사용량, 활동을 확인할 수 있습니다. 에이전트가 공급한 값은 지표입니다. 도구를 승인할 권한은 없습니다.

로컬 ACP v1 stdio 연결은 새 에이전트 세션 하나를 시작합니다. 이 모드에서 **F6**은 읽기 전용 진단 터미널을 표시합니다. 에이전트는 표준 스트림으로 통신하며 이 세션에는 대화형 TUI가 없습니다. 선택한 프로그램은 별도로 설치하고 인증하세요. 지원되는 계정, 모델, 과금 방식은 각 프로그램이 결정합니다.

| 명령 | 필요한 실행 파일 |
|---|---|
| `./gladterm run opencode --acp` | `opencode acp` |
| `./gladterm run claude --acp` | `claude-agent-acp` |
| `./gladterm run codex --acp` | `codex-acp` |
| `./gladterm run my-agent --acp -- --stdio` | 이 인자를 받는 신뢰할 수 있는 `my-agent` |

실행기는 호출자의 PATH에 있는 절대 경로 항목을 검색합니다. 자식 프로세스는 데몬 환경을 상속합니다. 필요에 따라 `--cd DIR` 또는 `--detach`를 사용하세요. 로컬 ACP는 `--socket` 전달을 사용할 수 없습니다. 적절한 프로젝트 권한이 있는 신뢰하는 에이전트만 실행하세요.

- Enter는 비어 있지 않은 최대 64 KiB의 텍스트 프롬프트 하나를 보냅니다. Shift+Enter는 줄바꿈을 삽입합니다. 한 번에 턴 하나만 실행할 수 있습니다. **중지**는 취소를 요청하고 남아 있는 승인 요청을 취소합니다. 에이전트가 턴을 종료할 때까지 기다리세요.
- **한 번만 허용** 또는 **거부**를 선택하기 전에 실시간 권한 요청 전체, 명령, 디렉터리를 확인하세요. 승인에는 모호하지 않은 일회용 옵션과 분명한 세부 정보가 필요합니다. 거부는 지원되는 경우 일회용 거부를 사용하고 그렇지 않으면 취소를 사용합니다. 에이전트에 이미 부여된 권한이 있을 수 있습니다. 로그를 재생해도 아무것도 승인할 수 없습니다.
- **F5**로 보기와 훅을 다시 구성합니다. `./gladterm attach ID`는 실행 중인 에이전트에 다시 연결할 수 있습니다. 비공개 도우미 소켓은 같은 사용자로 실행되는 프로세스를 신뢰합니다. 이벤트 파일에는 어시스턴트 출력, 도구 종류, ID, 상태, 오류, 명령 또는 경로처럼 각 호출을 요약한 짧은 줄 하나가 포함될 수 있습니다. [관리형 로그](../agents.md#long-conversations-and-search)는 턴 사이에 순환합니다. 턴 하나에서 저널 용량을 모두 소모했다면 다른 세션을 시작하기 전에 작업 내용을 확인하세요.
- [도우미 프로그램](../../src/bin/gladterm-acp/main.rs)은 프로토콜 줄을 8 MiB, 대기 중인 권한 요청을 16개로 제한합니다. 표시하는 데 44,000자가 넘는 요청은 승인할 수 없습니다. 시작 제한 시간은 90초입니다. 취소 요청의 확인이 12초 동안 오지 않으면 연결을 닫습니다. 계속하기 전에 프로젝트 상태를 확인하세요.
- 에이전트에서 지원하는 경우 `--resume ID`로 [저장된 대화](../agents.md#continuing-a-saved-acp-conversation)를 이어가세요. 대화형 ACP 로그인, 이미지, 모델 선택, 클라이언트 파일이나 터미널 요청은 이 구현의 범위에 포함되지 않습니다. [프로토콜 테스트](../../tests/test_acp.py) 및 [OpenCode 통합](../../tests/opencode_acp.py)을 참조하세요.
