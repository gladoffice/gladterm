# GladTerm 자동화

창, 터미널 및 에이전트를 제어하려면 [명령줄](cli.md)을, 키나 명령 팔레트에 할당할 동작에는 [창 동작](actions.md)을, 콘텐츠의 표시 방식을 바꾸려면 [플러그인](extensions/README.md)을 사용하세요. 창과 호스트의 서비스는 수명 주기가 서로 다릅니다. 창 영역을 재배치하는 동작에는 실행 중인 데스크톱 앱이 필요합니다. 분리된 PTY를 시작하는 명령은 그래픽 화면이 없는 호스트에서도 실행할 수 있습니다.

## 창 하나로 시작하기

GladTerm의 로컬 셸에서 다음 명령을 실행하세요. 소스 코드를 체크아웃했다면 빌드한 실행기의 절대 경로를 쓰거나 저장소 루트에서 `./gladterm`을 사용하세요.

```bash
pane=$(gladterm tab new --title Monitor --json -- top | jq .pane)
gladterm pane split right --pane "$pane"
gladterm pane split down --whole-tab --size 25% --pane "$pane"
gladterm window rename Monitoring
```

첫 번째 명령은 백그라운드의 새 탭에서 `top`을 시작합니다. 첫 번째 분할은 오른쪽에 셸을 열고, 두 번째 분할은 둘 아래에 셸을 엽니다. 창에 이름을 붙이면 데스크톱의 창 전환기에서 쉽게 찾을 수 있습니다. `gladterm window rename --reset`으로 자동 제목을 복원합니다. GladTerm 밖에서 실행할 때 여러 창이 열려 있다면 `gladterm window list`에 나온 번호와 함께 `--window N`을 추가하세요. 명령과 동작의 이름은 인터페이스 언어에 관계없이 동일합니다.

