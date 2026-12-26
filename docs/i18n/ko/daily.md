# Linux의 GladTerm Daily

같은 계정에서 **GladTerm Daily**를 작업 세션에 사용하면서
`./gladterm`을 다시 빌드하고 테스트하세요. Daily는 선택한 빌드의 로컬 복사본입니다.
다시 설치할 때만 업데이트됩니다.

## 설치 및 시작

검증한 [Linux 미리보기 아카이브](linux-release.md#install-a-preview-archive)의 압축을 푼 디렉터리에서 `./scripts/install.sh --daily`를 실행한 다음 `~/.local/bin/gladterm-daily`를 실행하세요. 미리보기 버전이 Daily 프로필에 설치됩니다.

소스 코드로 설치하려면 같은 체크아웃에서 두 부분을 모두 빌드해야 합니다.
도구 체인과 의존성은 [데스크톱 가이드](../native-ui/README.md)를 참조하세요.

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh --daily
~/.local/bin/gladterm-daily
```

**GladTerm Daily**를 열면 마지막 창을 다시 사용할 수 있습니다.
최초 실행 시 터미널 하나가 열립니다. 설치본마다 [시작 설정](guide/configuration.md#startup)을 별도로 지정하세요.
실행기를 오른쪽 클릭하고 **New terminal window**를 선택하면 저장된 레이아웃을 건드리지 않고 새 셸을 열 수 있습니다.
`~/.local/bin`이 `PATH`에 포함되어 있다면 다음 명령도 사용할 수 있습니다.

| 수행할 작업 | Daily | 개발용 체크아웃 |
|---|---|---|
| 마지막 창 다시 열기 | `gladterm-daily` | `./gladterm` |
| 셸 시작 | `gladterm-daily open` | `./gladterm open` |
| 세션 확인 | `gladterm-daily list` | `./gladterm list` |
| 편집기로 파일 열기 | `gladterm-daily edit FILE...` | `./gladterm edit FILE...` |
| 세션 1에 다시 연결 | `gladterm-daily attach 1` | `./gladterm attach 1` |
| 데스크톱 창 찾기 | `gladterm-daily cli list-windows` | `./gladterm cli list-windows` |

파일 관리자는 **Open with**에서 **GladTerm Daily**를 별도의 프로그램으로 표시합니다. 이 프로그램으로 연 파일은 Daily 창에서 열립니다.

세션 번호는 하나의 서비스 안에서만 유효합니다. 세션을 닫기 전에 명령과
세션 목록을 확인하세요. 일반 `gladterm` 설치본은
`./gladterm`과 개발 프로필을 공유합니다. 도움말의 예제에서 Daily를 대상으로 하려면
`gladterm` 대신 `gladterm-daily`를 사용하세요.

데스크톱 창 전환기에서 Daily 창을 구별하려면 해당 창의 셸에서
`gladterm-daily cli set-window-title "Daily"`를 실행하세요.

각각 어떤 빌드를 사용하는지 확인하려면 `gladterm-daily --version`과
`./gladterm --version`을 비교하세요. Git 체크아웃에서 만든 빌드에는 커밋 정보가 포함됩니다.
커밋되지 않은 변경 사항은 표시되지 않습니다. 실행 중인 서비스는 설치된 파일보다 오래된 버전일 수 있습니다.

Daily의 기본 로컬 Bash 또는 Zsh 셸을 새로 열고 인수 없이 `claude` 또는 `codex`를 입력하세요. 원래 인터페이스가 먼저 열립니다. **F6**을 누르면 같은 창 영역에서 채팅으로 전환합니다. **F6**을 다시 눌러 터미널로 돌아가고 에이전트를 정상 종료하면 같은 셸에서 작업을 이어갈 수 있습니다. 채팅이 열려 있는 상태에서 에이전트가 종료되면 입력이 일시 중지되고 초안은 탭에 남습니다. 계속하려면 터미널을 클릭하세요.

**새 Codex**에서는 서식 있는 응답이 표시되는데 `codex`를 입력하면 채팅에 터미널의 복사본만 표시되는 경우, 새 기본 셸에서 `type codex`를 실행하세요. [셸 단축 명령](agents.md#bash-and-zsh-shortcuts)은 함수 형태여야 합니다. 업데이트한 이후에도 오래된 서비스는 단축 명령 없이 셸을 시작할 수 있습니다. 세션을 종료할 준비가 되면 [서비스를 업데이트하세요](#update-or-remove). 그 전까지 **새 Codex**를 사용하면 별도의 관리형 대화를 시작할 수 있습니다.

`opencode`를 입력하면 [채팅과 함께 TUI가 열립니다](agents.md#opencode-in-chat). 인식되는 다른 ACP 프로그램은 탭을 오른쪽 클릭하고 **새 ACP 대화**를 선택하면 새 탭에 별도의 대화를 열 수 있습니다. 현재 셸에서 ACP를 직접 실행하려면 `gladterm-daily inline opencode --acp`를 사용하세요. 대기 상태이고 초안이 비어 있을 때 **ACP 나가기**를 선택하세요.

Claude Code 및 Codex에서는 기존의 별칭과 함수가 우선합니다. 지원되는 Codex 옵션은 구조화된 채팅을 유지합니다. 하위 명령, 그 밖의 인수, 파이프, 리디렉션, 명시적 실행 명령은 자동 통합을 건너뜁니다. Daily는 개인 시작 파일을 변경하지 않습니다. 기존 셸은 현재의 정의를 유지합니다. 별칭, CLI 직접 사용, 수동 설정, 사용 안 함 설정은 [Bash 및 Zsh 단축 명령](agents.md#bash-and-zsh-shortcuts)을 참조하세요.

## 별도로 유지되는 항목

| Daily 파일 | 기본 위치 |
|---|---|
| 바이너리 및 도우미 프로그램 | `~/.local/lib/gladterm-daily/` |
| 메뉴 항목 | `~/.local/share/applications/gladterm-daily.desktop` |
| 설정, 키, 호스트, 플러그인, `startup.lua`, `window.lua` | `~/.config/gladterm-daily/` |
| 마지막 창 레이아웃 | `~/.local/state/gladterm-daily/last-window.json` |
| 마지막 검색 입력 | `~/.local/state/gladterm-daily/search.json` |
| 세션 및 데스크톱 제어 소켓 | `$XDG_RUNTIME_DIR/gladterm-daily-<uid>/` |

메뉴 항목 및 아이콘은 `XDG_DATA_HOME`을 따릅니다. 설정과 상태는
절대 경로의 `XDG_CONFIG_HOME`과 `XDG_STATE_HOME`을 따릅니다. 런타임 기본 경로는
`XDG_RUNTIME_DIR`이 설정되어 있지 않을 경우 `/tmp`입니다.

GladTerm은 실제 실행 파일이 있는 디렉터리를 기반으로 프로필을 선택합니다.
설치된 디렉터리의 이름을 변경하지 마세요. Daily는 자체 기본값으로 시작합니다.
기존 사용자 지정을 재사용하려면 신뢰할 수 있는 파일만 해당 설정 디렉터리로 복사하세요.
[플러그인](worker.md)과 [자동화](automation.md)에는 `gladterm-daily`를 사용하세요.
Lua 및 MCP도 포함됩니다. Daily 셸 안에서도 체크아웃의 `./gladterm`은
여전히 개발 프로필을 대상으로 합니다. 여러 프로필에 걸쳐 자동화하려면 대상 프로필의 창 목록에 있는
`--window ID`로 창을 명시적으로 지정하세요.

셸과 프로그램에는 평소 사용하는 홈 및 XDG 환경이 유지됩니다. 두 프로필은 모두
본인 계정으로 실행되며 같은 프로젝트, 셸 설정 및 CLI 로그인에 접근할 수 있습니다.
명시적 [시작 설정 덮어쓰기](startup.md)는 해당 환경을 상속한 서비스에
여전히 적용됩니다. `--socket`을 명시하면 데스크톱 프로필과 관계없이
서비스를 선택합니다. [원격 접근](remote.md)에는 호스트의 실제 소켓을 사용하세요.
Daily 소켓 경로를 확인하려면 호스트에서 서비스와 동일한 환경으로 다음 명령을 실행하세요.

```bash
printf '%s/gladterm-daily-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
```

일시적으로 LAN에서 공유하려면 Daily에서 **Ctrl+Shift+H**를 누르고 [SSH 없이 페어링하기](remote.md#pair-without-ssh)를 따르세요. SSH로 반복 접근하는 경우 [모바일 보조 앱](../mobile/README.md)은
기본적으로 표준 프로필용 제한된 명령을 생성합니다. 휴대전화를 Daily와 페어링하려면
호스트에서 해당 명령의 실행 파일만 `~/.local/bin/gladterm-daily`로 변경하세요.
제한 조건, `mobile` 인수 및 선택한 권한은 그대로 유지하세요. SSH 로그인에서
Daily와 같은 런타임 디렉터리를 사용하는지 확인하세요.

## 업데이트 또는 제거

업데이트하려면 새 빌드로 Daily 설치 절차를 반복하세요. 이전의 압축을 푼 디렉터리나 컴파일한 체크아웃은 되돌릴 때 쓸 수 있도록 보관하세요. 기존 창 및 세션은
지금 사용 중인 버전으로 계속 실행됩니다. 서비스도 전환하려면 작업을 마치고
더 이상 필요하지 않은 Daily 세션을 닫은 후 창을 종료하세요.
`gladterm-daily list`로 확인한 다음 `gladterm-daily stop`을 실행하세요.
세션이 남아 있다면 서비스 중지를 거부합니다. 다음에 `gladterm-daily`를 실행하면 설치된 빌드가 시작됩니다.

복사본을 제거하려면 먼저 대기 중인 서비스를 중지한 후
`./scripts/install.sh --daily --uninstall`을 실행하세요. 설치된 파일,
명령, 메뉴 항목과 아이콘이 삭제됩니다. 설정, 플러그인, 레이아웃 및 실행 중인
프로세스는 건드리지 않습니다.

제거 후 이전 버전으로 돌아가려면 보관한 이전 디렉터리에서 `./scripts/install.sh --daily`를 실행하세요. 백업을 만들거나 복원할 때는 위의 Daily 설정 및 상태 경로를 사용하세요.

사용 중인 세션을 건드리지 않고 두 빌드를 함께 테스트하려면 빌드 후
`native-ui/tests/run.sh native-ui/tests/daily_install.py`를 실행하세요.
이 테스트는 임시 홈과 비공개 X 디스플레이를 사용합니다.
