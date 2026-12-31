# 다른 ACP 에이전트 실행하기

[현재 터미널 창 영역](agents.md#bash-and-zsh-shortcuts)에서 사용하려면 이 예제의 `gladterm run` 대신 `gladterm inline`을 사용하세요. 터미널에서 원래 ACP CLI를 실행하면 자체 TUI가 열린 채로 유지됩니다. 해당 탭을 오른쪽 클릭하고 **새 ACP 대화**를 선택해 새 탭에서 별도의 대화를 시작하세요.

로컬 데스크톱 창에서 더하기 버튼(**+**) 위에 마우스를 올리세요. 실행기가 열릴 때마다 Claude Code, Codex 및 OpenCode 등 설치된 프로그램을 확인합니다. 실행 가능한 파일만 표시됩니다. 열 위치를 선택한 후 에이전트를 클릭하세요. [GladTerm이 터미널 프로그램을 인식하는](agents.md#launch-from-the-desktop) 에이전트는 해당 터미널에서 시작합니다. ACP를 통한 채팅을 사용하려면 오른쪽 클릭하고 이름이 **ACP**로 끝나는 항목을 선택하세요. ACP 명령만 있는 에이전트는 바로 채팅을 시작합니다. 클릭했을 때 어떤 명령을 실행하는지 확인하려면 에이전트 위에 마우스를 올리세요. 메뉴는 에이전트를 실행하거나 로그인하지 않고 실행 파일의 경로를 확인합니다. VS Code Copilot 설치용 실행 래퍼(shim)는 제외합니다. 실행 파일 이름만으로는 호환성을 판단할 수 없습니다.

GladTerm은 데스크톱의 PATH에 등록된 절대 디렉터리를 먼저 확인한 뒤 `~/.local/bin`, `$NVM_DIR` 또는 `~/.nvm`에 있는 기본 NVM Node.js 설치를 확인합니다. `24`, `24.21`, `v24.21.0`과 같은 숫자로 된 기본값은 일치하는 가장 최신 설치본을 선택합니다. `node` 및 `stable` 별칭은 설치된 최신 버전을 선택합니다. 다른 별칭을 사용하려면 원하는 버전이 PATH에 들어 있는 셸에서 GladTerm을 시작하세요. 이후 `~/.cargo/bin`, `~/.bun/bin`, `~/.local/share/pnpm`, `~/.npm-global/bin`에서도 검색합니다. OpenCode, Kimi Code, Grok는 각각 `~/.opencode/bin`, `~/.kimi-code/bin`, `~/.grok/bin`도 확인합니다. 메뉴에서 실행하면 프로그램의 절대 경로가 서비스에 전달되므로 `codebuddy --acp` 같은 npm 실행기가 그 자체의 Node.js 설치본을 사용할 수 있습니다.

[데스크톱 프리셋](../native-ui/src/tabs/launcher/acp.rs)은 Kimi와 OpenCode의 중복 레지스트리 항목을 합쳐 서로 다른 실행 파일 이름 46개를 지원합니다. Google Antigravity는 [공식 `agy acp` 명령](https://antigravity.google/docs/cli/acp/)을 사용합니다. Antigravity와 OpenCode가 설치되어 있다면 첫 행 마지막에 해당 순서대로 표시됩니다. OpenCode 위에 마우스를 올리면 `OpenCode TUI    opencode`가 표시됩니다. 클릭하면 이 터미널 프로그램이 시작됩니다. 컨텍스트 메뉴의 **OpenCode ACP**는 `opencode acp`를 실행합니다. Claude Agent와 Codex ACP는 각각 별도의 어댑터가 필요합니다. Claude Code 또는 Codex도 설치되어 있다면 해당 아이콘의 컨텍스트 메뉴에서 찾을 수 있습니다. 일반 Claude Code 및 Codex 단축 명령은 원래의 TUI를 실행합니다. 이미 PATH에 있는 디렉터리에 프로그램을 설치했다면 실행기를 다시 여세요. PATH를 변경했다면 해당 환경에서 데스크톱 앱을 다시 시작하세요. 셸 별칭이나 함수는 해당 셸 안에서만 유효합니다. 사용자 지정 실행 파일이나 다른 인수를 쓰려면 명령줄을 사용하세요.

먼저 자체 안내에 따라 신뢰할 수 있는 에이전트를 설치하고 로그인하세요. 프로젝트 디렉터리에서 설치한 실행 파일로 새 대화를 시작합니다. ACP 인수는 두 번째 구분 기호 `--` 뒤에 지정하세요.

```sh
gladterm run freehand --acp -- acp
gladterm run kimi --acp -- acp
gladterm run qodercli --acp -- --acp
gladterm run gemini --acp -- --acp
gladterm run qwen --acp -- --acp --experimental-skills
```

OpenCode, Claude Agent, Codex에는 [내장 명령](agents.md#two-way-acp)을 사용하세요. 이 세 프로그램은 통합 테스트가 있습니다. 다른 프로그램을 실행하는 것만으로 실행 중인 TUI를 새 ACP 세션으로 옮길 수는 없습니다.

[Freehand 0.1.4 이상](https://github.com/microsoft/FreeHand/blob/main/docs/acp.md)은 `freehand acp`를 사용합니다. 먼저 `freehand login`으로 로그인하세요. Freehand는 ACP를 통해 권한을 묻지 않고 로컬 명령을 실행할 수 있습니다. 신뢰할 수 있는 환경에서만 사용하세요. 프로젝트를 격리하려면 컨테이너나 VM을 사용하세요.

## 사용자 지정 ACP 실행기

**설정 → 에이전트**를 열고 **ACP**를 선택하거나 단축키 **Ctrl+,**, **Ctrl+4**, **Alt+2**를 차례로 누르세요. 목록의 처음에 설치된 에이전트가 표시됩니다. 그 외의 프로그램용 프리셋은 **설치되지 않음** 아래에 표시됩니다. 에이전트의 스위치를 끄면 [더하기 메뉴(**+**)에서 숨김 처리할 수 있습니다](agents.md#choose-and-change-agents). **만들기**로 다른 명령을 추가하거나 프리셋을 선택해 명령과 표시 이름 및 로고를 변경하세요. 신뢰할 수 있는 프로그램만 설정하세요. 어댑터를 검사할 때 선택한 실행 파일이 계정 권한으로 실행됩니다.

| 필드 | 예제 | 동작 |
|---|---|---|
| ID | `my-agent` | 터미널에서 채팅 동작을 표시하려면 포그라운드 CLI 명령 이름을 사용하세요. 새 ID를 비워 두면 실행 파일 이름을 사용하며, Windows에서는 확장자를 뺍니다. 프리셋의 ID는 변경할 수 없습니다. |
| 이름 | `My Agent` | 새로 만들기 메뉴, 탭 및 채팅에 표시됩니다. |
| 파일 경로 | `/opt/My Agent/bin/my-agent` | 따옴표 없이 실행 파일 이름 또는 절대 경로를 입력하세요. |
| argv | `serve --stdio --profile 'Local work'` | 공백이 있는 인수에는 따옴표를 사용하세요. Windows에서 백슬래시는 큰따옴표 바로 앞이 아니면 일반 문자입니다. 셸을 호출하지 않으므로 변수, 글롭 패턴 및 파이프는 문자 그대로 처리합니다. 에이전트 자체의 인증 설정을 사용하세요. 인수는 툴팁에 표시되고 일반 텍스트로 저장됩니다. |
| SVG | `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><circle cx="8" cy="8" r="7" fill="teal"/></svg>` | 선택 사항으로 최대 256 KiB의 벡터 이미지를 붙여넣을 수 있습니다. 미리보기를 확인하세요. 외부 파일 및 내장 래스터 이미지는 사용할 수 없습니다. |

**어댑터 확인** 또는 **Ctrl+Enter**는 90초의 제한 시간으로 ACP v1 초기화만 요청합니다. 세션을 만들거나 프롬프트를 보내지 않습니다. 응답에 성공하더라도 로그인이나 모델 접근을 테스트한 것은 아닙니다. **저장** 또는 **Ctrl+S**로 실행기를 모든 창에서 사용할 수 있게 합니다. **버리기**는 양식에서 저장하지 않은 변경 사항을 버립니다. 변경 사항을 저장하거나 버린 뒤에는 **Esc**로 설정을 닫습니다. 더하기 버튼(**+**) 위에 마우스를 올리고 로고를 클릭해 새 대화를 시작하세요. 에이전트에 터미널 프로그램도 있는 경우 로고를 오른쪽 클릭하고 이름이 **ACP**로 끝나는 항목을 선택하세요. 여기에서 설정을 덮어쓰는 것은 ACP 명령만 변경합니다. 터미널 프로그램은 **TUI** 탭에 있습니다.

저장한 항목을 선택하고 **초기화**로 내장 실행기를 복원하거나(스위치의 켜짐/꺼짐 상태는 유지) **제거**로 사용자 지정 실행기를 삭제하세요. 변경 사항을 확인하세요. 기존 프로세스의 실행 인수는 유지됩니다. 프리셋과 다른 필드만 [프로필 설정 디렉터리](guide/configuration.md)의 `acp.json`에 저장됩니다. 명령줄에서 명시적으로 실행하는 경우 자체 인수를 사용합니다.

## 실행 진입점 찾기

다음 후보는 2026년 12월 16일 기준 [ACP 레지스트리](https://github.com/agentclientprotocol/registry)와 [배포 메타데이터](https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json)에서 가져왔습니다. 항목에는 커뮤니티 브리지와 이전 ID도 포함됩니다. 목록에 있다고 해서 호환성, 공급사의 보증 또는 로고 재배포 권리가 확인된 것은 아닙니다.

에이전트 이름에는 식별을 위해 레지스트리 이미지 링크가 제공됩니다. [레지스트리에서는 단색 아이콘을 요구합니다](https://github.com/agentclientprotocol/registry/blob/main/CONTRIBUTING.md). 모든 빌드에서는 사용할 수 있는 경우 새로 만들기, 탭, 채팅에서 동일한 [번들에 포함된 컬러 마크](../NOTICE.md#product-names-trademarks-and-fair-use)를 사용합니다. 일부 항목은 제품군 로고를 사용합니다. Kimi Code에는 Kimi, Cortex Code에는 Snowflake, DeepAgents에는 LangChain 로고를 사용합니다. 표에는 가능한 경우 Linux x86-64용 실행 파일 이름을, 그렇지 않으면 패키지 이름을 표시합니다. 패키지의 경우 문서에서 실제 설치되는 명령을 확인하세요. 패키지 이름과 레지스트리 ID가 반드시 명령 이름인 것은 아닙니다. 이 인수를 사용하기 전에 현재 버전의 도움말을 확인하세요. 인수가 표시되지 않으면 구분 기호를 생략하세요. GladTerm은 표준 입력과 출력으로 통신하는 ACP v1 서버를 요구합니다. 서버에서 모델, 사용량 또는 작업 데이터를 제공하지 않을 수도 있습니다.

| 에이전트 | 레지스트리 ID | 실행 파일 또는 패키지 | 인수 |
|---|---|---|---|
| [Amp](https://cdn.agentclientprotocol.com/registry/v1/latest/amp-acp.svg) | `amp-acp` | `amp-acp` | — |
| [Antigravity](https://cdn.agentclientprotocol.com/registry/v1/latest/antigravity-acp.svg) | `antigravity-acp` | `agy` | `acp --process-per-session` |
| [DeepSeek Harness](https://github.com/deepseek-ai/deepseek-harness/blob/master/docs/cli-help.md) | 로컬 프리셋 | `dsh` | `--profile acp` |
| [Auggie CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/auggie.svg) | `auggie` | `@augmentcode/auggie` (패키지) | `--acp` |
| [Autohand Code](https://cdn.agentclientprotocol.com/registry/v1/latest/autohand.svg) | `autohand` | `autohand` | `--acp` |
| [Bob](https://cdn.agentclientprotocol.com/registry/v1/latest/bob.svg) | `bob` | `@ibm/bob` (패키지) | `acp` |
| [Claude Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/claude-acp.svg) | `claude-acp` | `claude-agent-acp` | — |
| [Cline](https://cdn.agentclientprotocol.com/registry/v1/latest/cline.svg) | `cline` | `cline` (패키지) | `--acp` |
| [CodeBuddy Code](https://cdn.agentclientprotocol.com/registry/v1/latest/codebuddy-code.svg) | `codebuddy-code` | `@tencent-ai/codebuddy-code` (패키지) | `--acp` |
| [Codex](https://cdn.agentclientprotocol.com/registry/v1/latest/codex-acp.svg) | `codex-acp` | `@agentclientprotocol/codex-acp` (패키지) | — |
| [Cortex Code](https://cdn.agentclientprotocol.com/registry/v1/latest/cortex-code.svg) | `cortex-code` | `cortex` | `acp serve` |
| [Corust Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/corust-agent.svg) | `corust-agent` | `corust-agent-acp` | — |
| [crow-cli](https://cdn.agentclientprotocol.com/registry/v1/latest/crow-cli.svg) | `crow-cli` | `crow-cli` | `acp` |
| [Cursor](https://cdn.agentclientprotocol.com/registry/v1/latest/cursor.svg) | `cursor` | `cursor-agent` | `acp` |
| [DeepAgents](https://cdn.agentclientprotocol.com/registry/v1/latest/deepagents.svg) | `deepagents` | `deepagents-acp` (패키지) | — |
| [Devin](https://cdn.agentclientprotocol.com/registry/v1/latest/devin.svg) | `devin` | `devin` | `acp` |
| [DimCode](https://cdn.agentclientprotocol.com/registry/v1/latest/dimcode.svg) | `dimcode` | `dimcode` (패키지) | `acp` |
| [Dirac](https://cdn.agentclientprotocol.com/registry/v1/latest/dirac.svg) | `dirac` | `dirac-cli` (패키지) | `--acp` |
| [Factory Droid](https://cdn.agentclientprotocol.com/registry/v1/latest/factory-droid.svg) | `factory-droid` | `droid` (패키지) | `exec --output-format acp-daemon` |
| [fast-agent](https://cdn.agentclientprotocol.com/registry/v1/latest/fast-agent.svg) | `fast-agent` | `fast-agent-acp` (패키지) | `-x` |
| [Freehand](https://github.com/microsoft/FreeHand/blob/main/docs/acp.md) | 로컬 프리셋 | `freehand` | `acp` |
| [Gemini CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/gemini.svg) | `gemini` | `@google/gemini-cli` (패키지) | `--acp` |
| [GitHub Copilot](https://cdn.agentclientprotocol.com/registry/v1/latest/github-copilot-cli.svg) | `github-copilot-cli` | `@github/copilot` (패키지) | `--acp` |
| [GitLab Duo](https://cdn.agentclientprotocol.com/registry/v1/latest/gitlab-duo.svg) | `gitlab-duo` | `duo-linux-x64` | `acp` |
| [GLM Agent](https://cdn.agentclientprotocol.com/registry/v1/latest/glm-acp-agent.svg) | `glm-acp-agent` | `glm-acp-agent` (패키지) | — |
| [goose](https://cdn.agentclientprotocol.com/registry/v1/latest/goose.svg) | `goose` | `goose` | `acp` |
| [Grok Build](https://cdn.agentclientprotocol.com/registry/v1/latest/grok-build.svg) | `grok-build` | `@xai-official/grok` (패키지) | `agent stdio` |
| [Harn](https://cdn.agentclientprotocol.com/registry/v1/latest/harn.svg) | `harn` | `harn` | `serve acp` |
| [Junie](https://cdn.agentclientprotocol.com/registry/v1/latest/junie.svg) | `junie` | `junie` | `--acp=true` |
| [Kilo](https://cdn.agentclientprotocol.com/registry/v1/latest/kilo.svg) | `kilo` | `kilo` | `acp` |
| [Kimchi](https://cdn.agentclientprotocol.com/registry/v1/latest/kimchi.svg) | `kimchi` | `kimchi` | `--mode acp` |
| [Kimi CLI (이전 버전)](https://cdn.agentclientprotocol.com/registry/v1/latest/kimi.svg) | `kimi` | `kimi` | `acp` |
| [Kimi Code](https://cdn.agentclientprotocol.com/registry/v1/latest/kimi-code.svg) | `kimi-code` | `@moonshot-ai/kimi-code` (패키지) | `acp` |
| [Kiro CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/kiro.svg) | `kiro` | `kiro-cli` | `acp` |
| [MiniMax Code](https://cdn.agentclientprotocol.com/registry/v1/latest/minimax-code.svg) | `minimax-code` | `@minimax-ai/code-acp` (패키지) | `acp` |
| [Minion Code](https://cdn.agentclientprotocol.com/registry/v1/latest/minion-code.svg) | `minion-code` | `minion-code` (패키지) | `acp` |
| [Mistral Vibe](https://cdn.agentclientprotocol.com/registry/v1/latest/mistral-vibe.svg) | `mistral-vibe` | `vibe-acp` | — |
| [Muse Code](https://cdn.agentclientprotocol.com/registry/v1/latest/muse-code.svg) | `muse-code` | `muse` | `acp` |
| [Nova](https://cdn.agentclientprotocol.com/registry/v1/latest/nova.svg) | `nova` | `@compass-ai/nova` (패키지) | `acp` |
| [OpenCode](https://cdn.agentclientprotocol.com/registry/v1/latest/opencode.svg) | `opencode` | `opencode` | `acp` |
| [OpenCode (이전 ID)](https://cdn.agentclientprotocol.com/registry/v1/latest/opencode-v2.svg) | `opencode-v2` | `opencode` | `acp` |
| [pi ACP](https://cdn.agentclientprotocol.com/registry/v1/latest/pi-acp.svg) | `pi-acp` | `pi-acp` (패키지) | — |
| [Poolside](https://cdn.agentclientprotocol.com/registry/v1/latest/poolside.svg) | `poolside` | `pool-linux-amd64` | `acp` |
| [Qoder CLI](https://cdn.agentclientprotocol.com/registry/v1/latest/qoder.svg) | `qoder` | `@qoder-ai/qodercli` (패키지) | `--acp` |
| [Qwen Code](https://cdn.agentclientprotocol.com/registry/v1/latest/qwen-code.svg) | `qwen-code` | `@qwen-code/qwen-code` (패키지) | `--acp --experimental-skills` |
| [siGit Code](https://cdn.agentclientprotocol.com/registry/v1/latest/sigit.svg) | `sigit` | `sigit-linux-amd64` | — |
| [Stakpak](https://cdn.agentclientprotocol.com/registry/v1/latest/stakpak.svg) | `stakpak` | `stakpak` | `acp` |
| [VT Code](https://cdn.agentclientprotocol.com/registry/v1/latest/vtcode.svg) | `vtcode` | `vtcode` | `acp` |
