# GladTerm 사용자 가이드

GladTerm은 Linux, macOS 또는 Windows 호스트의 터미널 세션에서 셸이나 프로그램을 실행합니다. 데스크톱 창은 해당 세션에 연결됩니다. 프로그램이 계속 실행되는 동안 창을 닫거나 나중에 다시 열거나 [다른 컴퓨터로 전환](remote.md)할 수 있습니다.

| 하고 싶은 일 | 시작할 곳 |
|---|---|
| 셸 열기, 빌드 시험, 업그레이드 | [첫 실행](#first-launch) · [설치](#build-and-install) · [업데이트](#update-or-uninstall) · [개발 빌드 분리](#isolate-a-development-build) |
| 복사, 붙여넣기, 검색, 스크린샷 캡처, 입력기 또는 화면 읽기 프로그램 사용, 그림 표시 | [터미널 및 키보드](terminal.md) · [그림](terminal.md#show-pictures) · [스크린샷](terminal.md#save-a-screenshot) · [화면 읽기 프로그램](terminal.md#use-a-screen-reader) |
| Markdown 읽기 또는 에이전트와 작업 | [채팅](terminal.md#chat) |
| 창 정리, 창 영역 분할 또는 파일 편집 | [탭 색상 변경, 복제 또는 다시 열기](workspace.md#arrange-tabs-and-panes) · [탭 또는 창 영역을 새 창으로 이동](workspace.md#move-work-to-another-window) · [고정 도크 분할](workspace.md#split-a-pinned-dock) · [편집기](workspace.md#edit-a-local-file) · [파일 관리자에서 파일 열기](workspace.md#open-files-with-gladterm) · [대용량 파일](large-files.md) · [코드 접기](editing.md#fold-code-in-the-file-editor) · [검색 색인](index.md) · [Git](workspace.md#inspect-git-changes) |
| 그림 편집, 오디오 또는 비디오 재생, 압축 파일 열기 | [그림 편집기](workspace.md#edit-a-picture) · [오디오](workspace.md#play-a-sound-file) · [비디오](workspace.md#play-a-video) · [압축 파일](workspace.md#extract-and-compress-archives) · [Office 문서](workspace.md#preview-an-office-document) · [기타 형식 미리 보기](workspace.md#preview-other-formats) |
| 에이전트 추적 또는 실행 중인 셸 찾기 | [세션 및 알림](workspace.md#sessions-and-notifications) · [재연결 및 복원](workspace.md#reattach-and-restore) · [에이전트 상태](../agents.md#status-of-agents-without-events) · [재시작 후 에이전트 작업 이어 가기](../agents.md#continuing-after-a-restart) |
| 색상, 글꼴, 단축키 또는 시작 설정 변경 | [GladTerm 사용자 지정](../customize.md) · [환경 설정](configuration.md) · [동작 참조](../actions.md) |
| 어댑터 추가 또는 새 세션 동작 변경 | [확장 가이드](../extensions/README.md) |
| 셸, 스크립트 또는 에이전트에서 창, 터미널, 에이전트 제어 | [명령줄 및 Lua](../cli.md) · [모든 명령](../commands.md) · [에이전트 권한](../cli.md#permissions-of-agents) · [MCP](../mcp.md) · [WezTerm에서 전환](../wezterm.md) · [호환성](../compatibility.md) |
| SSH로 연결하거나 스마트폰에서 작업 확인 | [데스크톱 및 모바일 접속](remote.md) |
| 오류 해결 | [문제 해결](troubleshooting.md) |

## 첫 실행

[설치](#build-and-install) 후 데스크톱 런처에서 **GladTerm**을 선택하거나 `gladterm`을 실행하세요. 처음 실행하면 터미널 하나가 열립니다. **새 창 영역**을 클릭하여 **파일**, **Git**, **세션**을 엽니다. 왼쪽에 파일 및 세션을 표시한 상태로 시작하려면 [시작 설정](configuration.md#startup)에서 도크를 켭니다. 이후 실행 시 가능하면 [기본 창을 복원합니다](workspace.md#restore-a-window). 새로 시작하려면 런처를 오른쪽 클릭하고 **New terminal window**를 선택하거나 `gladterm open`을 실행하세요.

빠르게 둘러보려면 일반 셸을 사용하고 사용자 지정 시작 스크립트가 없는 프로젝트를 여세요.

1. 프로젝트 디렉터리에서 `gladterm`을 실행합니다. 셸에 `pwd`를 입력하세요. `gladterm open`은 저장된 레이아웃을 변경하지 않으므로 이 둘러보기에는 기본 창을 사용합니다.
2. 플러스 버튼(**+**)에 마우스를 올리고 **오른쪽으로 분할**을 선택한 후 **터미널**을 클릭하여 옆에 두 번째 셸을 엽니다. **Ctrl+Shift+Space**로 창 영역을 순회합니다. **Ctrl+Shift+P**로 이름에 따라 명령을 찾을 수 있습니다.
3. 오른쪽 위 닫기 버튼(**×**)을 클릭하고 **계속 실행**을 선택합니다. 원래 터미널에서 `gladterm list --details`를 실행하세요. 두 세션이 모두 남아 있어야 합니다.
4. `gladterm`을 실행합니다. 두 셸이 나란히 다시 열려야 합니다. 셸을 종료하려면 해당 셸에 `exit`를 입력합니다. GladTerm은 세션을 제거할 때까지 마지막 화면을 유지합니다.

서비스는 필요할 때 시작되며 `SHELL`과 `PATH`를 비롯한 시작 환경을 상속합니다. `TMUX`, `TERM_PROGRAM` 같은 다른 터미널의 변수는 세션에 전달되지 않습니다. 이런 변수를 일부러 설정하려면 [`startup.lua`](../startup.md)나 셸의 시작 파일을 사용하세요. `SHELL`이 설정되지 않았으면 `/bin/sh`를 사용합니다. Windows는 [PowerShell을 먼저 선택](../windows.md#shells)합니다. 서비스가 유지되어야 세션이 계속 실행됩니다. 로그아웃하면 사용자 프로세스가 중지될 수 있고, 재부팅하면 프로세스가 종료됩니다. 지원되는 에이전트는 이후에 [대화를 이어 갈 수](../agents.md#continuing-after-a-restart) 있습니다.

특정 프로그램을 실행하려면 `gladterm open -- top`과 같이 명령을 `--` 뒤에 놓으세요. 데스크톱 창을 열지 않고 셸을 실행하려면 `gladterm open --detach`를 사용한 후 세션에서 나중에 연결합니다.

## 빌드 및 설치

배포된 Linux 빌드를 사용하려면 [웹사이트 설치 프로그램](../linux-release.md#install-with-the-website-script), [Nix](../linux-release.md#run-or-install-with-nix), [배포판 패키지](../linux-release.md#install-a-system-package) 중 하나를 선택하세요. Mac에서는 [macOS에서 GladTerm 사용](../macos.md)에 따라 초기 프리뷰 버전을 설치합니다. Windows 11에는 서명되지 않은 설치 프로그램을 포함한 새 프리뷰 버전이 있습니다. [Windows에서 GladTerm 사용](../windows.md)을 참조하세요.

GladTerm을 빌드하려면 X11 또는 Wayland를 사용하는 Linux 데스크톱, 작동하는 Vulkan 또는 OpenGL 드라이버, [rustup](https://rustup.rs), C 컴파일러, pkg-config, Python 3을 사용합니다. 비디오와 일부 오디오를 재생하고 HEIC 사진을 표시하는 [소형 FFmpeg](../../native-ui/README.md#build-and-run)의 경우 make, pip, 그리고 x64에서는 nasm도 설치하세요. 데스크톱 빌드에는 번역을 갱신하는 데 Python을 사용합니다. `pipx install OpenCC==1.4.1`로 업스트림 OpenCC를 설치하고 중국어 번체를 다시 생성할 때 `opencc`가 PATH에 있는지 확인하세요. Ubuntu에서 일반적으로 사용하는 빌드 및 글꼴 패키지에는 다음이 포함됩니다.

```bash
sudo apt install build-essential nasm pkg-config python3 python3-pip pipx libxkbcommon-dev libxkbcommon-x11-dev \
  libwayland-dev libfontconfig1-dev libfreetype-dev fonts-dejavu-core \
  fonts-noto-core fonts-noto-cjk fonts-noto-color-emoji
```

Mesa가 지원하는 하드웨어의 `mesa-vulkan-drivers`처럼 시스템에 맞는 그래픽 드라이버를 선택하세요. 저장소 루트에서 두 프로젝트를 모두 빌드합니다. `rust-toolchain.toml`은 전체 저장소용으로 Rust 1.100.1을 선택하며 첫 번째 명령이 필요에 따라 이를 설치합니다.

```bash
rustup toolchain install
cargo build --release --locked
./native-ui/build.sh
./gladterm
```

빌드 디렉터리와 별도로 설치본을 유지하려면 평소 사용하는 사용자 계정으로 설치 프로그램을 실행하세요.

```bash
./scripts/install.sh
~/.local/bin/gladterm --help
```

설치 프로그램은 `~/.local/lib/gladterm`에 사본을, `~/.local/bin`에 런처를, `$XDG_DATA_HOME`(일반적으로 `~/.local/share`) 아래에 데스크톱 메뉴 항목과 아이콘을 만듭니다. 필요한 경우 셸의 `PATH`에 `~/.local/bin`을 추가하세요. 이 가이드의 `gladterm` 대신 저장소에 있는 `./gladterm`을 사용해도 됩니다.

## 업데이트 또는 제거

GladTerm은 설치한 방법과 동일한 방법으로 업데이트합니다. [설치 가이드](../linux-release.md)에서 각 패키지의 자세한 내용을 다룹니다.

| 설치 방식 | 업데이트 |
| --- | --- |
| 웹사이트 스크립트 | `curl -fsSL https://gladterm.com/install.sh \| sh`를 다시 실행합니다. |
| tar.gz 아카이브 | 새 아카이브를 풀고 그 안의 `scripts/install.sh`를 실행합니다. |
| deb, rpm 또는 Arch 패키지 | 새 패키지를 다운로드하고 `apt`, `dnf`, `zypper` 또는 `pacman`으로 [설치](../linux-release.md#install-a-system-package)합니다. |
| AppImage | [파일을 교체](../linux-release.md#run-an-appimage)하고 실행 권한을 부여합니다. |
| Nix 프로필 | `nix profile upgrade gladterm`을 실행합니다. |
| macOS 앱 | GladTerm을 종료하고 응용 프로그램 폴더의 앱을 교체합니다. |
| Homebrew | `brew update && brew upgrade --cask gladterm`을 실행합니다. |
| Windows 설치 프로그램 | [새 설치 프로그램을 실행](../windows.md#update)합니다. |
| Windows ZIP | 세션을 종료하고 모든 창을 닫습니다. GladTerm 폴더에서 PowerShell을 열어 `.\gladterm.exe stop`을 실행하고 PowerShell을 닫습니다. 그런 다음 [폴더를 교체](../windows.md#update)합니다. |
| 소스 체크아웃 | 새 릴리스를 체크아웃한 다음 아래 단계를 따릅니다. |

열린 창과 실행 중인 서비스는 불러온 버전을 계속 사용합니다. 새 버전을 사용하려면 [다시 시작](#restart-after-an-update)하세요.

### 업데이트 후 다시 시작

**설정 → 정보 및 업데이트**의 **창 다시 시작** 또는 `gladterm restart window`는 동일한 창을 유지하면서 설치된 데스크톱을 시작합니다. 세션은 계속 실행됩니다. 같은 프로세스의 모든 창이 함께 다시 시작됩니다. 창 중 하나에 저장하지 않은 편집 사항, 초안, 파일 작업 등의 완료하지 않은 작업, 다른 호스트의 탭 또는 플러그인 보기가 있으면 GladTerm은 다시 시작하기를 거부하고 아무것도 변경하지 않습니다. 새 프로그램이 20초 이내에 시작되지 않으면 이전 창이 유지됩니다. `startup.lua`와 `window.lua`는 다시 실행되지 않습니다.

**서비스 다시 시작** 또는 `gladterm restart service`는 로컬 서비스를 교체합니다. **모든 터미널이 종료됩니다.** GladTerm은 먼저 탭이 없는 세션까지 포함하여 세션과 그 안에서 실행 중인 프로그램을 나열합니다. 사용자가 확인하기 전에는 아무것도 종료하지 않습니다. 확정하면 레이아웃이 복원되고 각 셸은 이전 기록 없이 기존 폴더에서 다시 시작합니다. **이전 레이아웃 복원**과 **에이전트 대화 이어가기**가 켜져 있으면 저장된 에이전트 대화는 해당 탭을 열 때 [이어집니다](../agents.md#continuing-after-a-restart). 목록을 본 뒤 세션 또는 다른 프로그램이 시작된 경우 GladTerm은 아무것도 종료하지 않고 새 목록을 보여 줍니다. 목록에 있는 것과 이름이 같은 프로그램은 다시 묻지 않고 종료됩니다. 먼저 작업을 저장하고, 다시 시작이 끝날 때까지 이 터미널들에서 아무것도 시작하지 마세요.

- 서비스를 다시 시작하기 전에 자체 `--socket`을 지정한 창 등 다른 GladTerm 프로세스를 닫아야 합니다. 다른 소켓 또는 원격 호스트의 서비스는 다시 시작하지 않습니다.
- 에이전트에서 요청한 명령을 포함하여 명령을 실행하면 창에 [권한 질문](configuration.md#cli-permissions)과 같은 질문이 표시됩니다. 이 질문은 키보드 포커스를 가져오지 않습니다. 답을 클릭하거나 먼저 **Ctrl+Alt+G**를 누르세요. 항상 허용 권한은 여기에 적용되지 않습니다.
- 열린 창이 없으면 `gladterm restart service`가 목록을 출력합니다. 하나의 값도 함께 출력합니다. 정확히 해당 세션들만 종료하려면 `--yes VALUE`를 추가하세요. GladTerm 밖에서 실행합니다.
- 다시 시작이 도중에 멈추면 새 창에 이유와 레이아웃 파일 이름이 표시됩니다. `gladterm layout restore --file FILE`을 실행하여 누락된 항목을 엽니다.
- Nix와 AppImage는 버전별로 자체 폴더에 보관되므로 해당 사본을 더 새 버전으로 다시 시작할 수 없습니다. GladTerm은 다시 시작하기를 거부하고 이유를 설명합니다. 해당 창을 닫고 새 버전을 여세요. 새 창의 정보 페이지에 서비스 버전이 더 오래되었다고 표시되면 그 창에서 서비스를 다시 시작합니다. 그때까지 세션은 계속 실행됩니다.
- 실행 중인 서비스가 이미 설치된 버전이라면 질문에 다시 시작해도 버전은 바뀌지 않는다고 표시됩니다.
- Windows에서는 설치 프로그램이 먼저 새 프로그램을 설치해야 합니다. 실행 중인 ZIP 사본은 교체할 수 없으므로 [업데이트](../windows.md#update)를 참조하세요.

실행 중인 서비스가 설치된 버전과 다르면 정보 페이지에 표시됩니다. 이전 버전의 서비스도 같은 방법으로 다시 시작할 수 있습니다.

### 업데이트 알림

시작하고 약 5초 뒤, 이후에는 하루에 한 번 GladTerm이 GitHub의 최신 릴리스를 확인합니다. 더 최신 릴리스가 있으면 제목 표시줄 오른쪽에 아이콘이 나타납니다. 클릭하여 릴리스 노트와 설치 버전의 업데이트 방법을 확인하고 브라우저에서 릴리스 페이지를 열 수 있습니다. **이 버전 무시**를 누르면 더 최신 릴리스가 나타날 때까지 아이콘을 숨깁니다. GladTerm은 업데이트를 다운로드하거나 설치하지 않습니다.

자동 확인을 중지하려면 **설정 → 정보 및 업데이트**에서 **업데이트 확인**을 끄세요. 같은 페이지의 **지금 확인** 버튼과 **업데이트 확인** 명령은 자동 확인을 꺼도 작동합니다. 자동 확인이 실패해도 별도로 알리지 않으며 다음 날까지 기다립니다.

확인할 때마다 `api.github.com`에 공개된 [최신 릴리스](https://api.github.com/repos/gladoffice/gladterm/releases/latest)를 한 번 HTTPS로 요청합니다. 요청 헤더는 `Host`, `Accept: */*`, `User-Agent: GladTerm`뿐입니다. 식별자, 계정, 설치된 버전에 관한 정보는 포함하지 않습니다. 모든 요청과 마찬가지로 GitHub에서는 사용자의 IP 주소를 알 수 있습니다. GladTerm은 `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY`를 따릅니다. 상태 폴더(일반적으로 `~/.local/state/gladterm`)의 `update.json`에 마지막 확인 시각, 최신 릴리스, 무시한 버전을 보관하므로 다른 창과 다음 시작에서는 다시 확인하지 않습니다.

### 소스 체크아웃 업데이트

1. 두 프로젝트를 모두 빌드합니다. 프리뷰 버전을 바꿀 때는 [업그레이드 가이드](../linux-release.md#upgrade-without-interrupting-work)를 따르세요. 같은 빌드를 다시 설치하려면 `./scripts/install.sh`를 다시 실행합니다. 기존 창과 실행 중인 서비스는 불러온 버전을 계속 사용합니다.
2. 새 빌드로 전환하려면 [창과 서비스를 다시 시작](#restart-after-an-update)하세요. 서비스를 직접 중지하려면 먼저 `gladterm list --details`를 확인합니다. 제거하려는 모든 세션에서 작업을 마치고 로컬 초안을 저장하세요. 다음 사항에 주의하세요. **`gladterm close ID`는 세션을 제거하며 실행 중인 프로그램이 종료될 수 있습니다.** `ID`를 현재 서비스의 세션 번호로 바꿉니다. 종료된 세션도 제거하세요.
3. 목록이 비어 있으면 `gladterm stop`을 실행합니다. 다음에 `gladterm open`을 실행하면 업데이트된 로컬 서비스가 시작됩니다. 아직 필요한 세션이 있으면 이 단계를 미룰 수 있습니다.

### 제거

체크아웃 디렉터리에서 `./scripts/install.sh --uninstall`을 실행합니다. 실행 중인 프로세스, 설정, 플러그인, 저장된 창 상태는 그대로 유지됩니다.

## 개발 빌드 분리

설치된 런처와 체크아웃은 일반적으로 같은 로컬 서비스를 사용합니다. 일상적인 세션을 건드리지 않고 다른 서비스를 테스트하려면 비공개 소켓을 사용하세요. 체크아웃 디렉터리에서 터미널 하나를 열고 다음을 실행한 후 계속 실행해 둡니다.

```bash
dev=$(mktemp -d)
printf '%s\n' "$dev"
./gladterm --socket "$dev/control" serve
```

같은 체크아웃에서 두 번째 터미널을 열고 앞에서 출력된 디렉터리로 바꿔 실행합니다. 이 테스트의 **모든** 명령에 `--socket` 접두어를 유지하세요.

```bash
dev=/tmp/REPLACE_WITH_PRINTED_DIRECTORY
./gladterm --socket "$dev/control" open --cd "$PWD" --workspace Dev
./gladterm --socket "$dev/control" list --details
```

명시적으로 소켓을 지정할 때는 실행 중인 서비스가 필요합니다. 이 모드에서는 로컬 전용 에이전트 런처의 데스크톱 단축키를 사용할 수 없습니다. 환경 설정, 시작 스크립트, 저장된 레이아웃도 분리하려면 서비스와 창을 시작하기 전에 **두** 터미널에서 `XDG_CONFIG_HOME` 및 `XDG_STATE_HOME`을 새로운 절대 경로의 디렉터리로 설정하세요. 셸은 여전히 사용자 계정과 개인 파일을 사용합니다. 테스트가 끝나면 테스트 세션을 종료한 다음 첫 번째 터미널에서 **Ctrl+C**로 포그라운드 테스트 서비스를 중지합니다.
