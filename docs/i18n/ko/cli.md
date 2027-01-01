# GladTerm 명령줄과 Lua

창에서 할 수 있는 모든 작업에 대응하는 명령을 제공하는 것이 목표입니다. 사람과 스크립트, AI 에이전트가 같은 명령을 사용합니다. 애플리케이션을 설치했다면 `gladterm`을, [소스 코드에서 빌드](guide/README.md)했다면 해당 디렉터리에서 `./gladterm`을 사용하세요. GladTerm 터미널에서 `GLADTERM_CLI` 환경 변수에는 그 터미널에 대응하는 프로그램 경로가 들어 있습니다.

```sh
gladterm window list
gladterm tab new --title Tests -- cargo test
gladterm pane split right --size 40%
gladterm terminal read --session 3 --lines 50
```

`gladterm --help`는 그룹을, `gladterm GROUP --help`는 그룹의 명령을, `gladterm GROUP COMMAND --help`는 모든 옵션을 나열합니다. [명령 참조](commands.md)에는 같은 내용이 JSON 필드와 함께 한 페이지에 정리되어 있습니다. 이 가이드는 명령 참조에 없는 내용을 설명합니다.

- **창.** GladTerm 터미널 안에서 실행한 명령은 해당 터미널을 제어하는 창을 사용합니다. 그 밖의 곳이나 어떤 창에도 표시되지 않는 터미널에서는 유일하게 열린 창을 사용합니다. 창이 여러 개라면 `window list`에서 확인한 번호로 `--window N`을 지정하세요. 창이 하나도 없으면 `gladterm open`으로 여세요. `status`, `permission`, `agent wait` 및 대부분의 `terminal` 명령은 백그라운드 서비스와 통신합니다. `--session N`으로 지정하면 창이 필요 없습니다.
- **대상.** 대상을 지정하지 않으면 명령을 호출한 터미널이, GladTerm 밖에서 실행하면 활성 창 영역이 대상입니다. 창에 표시되지 않는 터미널에서는 `pane`과 `tab` 명령 및 `notification mute`, `unmute`에 대상이 필요합니다. `--pane N`, `--session N` 또는 `--tab N`으로 다른 대상을 고르세요.
- **번호.** **세션**은 프로그램과 그 터미널입니다. 창이 없어도 서비스에 남으며 서비스가 다시 시작되기 전까지 번호를 재사용하지 않습니다. **창 영역**에는 세션이나 도구 하나가 표시됩니다. 같은 창에 남아 있는 동안 번호가 유지됩니다. **탭** 번호는 1부터 시작하는 위치이며 탭을 옮기면 바뀝니다. 스크립트에서는 창 영역 번호나 세션 번호를 기억해 두세요.
- **포커스.** 명령은 키보드 포커스와 현재 표시된 탭을 그대로 둡니다. 결과로 이동하려면 `--focus`를 추가하세요. `tab focus`처럼 원래 포커스를 옮기는 명령에는 이 옵션이 필요 없습니다.
- **출력.** 사람이 읽을 수 있는 텍스트를 출력합니다. [카탈로그](commands.md)에 있는 명령은 `--json`이 표준 출력에 JSON 값 하나를, 스트림이면 줄마다 JSON 값 하나씩을 출력합니다. 결과가 없는 명령은 `null`을 출력합니다. `--json`을 사용하면 오류는 표준 오류로 `{"error":TEXT,"code":NAME}` 형식으로 출력됩니다.

## 종료 코드

