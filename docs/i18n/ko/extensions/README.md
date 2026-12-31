# GladTerm 확장하기

먼저 프로그램에서 제공하는 데이터를 살펴보세요. 일반 PTY는 GladTerm에 터미널 상태와 렌더링된 셀을 제공합니다. 구조화된 이벤트도 발행하는 프로그램은 메시지 경계, 도구 ID, 완료 신호를 제공할 수 있습니다. 실시간 프로토콜 연결은 양방향으로 요청을 전달할 수 있습니다. 아래 각 확장 기능의 수명 주기와 권한 범위는 서로 다릅니다.

| 목적 | 진입점 | 실행 위치 |
|---|---|---|
| 모든 새 PTY의 환경, 명령, 작업 디렉터리 설정 | [전역 시작 설정](startup.md#global-startup), `startup.lua` 또는 실행 파일 | 서비스 호스트, 새 PTY마다 한 번 |
| 터미널 옆에 체크리스트 또는 코드 조각 표시 | [도크 뷰](#dock-views), `views/NAME.lua` | 데스크톱 애플리케이션, 뷰가 열려 있는 동안 |
| 에이전트를 따라 움직이는 캐릭터, 배지 또는 패널을 그리거나 창의 일부를 바꾸기 | [폴더 플러그인](../worker.md#plugins-in-folders-experimental), `plugins/ID/`, 실험적 | 데스크톱, 표시 위치 중 하나가 보이는 동안 |
| 별도의 편집기를 사용하여 구조화된 메시지, 도구, 상태 표시 | [관리형 채팅 또는 `NAME.chat.lua`](chat.md) | 로컬 실행기 및 데스크톱 애플리케이션 |
| 보낼 프롬프트 검토 또는 어시스턴트 Markdown 변환 | [채팅 훅](chat.md#chat-hooks), `chat-hooks/*.lua` | 데스크톱 애플리케이션, 열려 있는 각 채팅 |
| 프로토콜을 지원하는 에이전트에 직접 연결 | [실시간 ACP](chat.md#live-acp) | 로컬 ACP 호스트 및 에이전트 프로세스 |

저장소의 명령을 사용하려면 [서비스와 네이티브 클라이언트를 빌드](../../native-ui/README.md)한 상태에서 저장소 루트에서 실행하세요. 필요한 경우 `./gladterm serve`로 해당 버전의 서비스를 시작하세요. 실행 중인 세션이 있는 서비스는 재시작하지 마세요. [실험을 격리하려면](startup.md#try-global-startup-in-isolation) 별도의 소켓을 사용하세요.

## 설치 및 복구

**설정 루트**는 `XDG_CONFIG_HOME`이 절대 경로일 경우 `$XDG_CONFIG_HOME/gladterm`, 그렇지 않으면 `$HOME/.config/gladterm`을 말하며, Windows의 경우 `%APPDATA%\gladterm`입니다. 데스크톱 애플리케이션과 서비스 프로세스에서 서로 다른 환경과 홈 디렉터리를 사용할 수 있습니다. 데스크톱 애플리케이션은 설정 루트의 `plugins/`를 사용합니다. 파일 이름은 ASCII 글자나 숫자로 시작하며 ASCII 글자, 숫자, 마침표, 밑줄, 하이픈으로 구성하세요. 디렉터리를 비공개로 유지하고 신뢰할 수 있는 출처의 일반 파일만 설치하세요.

```sh
./gladterm plugin install plugins/length.chat.lua
./gladterm plugin list
```

`./gladterm run length`를 실행하여 설치된 채팅 어댑터를 시작하세요. 제거하려면 `./gladterm plugin remove length.chat.lua`를 실행하세요. 훅, 도크 뷰 및 시작 스크립트에는 각자 디렉터리가 있습니다.

## 도크 뷰

뷰는 탭을 전환해도 자체 상태가 유지되는 로컬의 스크롤 가능한 열입니다. [코드 조각 예제](../../plugins/views/snippets.lua)를 시험해 보려면 현재 셸에서 데스크톱 애플리케이션 설정 경로를 지정하세요.

```sh
case "$XDG_CONFIG_HOME" in
  /*) config="$XDG_CONFIG_HOME/gladterm" ;;
  *)  config="$HOME/.config/gladterm" ;;
esac
mkdir -p "$config/views"
cp -i plugins/views/snippets.lua "$config/views/"
```

**Ctrl+Shift+P**를 눌러 **snippets**를 검색한 후 **Enter**를 누르고 **Show Rust checks**를 클릭한 다음 원하는 행의 **복사**를 클릭하세요. 안전한 곳에 붙여 넣어 내용을 확인하세요. 해당 컨트롤은 화면에 표시된 텍스트만 복사합니다. 직접 뷰를 만들려면 아래 스크립트를 `$config/views/review.lua`로 저장하고 명령 팔레트에서 **review**를 검색하세요.

```lua
local done = false
function view(event)
    if event.id == "check" then done = not done end
    return {
        {kind = "heading", text = "Before commit"},
        {kind = "text", text = event.root},
        {kind = "copy", text = "git diff --cached --check"},
        {kind = "button", id = "check", text = done and "Undo" or "Mark checked"},
    }
end
```

`view`는 `kind = "open"`을 한 번 받고, 버튼을 누른 경우에는 `id`와 함께 `kind = "click"`을 받습니다. 호출할 때마다 전체 레이아웃을 순서대로 반환해야 합니다. `event.root`는 원격 탭에서도 데스크톱 애플리케이션의 프로젝트 경로를 나타냅니다. 복사 작업은 호스트 안에서만 이루어집니다. 여기서 Lua는 화면, 키보드, 클립보드 읽기 또는 명령에 접근할 수 없습니다.

뷰의 제목 표시줄을 창 영역의 가장자리로 드래그하여 분할하거나, 중앙으로 드래그하여 대상 창 영역과 같은 위치에 탭 형태로 배치하세요. 뷰를 이동해도 Lua 상태가 유지됩니다. 저장된 창을 다시 열어도 사용자 지정 뷰가 시작되지는 않습니다.

위에 나온 네 종류의 행을 1–64개 반환하세요. `text`에는 최대 1,024자의 비어 있지 않은 표시 가능한 한 줄을 사용하세요. 각 버튼에는 1–32개의 ASCII 글자, 숫자, 밑줄 또는 하이픈으로 이루어진 고유한 ID를 지정하세요. 뷰를 탐색할 때는 일반 파일만 목록에 표시됩니다. 뷰를 선택하면 해당 작업 스레드가 시작됩니다. **다시 불러오기**는 상태를 초기화하고 수정한 파일로 다시 시도합니다. 뷰를 닫아 해제한 후 설치된 복사본을 삭제하면 제거됩니다. [호스트 코드](../../native-ui/src/dock_plugin.rs) 및 [상호작용 테스트](../../native-ui/tests/dock_plugin.py)를 참조하세요.

## Lua 환경과 신뢰

[제한된 스크립트 호스트](../../shared/lua_script.rs)는 도크, 훅 및 어댑터용 Lua를 실행합니다. 최대 256 KiB의 UTF-8 Lua 5.4 소스 코드를 허용합니다. 각 상태의 Lua 힙 크기는 8 MiB입니다. 로딩 및 각 호출에는 약 200만 VM 명령어 또는 100 ms의 프로세서 시간이 할당되며 1,000개 명령어마다 이를 확인합니다. 콜백은 짧게 유지하세요. 훅은 실행 중인 C 함수를 중단할 수 없습니다. 호스트의 메모리 할당은 Lua 힙 바깥에서 이루어집니다. 프로세스 내부에서 장애가 발생하면 데스크톱 애플리케이션에도 영향을 줄 수 있습니다.

사용 가능한 전역 항목은 `assert`, `error`, `ipairs`, `next`, `pairs`, `select`, `tonumber`, `tostring`, `type`, `math`, `utf8` 및 일부 기능만 제공하는 `string`과 `table`입니다. `string.find`는 바이트를 그대로 검색합니다. `string.match`, `gmatch`, `gsub`, `dump`, `table.move`, `pcall`, `xpcall`, 코루틴, 모듈 로딩, 사용자 메타테이블 설정, 파일·프로세스·네트워크 API는 제공되지 않습니다.

**모든 실행기를 검토하세요.** 기능이 제한된 `launch` 함수도 사용자의 권한을 가진 임의의 프로그램을 선택하여 실행할 수 있습니다. 전역 시작용 Lua에는 시스템 접근이 가능한 별도의 환경이 있습니다. 터미널 텍스트, 원격 입력 및 이벤트 파일은 신뢰할 수 없는 데이터로 취급하세요. 표시 필터로는 PTY, 원본 로그 또는 클립보드에서 비밀 정보를 지울 수 없습니다. 인증 정보, 비공개 경로, 프롬프트 내용은 테스트 픽스처와 로그에 포함하지 마세요.
