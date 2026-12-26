# 프로그램에 GladTerm 채팅 추가하기

`NAME.chat.lua` 파일을 설치하면 내장된 대화 목록, Markdown 렌더링, 도구 카드, 초안, 인용, 기록 및 [채팅 훅](worker.md#add-lua-hooks-to-built-in-chat)을 사용할 수 있습니다. GPUI를 다시 빌드하지 않아도 되며 프로그램은 원래 PTY에서 계속 실행됩니다. **F6**을 눌러 채팅과 터미널 사이를 전환하세요.

| 현재 사용할 수 있는 것 또는 필요한 기능 | 시작 방법 |
|---|---|
| 화면에 표시된 텍스트뿐인 경우 | 프로그램에서 신뢰할 수 있는 [이벤트 소스](#minimal-interface)를 제공할 때까지 터미널을 사용합니다. |
| 세션마다 별도의 이벤트 소스와 미리 만들어진 대화 보기 | 아래와 같이 `NAME.chat.lua`를 사용합니다. |
| 기존 채팅에서 프롬프트나 응답 변경 | [전송 및 표시 훅](worker.md#add-lua-hooks-to-built-in-chat)을 사용합니다. |

프로그램에 정상 작동하는 ACP v1 서버가 이미 있다면 Lua 어댑터 없이 [양방향 ACP 세션을 시작](agents.md#two-way-acp)할 수 있습니다. 아래의 `source = "acp"` 옵션은 기존 파일에서 알림을 읽기만 합니다.

## 모델 없이 채팅 사용해 보기

[length.chat.lua](../plugins/length.chat.lua)를 검토한 뒤 저장소 루트에서 다음 명령을 실행하세요.

```bash
./gladterm plugin install plugins/length.chat.lua
./gladterm run length
```

입력란에 `hello`를 입력하고 **Enter**를 누르세요. 예제는 Bash Readline을 사용해 한 줄을 읽고 문자 수를 셉니다. 응답에 **5**가 굵은 글씨로 표시됩니다. **F6**을 누르고 터미널에 몇 글자 입력한 다음 **F6**을 다시 누르세요. 터미널로 돌아가 해당 줄을 지울 때까지 채팅에서 전송이 일시 중지됩니다. 예제는 입력을 명령으로 실행하지 않습니다.

로컬 창에서 **Ctrl+Shift+X**를 누른 뒤 `length.chat.lua`를 선택하고 **채팅 탭 열기**를 클릭해도 됩니다. 키보드로 조작하려면 방향키로 이동하고 **Space**로 선택한 뒤 **Enter**로 실행하세요. 새 탭에 자체 PTY가 생성됩니다. 원래 탭의 프로세스와 초안은 유지됩니다. `--socket`으로 연 창에는 로컬 실행 옵션이 표시되지 않습니다.

[OpenCode 2 예제](../plugins/opencode/README.md)는 원래 TUI와 서버 플러그인을 연동합니다. 제공되는 이벤트는 애플리케이션마다 다릅니다. 이 예제에서는 OpenCode가 대응하는 JavaScript 파일을 직접 로드합니다. [OpenCode는 채팅을 기본 지원](agents.md#opencode-in-chat)하므로 일상적으로 사용할 때는 이 플러그인이 필요하지 않습니다.

## 최소 인터페이스

이 예제에서는 프로그램이 `--events FILE`을 받아 해당 파일에 UTF-8 JSONL 레코드를 추가한다고 가정합니다. 사용 중인 CLI에 맞게 인수와 이벤트 매핑을 조정하세요. 프로그램에 이벤트 인터페이스가 없다면 신뢰할 수 있는 다른 공개 데이터 소스를 찾으세요.

```lua
chat = { title = "My Agent", program = "my-agent" }

function launch(ctx)
    return { argv = { "my-agent", "--events", ctx.events } }
end

function handle(row)
    if row.kind == "answer" then
        return { session = row.session, type = "message",
                 id = row.id, text = row.body }
    end
    return { type = "skip" }
end
```

- `NAME`은 `.chat.lua`를 제외한 파일 이름입니다. ASCII 영문자 또는 숫자로 시작하는 고유한 이름을 사용하세요.
- `launch(ctx)`는 새 PTY에서 한 번 실행됩니다. `ctx.cwd`, `ctx.args`, `ctx.events`, `ctx.plugin_dir`를 읽을 수 있습니다. 비어 있지 않은 인수 배열 `argv`를 반환하고, 선택적으로 환경 변수 이름과 문자열 값의 테이블 `env`도 반환할 수 있습니다. 실행기는 인수 배열을 사용해 프로그램을 직접 실행합니다. **사용자의 권한으로 명령을 실행할 수 있습니다. 신뢰할 수 있는 코드만 설치하세요.**
- `handle(row)`는 별도 워커 스레드에서 실행됩니다. 소스 레코드마다 이벤트 하나 또는 `{type="skip"}`를 반환하세요. 관련이 없다고 확실히 아는 레코드만 건너뛰세요. 화면에 표시된 텍스트를 바탕으로 승인이나 대기 상태를 추정하지 마세요. 어댑터가 전송을 제어하는데 알 수 없는 상태가 나타난다면 `busy` 이벤트를 반환하거나 `error("…")`를 호출하세요.
- **F5**는 설치된 복사본을 다시 로드하고 새 Lua 상태를 만든 다음 파일을 첫 줄부터 다시 재생합니다. 기록 및 실시간 업데이트에 동일한 결정적 매핑을 사용하세요. 터미널로 전환하면 워커 스레드가 해제됩니다. 실행 명령이나 프로그램의 이벤트 감시기를 변경한 후에는 새 세션을 시작하세요.
- GladTerm은 `${XDG_CONFIG_HOME:-$HOME/.config}/gladterm/plugins`에 플러그인을 설치합니다. 로컬 복사본을 제거하려면 `gladterm plugin remove NAME.chat.lua`를 실행하세요. 열려 있는 보기는 보기를 전환하거나 새로고침할 때 이를 해제합니다. **일반 셸에서 프로그램 이름으로 실행하면 이벤트 소스가 설정되지 않습니다.**

## 이벤트

중첩되지 않은 테이블을 반환하세요. `skip`을 제외한 모든 레코드의 `session`과 `type`에는 비어 있지 않은 문자열이 필요합니다. 이벤트 파일 하나에 세션 하나만 기록하도록 제한하세요. ID도 비어 있지 않은 문자열이어야 합니다. Rust 프로그램은 [`Record` 및 `Event`](../native-ui/plugin-api/src/harness.rs)를 직렬화하고 Lua의 `function handle(row) return row end`를 통해 각 행을 전달할 수 있습니다.

| `type` | 기타 필드 | 효과 |
|---|---|---|
| `submitted` | 선택 사항 `text` | 프로그램이 사용자 입력 한 건을 받았음을 확인합니다. 기본적으로 수신 표시만 기록합니다. GladTerm은 이 탭에서 전송한 텍스트를 채워 넣습니다. |
| `message.delta` | `id`, `text` | 이 ID의 메시지에 텍스트를 추가합니다. |
| `message.end` | `id` | 스트리밍 메시지를 완료하고 그동안 누적된 텍스트를 유지합니다. |
| `message` | `id`, `text` | 완성된 메시지 전체를 새로 제공하거나 이전의 증분 데이터를 대체합니다. 스트림을 마치려면 `message` 또는 `message.end` 중 하나를 사용하세요. |
| `tool` | `id`, `name`, `phase` | 동일한 도구 호출을 기존 위치에서 갱신합니다. 유효한 단계는 `pending`, `in_progress`, `completed`, `failed`입니다. |
| `permission`, `resolved` | `id` | 권한 요청을 열거나 해결합니다. GladTerm은 여러 동시 요청을 ID로 추적합니다. |
| `idle`, `busy`, `failed`, `interrupted` | 없음 | 프로그램 상태를 갱신합니다. 전송하려면 명시적 `idle` 이벤트가 있어야 하고 보류 중인 권한 요청은 없어야 합니다. |

기본적으로 도구 인수, 인증 정보, 추론 내용 및 사용자가 입력한 원문이 이벤트 파일에 포함되지 않도록 하세요. 원시 로그는 Lua에서 처리하기 전에 평문으로 존재합니다. 세션을 닫으면 서비스가 임시 디렉터리를 제거합니다.

Lua 어댑터의 각 소스 로그는 최대 1 MiB까지 저장할 수 있습니다. 개별 Lua 반환 테이블은 최대 256 KiB, 매핑된 데이터의 총량은 최대 4 MiB입니다. 한도에 도달했다면 터미널에서 계속 사용하세요. 개별 Lua 호출의 제한은 [워커 문서](worker.md#add-lua-hooks-to-built-in-chat)를 참조하세요. 워커는 새 레코드를 처리하기 전에 배치에서 남은 시간을 확인합니다. 최초 재생에는 1초, 실시간 갱신에는 배치당 350 ms가 주어집니다.

## 입력 옵션

1. **초안만 사용.** `title` 및 `program`만 설정합니다. **Enter**는 줄바꿈을 삽입합니다. 초안을 복사하고 **F6**을 눌러 원래 프롬프트를 확인한 후 붙여넣으세요. 채팅을 보거나 보기를 전환해도 PTY 입력에는 영향을 주지 않습니다.
2. **고정된 한 줄 프롬프트.** `chat.prompt`를 추가합니다. 예를 들어 `"Text> "`입니다. 한 번에 한 줄씩 읽고 브래킷 붙여넣기를 활성화하며 고정된 프롬프트를 사용하는 프로그램에만 적용하세요. 프롬프트는 표시 가능한 ASCII 문자 1~128바이트여야 합니다. 뒤에 붙는 공백을 모두 포함하세요. 입력을 받을 때마다 `submitted`를, 작업이 끝나면 `idle`을 발행합니다. 확인 응답이 없으면 GladTerm은 초안을 유지하고 재시도하지 않습니다. 다시 보내기 전에 터미널을 확인하세요.
3. **내장 이벤트 형식.** `chat`에서 `source = "acp"`를 설정해 한 세션의 ACP `session/update` 알림을 읽습니다. 초안은 복사만 가능하며 양방향 ACP 연결을 열지 않습니다. `source = "claude"` 또는 `source = "codex"`의 경우 프로그램 이름이 소스와 일치해야 하며 파일은 GladTerm의 [Claude](../src/bin/gladterm-claude.rs) 또는 [Codex](../src/bin/gladterm-codex/events.rs) 감시기 형식을 따라야 합니다. 세 형식 모두 `prompt`를 생략하세요. 어느 것도 `handle`을 요구하지 않습니다. 다만 실행기가 이벤트 소스를 제공하고 CLI가 관련 프로토콜을 지원해야 합니다.

제어 권한이 있는 로컬 탭에서는 채팅이 자동으로 열릴 수 있습니다. Lua 어댑터는 애플리케이션이 브래킷 붙여넣기를 활성화하면 전환을 한 번 시도합니다. 계속 터미널 보기가 표시된다면 **F6**을 누르세요. 채팅이 비어 있다면 **F6**으로 로그인 질문, 신뢰 요청 또는 CLI 오류가 있는지 확인하세요. 직접 전송을 요청할 수 있는 것은 GladTerm이 자동으로 연결한 설치된 채팅 어댑터뿐입니다. 로그를 수동으로 연결해도 프로그램에 입력을 보낼 권한은 부여되지 않습니다.

고정 프롬프트의 경우 GladTerm은 포그라운드 프로그램, 활성 창, 편집 및 입력기 상태, 원래 그리드의 빈 프롬프트 줄과 커서 위치, 아래쪽의 빈 줄, 이벤트 파일과 화면의 리비전을 검사합니다. 전체 화면 모드, 마우스 캡처, 줄바꿈 또는 알 수 없는 프로그램이 있으면 전송이 일시 중지됩니다. 전송 훅이 텍스트를 변경했다면 다시 검토하고 확인하세요. GladTerm은 브래킷 붙여넣기와 **Enter**를 하나의 검증된 쓰기 작업으로 합칩니다.

이 검사로는 프로그램이 화면과 이벤트 스트림 모두에서 숨긴 상태를 검출할 수 없습니다. PTY에 대한 쓰기와 로그 갱신은 각각 따로 발생할 수도 있습니다. 숨겨진 초안, 일반 프롬프트처럼 보이는 승인 대화 상자 또는 여러 입력 모드를 갖는 프로그램에서는 일반적인 프롬프트 매칭을 피하세요. 복잡한 TUI를 위한 새로운 커서 및 스타일 검출기를 구현하려면 여전히 Rust가 필요합니다.

## 오프라인 재생

```bash
file=$(mktemp)
printf '%s\n' '{"event":"input"}' '{"event":"length","n":1,"size":5}' '{"event":"ready"}' > "$file"
./gladterm plugin replay length "$file"
rm "$file"
```

명령은 설치된 채팅 플러그인과 현재 표시 훅을 읽고 상태, 단락, 그룹을 JSON으로 출력합니다. `launch`를 건너뛰고 창이나 PTY 연결을 열지 않으며 입력을 보내지도 않습니다. 테스트 파일의 마지막 줄은 줄바꿈으로 끝나야 합니다.

재생으로 메시지, 도구 갱신 및 권한 상태를 검증하세요. 포그라운드 프로세스 검출, 화면 인식 및 입력은 실제 터미널에서 테스트하세요. [GUI 테스트](../native-ui/tests/harness.py)를 참조하세요.

### Replay Claude Code and Codex

The [desktop samples](../native-ui/tests/chat_samples/) come from stock Claude Code 2.1.353 and Codex 0.179.0 running under GladTerm on Linux. A loopback test server supplied a simulated request to write a file in a temporary project. The installed CLIs displayed the prompts and permission choices. GladTerm recorded the styled terminal rows and its own projected event stream. No signed-in sessions or production model responses are involved.

Run the offline checks from the repository root with the [desktop build dependencies](../native-ui/README.md) installed. They work without either CLI.

```bash
(cd native-ui && cargo test --release --locked recorded_cli_)
```

The tests distinguish an empty prompt from a real draft containing the exact Codex placeholder. Pressing **Home** can make them look identical. In this case Chat pauses sending and leaves the draft in the terminal. The tests also check that the permission request blocks input and that rejecting it leaves the same interrupted state after reopening Chat.

To capture a new CLI version, first build GladTerm and its desktop client. Run each command separately in a checkout with the indicated CLI on your path.

```bash
native-ui/tests/run.sh native-ui/tests/chat_capture.py claude "$(command -v claude)"
native-ui/tests/run.sh native-ui/tests/chat_capture.py codex "$(command -v codex)"
```

[The capture script](../native-ui/tests/chat_capture.py) uses a fresh home directory, control socket and X display. It checks that pressing **Enter** in Chat leaves the request pending. It then opens the full terminal, presses **Escape** and checks that no file was created. Each command writes or replaces the JSON sample for that version. Only three rows per state are retained. Row numbers are relative to that strip, uniform divider cells are combined, and event IDs are replaced with local identifiers. Review the saved data for identifying details before adding a sample to `CAPTURES` in [chat.rs](../native-ui/src/chat.rs).

#### Recorded conversations

The [recordings](../native-ui/tests/chat_replay/) are written by hand after the formats of the versions below. Each step holds one hook of Claude Code or one app-server message of Codex, and says when a dialog opens or closes and when the program can take a prompt. The launchers turn the steps into journals, and the desktop compares what Chat shows with what the program showed. For Claude Code it also reads the transcript, as Chat does when `claude` was typed in a shell. A test fails if Chat or **Sessions** looks free while a dialog waits or the program works, or if Chat shows text marked as private.

```bash
cargo test --release --locked replay
(cd native-ui && cargo test --release --locked replay::)
```

After a deliberate change to a launcher, set `GLADTERM_UPDATE_REPLAY=1` for the first command to write the journals again. Review the difference.

#### Orders of arrival

Events and screens reach Chat separately. The desktop tests replay each recording against the captured screens of every CLI version in `CAPTURES` and vary the order without any randomness:

- After every event, Chat meets every screen: the empty prompt, a permission request, a command to approve, a question, a plan, a draft, a draft with the cursor at its start, earlier output, a half drawn prompt, an unknown screen and an ended program. This covers all delays between the two.
- Each event is lost once and repeated once. Replies and results of Claude Code also arrive late, because it does not wait for those hooks.
- Chat reopens after each event.

A test fails if Chat can send into anything but an empty prompt, can send between a request and its dialog, offers an answer that the program did not ask for, or would send a message into another conversation. It also fails if a turn, a reply or the outcome of a call is lost, repeated or out of order. In the recorded order, the status must match the program after every step: ready, working, waiting, interrupted or failed. The checks call the same functions as the window. A failure names the CLI versions and prints the shortest list of events that still shows the problem.

Chat stops and leaves the conversation in Terminal if an event is repeated that must not be, such as a part of a reply, or if the start of a turn or a conversation is lost. The tests accept that only for these events.

To cover a new kind of dialog, add its screen to `screens` in [replay.rs](../native-ui/src/worker/replay.rs) and name it in `dialog_of`. A step can say `answered` when the dialog closed before any event reports it.

To compare versions, stock CLIs ran the same script against a loopback test server in temporary home directories on Linux. No model was paid for. Claude Code sent the same 77 hooks with the same fields in all four versions.

| Recorded behavior | Claude Code 2.1.354–2.1.357 | Codex 0.179.0 |
| --- | --- | --- |
| Replies, calls and failed calls in the order of the program | Yes, even when hooks finish out of order | Yes |
| Messages typed during a turn | Yes | Yes |
| **Esc** during a call or a reply | Yes | Yes. Chat can send again at once. A command that ends during the next turn keeps its place. |
| Approval, rejection, questions | Yes, with the question and answer | Yes. A question blocks sending. Chat shows it only as a [form](agents.md#answer-questions-and-permission-requests-in-chat) while it is open. |
| Plans | Full plan below the call | Checklist and proposed plan |
| Failed requests | Error of the program | Error of the program. Retries stay **Working**. |
| Compaction | Yes | Yes |
| Subagents and background tasks | One line for each result. Stopping a subagent also ends its request. | Start of each agent |
| Pictures and long output | Name of the call. Output stays in the program. | Same |
| Resumed conversation | New messages. Earlier ones only if `claude` was typed in a shell. | New messages |
| `/compact`, `/init` and `/review` | Yes. Local commands such as `/status` stay in the program. | Yes |
| `!` shell commands | Only if `claude` was typed in a shell | Yes |
| Journal rotation and partial records | Yes | Yes |

Claude Code 2.1.353 has only the drafts and approval sample above. Claude Code runs no hook for a call that it refuses before asking, so a managed session leaves out that call. Codex reports `sleep` and calls between agents that Chat leaves out too.

The orders of arrival leave out OpenCode, whose log has one writer, and Antigravity, which has no log. For OpenCode only the recorded order is checked. The recordings do not cover the keys that answer a dialog, a dialog that opens more than a second after its event, or a program that changes its conversation on screen before it reports the change. When `claude` was typed in a shell, only the transcript is replayed. Separate tests check prompts that wrap, or that a resized program has not drawn again. Sending waits in both cases.