| 종료 코드 | JSON 오류 코드 | 의미 |
|---|---|---|
| 0 |  | 완료 |
| 1 | `failed` | 실패 |
| 2 | `timeout` | 제한 시간 초과 |
| 3 | `missing` | 대상이 없거나 닫혔습니다 |
| 4 | `unknown` | 결과를 알 수 없습니다. 명령이 실행되었을 수 있으므로 반복하기 전에 확인하세요. |
| 5 | `denied` | 허용되지 않았거나 터미널이 사용자의 응답을 기다립니다 |
| 6 | `usage` | 잘못된 인수 |
| 77 |  | Windows 전용: GladTerm은 [관리자 권한으로 실행되지 않습니다](windows.md#administrator-rights). |

창이나 서비스가 응답하지 않으면 명령을 이미 전송했는지에 따라 코드가 달라집니다. 전송 전이라면 아무 일도 일어나지 않았으며 코드는 1입니다. 전송 후에는 4입니다. `agent start --message`는 예외로, 메시지가 전송되지 않았어도 에이전트가 실행될 수 있으며 출력에 이를 명시합니다. `gladterm wait`, `cli`, `lua`, `actions`는 예전 명령입니다. `wait`에는 [별도의 코드](#wait-for-a-status)가 있으며, 나머지는 `cli`의 응답을 받지 못해 발생하는 4를 제외하고 모든 오류에 1을 사용합니다. 버전 간에 달라질 수 있는 사항은 [호환성](compatibility.md)을 참조하세요.

공백과 셸이 확장할 텍스트는 따옴표로 묶으세요. 대시로 시작하는 위치 인수는 `gladterm window rename --window 2 -- "--计划 甲"`처럼 옵션을 먼저 쓰고 `--`를 넣으세요. 옵션 값은 `--title=--json`처럼 쓸 수 있습니다. 프로그램을 시작하는 명령에서는 `--` 뒤의 모든 것이 그 프로그램에 속합니다. `--json` 같은 GladTerm 옵션은 그 앞에 두세요. 명령은 대상을 하나만 받습니다. 같은 옵션에 서로 다른 번호를 두 개 지정하면 오류입니다.

인수는 UTF-8이어야 합니다. 다른 프로그램이나 셸 기록에 노출될 수 있으므로 인수에 비밀 정보를 넣지 마세요. 탭이나 보기를 변경하는 명령은 사용자를 기다리지 않습니다. 대화 상자, 끌기 동작 또는 완료되지 않은 입력으로 작업할 수 없으면 실패하고 그 이유를 알립니다.

업데이트하기 전에 이미 실행 중이던 창이나 서비스는 새 명령을 알지 못합니다. [다시 시작하세요](guide/README.md#restart-after-an-update). `gladterm restart service`는 이 명령이 없던 구버전 서비스에서도 작동합니다.

## 에이전트 권한

사용자가 직접 실행하는 명령에는 권한이 필요 없습니다. 명령을 실행한 주체가 Claude Code나 Codex 같은 에이전트로 인식되면 다음 네 권한 수준 중 하나가 적용됩니다.

| 수준 | 범위 | 기본값 |
|---|---|---|
| 레이아웃(Layout) | 나열, 포커스 이동, 분할, 이동, 크기 및 이름 변경. 빈 셸이나 도구 열기. | 허용 |
| 읽기(Read) | 다른 터미널의 텍스트, 검색 결과 내용, 대화 및 대부분의 스크린샷 | 묻기 |
| 입력 | 터미널에 텍스트, 키 입력, 메시지 보내기. 프로그램이나 에이전트 실행. 파일 변경. | 묻기 |
| 관리(Manage) | 세션 종료, 기록 지우기, 미저장 작업 버리기, 파일을 휴지통으로 이동, 설정 및 플러그인 변경, SSH 호스트 사용 | 묻기 |

`--help`에서 명령마다 권한 수준을 확인할 수 있습니다. `--end`나 `--` 뒤의 프로그램처럼 일부 옵션에는 더 높은 수준의 권한이 필요합니다. 에이전트는 항상 자신의 터미널을 읽을 수 있습니다.

**묻기**는 에이전트, 터미널, 명령을 표시하며 창에서 사용자의 결정을 요청합니다. 명령을 읽고 응답을 클릭하세요.

- **한 번만 허용**은 이 명령만 허용합니다.
- **이 세션에서 허용**과 **항상 허용**은 이 에이전트가 실행하는 해당 수준의 모든 명령에 적용됩니다. **항상 허용**은 설정에 저장되며 거기에서 제거할 때까지 유지됩니다. GladTerm이 저장하지 못하면 메시지로 알리며, 응답은 이 명령과 이미 대기 중인 같은 종류의 명령에만 적용됩니다.
- **거부**는 명령을 거부합니다.

관리 수준에서는 **한 번만 허용**과 **거부**만 제공됩니다. 질문이 키보드 포커스를 가져가지는 않으므로 평소의 입력으로 응답할 수 없습니다. 마우스 없이 응답하려면 **Ctrl+Alt+G**를 누르세요. 그러면 질문으로 키보드 포커스가 이동하고 **거부**가 선택됩니다.

- **←**, **→** 또는 **Tab**으로 응답을 고릅니다. **거부**에서 시작할 때는 어느 키든 처음에는 **한 번만 허용**으로 이동합니다.
- **Enter**로 응답을 확정합니다. 키를 계속 누르고 있어도 응답되지 않으며 포커스를 이동한 직후에는 잠깐 동안 **Enter**로 거부만 할 수 있습니다.
- **Page Up**과 **Page Down**으로 긴 명령을 스크롤합니다. **Home**과 **End**로 처음과 끝으로 이동합니다.
- **Esc**, **Ctrl+Alt+G** 또는 다른 키를 누르면 응답하지 않고 원래 위치로 돌아갑니다.

다음 경우에는 응답 없이 명령이 실패합니다.

- 1분 안에 아무도 응답하지 않거나 열린 창이 없는 경우. 열린 창이 없으면 즉시 실패합니다. 둘 다 종료 코드 5를 반환합니다.
- 창에 이미 16개의 질문이 대기 중인 경우. 질문은 하나씩 표시되며, 응답 시간 1분은 질문이 나타날 때부터 시작됩니다.
- 명령이 20,000자를 넘는 경우. 아무도 검토할 수 없으므로 GladTerm은 묻지 않고 거부합니다.

허용할 수 있는 범위는 화면에 보이는 내용과 실행 중인 것에 따라서도 달라집니다.

- 긴 명령은 끝까지 스크롤한 뒤에만 허용할 수 있습니다. 창 크기가 바뀌면 끝부분을 다시 확인하세요. 보이지 않는 문자와 긴 공백은 이스케이프로 표시됩니다.
- 창이 너무 작아 명령을 표시할 수 없으면 **거부**만 가능합니다. **이 세션에서 허용**과 **항상 허용**은 적용 범위 안내를 표시할 공간도 필요합니다.
- 터미널에 대한 **한 번만 허용**은 물었을 때와 같은 프로그램이 그 터미널에서 실행 중일 때만 유효합니다. GladTerm이 알 수 없으면 거부합니다. [표시](startup.md#marks-of-prompts-and-commands)가 없는 셸이 직접 실행하는 명령만 알아채지 못할 수 있습니다.
- [플러그인의 버튼](worker.md#buttons-that-run-a-command)이면 질문에 플러그인 이름이 표시됩니다. 이때는 **이 세션에서 허용**이 없고, 열려 있는 터미널에 대한 입력은 **한 번만 허용**과 **거부**만 제공합니다.

[설정 → CLI 권한](guide/configuration.md#cli-permissions)에서 규칙을 변경하거나 **항상 허용** 설정을 제거하세요. 해당 세션에만 적용되는 응답을 관리하려면 명령줄을 사용하세요. `permission list`는 규칙 아래에 그런 응답이 있는 각 세션과 에이전트, 수준을 보여 줍니다.

```sh
gladterm permission list
gladterm permission revoke --session 4
gladterm permission revoke            # for all sessions
```

이 수준들은 실수와 단순한 프롬프트 주입을 막아 줍니다. 하지만 이를 우회하라는 지시를 받은 에이전트를 막는 벽은 아닙니다. 에이전트는 사용자 계정으로 실행되므로 이 명령 없이도 서비스에 접근할 수 있습니다. 그런 경우에는 샌드박스를 사용하세요.

에이전트에는 다음 규칙이 예외 없이 적용됩니다.

- 에이전트가 승인을 기다리는 터미널에는 사용자가 직접 실행한 명령으로도 입력을 보낼 수 없습니다. 창에서 응답하세요.
- 에이전트는 이 명령으로 자신의 권한을 변경하거나 질문에 응답하거나 GladTerm의 설정 폴더에 쓸 수 없습니다.
- 에이전트가 입력했거나 프로그램을 시작한 터미널은 닫힐 때까지 해당 에이전트의 터미널로 간주됩니다. 사용자가 그 터미널에서 직접 실행하는 명령에도 마찬가지입니다.

규칙은 `gladterm cli`, `gladterm lua`, [`gladterm mcp`](mcp.md), 그리고 `gladterm open` 및 `gladterm close` 같은 예전 명령에도 적용됩니다.

**이는 보안 경계가 아닙니다.** 이 규칙은 실수와 단순한 프롬프트 주입을 방지합니다. 사용자 계정 권한으로 실행되는 악성 프로그램은 `settings.json`을 편집하고 데스크톱에서 버튼을 누르거나 이 명령을 거치지 않고 터미널에 접근할 수 있습니다. 또한 에이전트로 인식되지 않는 프로그램에는 GladTerm이 질문을 표시할 수 없습니다. 자신이 제어하는 서비스의 터미널 밖에서 실행되는 에이전트는 사용자로 간주됩니다. 예를 들어 다른 터미널 애플리케이션이나 다른 GladTerm 서비스에서 실행될 때입니다. 예전 실행기 명령은 기본 서비스에 대해서만 질문하며, `--socket`으로 다른 서비스를 지정하면 묻지 않습니다. 에이전트를 격리하려면 별도의 샌드박스에서 실행하세요.

### 에이전트에게 사용 방법 알려주기

`gladterm skill`은 에이전트가 명령을 사용하고 사용자의 응답을 존중하도록 설명하는 짧은 텍스트를 출력합니다. 스킬로 저장하려면 다음 중 하나를 직접 실행하세요. 에이전트가 대신할 수 없습니다.

```sh
gladterm skill --install claude
gladterm skill --install codex
```

GladTerm을 업데이트한 후에는 명령을 다시 실행해 현재 버전의 텍스트를 설치하세요. GladTerm이 설치했고 아무도 바꾸지 않은 파일만 교체합니다. 직접 편집했다면 에이전트의 폴더(보통 `~/.claude` 또는 `~/.codex`)에 있는 `skills/gladterm/SKILL.md`를 다른 곳으로 옮기세요. 그런 다음 다시 설치하고 변경한 내용을 새 파일에 추가하세요.

## 창과 탭

```sh
gladterm window new --directory ~/work
gladterm window rename "My project"
gladterm tab new --title Logs -- tail -f app.log
gladterm tab new --agent claude --focus
gladterm tab move --tab 2 --new-window
gladterm tab close --tab 2 --keep
gladterm tab new --attach 7
```

- 새 탭은 백그라운드에서 열립니다. 대화 상자가 열려 있을 때도 여러 `tab new`를 동시에 실행할 수 있습니다. 새 창이 앞으로 나오는지는 데스크톱 환경이 결정합니다.
- 닫기 명령은 창에서 질문하지 않습니다. `--keep`을 선택하면 백그라운드에서 세션을 계속 실행하고 `--end`를 선택하면 종료하고 기록을 삭제합니다. 설정에서 이미 세션을 계속 실행하도록 되어 있으면 둘 다 생략할 수 있습니다. 미저장 파일이나 초안이 있으면 `--discard`를 추가하지 않는 한 명령이 중단됩니다.
- 탭과 창 영역은 같은 GladTerm 프로세스의 창 사이에서만 이동할 수 있습니다. 다른 창으로 옮기면 창 영역에 새 번호가 부여됩니다.

## 창 영역

```sh
gladterm pane split down --size 12 --env LANG=C -- ./watch.sh
gladterm pane split down --whole-tab --size 25%
gladterm pane resize --pane 3 --cols +5
gladterm pane move --pane 3 --beside 1 --side down
gladterm pane swap --pane 3 --with 5
gladterm pane close --pane 3 --end
```

- `split`의 `--size`는 열 수, 줄 수 또는 분할할 창 영역의 백분율입니다. `--whole-tab`은 새 창 영역을 다른 모든 창 영역 옆, 탭의 가장자리에 배치합니다. 도크에는 도구만 넣을 수 있으므로 하단 전체에 터미널을 두려면 이 옵션을 사용합니다. `resize`에서 백분율은 탭 전체를 기준으로 합니다. 창 영역이 너무 작아지는 작업은 프로그램을 시작하기 전에 거부합니다.
- `pane move`, `pane swap`, `dock move` 및 다른 창으로 이동하는 `tab move`는 포커스가 있는 창 영역을 옮긴 결과 입력이 다른 창 영역에 전달된다면 이를 거부합니다. `--focus`를 지정하면 키보드 포커스가 이동한 창 영역을 따라갑니다.
- `pane close`는 닫기 설정을 따릅니다. 설정이 "묻기"라면 `--keep` 또는 `--end`를 선택하세요. `--end`는 `--force` 없이는 실행 중인 프로그램이나 백그라운드 작업을 중지하지 않습니다. 수정한 파일에는 `--save` 또는 `--discard`가 필요합니다. 메시지 초안을 버리려면 `--discard`, 나중에 쓰도록 보존하려면 `--keep --save`를 지정해야 합니다. Git의 커밋 메시지에는 `--discard`가 필요합니다.

## 도크

`gladterm dock list`는 파일, 편집기, Git, 세션 및 플러그인 보기 각각의 이름을 `files:5` 같은 형식으로 출력합니다. 창 안에서 보기의 위치가 바뀌어도 이름은 같습니다. 이 번호는 파일 명령의 `--view N`에도 사용합니다. 창에 파일 보기가 하나뿐이면 `files`만으로 지정할 수 있습니다.

```sh
gladterm dock show files
gladterm dock move files:5 left --split down
gladterm dock move editor tab --beside 3 --split right   # 3 is a pane here
gladterm dock resize left --size 320
gladterm dock hide left
```

선택된 창 영역과 같은 공간에 겹쳐 추가하는 보기는 `--focus` 없이는 뒤에 남고 응답에 `not visible`이라고 표시됩니다. 저장하지 않은 변경 사항이 있는 보기는 닫히지 않습니다.

## 레이아웃

```sh
gladterm layout save work
gladterm layout restore work --dry-run
gladterm layout restore work
gladterm layout save > work.json
gladterm layout restore --file work.json --here
```

레이아웃에는 탭, 분할 상태, 도크, 탭 이름, 폴더, 열린 파일 및 에이전트 대화 ID가 담깁니다. 터미널 텍스트, 초안, 명령이나 인수는 담지 않습니다. 플러그인 보기와 다른 호스트의 터미널은 제외되며, JSON의 `omitted`에 그 수가 기록됩니다. `--json`을 지정하면 레이아웃 자체는 `layout` 필드에 담깁니다. `restore --file`은 일반 출력이나 해당 필드의 값만 받습니다. 파일은 최대 4 MiB까지 허용합니다.

- `restore`는 새 창을 열고 다른 창은 건드리지 않습니다. 실행 중이지만 어디에도 열려 있지 않은 세션에 다시 연결합니다. 나머지 터미널에서는 해당 폴더에서 셸을 시작합니다. 편집기, 서버 및 기타 프로그램은 다시 실행하지 않습니다. 설정에서 허용하면 에이전트가 [대화를 이어갑니다](agents.md#continuing-after-a-restart).
- `--here`는 현재 창에 탭을 추가하고 도크를 유지합니다. `--replace`는 탭과 도크를 교체합니다. 창에서 사라지는 터미널은 계속 실행됩니다. 저장되지 않은 초안이나 파일이 있으면 거부합니다.
- 에이전트가 이 작업을 할 때는 레이아웃 전체에 대해 권한을 한 번만 묻습니다.

## 터미널

```sh
gladterm terminal list
gladterm terminal read --session 3 --command          # output of the last command
gladterm terminal run "make test" --session 3 --timeout 600 --json
gladterm terminal new --wait --close -- make test     # its own session, needs no marks for the exit code
gladterm terminal key ctrl-c --session 3
```

`--close`는 응답에 긴 출력의 마지막 몇 줄만 있더라도 세션과 그 기록을 삭제합니다. 전체 출력이 필요하면 사용하지 마세요.

무언가를 입력하고 반응을 기다리려면 응답의 `position` 값을 다음 명령에 전달하세요. 그러면 그 사이에 나온 내용을 놓치지 않습니다. 커서가 있는 줄은 입력한 텍스트가 거기에 나타나므로 일치 대상에서 제외합니다. `wait --text`와 `--regex` 뒤의 위치는 일치한 줄 다음이므로 같은 일치를 다시 세지 않습니다. 프로그램이 그런 줄에 이어서 출력한다면 위치에서 1을 뺀 값을 전달하세요.

```sh
position=$(gladterm terminal send "npm run dev" --enter --session 3 --json | jq .position)
gladterm terminal wait --text "ready in" --after "$position" --timeout 60 --session 3
```

- **명령과 종료 코드.** `run`은 비어 있는 셸 프롬프트에 명령을 입력합니다. 마지막 명령의 출력과 `run`의 종료 코드를 얻으려면 OSC 133으로 명령 위치를 표시하는 셸이 필요합니다. 새 Bash 및 Zsh 탭은 [자동으로 표시](startup.md#marks-of-prompts-and-commands)합니다. 표시가 없어도 `run`은 종료를 기다리지만 `exit_code`는 null입니다. 셸 자체에서 실행되어 약 2초 동안 출력이 없는 명령은 이 경우 너무 일찍 완료된 것으로 판단될 수 있으며, 다음에 입력하는 내용은 그 명령의 입력이 됩니다. Dash처럼 줄 편집 기능이 없는 셸에서 입력을 읽는 명령도 마찬가지입니다.
- **단일 프로그램.** 신호로 프로그램이 종료되었거나 마지막 출력이 너무 오래 걸리면 `new --wait`의 `exit_code`는 null입니다.
- **위치.** 스크롤되어도 행 번호는 해당 텍스트를 따라갑니다. 기록에서 이미 일부 내용이 삭제되었다면 `gap`이 true입니다. 너비를 바꾸면 번호가 변경되지만 최근 응답에서 얻은 위치는 계속 유효합니다. 이때 `read --wrapped`는 이전 응답이 끝난 줄을 반복합니다. 전체 화면 프로그램의 화면은 언제나 새 화면으로 간주됩니다.
- **제한.** 줄 수를 따로 지정하지 않으면 응답 한 번에 최대 1,000줄 또는 256 KiB이며 `find`는 100줄입니다. 이보다 긴 한 줄은 통째로 반환됩니다. `read --wrapped`는 그 화면 행들을 나눈 채로 둡니다. `earlier`와 `more`는 빠진 내용이 있음을 알립니다. `send` 한 번에 최대 128 KiB를 보낼 수 있습니다. 여러 줄을 보내려면 괄호 붙여넣기를 지원하는 프로그램이 필요합니다.
- **거부.** 다른 기기의 클라이언트가 터미널을 제어 중이면 `--shared` 없이는 아무것도 입력되지 않습니다. `--program NAME`은 지정한 프로그램이 포그라운드에 있을 때만 입력합니다. 표시된 프롬프트에 아직 입력을 마치지 않은 텍스트가 있거나 셸이 다른 `run`의 명령을 아직 처리 중이면 `run`은 거부합니다. 무언가 실행 중이면 `close`에 `--force`가 필요합니다.

## 에이전트

```sh
gladterm agent start claude --cwd ~/project --message "Run the tests and fix what fails"
gladterm agent start codex --split right
gladterm agent message --session 4 "Summarize the changes" --wait --timeout 600
gladterm agent read --session 4 --last 6
gladterm agent wait --session 4 --until ready --until failed --timeout 900
gladterm agent interrupt --session 4
gladterm agent view chat --session 4
gladterm agent draft "Also update the docs" --session 4
```

- **메시지는 채팅과 같은 방식으로 전송됩니다.** 에이전트가 승인을 기다리거나 미전송 초안이 있거나 대화 상자를 표시 중이면 아무것도 입력하지 않습니다. Claude Code는 작업 중에 메시지를 받지만 다른 에이전트는 거부합니다. `--wait`를 사용하려면 에이전트가 작업 중이면 안 됩니다. 어떤 명령도 권한 요청에 응답하지 않습니다.
- **채팅 또는 원래 프로그램.** `agent view`는 F6처럼 창 영역에 표시되는 화면을 바꿉니다. 프로그램에는 아무것도 입력하지 않으며 초안은 유지됩니다. 창 영역에 키보드 포커스가 있으면 `--focus`를 추가하세요. 입력기의 입력을 먼저 끝내야 하면 `pending`이 true가 되고 창 영역에 눌러야 할 키가 표시됩니다.
- **초안은 사용자를 위한 것입니다.** `agent draft`는 채팅의 입력 상자를 채울 뿐 아무것도 보내지 않습니다. `--replace`가 없으면 기존 초안을 바꾸지 않습니다. 입력 상자에 키보드 포커스가 있는 동안에는 상자가 비어 있어도 모든 초안을 거부합니다. 다음 Enter로 읽지 않은 텍스트가 전송될 수 있기 때문입니다. 유일한 예외는 사용자가 직접 [플러그인의 버튼](worker.md#buttons-that-run-a-command)을 누른 경우이며, 상자에 전체 텍스트가 보이거나 질문에서 허용해야 합니다. 보내기 전에는 채팅에서 실행 취소로 이전 초안을 복원할 수 있습니다. 편집이 실행 취소 한도인 1 MiB를 넘으면 GladTerm은 교체를 거부합니다.
- **종료 코드 4**는 메시지가 도착했을 수 있음을 의미합니다. 터미널을 읽어 확인하고 다시 보내지 마세요. `--wait`의 제한 시간에 도달해도 메시지는 이미 전송된 상태입니다. `agent start`의 첫 메시지 전송에 실패해도 에이전트는 계속 실행되며 오류 메시지에 세션이 표시됩니다.
- **상태는 결과가 아닙니다.** JSON의 `certain`은 에이전트 자신이 상태를 보고했을 때만 true입니다. 화면을 통해 알아낸 상태에는 `agent list`에서 물음표가 붙으며 해당 상태의 `ready`가 턴의 종료를 보장하지는 않습니다. [GladTerm이 상태를 알아내는 방식](agents.md#status-of-agents-without-events)과 [대기 명령의 종료 코드](#wait-for-a-status)를 참조하세요.

Claude Code, Codex, OpenCode 및 Antigravity의 저장된 대화:

```sh
gladterm agent conversations --directory ~/project
gladterm search conversations "cursor offset"
gladterm agent show ID --find "cursor offset"
gladterm agent resume ID
```

`--directory`의 폴더와 `search edits`의 파일은 링크이거나 `..`를 포함할 수 있습니다. GladTerm은 입력한 경로와 링크를 뺀 경로를 모두 찾습니다. 네트워크 폴더는 링크가 어디로 이어지는지 1초 안에 알려야 합니다.

`agent resume`은 다른 프로그램에서 열려 있는 대화의 재개를 거부합니다. 두 프로그램이 대화를 손상시킬 수 있기 때문입니다. GladTerm에서 확인할 수 없으면 다른 프로그램을 닫고 `--closed-elsewhere`를 추가하세요. OpenCode나 Antigravity 대화는 ACP를 통해 채팅에서 이어집니다.

## 파일, 편집기 및 Git

```sh
gladterm edit README.md src/main.rs
gladterm file open src/main.rs --line 42
gladterm file set --mode details --sort modified --order descending
gladterm file move notes.txt --to archive
gladterm file compress notes docs --name backup --format tar.gz
gladterm file extract backup.tar.gz --to /tmp
gladterm file extract private.7z --password-stdin < password.txt
gladterm file checksum dist --save dist/SHA256SUMS
gladterm file verify-checksums dist/SHA256SUMS dist
gladterm editor replace colour color --all --word --file notes.md
gladterm editor insert "Done" --end --file notes.md
gladterm editor save notes.md
gladterm git diff --from v1.0 --to HEAD
gladterm git history src/main.rs
```

- **보기.** 명령은 해당 종류의 보기 중 마지막으로 사용한 보기를 대상으로 합니다. 없으면 무언가를 여는 명령에서 보기를 추가합니다. `--view N`으로 `file views`, `editor list` 또는 `git views`의 목록에서 하나를 지정합니다. 편집기에서 작업 중이면 새로 연 파일은 작업 중인 문서 뒤쪽 탭에서 기다립니다. 숨겨진 파일 보기는 표시할 때만 폴더를 읽으며 `file entries`가 이를 알립니다.
- **파일 관리자처럼 열기.** `gladterm edit PATH...`는 파일을 편집기에서, 폴더를 파일 보기에서 열고 키보드 포커스를 그곳으로 옮깁니다. 마지막으로 활성화된 창을 사용하거나 [새 창을 시작](guide/workspace.md#open-files-with-gladterm)합니다. `gladterm /absolute/path`와 `gladterm file:///path`도 마찬가지입니다. `gladterm open`은 대신 프로그램을 실행합니다. 스크립트에서는 키보드 포커스를 유지하는 `file open`을 사용하세요.
- **파일 변경.** `file rename`, `move`, `copy`, `duplicate`, `trash`는 파일을 절대 덮어쓰지 않습니다. 열려 있는 문서는 이름 변경이나 이동을 따라갑니다. 파일에 저장하지 않은 편집 내용이 있으면 이동하거나 휴지통에 넣을 수 없습니다. 복사본에는 저장된 내용만 포함됩니다. 이동 후 표시된 파일 보기에서는 **실행 취소**를 제공합니다. `Documents`나 `.config` 같은 표준 폴더와 이를 포함하는 폴더에는 `--standard-folders`가 필요합니다.
- **압축 파일.** `file extract`와 `file compress`는 [파일 보기의 메뉴](guide/workspace.md#extract-and-compress-archives)와 같습니다. 작업이 끝날 때까지 기다리고 만든 파일을 출력하며 파일을 절대 덮어쓰지 않습니다. 명령을 종료하면 작업을 취소합니다. 암호가 없거나 틀리면 대화 상자를 열지 않고 오류를 반환합니다. 다른 프로그램에서 명령줄을 볼 수 있으므로 `--password-stdin`은 파일이나 파이프의 첫 줄에서 암호를 읽습니다. `--level fast` 또는 `--level smallest`로 `file compress`의 압축 강도를 조절합니다. 에이전트에는 `file copy`와 같은 권한이 필요합니다.
- **속성.** `file properties PATH`는 파일 보기의 [**속성**](guide/workspace.md#find-duplicate-and-inspect-entries)에 표시되는 내용을 출력합니다. `--total`은 폴더의 총 크기를 계산하고 `--checksum`은 파일의 SHA-256 체크섬을 계산합니다.
- **체크섬.** `file checksum PATH...`는 파일과 폴더 안의 모든 항목에 대한 SHA-256 체크섬 목록을 출력합니다. `--algorithm md5`로 다른 알고리즘을 선택할 수 있으며 이 옵션은 반복해서 지정할 수 있습니다. 출력하는 경로는 입력의 공통 폴더를 기준으로 한 상대 경로이며, 폴더 하나만 지정하면 그 폴더 자체를 기준으로 합니다. `--save SHA256SUMS`를 사용하면 목록의 폴더가 모든 파일을 포함하는 경우 그 폴더를 기준으로 합니다. 그렇지 않으면 GladTerm은 출력하는 목록과 같은 기준을 사용하고, 확인 전에 목록을 어디로 옮겨야 하는지 알려 줍니다. 기존 파일을 바꾸려면 `--replace`가 필요합니다. 심볼릭 링크는 대상으로 지정할 수 없습니다. 에이전트가 저장하려면 입력 권한이 필요합니다. `file verify-checksums SHA256SUMS`는 파일을 목록과 비교하고 각 문제를 이유와 함께 출력합니다. 경로를 추가하면 목록에 없는 파일도 찾고, `--all`을 사용하면 일치하는 파일도 보여 줍니다. 파일이 다르거나, 없거나, 읽을 수 없거나, 목록의 폴더 밖에 있어도 명령은 결과를 출력하고 종료 코드 1로 끝납니다. `file checksum`이 파일을 읽을 수 없을 때도 같습니다. MD5, SHA-1 및 그 밖의 오래되었거나 짧은 체크섬은 손상을 찾아내지만, 누구나 같은 값을 가진 다른 파일을 만들 수 있습니다. 게시된 값과 비교할 때만 사용하세요.
- **편집기.** 이 명령들은 열린 문서에 작용하며 문서 텍스트를 출력하지 않습니다. 텍스트를 변경하는 명령에는 경로나 `--untitled`를 지정해야 합니다. `editor insert`는 커서 위치, `--line`으로 지정한 줄 또는 `--end`로 문서 끝에 텍스트를 삽입합니다. 편집 내용은 `editor save`를 실행하기 전까지 편집기에만 남습니다. 다른 프로그램에서 파일을 변경했으면 저장에 실패합니다. `editor close`는 저장하지 않은 편집 내용이 있으면 거부하며, `editor revert`로 편집 내용을 잃으려면 `--discard`가 필요합니다. `--focus` 없이는 키보드 포커스가 있는 편집기의 커서를 움직이지 않습니다. 뒤쪽 탭의 문서는 먼저 불러와야 할 수 있습니다. 예를 들어 `editor show PATH --focus`를 사용하세요. `editor play`와 `editor pause`는 열린 [오디오 파일](guide/workspace.md#play-a-sound-file)이나 [동영상](guide/workspace.md#play-a-video)을 제어하고 `editor show`는 재생 위치와 길이를 알려 줍니다.
- **Git.** 이 명령들은 조회만 수행합니다. 스테이징, 커밋, 푸시는 하지 않습니다. 응답은 변경한 파일을 나열합니다. diff 텍스트는 Git 자체를 사용해 확인하세요. 명령으로 표시하는 저장소를 바꾼 뒤에는 `git follow auto`를 실행하기 전까지 보기가 해당 저장소에 머뭅니다.

## 검색

```sh
gladterm search terminals "error" --all --context 2
gladterm search go 1204 --pane 3 --text "error: missing file"
gladterm search files "TODO" --contents --glob "*.rs" --directory ~/project
gladterm search conversations "release notes" --directory ~/project
gladterm search edits src/main.rs
gladterm search window "error" --focus
```

검색 창의 검색에 해당하므로 GladTerm 창이 열려 있어야 합니다. `--case`를 추가하지 않으면 대소문자를 구분하지 않으며 출력에 더 많은 결과가 있는지 알립니다. 텍스트나 옵션 없이 `search window --focus`를 실행하면 [마지막 입력 내용](guide/terminal.md#what-search-remembers)을 표시합니다. 터미널에서 오래된 출력을 버리면 줄이 위로 이동하므로 `--text`를 지정한 `search go`는 줄에 그 텍스트가 더 이상 없으면 거부합니다.

명령 하나의 결과는 최대 10,000개, 8 MiB입니다. 줄은 2,000바이트에서 잘리며 파일이 16 MiB보다 크면 문맥이 생략됩니다. 에이전트는 질문 없이 자신의 터미널을 검색할 수 있습니다.

## 스크린샷

```sh
gladterm screenshot pane --pane 3 --all     # the whole history, file or diff
gladterm screenshot tab --tab 2 --focus
gladterm screenshot window shot.png
gladterm screenshot screen                  # you choose in the dialog of the desktop
```

명령은 PNG 파일을 저장하고 그 경로를 출력합니다. 터미널은 백그라운드 탭에 있어도 됩니다. 그 밖의 대상은 `--all`을 지정한 경우를 제외하고 표시되어 있어야 하며 창은 최소화되어 있으면 안 됩니다. 기존 파일을 덮어쓰려면 `--replace`가 필요하며 `--copy`를 사용한 경우에만 클립보드가 변경됩니다. `screen`, `scroll`, `pick`은 사용자 조작을 기다리며 취소하면 실패합니다.

에이전트는 설정에 지정한 폴더에 자신의 창 영역 스크린샷을 저장할 수 있습니다. 다른 스크린샷에는 읽기 권한이, 파일을 선택하는 데에는 입력 권한이 필요합니다.

## 알림

```sh
gladterm notification show "Tests failed" "2 of 40"
gladterm notification show "Deploy finished" --pane 3 --urgency critical
gladterm notification list
gladterm notification mute --session 4
gladterm notification open --focus   # The list under the bell
```

| 긴급도 | 데스크톱 환경 | 창 내 표시 |
|---|---|---|
| `low` | 표시하지 않음 | 10초 |
| `normal` | 창이 백그라운드에 있는 동안 | 10초 |
| `critical` | 항상 | 닫을 때까지 |

사용자는 **설정 → 도구 및 알림**에서 데스크톱과 창 내의 알림을 끌 수 있습니다. 알림 목록에는 여전히 모두 들어갑니다. 거기서 선택한 소리는 `normal`과 `critical`에서 재생됩니다.

알림을 클릭하면 창 영역이 선택됩니다. 첫 줄에는 항상 발신자가 표시되며 변경할 수 없습니다. 알림으로 어떤 질문에도 응답하거나 승인하지 않습니다. 알림을 열거나 읽거나 지우거나 해당 터미널로 이동하거나 창을 닫으면 데스크톱에서 사라집니다. 터미널에서 알림 내용을 표시하지 않을 수 있으므로 알림 목록에서는 종 모양 버튼 아래의 해당 항목을 클릭하거나 읽은 것으로 표시할 때까지 남습니다. 목록을 여는 것만으로는 읽음 표시되지 않습니다. `gladterm notification mark-read`와 `clear`는 둘 다 항목을 제거하며 번호를 지정하지 않으면 항목 전체를 제거합니다. `--focus`를 지정하지 않으면 `gladterm notification open`은 키보드 포커스를 유지합니다. 창에 이미 스크린샷 결과 등 다른 내용이 표시되어 있으면 알림은 목록으로만 들어갑니다.

제목은 최대 80자, 본문은 최대 500자로 각각 한 줄입니다. 세션 하나에서 분당 10개, 모든 세션을 합해 분당 30개를 보낼 수 있습니다. 목록에는 최근 64개가 남습니다. 알림을 끈 세션의 알림은 읽은 것으로 간주하므로 알림을 다시 켜거나 GladTerm을 닫기 전까지 어느 창에도 나열되지 않습니다. [이벤트](#events)에는 여전히 보고됩니다. 관리 권한이 없다면 에이전트는 자신이 보낸 알림만 읽은 것으로 표시하거나 지울 수 있습니다.

프로그램은 OSC 9, OSC 777 및 [OSC 99](guide/workspace.md#notifications-from-programs)로 알림을 보낼 수도 있습니다. `gladterm notification show`로 보낸 알림과 달리 해당 터미널로 이동하면 읽은 것으로 간주됩니다. 단 OSC 99의 긴급 알림은 예외입니다.

## 이벤트

`gladterm events`는 원인과 관계없이 창 및 해당 서비스의 세션에서 일어나는 변경을 하나씩 JSON 한 줄로 출력합니다.

```sh
gladterm events tab pane.closed
gladterm events command.finished --session 4 --once --timeout 600
gladterm events agent.status | jq -r 'select(.status == "approval") | .session'
```

- 첫 줄은 `events.started`입니다. 리스너에 보고되어야 할 작업을 실행하기 전에 이 줄을 기다리세요.
- 읽기가 느려도 창은 느려지지 않습니다. 대기 중인 이벤트가 약 1,000개를 넘으면 이후의 이벤트는 버려지며 `events.dropped`에 그 개수가 표시됩니다. 서비스는 초당 최대 1,000개의 이벤트를 보냅니다.
- `--all-windows`는 같은 GladTerm 프로세스의 다른 창도 포함합니다. 다른 프로세스에는 `--window`로 두 번째 리스너를 시작하세요.
- `command.started`와 `command.finished`에는 [새 Bash, Zsh 또는 PowerShell 탭](startup.md#marks-of-prompts-and-commands)처럼 OSC 133 표시를 사용하는 셸이 필요합니다.
- 에이전트의 상태는 1초마다 확인합니다. 그 사이에 한 턴이 끝나고 다음 턴이 시작되어도 `notice`에는 `completed`가 표시됩니다.
- 프로그램이 알림에 넣은 텍스트는 `--text`를 지정할 때만 표시합니다. 창이나 서비스가 종료되면 스트림도 종료됩니다.

## 설정, 단축키 및 테마

```sh
gladterm settings list font --changed
gladterm settings set font_size=16 editor_wrap=false
gladterm settings reset --page terminal
gladterm shortcut set pane.split_right ctrl-shift-l
gladterm shortcut add tab.new ctrl-alt-n
gladterm shortcut remove tab.new ctrl-alt-n
gladterm shortcut conflicts
gladterm theme use catppuccin --for editor
gladterm theme set --for terminal ansi_1=#ff5f5f cursor=#38bdf8 --name "My colors"
gladterm theme import ~/Downloads/dracula.itermcolors --for terminal
gladterm icons import icons.vsix --theme "Magenta"
```

- **설정.** 명령은 설정 창과 같은 방식으로 값을 확인하며 동일한 파일을 저장합니다. 값 하나라도 잘못되면 아무것도 변경하지 않습니다. 대부분의 변경 사항은 프로세스의 모든 창에 즉시 적용됩니다. 나머지는 JSON의 `applies`에 `next_start`로 표시합니다. `settings import`는 파일에 없는 설정을 그대로 둡니다. `settings reset --all`은 단축키와 파일 보기 설정도 초기화하고, 에이전트에 저장된 권한을 제거하며, 폴더 플러그인을 끕니다. `settings export`에는 이 중 어느 것도 포함되지 않으므로 가져오기로 되돌릴 수 없습니다. 단축키는 `shortcut export`로 저장하세요.
- **가이드 및 스키마.** `gladterm guide settings`는 설치된 버전의 가이드를 출력하며 `gladterm guide`는 나머지 주제를 나열합니다. `settings schema`와 `shortcut schema`는 편집기용 JSON Schema를 출력합니다. 어느 명령에도 창이 필요 없습니다.
- **열려 있는 설정 창.** 저장하지 않은 편집 내용은 그대로 유지됩니다. 설정 창에서 편집 중인 설정을 명령으로 변경하려 하면 거부합니다. `settings reset --all` 전에 창을 닫으세요. 테마 및 아이콘 명령은 설정 창에서 테마를 편집하고 저장하지 않은 상태라면 종료 코드 5로 중단합니다.
- **에이전트.** `settings agents`와 `settings set-agent`는 [채팅에서 시작하는 에이전트](acp-agents.md#custom-acp-launchers)를 관리합니다. `--tui`를 지정하면 [터미널에서 시작하는 프로그램](agents.md#choose-and-change-agents)을 관리합니다. `--off`는 **+** 메뉴에서 에이전트를 숨깁니다. 목록에서 비밀 정보로 보이는 인수는 `***`로 표시합니다.
- **단축키.** 키는 `ctrl-shift-t` 또는 창의 표시처럼 `Ctrl+Shift+T`로 작성하세요. 더하기 키는 `ctrl-+` 또는 `ctrl++`입니다. 단축키에는 Ctrl 또는 Alt가 필요합니다. `shortcut set`은 동작에 할당된 모든 키를 대체하며 여러 키를 지정할 수 있습니다. `shortcut add`는 기존 키를 유지합니다. 키를 지정하지 않은 `shortcut remove`는 모두 제거합니다. 그 키가 다른 동작에 이미 할당되어 있다면 해당 동작부터 변경하세요. `shortcut conflicts`는 다른 동작에 할당한 기본 단축키를 나열합니다. `shortcut import`는 모든 단축키를 대체합니다.
- **테마.** `theme set`은 해당 부분의 [사용자 지정 테마](theme.md#save-and-exchange-colors)로 색상을 저장해 이전 테마를 대체합니다. 대신 새 테마로 저장하려면 `--name`을 추가하세요. `theme list`는 사용자 지정 테마를 `custom:interface`, `custom:terminal`, `custom:editor`로 표시합니다. **항상 색 구성표의 배경 사용**을 켜면 터미널과 편집기에 인터페이스 테마의 배경이 표시됩니다. 한 파일에 테마가 여러 개 있으면 오류 메시지에 `--theme`에서 고를 수 있는 테마 목록이 표시됩니다. [테마 가이드](theme.md)에 파일 형식 설명이 있습니다.

## 플러그인, SSH 호스트 및 업데이트

```sh
gladterm plugin status
gladterm plugin open snippets
gladterm plugin press snippets rust
gladterm host connect lab
gladterm host open lab --cwd /srv -- make
gladterm update status
```

- **플러그인.** `plugin status`는 보기, 폴더 플러그인, 어댑터, 훅 및 시작 스크립트를 보여 주며, 중지된 항목에는 오류도 표시합니다. `plugin off [NAME]`은 [폴더 플러그인](worker.md#plugins-in-folders-experimental) 하나 또는 전체를 끕니다. 다른 스크립트를 끄려면 해당 폴더에서 파일을 다른 곳으로 옮기세요. `plugin folder`를 참조하세요. `plugin press`는 보기의 버튼에 사용합니다. 폴더 플러그인의 버튼은 창에서 사용자만 누를 수 있습니다. `plugin update`는 `--yes`를 추가하기 전에는 채팅 어댑터에서 변경될 내용만 표시합니다. 폴더 플러그인을 업데이트하려면 **플러그인**을 열고 **경로 붙여넣기**를 선택하세요. `plugin install`, `list`, `remove`, `replay`에는 창이 필요 없습니다. `plugin remove`는 폴더 플러그인의 [저장된 상태](worker.md#saved-state)도 삭제하고 항상 허용한 내용을 잊습니다. 에이전트가 플러그인을 설치, 업데이트 또는 제거할 때는 매번 승인 여부를 묻습니다.
- **SSH 호스트.** 포트, 키 및 신뢰는 OpenSSH에서 관리합니다. 먼저 `~/.ssh/config`에 키 기반 로그인 설정을 하세요. GladTerm은 [호스트에서 실행](guide/remote.md) 중이어야 합니다. 로그인 실패는 명령의 응답으로 전달되며 대화 상자는 열리지 않습니다. 호스트의 상태는 `connected`, 터미널이 재연결을 기다리는 동안의 `lost`, 또는 `closed`입니다. 연결은 창 하나에 속하며 그 창에서 해당 호스트의 터미널이나 세션 보기가 더는 남아 있지 않으면 연결이 끝납니다. 호스트의 프로그램은 계속 실행됩니다. `host folders`는 SSHFS 등에서 마운트한 원격 폴더를 나열합니다.
- **페어링.** `host pairing`은 설정에서 휴대전화나 컴퓨터를 페어링했는지, 입력할 수 있는지 알려 줍니다. 코드나 주소는 표시하지 않습니다. 기기 페어링 및 연결 해제는 설정에서 하세요.
- **업데이트.** `update status`는 열린 창, 설치된 프로그램 및 실행 중인 서비스를 비교합니다. 각 구성 요소는 재시작하기 전까지 자신의 버전을 유지합니다. 개발 빌드의 창은 자신의 커밋을 알지 못합니다. `update check`는 자동 확인 기능을 꺼도 GitHub에 확인합니다. GladTerm은 업데이트를 다운로드하거나 설치하지 않습니다.
- **다시 시작.** `restart window`는 같은 창과 세션을 유지하면서 설치된 데스크톱 애플리케이션을 시작합니다. `restart service`는 모든 터미널을 종료하므로 창에서 먼저 묻습니다. [유지되는 항목](guide/README.md#restart-after-an-update)을 참조하세요.

## 셸 자동 완성

Bash, Zsh 또는 Fish에서 **Tab**으로 GladTerm 명령을 자동 완성하세요. 어느 터미널에서나 작동합니다. 소스에서 빌드한 체크아웃에서는 실행기를 `PATH`에 추가하세요. Bash나 Zsh에서는 저장소 루트에서 다음을 실행하세요.

```sh
export PATH="$PWD/target/release:$PATH"
```

**Bash**는 저장소 루트에서 [자동 완성 함수](../shell/gladterm.bash)를 불러옵니다.

```bash
source "$PWD/shell/gladterm.bash"
```

**Zsh**는 `fpath`에서 [자동 완성 파일](../shell/_gladterm)을 찾습니다. 새 셸에서 저장소 루트로 이동한 뒤 이 명령을 실행하세요.

```zsh
fpath=("$PWD/shell" $fpath)
autoload -Uz compinit
compinit
```

**Fish**는 저장소 루트의 [자동 완성 함수](../shell/gladterm.fish)를 불러옵니다.

```fish
fish_add_path --path "$PWD/target/release"
source "$PWD/shell/gladterm.fish"
```

이후 세션에도 적용하려면 셸 설정에서 `$PWD` 대신 체크아웃한 디렉터리의 절대 경로를 사용하세요. `~/.bashrc`에 `source` 줄을 추가하세요. `~/.zshrc`에서는 기존 `compinit`이나 프레임워크 초기화 앞에 `fpath` 줄을 넣으세요. Fish에서는 `gladterm.fish`를 `~/.config/fish/completions/`에 넣으세요. 설치 프로그램은 이 파일을 변경하지 않습니다.

`gladterm cli split-pane --ri`를 입력하고 **Tab**을 눌러 `--right`를 완성하세요. `gladterm cli perform pane.ba`를 입력해 `pane.balance`도 완성해 보세요. 동작 이름은 명령줄이 `./gladterm`으로 시작해도 `PATH`에 있는 `gladterm actions`에서 가져옵니다. `gladterm pane`과 다른 그룹도 같은 방식으로 명령과 옵션, 선택지를 완성합니다. 목록에는 데스크톱 전용 동작도 포함됩니다. [창 명령 규칙](#window-commands)은 그대로 적용됩니다. 자동 완성은 창이나 세션을 나열하거나 원격 호스트에 연결하거나 편집 중인 명령을 실행하지 않습니다.

## 실행 중인 데스크톱 제어

`gladterm cli`는 예전 창 명령 집합입니다. 기존 출력 형식으로 계속 작동합니다. 새 스크립트에서는 대상을 지정할 수 있고 터미널뿐 아니라 도구도 확인할 수 있는 위의 그룹별 명령을 사용하는 것이 좋습니다. 열린 GladTerm 창 영역에서 이 명령을 하나씩 실행해 보세요. 첫 명령은 같은 프로젝트에서 새 셸을 엽니다. 나머지 명령은 새 셸 안에서 실행하세요.

```sh
gladterm cli spawn --cwd "$PWD"
gladterm cli set-tab-title "Build and test"
gladterm cli split-pane --right
gladterm cli list
gladterm cli perform pane.balance
```

다른 터미널에서 대상 창을 지정하려면 먼저 `gladterm cli list-windows`를 실행하세요. 이 명령에 나온 창 ID를 `12345` 대신 사용하세요. 프로세스의 첫 창은 프로세스 ID를 사용합니다. 메뉴나 끌기 동작으로 연 창에는 별도의 ID가 있고 첫 창을 닫아도 접근할 수 있습니다.

```sh
gladterm cli --window 12345 list --json
gladterm cli --window 12345 set-window-title "Backend"
gladterm cli --window 12345 split-pane --bottom --cwd "$PWD" -- /bin/bash -i
gladterm cli --window 12345 activate-tab --tab-index 1
```

명령 앞에 `--window ID`를 넣으세요. 직접 지정한 창이 `GLADTERM_WINDOW`와 세션 힌트 `GLADTERM_SESSION`보다 우선합니다. 대상을 하나로 정할 수 없으면 창 ID를 직접 지정하세요. `list-windows`는 로컬 데스크톱 창을 모두 찾으며 창 ID를 받지 않습니다. 데스크톱 명령과 스크립트는 로컬에서 실행합니다. 전역 옵션 `--socket`은 세션 서비스를 선택하며 이 명령에는 적용되지 않습니다.

### 창 명령

`gladterm cli [--window ID] COMMAND`를 사용하세요. 방향은 `left`, `right`, `up`, `down`입니다.

| 명령 | 결과 |
|---|---|
| `list-windows [--json]` | 창 및 각 창의 창 영역. JSON은 창 객체 배열을 반환합니다. |
| `list [--json]` | 창 하나. 활성 로컬 터미널이 선택되어 있으면 표에 `*`로 표시합니다. 두 목록 명령 모두 `--format table`과 `--format json`도 지원합니다. |
| `chat claude`, `chat codex` 또는 `chat opencode` | 현재 디렉터리의 새 탭에 [채팅 열기](agents.md#open-chat-from-your-shell) 및 창 영역 번호 출력. 호출한 셸이 계속 활성 로컬 창 영역을 제어하고 있어야 합니다. |
| `spawn [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | 탭을 열고 창 영역 번호를 출력합니다. JSON은 새 창 영역 객체를 반환합니다. |
| `split-pane [SIDE] [--cwd DIR] [--json] [-- PROGRAM ARG ...]` | 활성 창 영역을 분할합니다. `--top`, `--bottom`(기본값), `--left` 또는 `--right`를 선택하세요. `--horizontal`도 오른쪽으로 분할합니다. 출력은 `spawn`과 같습니다. |
| `activate-pane --pane-id N` | 선택한 창 영역에 포커스를 둡니다. |
| `activate-tab --tab-index N` | 1부터 센 N번째 탭으로 전환합니다. |
| `set-tab-title TITLE` | 활성 탭 이름을 바꿉니다. `""`를 사용하면 기본 이름으로 복원합니다. |
| `set-window-title TITLE` | 탭이나 창 영역에 관계없이 창 자체의 제목을 변경합니다. 다시 활성 세션을 따라가게 하려면 `""`를 사용하세요. |
| `get-pane-direction DIRECTION` | 인접한 창 영역의 번호를 출력합니다. 인접 영역이 없으면 출력하지 않습니다. |
| `activate-pane-direction DIRECTION` | 인접 창 영역으로 포커스를 이동합니다. |
| `zoom-pane` | 분할 레이아웃에서 확대 상태를 전환합니다. |
| `move-pane-to-new-tab` | 프로그램을 계속 실행하면서 분할 창 영역을 독립 탭으로 옮깁니다. |
| `adjust-pane-size SIZE` | `wider`, `narrower`, `taller` 또는 `shorter`로 가장 가까운 해당 구분선을 한 단계 이동합니다. |
| `get-text [--pane-id N]` | 현재 표시된 터미널 격자의 텍스트를 출력합니다. 기본 대상은 활성 창 영역입니다. |
| `send-text --pane-id N TEXT` | 명시적으로 선택한 활성 창 영역에 인수 하나를 붙여넣습니다. Enter를 추가하지 않습니다. |
| `perform ACTION` | `tab.next` 또는 `pane.rotate`와 같이 이름이 지정된 데스크톱 동작을 호출합니다. |

`spawn`과 `split-pane`에서는 GladTerm의 모든 옵션을 `--` 앞에 넣으세요. 그 뒤의 단어들은 그대로 인수 벡터가 됩니다. 프로그램을 생략하면 기본 셸을 시작합니다. CLI는 상대 `--cwd` 경로를 자신의 현재 디렉터리 기준으로 해석합니다. 창 영역 번호가 반환되면 창 영역이 만들어졌음을 뜻합니다. 프로그램은 아직 시작 중일 수 있습니다.

**제목.** 최대 80자의 한 줄을 사용하세요. GladTerm은 앞뒤 공백을 제거합니다. 사용자 지정 창 제목은 지우거나 창을 닫을 때까지 유지됩니다. 해당하는 경우 여전히 SSH 대상 및 관찰 상태가 표시됩니다. 대화 상자는 자체 제목을 잠시 표시합니다. 탭 이름표는 독립적으로 유지됩니다.

**JSON 필드.** 각 창에는 `window`(숫자 창 ID), `title`(사용자 지정 창 제목, 자동이면 null), `panes`(배열)가 있습니다. 각 창 영역에는 `pane`, `session`, `instance`(서비스 식별자), `tab`(1부터 시작하는 위치), `title`(탭 이름표), `active`, `watching`, `rows`, `cols`가 있습니다. 스크립트에서는 JSON 형식을 사용하세요. 제목은 표시용 텍스트이며 변경될 수 있습니다.

**범위.** 클립보드 동작, `terminal.clear_scrollback`, `tab.close`, `tab.close_others`, `tab.close_right`에는 데스크톱에서 사용자 조작이 필요합니다. 다른 창 영역을 배치하거나 선택할 수 있는 명명된 데스크톱 동작에는 로컬 세션만 있는 창이 필요합니다. SSH 세션이 섞인 창에서는 로컬 창 영역 ID를 명시하고 먼저 로컬 세션을 선택하세요. 방향을 선택할 수 없거나 해당 구분선이 없으면 오류를 반환합니다.

**입력 및 개인정보 보호.** 먼저 원래 화면을 읽고 활성 프로그램을 확인하세요. `get-text`에는 비공개 정보가 들어 있을 수 있으며, 터미널 이스케이프 시퀀스나 채팅 카드, 전체 대화 기록이 아닌 격자의 스냅샷을 반환합니다. 비활성 창 영역에는 이전 프레임이 표시될 수 있습니다. 화면 텍스트를 승인 요청에 응답할 권한의 근거로 삼지 마세요. `send-text`에는 창 영역 ID가 필요하며 줄 바꿈을 포함한 제어 문자를 거부하고 데스크톱의 붙여넣기 검사를 따릅니다. TUI에서는 문자 하나로도 동작이 실행될 수 있습니다. 명령 인수 및 셸 기록에 비밀 정보를 넣지 마세요.

**오류.** 모든 오류의 종료 코드는 1이며 창의 응답을 받지 못한 경우에만 4입니다. 서비스 연결이 끊겨 창이 `spawn` 또는 `split-pane`에 오류로 응답하면 이때도 코드는 1입니다. 이 경우 프로그램이 실행 중일 가능성은 응답 텍스트로만 알 수 있습니다. 응답을 받지 못하면 실제로 무슨 일이 일어났는지 판단하기 전에 `gladterm cli list`와 `gladterm list --details`를 확인하세요. 실행 또는 붙여넣기를 반복하면 중복으로 이루어질 수 있습니다.

### 동작

```sh
gladterm actions
gladterm actions --json
gladterm actions --markdown
gladterm cli perform tab.next
```

일반 목록은 식별자, 표시 이름, 기본 단축키를 보여 줍니다. JSON은 `action`, `group`, `title`, `detail`, `keys`가 있는 배열을 반환합니다. Markdown은 같은 목록을 읽기 좋은 형식으로 보여 줍니다. 상황에 따라 달라집니다. 어떤 동작에는 분할 상태, 활성 선택 영역 또는 사용할 수 있는 데스크톱 기능이 필요할 수 있습니다. 대화 상자를 여는 동작에는 여전히 사용자의 조작이 필요합니다.

### 키보드 단축키

**Ctrl+Shift+P**로 이름, ID 또는 단축키별로 동작을 찾으세요. **Ctrl+Alt+K**로 단축키를 편집합니다. 키 바인딩을 기록할 때 **Delete**로 할당을 해제하고 **Backspace**로 기본값을 복원하며 **Esc**로 취소합니다. 키보드 단축키에서 **모든 단축키 초기화**를 클릭하거나 **Alt+R**을 누르고 확인하면 사용자 지정 바인딩을 모두 지울 수 있습니다. **Ctrl+Alt+H**로 도움말을 엽니다.

직접 편집하려면 `~/.config/gladterm/keys.json` 또는 설정 루트의 절대 경로가 있을 때 `$XDG_CONFIG_HOME/gladterm/keys.json`을 사용하세요. 기존 객체에 항목을 병합하세요. 저장하면 열린 창에서 [파일을 적용](guide/configuration.md#changes-from-other-programs)합니다.

```json
{
  "tab.new": "ctrl-shift-y",
  "pane.zoom": ""
}
```

각 항목은 해당 동작의 모든 기본 단축키를 대신합니다. 키가 여러 개면 목록을 사용하세요. 빈 문자열은 키 바인딩을 지웁니다. 항목을 제거하면 기본값으로 돌아갑니다. 키에 Ctrl 또는 Alt를 조합하세요. Esc, F5, F6, Ctrl+Shift+E 및 Shift 없는 Alt+1부터 Alt+9까지는 예약되어 있습니다. 저장하기 전에 키 충돌을 해결하세요. GladTerm은 사용할 수 없는 항목을 건너뛰고 [명령 팔레트에 이름을 표시](guide/configuration.md#keyboard-shortcuts)합니다.

## 신뢰하는 Lua 스크립트

`gladterm lua [--window ID] FILE [ARG ...]`를 실행하세요. GladTerm은 실행기에서 파일을 Lua 5.4 소스로 불러옵니다. `arg[0]`은 파일 이름, `arg[1]`은 첫 추가 인수입니다. 전역 `gladterm` 테이블은 스크립트 전체에서 선택한 창 하나를 대상으로 합니다. 점 표기법으로 호출하세요.

예를 들어 다음 내용을 `project.lua`에 저장한 뒤 로컬 창을 열고 `gladterm lua project.lua "$PWD"`를 실행하세요.

```lua
local g = gladterm
local directory = assert(arg[1], "Pass an absolute project path")
local editor = g.spawn({ cwd = directory, argv = { "vim" } })
g.set_tab_title("Project")
g.split_pane({ direction = "right", cwd = directory })
g.activate_pane(editor.pane)
print("Editing in pane " .. editor.pane)
```

이 예제를 사용하려면 호스트에 Vim이 필요합니다. [examples/window.lua](../examples/window.lua)는 편집기에 의존하지 않고 셸 3개인 레이아웃을 구성합니다.

| Lua 호출 | 반환값 또는 효과 |
|---|---|
| `gladterm.list_windows()` | 로컬 창 테이블 배열 |
| `gladterm.list()` | `panes`를 포함하는 선택된 창 테이블 |
| `gladterm.spawn(opts)` | 새 탭의 새 창 영역 테이블 |
| `gladterm.split_pane(opts)` | 분할 시 새 창 영역 테이블 |
| `gladterm.activate_pane(pane)` | 숫자 ID로 창 영역에 포커스 |
| `gladterm.activate_tab(tab)` | 1부터 시작하는 위치로 탭에 포커스 |
| `gladterm.set_tab_title(title)` | 활성 탭 이름 변경 |
| `gladterm.set_window_title(title)` | 선택한 창 이름 변경. `""`를 전달하면 자동 제목 복원. |
| `gladterm.get_pane_direction(direction)` | 인접 창 영역 번호 또는 `nil` |
| `gladterm.get_text(pane)` | 격자 텍스트를 문자열로 반환. 인수를 생략하면 활성 창 영역을 대상으로 함. |
| `gladterm.send_text(pane, text)` | CLI와 같은 검사 후 붙여넣기 |
| `gladterm.actions()` | 테이블 배열 형태의 동작 목록 |
| `gladterm.perform(id)` | 데스크톱 동작 호출 |
| `gladterm.command(name, args, options)` | [명령 참조](commands.md)에 있는 임의 명령의 결과 |

`command`는 `gladterm`을 제외한 이름, 이름으로 지정한 인수들 및 대상을 받습니다. JSON 필드를 테이블로 반환하며 스트림은 배열로 반환합니다.

```lua
local panes = gladterm.command("pane list").panes
gladterm.command("pane split", { side = "right", size = "40%" }, { pane = panes[1].pane, focus = true })
```

옵션은 `pane`, `session`, `tab`, `current`, `focus`입니다. [에이전트 권한](#permissions-of-agents)이 적용됩니다.

두 실행 함수는 인수 없이 호출하거나 선택적 `cwd`(절대 디렉터리 경로)와 `argv`(실행 파일로 시작하는 문자열 배열)를 갖는 테이블을 받을 수 있습니다. `split_pane`만 `direction`을 받으며 `"left"`, `"right"`, `"up"`, `"down"`(기본값) 중 하나입니다. 창과 창 영역의 테이블에는 위의 JSON 필드를 사용합니다. Lua 배열은 1부터 시작합니다. JSON null은 `nil`이 됩니다.

세션 번호는 실행 중인 서비스에 속합니다. 서비스가 다시 시작되면 스크립트가 터미널 목록을 조회하거나 새 터미널을 열 때까지 이전 번호를 쓴 `terminal` 명령은 실패합니다. 호출은 순서대로 실행됩니다. 호출 사이에 다른 사용자나 로컬 키보드가 포커스를 변경할 수 있습니다. 창 영역을 선택할 때는 반환된 창 영역 ID를 사용하세요. 오류는 Lua 오류를 발생시키며 `pcall`로 처리하지 않으면 스크립트를 중지합니다. 앞서 이루어진 변경 사항은 유지됩니다. 스크립트는 사용자 계정과 같은 파일 및 프로세스 접근 권한을 가집니다. 실행하기 전에 코드와 가져오는 모듈을 검토하세요.

### 시작할 때

데스크톱 레이아웃을 지정하려면 `~/.config/gladterm/window.lua`를 사용하세요. 절대 경로인 `XDG_CONFIG_HOME`을 사용한다면 그 안의 `gladterm` 하위 디렉터리를 사용하세요. 먼저 파일을 수동으로 실행해 동작을 확인하세요. 최소 예제로 다음 줄을 `window.lua`에 저장해 보세요.

```lua
gladterm.set_tab_title("Work")
```

로컬 `gladterm open`은 `-- PROGRAM ...`을 지정했을 때도 GPUI 창마다 이 스크립트를 한 번 실행합니다. 명령 없이 `gladterm`만 실행할 때도 새 로컬 셸을 시작하면 이 스크립트를 실행합니다. GladTerm은 새 창을 대상으로 삼도록 `GLADTERM_WINDOW`를 제공합니다. 재연결, 복원, 관리형 채팅 시작, `--detach`, 명시적 `--socket` 및 추가 탭은 이 훅을 건너뜁니다. 파일을 제거하면 비활성화되며 한 번만 건너뛰려면 `GLADTERM_NO_STARTUP=1 gladterm open`을 사용하세요.

[`startup.lua`](extensions/startup.md)는 서비스 호스트의 PTY별 환경 및 명령 변경을 처리합니다. 레이아웃 스크립트로 여러 PTY를 시작할 수 있으며 각각 자신의 시작 훅을 사용합니다. 실행 중인 서비스는 자체 시작 환경을 사용합니다. `GLADTERM_NO_STARTUP=1`로 새 서비스를 시작하면 PTY별 훅도 비활성화됩니다.

## 호스트 세션 관리

이 명령들은 세션과 창을 시작합니다. 직접 세션을 종료하지 않는 한 창이 닫힌 뒤에도 세션은 계속 실행됩니다. `gladterm close ID`는 세션을 종료하고 기록을 삭제합니다. 같은 서비스에서는 이 번호를 다시 사용하지 않습니다. `gladterm list`에 세션이 하나도 표시되지 않으면 `gladterm stop`으로 세션이 없는 서비스를 종료합니다. 다음에 실행하면 1부터 세는 새 서비스가 시작됩니다. 서비스 없이 버전과 소스 커밋을 출력하려면 `gladterm --version`을 실행하세요.

`gladterm [--socket PATH] COMMAND`를 실행하세요. 명령을 지정하지 않으면 GladTerm은 [마지막 창을 복원](guide/workspace.md#restore-a-window)하거나 셸 하나를 시작합니다. `gladterm open`을 명시적으로 실행하면 저장된 레이아웃과 창의 위치 및 크기를 변경하지 않고 새로 시작합니다. 기본 실행기와 로컬 프로그램 시작은 필요할 때 서비스를 시작합니다. `--socket PATH`를 지정하면 서비스 소켓을 명시적으로 선택하고 자동 시작을 비활성화합니다. SSH 포워딩 및 호스트 경로는 [원격 액세스](remote.md)를 참조하세요.

| 명령 | 효과 |
|---|---|
| `serve [--engine ENGINE]` | 포그라운드에서 서비스를 실행합니다. `ENGINE`은 `libghostty`(기본값) 또는 `alacritty`이며 이전 버전의 창에 속한 세션처럼 [**터미널 엔진** 설정](guide/configuration.md)이 없는 세션에만 적용됩니다. [libghostty 없이 빌드](vt.md)하면 항상 Alacritty를 사용합니다. |
| `stop` | 보존된 세션이 남아 있지 않을 때만 기본 로컬 서비스를 종료합니다. |
| `list` | 세션 ID, PID, 종료 상태 및 제어 상태를 나열합니다. |
| `list --details` | 프로그램, 상태, 제어 상태 및 프로젝트를 표시합니다. |
| `list --json` | 인스턴스와 세션이 포함된 서비스 개요를 출력합니다. |
| `open [OPTIONS] [-- PROGRAM ARG ...]` | 새 세션을 시작합니다. 기본값은 셸입니다. 데스크톱을 시작하기 전에 ID를 출력합니다. |
| `attach ID [--watch] [VIEW OPTIONS]` | 보존된 세션을 엽니다. 읽기 전용 탭에는 `--watch`를 사용하세요. |
| `explain ID [--screen]` | 에이전트의 상태를 결정한 이벤트 소스 또는 [화면 규칙](agents.md#status-of-agents-without-events)을 출력합니다. `--screen`은 규칙이 읽은 텍스트, 제목, 진행 상황을 추가합니다. |
| `wait ID --until STATE[,STATE...] [--timeout SECONDS]` | [상태 대기](#wait-for-a-status). 입력은 절대 보내지 않습니다. |
| `close ID` | 호스트 세션을 종료하고 제거합니다. 먼저 작업을 저장하고 서비스와 ID를 확인하세요. |
| `mobile [--control]` | 휴대전화 클라이언트용 SSH 강제 명령입니다. 명시적으로 제어를 허용하지 않으면 읽기 전용입니다. |

`gladterm --no-plugins`, `open --no-plugins`, `attach --no-plugins`는 [폴더 플러그인](worker.md#plugins-in-folders-experimental) 없이 창을 시작합니다. 새 세션에는 `--cd DIR`, `--workspace NAME`, `--detach`를 지정할 수 있습니다. 로컬 세션은 기본적으로 호출자의 디렉터리에서 시작합니다. `--socket`을 사용한다면 `open --cd`에 호스트의 절대 디렉터리 경로를 지정하거나, 생략해서 호스트 기본값을 사용하세요. 작업 공간으로 시작 디렉터리가 서로 다른 세션을 한데 묶을 수 있습니다. `--detach`는 세션 ID를 출력하고 창을 열지 않은 채 반환합니다. 나중에 연결할 때 보기를 선택하세요.

```sh
id=$(gladterm open --workspace Build --cd "$PWD" --detach -- /bin/bash)
gladterm list --details
gladterm attach "$id"
```

데스크톱에는 `--ui gpui`, 참조용 격자에는 `--ui gtk`를 사용하세요. 제어권을 가져오지 않고 세션을 관찰하려면 `--watch`를 사용하세요.

### 상태 대기

`gladterm wait`는 세션이 지정된 상태 중 하나가 되는 즉시 반환하며 그 상태를 출력합니다.

```sh
gladterm wait 5 --until ready,approval --timeout 600
```

| 상태 | 의미 |
|---|---|
| `approval` | 에이전트가 승인이나 응답을 요청합니다. `approval` 또는 `blocked`를 출력합니다. |
| `ready` | 에이전트가 메시지를 기다립니다. `ready` 또는 `completed`를 출력합니다. |
| `working` | 에이전트가 작업 중입니다. |
| `failed` | 이를 보고할 수 있는 에이전트에서 턴이 실패했거나 중단되었습니다. `failed` 또는 `interrupted`를 출력합니다. |
| `exited` | 프로그램이 종료되었습니다. 세션은 아직 존재합니다. |

| 종료 코드 | 의미 |
|---|---|
| 0 | 세션이 지정 상태 중 하나에 도달했습니다. |
| 1 | 인수가 유효하지 않거나 서비스에 연결되지 않았습니다. |
| 2 | 제한 시간을 초과했습니다. |
| 3 | 세션이 닫혔거나 알 수 없거나, 다른 상태를 기다리는 도중에 종료되었습니다. 에이전트가 약 5초 전에 종료되었거나, 포그라운드에서 벗어났거나, 교체된 경우도 마찬가지입니다(`exited`도 함께 기다리는 경우는 제외). |
| 4 | 5초 동안 상태를 알 수 없었습니다. 예를 들어 알려진 에이전트가 아니거나 규칙에서 파악할 수 있는 내용이 표시되지 않는 경우입니다. `exited`도 함께 기다리는 경우에는 이 검사가 비활성화됩니다. |

`gladterm agent wait`는 창 영역이나 명령을 호출한 터미널에 대해 같은 작업을 합니다.

이 명령은 초당 두 번 서비스에 확인하며 아무도 기다리지 않을 때는 리소스를 사용하지 않습니다. 약 1초보다 짧은 상태는 확인하지 못하고 지나갈 수도 있습니다. **화면을 읽어 얻은 `ready`는 프롬프트가 표시되었음을 뜻할 뿐 작업이 끝났거나 결과가 올바르다는 뜻은 아닙니다.** 결과 자체를 확인하세요.

### 에이전트 및 플러그인

| 명령 | 효과 |
|---|---|
| `gladterm claude`, `gladterm codex` | 비공개 로컬 이벤트로 채팅을 연결해 원래 프로그램을 시작합니다. |
| `gladterm inline claude`, `gladterm inline codex` 또는 `gladterm inline opencode` | [현재 셸에서 채팅 열기](agents.md#bash-and-zsh-shortcuts). 셸은 프로그램의 종료를 기다립니다. Codex와 OpenCode는 `--` 뒤의 대화형 옵션을 받습니다. 예: `gladterm inline codex -- --sandbox read-only`. |
| `gladterm inline NAME --acp [--resume ID] [-- ARG ...]` | 현재 창 영역에서 로컬 ACP 서버를 시작합니다. **ACP 나가기**로 셸에 돌아갑니다. |
| `gladterm run NAME [-- ARG ...]` | 설치된 `NAME.chat.lua`를 실행합니다. |
| `gladterm run NAME --native [-- ARG ...]` | `claude`, `codex` 또는 [`opencode`](agents.md#opencode-in-chat)에 대한 내장 통합 기능을 선택합니다. 다른 이름은 설치된 Lua 어댑터를 사용합니다. Claude Code와 Codex의 내장 통합 기능에는 추가 인수를 전달할 수 없습니다. |
| `gladterm run NAME --acp [-- ARG ...]` | 로컬 `opencode acp`, `claude-agent-acp`, `codex-acp` 또는 PATH상의 절대 디렉터리에서 찾은 다른 이름의 stdio 에이전트를 실행합니다. |
| `gladterm run NAME --acp --list-sessions [TEXT] [--cd DIR] [-- ARG ...]` | PTY 없이 디렉터리에 저장된 대화를 나열합니다. 선택적 텍스트로 표시된 제목과 ID를 대소문자 구분 없이 필터링합니다. |
| `gladterm run NAME --acp --resume ID [--cd DIR] [--detach] [-- ARG ...]` | 에이전트 세션 ID로 [저장된 ACP 대화 이어가기](agents.md#continuing-a-saved-acp-conversation). |
| `gladterm plugin list` | 설치된 플러그인을 표시합니다. |
| `gladterm plugin install NAME.chat.lua` | 신뢰하는 [채팅 어댑터](extensions/chat.md)를 명령 시작 당시의 상태 그대로 설치합니다. 업데이트하기 전에 기존 파일을 검토하세요. |
| `gladterm plugin install FOLDER` | [폴더 플러그인](worker.md#plugins-in-folders-experimental)을 설치합니다. 꺼진 상태로 유지됩니다. |
| `gladterm plugin remove NAME` | `length.chat.lua`처럼 확장명을 포함한 설치된 파일 이름으로, 또는 꺼져 있는 폴더 플러그인의 ID로 제거합니다. |
| `gladterm plugin replay NAME EVENTS.jsonl` | 로컬 기록을 사용해 설치된 채팅 어댑터를 오프라인으로 미리 봅니다. |

에이전트를 시작할 때 위의 새 세션 플래그를 사용할 수 있습니다. 단순히 프로세스만 시작하려면 `gladterm open -- claude` 또는 `gladterm open -- codex`를 사용하세요. 이벤트 처리에 대해서는 [에이전트 통합](agents.md)을, 어댑터, 스크립트 및 플러그인 개발에 대해서는 [확장 기능 가이드](extensions/README.md)를 참조하세요.
