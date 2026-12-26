# GladTerm MCP 서버

MCP 클라이언트를 사용해 로컬 GladTerm 창을 살펴보세요. 신뢰하는 클라이언트가 창 **하나** 안에서 기존 창 영역의 포커스를 변경하고 배치를 재구성하도록 할 수도 있습니다. GladTerm을 실행하는 사용자 계정으로 데스크톱 호스트에서 서버를 시작하세요. 표준 입력과 표준 출력으로 통신하며 네트워크 포트를 열지 않습니다.

레이아웃 동작에는 로컬 전용 창이 필요합니다. SSH와 로컬 세션이 섞인 창에서는 로컬 창 영역 ID를 명시적으로 지정하세요.

## 클라이언트 연결하기

클라이언트가 `mcpServers`를 사용한다면 그 설정에 이 항목을 추가하세요. 클라이언트가 PATH에서 실행 파일을 찾을 수 없으면 `gladterm`을 실행 파일의 절대 경로로 바꾸세요.

```json
{
  "mcpServers": {
    "gladterm": { "command": "gladterm", "args": ["mcp"] }
  }
}
```

클라이언트에 창 목록과 각 창의 활성 창 영역을 표시해 달라고 요청하세요. 기본 설정은 읽기 전용 도구 하나를 제공합니다. 소스 코드 체크아웃에서 결과를 직접 확인하려면 GladTerm 창을 열고 다른 터미널에서 다음 명령을 실행하세요.

```sh
./gladterm mcp <<'MCP'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"check","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"gladterm_list_windows","arguments":{}}}
MCP
```

응답 3의 `result.structuredContent.windows`를 읽으세요. 각 `window`는 로컬 작업 공간을 가리키는 숫자 ID입니다. 같은 프로세스의 서로 다른 두 작업 공간은 ID가 다릅니다. `panes`의 각 항목에는 창 내부에서 유효한 `pane` ID, 1부터 시작하는 현재 `tab` 위치(탭 밖이면 `null`), `active`, `watching`, `rows`, `cols`가 표시됩니다. `content`만 표시하는 클라이언트에서도 같은 JSON을 텍스트로 사용할 수 있습니다. 창과 창 영역 ID는 임시 값으로 취급하세요. 탭을 재배치한 뒤 목록을 새로 고치세요.

## 레이아웃 접근 권한 부여하기

`12345`를 현재 창 ID로 바꾸고 클라이언트에서 MCP 서버를 다시 시작하세요.

| 서버 인자 | 접근 권한 |
| --- | --- |
| `["mcp"]` | 모든 로컬 창의 메타데이터 읽기 |
| `["mcp","--window","12345"]` | 이 창의 메타데이터만 읽기 |
| `["mcp","--window","12345","--layout"]` | 이 창의 메타데이터 읽기 및 이 창의 레이아웃만 변경 |

클라이언트는 도구 호출에서 권한 범위를 바꿀 수 없습니다. 창을 다시 연 뒤 현재 ID를 찾으세요. 프로세스 종료 후 같은 번호가 재사용될 수 있습니다. **포커스를 바꾸면 다음 키 입력이 전달될 위치가 변경됩니다.** 사람이 같은 창에 입력할 예정이라면 클라이언트 측 확인 기능을 켜세요. 레이아웃을 변경하면 실행 중인 TUI의 크기가 바뀔 수 있습니다.

| 도구 | 인자 예시 | 효과 |
| --- | --- | --- |
| `gladterm_list_windows` | `{}` | 위의 메타데이터 반환 |
| `gladterm_activate_pane` | `{"pane":3}` | 목록에 있는 창 영역에 포커스 |
| `gladterm_activate_tab` | `{"tab":2}` | 두 번째 탭 선택 |
| `gladterm_layout` | `{"action":"pane.balance"}` | 활성 탭의 분할 크기를 균등하게 복원 |

`--layout` 없이는 첫 번째 도구만 사용할 수 있습니다. 레이아웃 도구는 다음 목록 중 동작 하나를 받습니다.

| 목적 | 동작 |
| --- | --- |
| 탭 전환 | `tab.next`, `tab.previous`, `tab.last` |
| 탭 순서 바꾸기 | `tab.move_left`, `tab.move_right` |
| 창 영역 포커스 | `pane.next`, `pane.left`, `pane.right`, `pane.up`, `pane.down` |
| 창 영역 크기 조절 | `pane.widen`, `pane.narrow`, `pane.taller`, `pane.shorter`, `pane.zoom`, `pane.balance` |
| 창 영역 재배치 | `pane.rotate`, `pane.to_tab`(기존 창 영역을 독립된 탭으로 이동) |

제목, 터미널 텍스트, 서비스 인스턴스 ID, 세션 ID, 클립보드 내용을 공개하는 도구는 없습니다. PTY 시작, 셸 명령 실행, 입력 전송, 프롬프트 승인도 어느 도구에서든 할 수 없습니다. 이러한 제한은 이 MCP 서버에 적용됩니다. 셸에서 명령을 실행할 수 있는 에이전트는 대신 [명령줄](cli.md)을 사용할 수 있습니다. 이때 [에이전트 권한](cli.md#permissions-of-agents)이 적용됩니다. 이 서버를 시작하는 에이전트에도 해당 권한이 적용됩니다.

## 프로토콜과 문제 해결

- [stdio 전송 방식](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/stdio)은 한 줄마다 UTF-8 JSON-RPC 2.0 메시지 하나를 받으며 줄바꿈을 포함해 최대 1 MiB까지 허용합니다. 한도를 넘긴 줄은 다음 줄바꿈까지 버립니다. 서버를 중지하려면 stdin을 닫으세요. 호출은 순차적으로 실행합니다. 알림에는 응답이 없으며 알림에서 동작을 실행할 수 없습니다. 취소해도 이미 창으로 보낸 동작을 되돌릴 수 없습니다.
- [요청별 클라이언트](https://modelcontextprotocol.io/specification/2026-07-28/basic/index)는 [server/discover](https://modelcontextprotocol.io/specification/2026-07-28/server/discover), `ping`, `tools/list`, `tools/call`을 사용할 수 있습니다. 모든 요청의 `params._meta`에 `"io.modelcontextprotocol/protocolVersion":"2026-07-28"`와 `"io.modelcontextprotocol/clientCapabilities":{}`를 넣으세요. 지원하지 않는 버전은 `-32022`를 반환합니다.
- [초기 협상 방식의 클라이언트](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle)는 `initialize`로 `2025-11-25`, `2025-06-18`, `2025-03-26` 중 버전을 협상하고 예제처럼 `notifications/initialized`를 보낼 수 있습니다.
- 알 수 없는 도구 오류(`-32602`)의 경우 `tools/list`와 실행 플래그를 확인하세요. `result.isError: true`라면 도구 스키마와 인자가 일치하는지 확인하고 창을 다시 살펴보세요. 일부 동작에는 창 영역이나 탭이 여러 개 필요합니다. 특히 전환이나 순환 배치처럼 상태를 바꾸는 동작을 실패했을 때 무작정 재시도하지 마세요.
