# Windows용 GladTerm

Windows용 GladTerm은 아직 서명되지 않은 새로운 프리뷰입니다. 1.0.0-alpha.0.dev.8 이후의 [릴리스](https://github.com/gladoffice/gladterm/releases)에는 x64 및 ARM64용 설치 프로그램과 포터블 ZIP이 포함됩니다. 실제 컴퓨터에서 거의 시험하지 않았으므로 다른 터미널도 사용할 수 있게 준비하세요.

GladTerm은 Windows 11을 대상으로 합니다. 설치 프로그램은 Windows 10 버전 1809 이상도 허용하지만 시험하지는 않았습니다. 그래픽 카드가 없는 환경에서 서비스, 창, 패키지 자동화 테스트를 진행합니다. x64는 GitHub의 Windows Server, ARM64는 Windows 11에서 실행합니다. 서비스 테스트는 실제 PowerShell, cmd, Git Bash와 Codex, Claude Code, ACP 에이전트를 대신하는 테스트용 프로그램을 사용합니다.

## 패키지 선택하기

| 파일 | 용도 |
| --- | --- |
| `gladterm-VERSION-windows-CPU-setup.exe` | 설치 프로그램 |
| `gladterm-VERSION-windows-CPU.zip` | 설치 없이 사용하는 포터블 폴더 |

Intel 및 AMD의 x64 프로세서에는 `x86_64`를, Snapdragon 등의 ARM64 프로세서에는 `aarch64`를 선택하세요. **설정 → 시스템 → 정보**의 **시스템 종류**에서 확인할 수 있습니다. 어느 패키지도 관리자 권한이나 Visual C++ 런타임이 필요하지 않습니다.

다운로드 파일의 체크섬을 옆에 있는 `.sha256` 파일과 비교하세요.

```powershell
Get-FileHash .\gladterm-*-setup.exe
```

[GitHub CLI](https://cli.github.com/)를 통해 GladTerm 릴리스 워크플로에서 빌드했는지도 확인할 수 있습니다. 정확한 파일 이름을 지정하세요.

```powershell
gh attestation verify gladterm-VERSION-windows-x86_64-setup.exe --repo gladoffice/gladterm --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml
```

## 서명되지 않은 설치 프로그램 열기

GladTerm에는 아직 코드 서명 인증서가 없습니다. 따라서 브라우저로 다운로드한 설치 프로그램을 Microsoft Defender SmartScreen이 차단하고 게시자를 알 수 없다는 **Windows의 PC 보호** 화면을 표시합니다.

1. 먼저 체크섬을 비교하세요.
2. **추가 정보**, **실행** 순으로 선택하세요.

SmartScreen은 각 서명되지 않은 파일의 다운로드 횟수를 따로 집계하므로 새 버전이 나올 때마다 경고가 다시 나타납니다. 조직의 정책으로 **실행** 버튼이 제거될 수 있습니다. Windows 11의 **Smart App Control**은 우회할 방법 없이 서명되지 않은 프로그램을 차단할 수 있습니다. 이를 끄면 컴퓨터 전체에 영향을 미치므로 GladTerm만을 위해 끄지 마세요.

ZIP의 경우 다운로드한 파일의 **속성**에서 **차단 해제**를 선택한 뒤 압축을 푸세요. 그렇지 않으면 Windows가 안에 들어 있는 프로그램마다 경고할 수 있습니다. PowerShell의 `Unblock-File`도 같은 작업을 합니다.

## 설치하기

설치 프로그램은 영어 또는 중국어이며 사용자의 계정 아래 `%LOCALAPPDATA%\Programs\GladTerm`에 GladTerm을 복사합니다. 시작 메뉴에 **GladTerm**을 추가하고 두 가지 옵션을 제공합니다.

- **Add the gladterm command to PATH**(PATH에 gladterm 명령 추가)는 선택된 상태입니다. 설치 후 새 터미널을 여세요.
- **Add "Open in GladTerm" to the menu of folders**(폴더 메뉴에 "GladTerm에서 열기" 추가)는 선택되지 않으며 Windows 11에서는 **더 많은 옵션 표시** 아래에 해당 항목이 들어갑니다.

파일 탐색기의 **연결 프로그램**에서 모든 파일에 대해 설치된 GladTerm을 사용할 수 있습니다. [직접 선택](guide/workspace.md#open-files-with-gladterm)하지 않는 한 어떤 파일 형식에서도 기본 앱이 되지 않습니다. 제거 프로그램은 이 항목을 삭제합니다.

ZIP을 사용하려면 쓰기 권한이 있는 위치에 폴더를 풀고 `gladterm-start.exe`를 여세요. 명령줄 프로그램은 `gladterm.exe`입니다. 포터블 복사본은 설치한 버전과 설정 및 세션을 공유합니다. **연결 프로그램**에 자체 등록하지 않지만 사용자가 직접 `gladterm-start.exe`를 선택할 수 있습니다.

## 업데이트하기

이전 버전에 새 설치 프로그램을 실행해 덮어 설치하세요. 세션 서비스가 실행 중이면 설치 프로그램이 어떻게 할지 묻습니다.

- **Keep all sessions running**(모든 세션 계속 실행)이 기본값입니다. 설치 프로그램은 사용 중인 프로그램 파일을 `.exe.old-1`로 이름을 바꾸어 옮겨 놓고 새 파일을 배치합니다. 실행 중인 세션과 열린 창은 이전 버전을 유지합니다. 버전을 바꾸려면 [창과 서비스를 다시 시작](guide/README.md#restart-after-an-update)하세요. 다음 업데이트 때 이전 파일을 제거합니다.
- **End all sessions**(모든 세션 종료)는 세션 안의 프로그램도 종료합니다. 세션이 하나라도 종료되지 않으면 파일은 변경하지 않습니다.
- **Cancel**(취소)은 아무것도 바꾸지 않습니다.

설치 프로그램이 더 최신 버전을 대체하기 전에는 확인을 요청합니다. 무인 설치에서는 묻지 않고 대체합니다.

세션을 종료하려면 GladTerm 바깥에서 설치 프로그램을 실행하세요. 아니면 설치 프로그램 자체도 종료됩니다.

ZIP은 세션을 종료하고 `gladterm stop`을 실행한 뒤 창을 닫고 폴더를 교체하세요. Windows는 실행 중인 프로그램 파일을 대체하지 않으므로 이 복사본은 다시 시작하는 것만으로 업데이트할 수 없습니다.

## 제거하기

**설정 → 앱 → 설치된 앱**을 사용하세요. 세션이 실행 중이면 제거 프로그램은 이를 종료하기 전에 확인을 요청합니다. 열려 있는 창을 모두 닫을 때까지 기다린 뒤 설정과 기록도 지울지 묻습니다. 기본값은 **No**(아니요)이며 `%APPDATA%\gladterm`과 `%LOCALAPPDATA%\gladterm`에 보존합니다. 프로그램 폴더에 사용자가 추가한 파일은 항상 남습니다.

포터블 복사본에는 제거 프로그램이 없습니다. 서비스를 중지하고 해당 폴더를 삭제하세요.

## 관리자 권한

GladTerm은 관리자로 실행하지 않습니다. 설정, 플러그인, 환경은 사용자 계정에 속하고 사용자의 모든 프로그램이 바꿀 수 있습니다. **관리자 권한으로 실행**하거나 권한이 상승된 터미널에서 시작하면 창, 서비스, `--version` 이외의 모든 `gladterm` 명령이 메시지를 표시하고 종료됩니다. 대신 시작 메뉴에서 GladTerm을 열거나 ZIP 안의 `gladterm-start.exe`를 두 번 클릭하세요.

관리자 권한이 필요한 명령은 탭에서 `sudo`를 사용하세요. Windows 11 버전 24H2 이상에는 이 기능이 있습니다. **설정 → 시스템 → Advanced**(고급 설정)에서 **Enable sudo**를 켜고 기본값인 **In a new window**(새 창에서) 또는 탭에 출력을 표시하는 **Input closed**(입력 닫힘)를 선택하세요. **Inline**은 피하세요. 사용자 계정에서 탭에 입력할 수 있는 프로그램이라면 권한이 상승된 명령에도 입력할 수 있기 때문입니다.

```powershell
sudo netstat -ab
```

`sudo`가 없다면 관리자 권한으로 PowerShell을 별도 창에 여세요.

```powershell
Start-Process powershell -Verb RunAs
```

예를 들어 SSH처럼 네트워크를 통해 로그인하는 관리자는 묻지 않고 즉시 이 권한을 얻을 수 있습니다. GladTerm은 이 경우에도 실행을 거부합니다. 관리자 권한이 없는 계정으로 로그인하세요.

사용자 계정 컨트롤이 꺼져 있거나(`EnableLUA`가 0) 관리자 승인 모드(`FilterAdministratorToken`) 없이 기본 제공 Administrator 계정을 사용하면 GladTerm은 정상적으로 실행됩니다. 이때는 계정의 모든 프로그램이 같은 권한을 가지므로 서로 분리할 것이 없습니다. GladTerm은 Windows와 관리자만 변경할 수 있는 컴퓨터 설정을 읽어 이 상태를 알아냅니다. 옵션이나 환경 변수로는 바꿀 수 없습니다.

설치 프로그램을 관리자로 시작하면 완료 시 GladTerm을 열겠다는 선택지를 제공하지 않습니다. 세션도 종료할 수 없으며 제거 프로그램도 마찬가지입니다. 둘 다 이 경우 아무것도 변경하지 않고 일반적인 방식으로 시작하라고 요청합니다.

## 창 없이 설치하기

설치 프로그램은 [Inno Setup](https://jrsoftware.org/ishelp/topic_setupcmdline.htm)을 사용하며 그 옵션을 받습니다. 이 옵션은 스크립트에 유용합니다.

| 옵션 | 효과 |
| --- | --- |
| `/VERYSILENT /SUPPRESSMSGBOXES` | 묻지 않습니다. 세션은 계속 실행됩니다. |
| `/SESSIONS=end` | 모든 세션을 종료합니다. [관리자로 실행한 경우](#administrator-rights) 서비스가 실행 중이면 변경하지 않고 코드 7로 종료합니다. |
| `/SESSIONS=cancel` | 서비스가 실행 중이면 변경하지 않고 코드 7로 종료합니다. |
| `/MERGETASKS=folder` | 폴더 메뉴 항목을 추가합니다. `!folder`는 항목을 제거하고 `!path`는 PATH를 건드리지 않습니다. |
| `/DIR="D:\GladTerm"` | 다른 폴더에 설치합니다. |
| `/LOG="setup.log"` | 로그를 작성합니다. |

제거 프로그램 `unins000.exe`는 `/VERYSILENT /SUPPRESSMSGBOXES`를 받습니다. 창이 없으면 자체적으로 세션을 종료하지 않습니다. GladTerm이 실행 중이라면 아무것도 바꾸지 않고 오류로 종료합니다. 세션을 종료하려면 `/SESSIONS=end`를 추가하세요. 열린 창이 있으면 여전히 작업을 중지합니다. `/DELETEDATA`는 설정과 기록까지 삭제합니다.

업데이트는 이전 폴더와 옵션을 유지합니다.

## 데스크톱

창 이동, 크기 조절, 배치는 Windows가 담당합니다. Windows 11에서 최대화 버튼에 포인터를 올려 레이아웃을 선택하세요. 단축키는 Linux와 같습니다. AltGr로 문자를 입력하고 Ctrl+Alt를 다른 키와 함께 사용하면 단축키로 작동합니다.

편집기와 파일 보기는 Windows의 다음 규칙을 따릅니다.

- 파일 보기는 파일을 삭제할 때 휴지통으로 옮깁니다. 대부분의 USB 메모리와 네트워크 폴더처럼 휴지통이 없는 드라이브에서는 작업을 거부하고 아무것도 바꾸지 않습니다.
- `CON` 또는 점으로 끝나는 이름처럼 Windows에서 예약했거나 바꿔 버리는 이름은 거부합니다. 이미 이런 이름이나 매우 긴 경로를 가진 파일은 사용할 수 있습니다.
- 저장은 파일의 권한, 속성 및 기타 스트림을 유지합니다. 다른 프로그램이 파일을 연 채로 잡고 있으면 저장에 실패하고 초안이 유지됩니다.
- 네트워크 폴더와 클라우드 드라이브가 아직 다운로드하지 않은 파일에는 썸네일이나 상세 정보를 자동으로 표시하지 않습니다.
- 파일 보기에서는 Windows에 해당 개념이 없는 모드, 소유자, 그룹을 숨깁니다.
- Windows는 일반 프로그램이 관리자로 실행 중인 프로그램에 파일을 끌어다 놓지 못하게 합니다. GladTerm도 마찬가지입니다.
- 응답하지 않는 프로그램 위로 파일을 끌어 놓으려 할 때 해당 프로그램이 응답하거나 종료될 때까지 GladTerm도 멈출 수 있습니다. Windows가 응답을 기다리기 때문입니다.

다음 명령은 제공되지 않으며 메뉴와 명령 팔레트에도 나오지 않습니다.

- 영역 스크린샷과 스크롤 스크린샷. Win+Shift+S를 누른 뒤 이미지를 붙여 넣으세요. `gladterm screenshot pane`과 `window`는 작동합니다.
- 데스크톱 색상 선택기와 기본 선택 영역.
- 새 창 영역에서의 `--env`. 셸에서 변수를 설정하세요.

GladTerm은 원격 호스트에 Windows의 OpenSSH 클라이언트를 사용합니다. 이 클라이언트는 비공개 소켓으로 전달할 수 없으므로 터널에는 해당 컴퓨터에서만 접근할 수 있는 임의 주소와 포트를 사용합니다. 같은 컴퓨터에 로그인한 다른 사용자의 프로그램도 창이 열린 동안에는 접속할 수 있습니다. 다른 사람과 동시에 공유하는 컴퓨터에서는 원격 호스트를 사용하지 마세요.

## 셸

새 터미널은 PowerShell 7, Windows PowerShell, cmd 중 설치된 첫 번째 프로그램을 시작합니다. 사용자 변수 `SHELL`에 지정한 프로그램의 절대 경로가 있으면 그것이 우선합니다. GladTerm은 Git for Windows의 Bash와 WSL 배포판도 찾습니다.

GladTerm은 두 PowerShell의 프롬프트에 표시를 추가합니다. 이는 명령의 시작과 끝, 종료 코드, 현재 폴더를 알려 줍니다. 사용자 프로필이 먼저 실행되고 프롬프트 자체는 그대로 유지됩니다. 두 PowerShell이 기본으로 불러오는 PSReadLine이 필요합니다. 다른 셸에서는 종료 코드 없이 명령들이 작동합니다. 새 탭에 이 표시를 끄려면 **설정 → 터미널 → 셸에서 프롬프트와 명령 표시**의 선택을 해제하세요. 이 경우에도 PowerShell은 현재 폴더 정보를 제공합니다.

Windows에는 포그라운드 프로세스 그룹이 없습니다. GladTerm은 셸이 가장 최근에 시작한 프로그램을 포그라운드 프로그램으로 간주합니다. 자체 창이 있는 프로그램은 제외합니다.

## 터미널 종료

터미널은 그 안에서 실행되는 모든 프로그램을 하나의 그룹으로 관리합니다. 터미널을 닫으면 콘솔이 없는 서버까지 GladTerm이 종료합니다. 창을 표시하는 프로그램과 그 프로그램이 시작한 다른 프로그램은 저장되지 않은 작업이 있을 수 있으므로 열린 상태로 남습니다. Codex나 ACP 에이전트가 열어 놓은 것도 에이전트를 종료할 때 마찬가지입니다. 에이전트의 도우미 프로그램이 충돌하거나 강제로 종료되면 도우미가 시작한 프로그램은 즉시 종료됩니다. 에이전트의 다른 프로그램은 터미널을 닫을 때까지 실행될 수 있습니다. 셸이 스스로 종료되면 해당 콘솔이 없는 프로그램은 계속 실행됩니다.

`gladterm terminal signal`은 `interrupt`, `terminate`, `kill`을 지원합니다. Windows에는 나머지 신호에 대응하는 기능이 없습니다.

## 서비스 중지하기

서비스는 마지막 창을 닫은 뒤에도 터미널을 유지합니다. 서비스가 실행 중이어도 설치 프로그램으로 [GladTerm을 업데이트](#update)할 수 있습니다. ZIP 안의 파일처럼 파일을 직접 대체하기 전에만 세션을 종료하고 서비스를 중지하세요.

```powershell
gladterm list
gladterm stop
```

세션이 존재하면 `stop`은 실행을 거부합니다. 컴퓨터를 다시 시작하거나 로그아웃하면 서비스와 그 터미널이 종료됩니다.

## 파일 위치

| 파일 | 위치 |
| --- | --- |
| 설정, 키, 플러그인, `startup.lua` | `%APPDATA%\gladterm\` |
| 제어 소켓 및 채팅 이벤트 | `%LOCALAPPDATA%\gladterm\run\` |
| 서비스 충돌 기록 | `%LOCALAPPDATA%\gladterm\crash.log` |
| 데스크톱 앱 충돌, 오류, 경고 | 제어 소켓 디렉터리의 `desktop.log` |

서비스가 충돌하면 `crash.log`에 버전, 시간, 소스 코드 위치, 고정된 메시지가 한 줄로 기록됩니다. 터미널, 세션, 명령줄의 텍스트는 포함하지 않으며 64 KB 뒤에는 처음부터 다시 기록합니다. GladTerm 코드 바깥에서 발생한 충돌은 Windows가 이벤트 뷰어의 **Windows 로그 → 응용 프로그램**에 기록합니다.

데스크톱 앱의 오류와 경고는 제어 소켓 디렉터리의 `desktop.log`에 들어갑니다. 파일은 컴퓨터에 남습니다. 사용자의 파일 경로가 기록될 수 있으므로 누구에게든 보내기 전에 내용을 확인하세요.

첫 알림에서 `HKEY_CURRENT_USER\Software\Classes\AppUserModelId` 아래에 GladTerm 이름을 추가합니다. Windows에서 알림을 표시하려면 필요합니다.

절대 경로인 `XDG_CONFIG_HOME` 또는 `XDG_RUNTIME_DIR`은 각각 첫 번째 또는 두 번째 디렉터리를 대체합니다. 이때 `crash.log`는 `$XDG_RUNTIME_DIR\gladterm\`에 들어갑니다. Windows는 소켓 경로 길이를 107바이트로 제한합니다.

제어 소켓은 다른 시스템과 마찬가지로 Unix 소켓입니다. 디렉터리에는 사용자 계정만 접근할 수 있으며 소켓에도 이 권한이 상속됩니다. GladTerm은 [관리자로 실행하지 않습니다](#administrator-rights).

## npm 프로그램

npm은 Claude Code 및 Codex와 같은 프로그램을 `.cmd` 실행기와 함께 설치합니다. GladTerm은 실행기를 읽고 해당 스크립트를 Node에서 직접 시작합니다. 그 밖의 배치 파일은 cmd를 거쳐 실행되는데 cmd는 모든 인자를 있는 그대로 처리할 수는 없습니다. GladTerm은 따옴표, 퍼센트 기호, 제어 문자를 cmd로 넘기기를 거부합니다.

## 제한 사항

- 실행 중인 셸의 터미널 안에서 채팅은 ACP 에이전트만 지원합니다. 채팅을 새 탭에 열려면 `gladterm claude` 또는 `gladterm codex`를 실행하거나 **+** 메뉴에서 **OpenCode**를 클릭하세요.
- 터미널에서 다른 사용자 계정 또는 더 높은 권한으로 열었던 프로그램은 해당 터미널을 종료해도 종료되지 않습니다.
- 명령 프롬프트와 Git Bash는 `copy`와 같은 내장 명령이 실행되는지 GladTerm에 알려 주지 않습니다. 따라서 무언가를 입력한 뒤에는 닫기 전에 GladTerm이 확인을 요청합니다. PSReadLine이 없는 PowerShell에도 적용됩니다. PSReadLine이 있으면 명령이 실행 중일 때만 확인합니다.
- 프로그램에서 암호를 표시하지 않고 읽는 경우 GladTerm은 이를 감지할 수 없습니다. [화면 읽기 프로그램](guide/terminal.md#use-a-screen-reader)은 이때도 터미널 텍스트를 전달받지만 숨겨진 글자는 받지 않습니다.
- 새 세션은 libghostty 엔진을 사용합니다. Windows에서는 아직 사용해 본 사람이 없으며 libghostty 개발자들은 이 ARM64 빌드를 시험하지 않습니다. **설정 → 터미널 → 터미널 엔진**에서는 Alacritty도 제공합니다.

## Build and test the service

Install Rust and the Visual Studio Build Tools with the C++ workload. For the [libghostty engine](vt.md#build-for-other-targets) also install Python 3.12 or later with pip. Without it, leave out the first command and `--features ghostty`. Every session then uses Alacritty. Then build and test from the root.

```powershell
python scripts/build_ghostty.py
cargo build --release --locked --features ghostty
cargo test --release --locked --features ghostty
python tests/windows/test_service.py
```

To run the desktop from a checkout, build it and put it next to the other programs. Then start `gladterm.exe`.

```powershell
cargo build --release --locked --manifest-path native-ui/Cargo.toml
copy native-ui\target\release\gladterm-ui.exe target\release\
python scripts\fetch_7zip.py target\release
```

Videos, HEIC photos and some sounds need an `ffmpeg.exe`, either on `PATH` or the small one of GladTerm. Its build needs a Unix shell and make. Run `python3 scripts/build_ffmpeg.py --target x86_64-pc-windows-msvc` in WSL, on Linux or on macOS, with [make and nasm](../native-ui/README.md#build-and-run) installed. Use `aarch64-pc-windows-msvc` for ARM64. Copy the folder `target/ffmpeg/x86_64-pc-windows-msvc` to the same place in the checkout on Windows, and then run `python scripts\build_ffmpeg.py target\release` there.

The test copies the programs to a temporary folder and keeps all its data there. To try a build beside an installation, set absolute folders of your own for `XDG_RUNTIME_DIR` and `XDG_CONFIG_HOME`.

## Build the packages

Install Rust, Git for Windows, Python 3.12 or later with pip, [7-Zip](https://www.7-zip.org/), [Inno Setup 6.7](https://jrsoftware.org/isdl.php), and the Visual Studio Build Tools with a Windows SDK and the C++ libraries for the target CPU. An x64 computer can build for both CPUs after `rustup target add`. First build FFmpeg on another system and copy it, as described above.

```powershell
python scripts\package_windows.py x86_64
python scripts\package_windows.py --placeholder all x86_64
```

The packages appear in `target\dist`. `tests\windows_package.py` installs, updates and removes them. It changes your account and PATH, so run it only on a disposable computer.

- [resources.rs](../packaging/windows/resources.rs) gives each program its icon, version and manifest during a normal `cargo build`. The manifest selects UTF-8, per-monitor scaling and long paths. GPUI links its own manifest into the desktop, without UTF-8 and long paths. The package script replaces it.
- [gladterm.ico](../packaging/windows/gladterm.ico) comes from `assets/gladterm.svg` with the dark center of the macOS icon, in nine sizes from 16 to 256 pixels. The smallest is drawn pixel by pixel in `assets/gladterm-16.svg`. `wizard.png` is the same picture for the installer window. Run `node scripts/app-icons.mjs` after changing the logo.
- [gladterm-start](../packaging/windows/programs/src/start.rs) opens GladTerm without a console window and shows errors in a dialog. Start menu, folder menu and installer use it.
- [gladterm.iss](../packaging/windows/gladterm.iss) is the installer. Its Start menu entry has the application ID `gladterm`. The desktop sets the same ID for notifications and taskbar pins.
- [fetch_7zip.py](../scripts/fetch_7zip.py) takes `7z.exe` and `7z.dll` out of the official installer of 7-Zip and checks its SHA-256.
- [build_ffmpeg.py](../scripts/build_ffmpeg.py) builds `ffmpeg.exe`. In the workflow, [a job on Linux](../.github/workflows/ffmpeg-windows.yml) does this for both CPUs.
- The programs contain the C runtime. The script refuses a program that needs the Visual C++ runtime, has the wrong CPU or names a local folder.

### How a package is made

The [workflow](../.github/workflows/windows-package.yml) runs only on demand and for a release. A manual run builds and tests both CPUs or the one you choose. Without `--release` the filename has `test` and the commit in it, and the installer shows them. Only the release workflow passes `--release`. The x64 test of a manual run also updates the last two packages of that branch, with a window and a session open.

`--placeholder all` packages stand-ins in place of every program, `--placeholder desktop` only for the desktop. Both test the installer when a program does not build. Add any further file to `stage` in [package_windows.py](../scripts/package_windows.py). The installer copies the whole folder.

The installer relies on this behavior.

- `gladterm list` prints one session per line and starts with its number. `gladterm close ID` ends it. `gladterm stop` ends an idle service.
- `gladtermd.exe` is the service. Its helpers start from the folder where it started, even after its file was renamed.
- Every `gladterm` command except `--version` ends with code 77 if GladTerm [refuses to run](#administrator-rights). The installer then does not offer to open it or try to end sessions, and `gladterm-start` lets the desktop show the message.
- User data is only in the two [folders above](#where-files-are). An uninstallation with `/DELETEDATA` removes both.

### Publish them

The job `windows` in [preview.yml](../.github/workflows/preview.yml) builds and tests the x64 and ARM64 packages for a release and in a manual run on `main`. They need the same checksums and build provenance as the others. If they fail, nothing is published for any system.

Signing, publishing and the text on the release page follow the packages of that job. To leave out ARM64, give the job `arch: x86_64` and correct the [release notes](alpha-notes.md), the READMEs, the website and this guide.

### WinGet

[packaging/winget](../packaging/winget) has the manifest templates. `scripts/winget.py` fills in the version, checksums and links for a folder with the installers or their `.sha256` files. It leaves out ARM64 if there is no such installer. A manual run of the package workflow for both CPUs validates the result. So does a release.

```powershell
python scripts\winget.py target\dist manifests
winget validate --manifest manifests
```

Nothing is submitted. After a release with Windows installers, a maintainer can propose these files in [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) under `manifests/g/GladOffice/GladTerm/VERSION/`. WinGet compares the checksum, so publish the release first and never replace its files. Afterwards the update notice can offer `winget upgrade GladOffice.GladTerm`.

### Code signing

A signature names the publisher and lets SmartScreen carry its trust from one version to the next. It does not remove the first warnings. Since 2024 that is also true for EV certificates. The table follows [Microsoft's comparison](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options) and the [terms of SignPath Foundation](https://signpath.org/terms.html), read in December 2026.

| Option | Cost | Needs |
| --- | --- | --- |
| Azure Artifact Signing | About $10 a month | A paid Azure subscription and an identity check. Open to organizations in the USA, Canada, the EU and the UK, and to individuals in the USA and Canada. Signs from GitHub Actions |
| OV certificate | $150 to $300 a year | An identity check. The key stays on a hardware token or in a cloud HSM. Only the latter works with GitHub Actions |
| EV certificate | $400 a year or more | As above, with a stricter check and no advantage in SmartScreen |
| SignPath Foundation | Free for accepted open source projects | A public code signing policy, multi-factor authentication and an approval of each release. Windows then names SignPath Foundation as the publisher |
| Microsoft Store | Free as MSIX | A developer account and another package format. An EXE installer in the Store still needs an own certificate |

To add a signature, sign the programs in `stage` before the ZIP and installer are made. Then pass Inno Setup a `SignTool`, so that it also signs the installer and the uninstaller. Use a timestamp, or the signature ends with the certificate.