[Lua](cli.md#trusted-lua-scripts)는 반환된 창 영역 번호를 보관하고 다음 대상을 선택해 전체 레이아웃을 구성할 수 있습니다. 임시 로컬 창에서 [창 영역 3개를 만드는 예제](../examples/window.lua)를 실행해 보세요.

```bash
gladterm lua examples/window.lua "$PWD"
```

## 프로젝트 여러 개를 함께 열기

[project.lua](../examples/project.lua)에 실제로 존재하는 절대 경로의 디렉터리를 하나 이상 전달하세요. 저장소 루트에서 core와 desktop 프로젝트를 하나의 로컬 창에 열어 보세요.

```bash
./gladterm lua examples/project.lua "$PWD/control" "$PWD/native-ui"
```

각 디렉터리는 이름이 붙은 탭으로 열리며, 같은 크기의 창 영역 두 개에서 호스트의 셸이 실행됩니다. 포커스는 첫 번째 프로젝트의 왼쪽 창 영역으로 돌아갑니다. 처리 중인 명령을 마치려면 원래 탭으로 전환하세요. 스크립트는 경로를 문자 그대로 전달하며 셸에는 입력을 보내지 않습니다.

창이 여러 개라면 `lua` 뒤에 `--window ID`를 지정하세요. 스크립트가 종료될 때까지 창의 포커스를 새 탭에 유지하세요. 제목 및 분할 명령은 활성 창 영역에 적용됩니다. 폴더가 없거나 분할하기에 창 영역이 너무 작으면 다시 실행하기 전에 `./gladterm cli list`로 확인하세요. 이미 생성된 탭은 열린 채로 유지됩니다.

## 창 없이 세션 시작하기

데스크톱 앱과 별개로 세션을 만들려면 서비스 명령을 사용하세요. 다음 예제에서는 분리된 세션 두 개를 만듭니다. Ctrl+Shift+O로 세션을 열어 원하는 쪽에 연결할 수 있습니다.

```bash
gladterm open --workspace Web --cd "$PWD" --detach
gladterm open --workspace Web --cd "$PWD" --detach -- top
gladterm list --details
gladterm list --json
```

`gladterm terminal new --wait -- make test`는 별도 세션에서 프로그램 하나를 실행한 후 출력과 종료 코드를 인쇄합니다. 프로그램이 실패해도 명령 자체는 성공하므로, 스크립트에서는 `--json`을 사용해 `.finished.exit_code`를 읽어야 합니다. 입력 및 대기 방법은 [터미널](cli.md#terminals)을 참조하세요.

에이전트가 사용자의 응답을 필요로 할 때 처리하려면 [상태](cli.md#wait-for-a-status)를 기다리세요. 이 동작은 입력을 전송하지 않습니다. 여러 변경 사항을 계속 추적하려면 [`gladterm events`](cli.md#events)를 사용하세요.

```bash
if state=$(gladterm wait "$id" --until ready,approval --timeout 900); then
  notify-send "Session $id" "$state"
fi
```

`ready`는 [에이전트 화면에 나타난 내용](agents.md#status-of-agents-without-events)을 바탕으로 판정한 것일 수 있으며, 작업의 성공을 보장하지 않습니다. [MCP 서버](mcp.md)는 세션에 접근할 수 없으므로 이 기능도 제공하지 않습니다.

## 트리거 선택하기

| 트리거 | 코드가 실행되는 곳 | 용도 |
|---|---|---|
| 새 PTY | Lua 또는 실행 파일을 통한 [서비스 시작](startup.md) | 작업 디렉터리, 인수, 환경 설정입니다. 다시 연결할 때는 훅을 건너뜁니다. |
| 복원할 레이아웃 없이 `gladterm open` 또는 `gladterm`으로 여는 새 로컬 창 | 별도 실행기 프로세스의 [window.lua](cli.md) | 레이아웃을 한 번 생성합니다. 추가 탭, 연결, 복원, 관리형 채팅, 명시적으로 지정한 서비스에서는 이 훅을 건너뜁니다. |
| 탭, 창 영역, 포커스, 제목 및 크기 변경 | 전용 Lua 워커에서 [창 이벤트](#format-a-running-window-with-lua) | 활성 탭과 창 제목, 짧은 도구 모음 상태 문구의 형식을 설정합니다. |
| 사용자 입력 | [키보드 단축키 및 팔레트](actions.md) | 키를 할당하거나 명령을 검색합니다. 컨텍스트 검사는 여전히 적용됩니다. |
| 명시적 로컬 자동화 | [명령줄, Lua](cli.md) 또는 Rust 클라이언트 | 창을 배치하고 프로그램을 실행하며 터미널의 출력을 읽거나 입력을 보내며 에이전트와 파일을 다룹니다. |
| 창 또는 세션 변경 | JSON 줄 형식의 [`gladterm events`](cli.md#events) | 명령의 완료, 새로운 에이전트 상태, 창 영역의 닫힘 등에 자체 프로그램으로 대응합니다. |
| 채팅 및 도크 | [플러그인 API](extensions/README.md) | 문서를 렌더링하고 버튼 클릭을 처리하며 로컬 초안을 변환하거나 지원되는 채팅 이벤트를 필터링합니다. |
| MCP 클라이언트 | [로컬 표준 입출력](mcp.md) | 제한된 창 메타데이터를 나열합니다. 하나의 창 ID에서 정해진 레이아웃 동작 집합을 사용하도록 명시적으로 설정합니다. |

## Lua로 실행 중인 창의 표시 형식 지정하기

데스크톱에서 `~/.config/gladterm/window-events.lua`를 만드세요. 절대 경로의 설정 디렉터리를 지정했다면 `$XDG_CONFIG_HOME/gladterm`을 사용합니다. 단축키(**Ctrl+,**)를 누르고 **Ctrl+S**로 설정을 저장하거나 `gladterm plugin reload window-events`를 실행하면 세션을 닫지 않고 이 파일을 로드하거나 새로고침할 수 있습니다. 창마다 자체 Lua 상태가 있습니다. 예를 들어 [창 검색](guide/terminal.md#scroll-and-find)(**Ctrl+Alt+P**)과 CLI에는 원래 이름을 유지하면서 탭 전환 횟수를 셀 수 있습니다.

```lua
local switches = 0

function window(e)
  if e.kind == "tab-changed" then switches = switches + 1 end
  local prefix = e.focused and "● " or "○ "
  return {
    title = prefix .. (e.title or "GladTerm") .. " · " .. e.tab_title,
    tab_title = string.format("%d/%d", e.tab, e.tabs),
    status = string.format("Pane %d · %d switches", e.pane, switches),
  }
end
```

호출마다 테이블을 반환합니다. 모든 필드는 선택 사항입니다. 어떤 필드를 생략하면 평소 표시로 복원되고 `{}`를 반환하면 세 항목 모두 초기화됩니다. 라벨당 인쇄 가능한 문자 1~80개를 사용하세요. `title`은 데스크톱 창 관리자에 전달되며 읽기 전용 모드에서는 **관찰 중** 접미사를 유지합니다. `tab_title`은 활성 탭의 라벨을 변경합니다. `status`는 너비가 1,050 논리 픽셀 이상인 창의 탭 옆에 표시됩니다. 긴 라벨은 잘릴 수 있습니다.

콜백은 현재 값이 담긴 새 테이블을 받습니다. 항상 이 값을 기준으로 라벨을 만드세요. 연달아 빠르게 변경하면 갱신 한 번으로 합쳐질 수 있습니다.

| 필드 | 의미 |
|---|---|
| `kind` | 첫 로컬 창 영역의 경우 `window-opened`, 설정 저장 후에는 `window-config-reloaded`입니다. 이후 이벤트는 `tab-changed`, `pane-changed`, `window-focus-changed`, `access-changed`, `window-resized`, `layout-changed` 또는 `title-changed`입니다. |
| `pane`, `session`, `tab` | 활성 창 영역 ID, 서비스 세션 번호, 1부터 시작하는 탭 위치입니다. 분할 영역을 전환하면 탭은 그대로인데 창 영역이 달라질 수 있습니다. |
| `tabs`, `panes` | 비활성 탭과 그 안의 창 영역을 포함한 창 내 개수입니다. |
| `title`, `tab_title` | 원래 사용자 지정 창 이름 또는 `nil`, 그리고 활성 탭의 원래 라벨입니다. 반환된 라벨은 이 값을 바꾸지 않습니다. |
| `focused`, `watching` | 활성 데스크톱 창 여부 및 읽기 전용 접근 여부입니다. |
| `width`, `height` | 논리 픽셀 단위의 창 크기입니다. |

로컬 데스크톱 앱은 실행 시, 설정 저장 시 및 `gladterm plugin reload window-events` 실행 시 이 파일을 확인합니다. 새로고침하면 Lua 상태가 다시 만들어집니다. 중지하려면 파일을 제거하고 설정을 저장하세요. `--socket` 또는 `GLADTERM_NO_STARTUP=1`로 시작한 경우 스크립트를 건너뜁니다. 대화 상자와 SSH 창 영역은 일반 제목을 사용합니다. 핸들러는 터미널 출력이나 키 입력을 받지 않으며 명령도 실행하지 못합니다. 동작을 실행하려면 [레이아웃 스크립트](cli.md)를 사용하세요.

신뢰할 수 있는 스크립트만 사용하세요. 활성화된 워커는 변경이 없을 때 대기하며, 채팅 훅과 같은 [제한된 Lua 환경](../shared/lua_script.rs)에서 실행됩니다. 소스 크기는 256 KiB, Lua 메모리는 8 MiB로 제한되고 명령 1,000개마다 실행 검사가 이루어집니다. 훅은 네이티브 함수를 중단할 수 없습니다. 스크립트 오류가 발생하면 워커를 멈추고 기본 라벨을 복원합니다. 파일을 고친 후 설정을 저장해 다시 시도하세요.

## Rust API

[제어 크레이트](../control/src/lib.rs)는 동작 ID, 그룹, 라벨, 설명 및 기본값을 정의합니다. 팔레트, 단축키 편집기, CLI, Lua, MCP 동작 검사 및 생성된 [참조 문서](actions.md)는 이 카탈로그를 공유합니다. 빌드된 실행기에서 `./gladterm actions --markdown > docs/actions.md`로 참조 문서를 다시 생성할 수 있습니다. [요청 타입 및 클라이언트](../control/src/client.rs)는 인수를 받는 작업도 지원합니다. 이 크레이트는 로컬 전용이며 공개하지 않았습니다. 같은 상위 디렉터리에 있는 Cargo 프로젝트에서 `[dependencies]` 아래에 `gladterm-control = { path = "../gladterm/control" }`을 추가할 수 있습니다.

```rust
use gladterm_control::{Action, Client, Request};

fn main() -> std::io::Result<()> {
    let window = Client::connect(None)?;
    let pane = window.call(Request::Spawn { cwd: None, argv: vec![] })?;
    println!("Opened pane {}", pane["pane"]);
    window.call(Request::Perform { action: Action::Rename })?;
    Ok(())
}
```

각 요청은 [창 핸들러](../native-ui/src/tabs/control.rs)로 연결되는 짧은 수명의 Unix 연결을 사용합니다. 핸들러는 데스크톱 스레드에서 변경 사항을 적용합니다. 탭을 만들거나 분할할 때는 창 영역이 연결될 때까지 기다립니다. 붙여넣기는 호스트의 결정을 기다립니다. 대화 상자 동작은 호출되면 즉시 반환하므로 사람이 마무리해야 할 수도 있습니다. 시작한 프로그램이 바로 종료될 수도 있습니다. 연결이 끊기거나 시간 제한을 넘으면 결과를 알 수 없을 수 있습니다. 또 다른 명령을 내리기 전에 창을 확인하세요.

## 식별 정보와 신뢰

- PTY 상태는 서비스가 관리합니다. 인스턴스 식별자를 세션 번호와 함께 사용하세요. 창은 창 영역 번호와 1부터 시작하는 탭 위치를 관리합니다. 순서를 재배치하면 위치가 바뀝니다.
- 우선순위는 명시적으로 지정한 창 ID, 창 스크립트의 `GLADTERM_WINDOW`, 호출한 PTY의 `GLADTERM_SESSION`을 제어하는 창 순입니다. 이러한 단서가 없을 때 로컬 창이 하나뿐이면 그 창을 선택할 수 있습니다. 여러 개라면 하나를 지정하세요. 스크립트가 실행되는 동안 클라이언트는 소켓의 inode를 고정합니다.
- 로컬 데스크톱 앱은 사용자의 비공개 런타임 디렉터리 아래에 엔드포인트를 공개합니다. 같은 사용자 계정으로 실행되는 프로세스는 이 API에 접근할 수 있습니다. CLI 호출자, 프로세스에 접근할 수 있는 로컬 플러그인, 레이아웃 스크립트는 신뢰할 수 있는 코드로 간주하세요. 인식된 에이전트의 명령에는 [에이전트의 권한](cli.md#permissions-of-agents)이 필요하지만, 이는 보안 경계가 아닙니다. MCP 프로세스는 더 제한된 작업 집합을 제공합니다. 이 제한은 MCP를 통한 호출에만 적용됩니다.
- `--socket`을 명시해 실행한 창은 창 자동화를 건너뜁니다. `gladterm cli`와 기존 Lua 호출은 메타데이터 및 그리드 읽기에서 SSH 창 영역을 제외합니다. 다음 탭으로 이동하는 것과 같은 상대적 동작을 사용할 때는 모든 창 영역이 로컬인 창을 사용하거나 로컬 창 영역을 명시적으로 선택하세요. 원격 서비스는 [원격 작업 절차](remote.md)에 따라 조작하세요.
- 화면 읽기는 터미널 텍스트를 반환하며 여기에는 민감한 데이터가 포함될 수 있습니다. 숨겨진 창 영역에서 `gladterm cli get-text`의 결과는 최신 내용보다 늦을 수 있지만 `gladterm terminal read`는 그렇지 않습니다. 어떤 명령도 클립보드를 붙여넣지 않습니다. `gladterm cli send-text`에는 활성 로컬 터미널이 필요하며 제어 문자, 입력기 조합 및 검토 상태의 입력을 거부합니다. 표시 가능한 키 하나만 입력해도 TUI의 질문에 답할 수 있습니다. 화면 텍스트, 재생 또는 알림을 근거로 작업을 승인하지 마세요.

## 현재 제한 사항

레이아웃 스크립트는 종료할 때까지 실행됩니다. 지속적으로 실행되는 창 콜백은 라벨만 반환할 수 있습니다. 에이전트의 승인 요청에 답하는 명령은 없습니다. `gladterm agent draft`는 채팅의 메시지 입력란을 채우며 [절대 전송하지 않습니다](cli.md#agents). `gladterm editor save-as`는 이름 없는 문서나 편집한 그림으로 파일을 만듭니다. 그 밖의 파일 생성 및 경로 복사는 셸에서 처리합니다. 여러 요청을 연속 실행하는 도중 사용자 입력이 끼어들 수 있습니다. 이전 선택을 대상으로 작업하기 전에 식별자를 갱신하세요. 개별 대응 관계 및 미지원 항목은 [WezTerm 이식 가이드](wezterm.md)를 참고하세요.

[창 통합 테스트](../native-ui/tests/automation.py)는 실제 CLI, Lua, 표준 입출력 MCP 및 두 데스크톱 창을 사용해 검증합니다. Linux에서 빌드한 체크아웃에서 `native-ui/tests/run.sh native-ui/tests/automation.py`로 실행하세요. 포커스 변경, 실시간 라벨, 다시 로드하기 및 반복 실행되는 스크립트에서 복구하는 동작은 `native-ui/tests/run.sh native-ui/tests/window_events.py`로 검증합니다.
