# 호스트에서 세션을 실행하고 데스크톱에서 제어하기

| 목적 | 사용할 방법 | 요구 사항 |
|---|---|---|
| 같은 네트워크에서 터미널을 빠르게 보거나 입력 | [Wi-Fi / LAN](#pair-without-ssh) | 서로 연결할 수 있는 두 기기와 비공개 초대 코드. SSH, VPN, 클라우드 계정은 필요 없습니다. |
| 다른 네트워크에서 동일한 단기 뷰어 사용 | [Cloudflare Tunnel](#use-your-own-cloudflare-tunnel) | 자체 터널, 호스트 이름, 커넥터. |
| 모든 기능을 지원하는 원격 탭, 구조화된 채팅 또는 반복적인 데스크톱 접속 | [SSH](#full-desktop-tabs-over-ssh) | 접속할 수 있는 SSH 서버 및 같은 버전의 Linux 빌드. |

Linux 아카이브에는 데스크톱 연결의 양쪽 프로그램이 모두 포함되어 있습니다. [스마트폰 앱](../mobile/README.md)은 별도의 프리뷰 버전입니다. [GladTerm Daily](daily.md#what-stays-separate)는 호스트에서 별도의 명령과 소켓을 사용합니다.

## SSH 없이 페어링하기

실행 중인 터미널을 빠르게 확인하거나 잠시 제어권을 넘길 때 이 방법을 사용하세요. Linux의 로컬 GladTerm 데스크톱과 버전이 맞는 스마트폰 또는 데스크톱 빌드가 필요합니다. 공유는 기본적으로 꺼져 있습니다. LAN에서는 계정이나 인터넷 연결이 필요하지 않습니다.

1. 호스트에서 셸을 엽니다. 제어권을 넘기려면 먼저 대상 탭을 선택하고 **Ctrl+Shift+O**를 누른 다음 **해제**를 선택하세요. 공유를 관리할 별도의 창을 열어 둘 수 있습니다.
2. 로컬 창에서 **Ctrl+Shift+H**를 누릅니다. **이 컴퓨터 공유**에서 **Wi-Fi / LAN**을 선택하고 다른 기기와 같은 네트워크의 Wi-Fi 또는 이더넷 주소를 고릅니다. 컨테이너나 VPN 인터페이스를 사용할 목적이 아니라면 무시하세요.
3. 보기만 하려면 **읽기 전용**을 유지합니다. **제어 허용**을 선택하면 연결된 기기가 사용 가능한 터미널의 제어권을 가져와 사용자 권한으로 명령을 실행할 수 있습니다. 두 옵션 모두 화면의 개인 정보를 포함해 모든 세션 화면을 공개합니다.
4. **페어링 코드 만들기**를 선택합니다. 스마트폰에서는 GladTerm으로 스캔하세요. 두 번째 Linux 데스크톱에서는 초대를 비공개로 복사한 다음 **Ctrl+Shift+H → 코드로 참여**를 열고 **초대 붙여넣고 연결**을 선택합니다. 코드는 비밀번호처럼 취급하세요. 먼저 받은 사람은 누구나 즉시 연결할 수 있습니다. 공유 클립보드 기록과 스크린샷에 남기지 마세요.
5. 볼 세션을 선택합니다. 입력하려면 **제어 권한 가져오기**를 선택하고 화면을 확인한 다음 한 줄을 보냅니다. **Enter**는 별도로 실행하는 동작입니다. 공유 패널을 계속 열어 두세요. **공유 중지**를 선택하거나 설정을 닫거나 다른 설정 페이지로 전환하거나 설정을 검색하면 터미널을 종료하지 않고 연결만 종료합니다.

초대는 각각 2분 동안 유효하며 기기 한 대의 연결을 한 번만 허용합니다. 다시 연결하려면 공유를 다시 여세요. 스마트폰에서 세션 목록을 열고 요청 없이 30초간 두면 연결이 시간 초과될 수 있습니다. 수신기는 선택한 사설 IPv4 주소의 임시 포트에 바인딩됩니다. 연결할 수 없다면 기기들이 해당 Wi-Fi에서 통신할 수 있는지, 올바른 네트워크를 선택했는지, 호스트 방화벽에서 연결을 허용하는지 확인하세요. 게스트 네트워크에서는 클라이언트가 서로 격리되는 경우가 많습니다.

이 기능은 제한된 텍스트 뷰어입니다. 세션을 만들거나 파일을 관리하거나 전체 터미널 격자를 재현하거나 구조화된 채팅을 제공하지 않습니다. 모든 기능을 지원하는 원격 탭이나 무인 접속에는 아래의 SSH를 사용하세요. 공유하는 동안 패널을 닫거나 벗어나면 보조 프로그램이 중지됩니다. 연결이 끊겼다면 마지막 입력이 처리되었는지 알 수 없을 수도 있습니다. 다시 입력하기 전에 원래 화면을 확인하세요.

### 자체 Cloudflare Tunnel 사용

임시 개발 테스트에는 [Cloudflare Quick Tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/)로 계정이나 도메인 없이 무작위 공개 호스트 이름을 발급받을 수 있습니다. 호스트에서 다음 명령을 실행하고 종료하지 마세요.

```bash
cloudflared tunnel --url http://127.0.0.1:7676
```

출력된 `*.trycloudflare.com` 호스트 이름을 아래 2단계에서 사용합니다. 먼저 쓸모가 끝나면 버려도 되는 읽기 전용 세션으로 시험하세요. 작업이 끝나면 공유를 중지하고 커넥터를 종료합니다. [workers.dev](https://developers.cloudflare.com/workers/configuration/routing/workers-dev/) 주소는 배포된 Worker로 요청을 라우팅합니다. 주소 자체만으로는 이 터널을 제공할 수 없습니다.

고정적인 호스트 이름을 사용하려면 기존 Cloudflare 계정, Cloudflare에 등록된 도메인, 호스트에서 실행 중인 커넥터가 필요합니다. GladTerm은 터널을 개설하거나 Cloudflare 자격 증명을 요청하지 않습니다. 자체적으로 호스팅하는 계정 서비스는 없으며 연결 경로를 자동으로 전환하지 않습니다.

1. [Cloudflare 설정 가이드](https://developers.cloudflare.com/tunnel/get-started/)에 따라 터널을 만듭니다. `term.example.com`과 같은 전용 호스트 이름을 사용합니다. GladTerm 데스크톱과 같은 컴퓨터의 `127.0.0.1:7676`에 서비스 유형을 HTTP로 설정합니다. 클라이언트에 WebSocket 업그레이드 및 공개적으로 신뢰할 수 있는 인증서가 필요합니다. 브라우저 로그인 페이지 및 대화형 Cloudflare Access 인증 절차는 지원되지 않습니다.
2. **이 컴퓨터 공유**에서 **Cloudflare Tunnel**을 선택합니다. 스킴이나 경로 없이 `term.example.com`처럼 공개 호스트 이름만 입력하세요. 첫 테스트에는 **읽기 전용**을 유지합니다. 위와 같이 코드를 생성하고 페어링합니다. QR 코드만으로 공개 경로를 검증할 수는 없습니다.
3. 공유를 중지하여 로컬 수신기를 닫습니다. 터널과 공개 DNS 레코드는 사용자가 제어합니다. 작업을 마치면 이후 해당 포트를 사용하는 다른 프로그램으로 요청을 전달하지 않도록 경로를 비활성화하세요.

LAN 모드와 달리 보조 프로그램은 7676번 포트의 IPv4 루프백에만 바인딩됩니다. 이 경로의 트래픽은 Cloudflare를 거칩니다. 네이티브 클라이언트는 WSS를 사용하며 Noise NNpsk0과 초대의 비밀 값을 이용하여 두 엔드포인트를 추가로 인증합니다. 릴레이는 연결 메타데이터를 관찰할 수 있습니다. 비밀 값은 네트워크 URL에 절대 포함되지 않습니다. 공개 엔드포인트는 핸드셰이크 시도를 받으므로 경로를 사용할 수 없거나 혼잡한 경우에는 연결하지 못할 수 있습니다. 데몬 소켓을 공개하지 마세요. 페어링 프로토콜은 아직 독립적인 보안 검토를 받지 않았습니다.

## SSH를 통한 모든 기능의 데스크톱 탭

**SSH에는 사용자가 제어하는 두 대의 Linux 컴퓨터를 사용하며 두 컴퓨터에서 모두 동일한 신뢰할 수 있는 계정에 연결하세요.** 두 컴퓨터의 버전을 동일하게 맞춥니다. 호스트 A는 `gladtermd`, PTY, 터미널 엔진, 셸, 애플리케이션을 실행합니다. 그래픽 데스크톱은 필요하지 않습니다. 클라이언트 B는 GUI, 입력기, 클립보드, 채팅 어댑터를 실행하고 초안을 로컬에 보관합니다. B에서 창을 닫아도 A의 데몬이 계속 실행되는 한 세션은 유지됩니다.

## 데스크톱에서 연결

1. A에서 `gladterm list`를 실행하여 데몬이 실행 중인지 확인하세요. 아직 시작하지 않았다면 `gladterm open --detach`를 실행합니다. 기본 소켓 경로를 출력하려면 A에서 다음 명령을 실행하세요. `--socket`을 지정하여 데몬을 시작했다면 그때 지정한 절대 경로를 사용합니다.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-/tmp}" "$(id -u)"
   ```

   [macOS 호스트](macos.md#where-files-are)는 다른 디렉터리를 사용합니다.

   ```bash
   printf '%s/gladterm-%s/control\n' "${XDG_RUNTIME_DIR:-$(getconf DARWIN_USER_DIR)}" "$(id -u)"
   ```

2. B에서 `ssh user@host`를 실행하여 호스트의 지문을 확인하세요. 추가 입력 없이 작동하는 키 기반 로그인을 설정합니다. 지정한 포트, 신원 파일, IPv6 주소, 점프 호스트를 사용하려면 `~/.ssh/config`에 별칭을 정의합니다. A의 SSH 서버에서 [StreamLocal 포워딩](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding)을 허용해야 합니다.
3. B의 GladTerm에서 **Ctrl+Shift+H**를 누르거나 로고를 클릭하여 설정에서 **호스트**를 선택합니다. 빈 창에서도 작동합니다. 세션에 SSH 접속 대상이 이미 표시되어 있으면 옆의 **호스트**를 클릭해도 됩니다. 신뢰할 수 있는 SSH 별칭 또는 `user@host`를 입력합니다. 두 번째 입력란에 A의 소켓 경로를 입력합니다. 제안된 경로에는 B의 사용자 ID가 사용되므로 주의 깊게 확인하세요. **저장하고 연결**을 클릭합니다.
4. **세션**에는 선택한 호스트의 세션이 나열됩니다. 행을 고르고 **Enter**로 연결하거나 **W**로 읽기 전용 열람을 시작합니다. 이미 다른 사람이 제어 중인 세션은 기본적으로 읽기 전용으로 열립니다. **새 셸**은 해당 호스트에서 세션을 시작합니다. 첫 연결 시 GladTerm이 호스트에 소프트웨어를 설치하거나 데몬을 다시 시작하는 일은 없습니다.
5. 로컬 탭과 SSH 탭은 같은 창에 함께 둘 수 있습니다. 원격 탭과 창의 제목에 SSH 접속 대상이 표시됩니다. **Ctrl+Alt+P**로 접속 대상에 따라 검색하거나, **Ctrl+Shift+T**로 현재 호스트에 탭을 열거나, **Ctrl+Shift+O**로 도크 또는 탭에 해당 호스트의 세션 목록을 표시합니다. 그 후 다른 컴퓨터의 탭으로 바꾸어도 목록은 유지되며 해당 컴퓨터의 이름과 **표시**가 포함된 버튼이 나타납니다. 로컬 목록으로 돌아가려면 **호스트**를 열고 **이 컴퓨터** 옆의 **세션**을 클릭합니다. `--socket`을 지정하여 GladTerm을 실행했다면 이 행은 원래 소켓을 가리키며 **시작 소켓**으로 표시됩니다.

**다시 연결**: 창 안에서 같은 SSH 접속 대상에 연결된 탭들은 터널을 공유합니다. 해당 호스트를 열람하는 세션 창 영역에서도 터널을 열린 상태로 유지합니다. 연결을 끊으려면 해당 호스트의 탭과 세션 창 영역을 모두 닫으세요. 세션은 A에서 계속 실행됩니다. 연결이 끊겼다면 **F5**를 누르거나 **다시 연결**을 클릭합니다. GladTerm은 이전 SSH 프로세스가 종료되기를 기다리며 네트워크 장애가 있던 경우 시간이 걸릴 수 있습니다. 그 후 터널을 다시 만들고 해당 탭의 원래 데몬 인스턴스 및 세션에만 다시 연결하려고 합니다. 입력을 재개하기 전에 화면을 확인하고 하단 안내를 따르세요. GladTerm은 키 입력을 절대로 재전송하지 않습니다. 채팅 전송 또는 검토 후 붙여넣기 도중 연결이 끊겼다면 하단에 **전송 여부를 알 수 없습니다. 계속하기 전에 터미널을 확인하세요.** 가 표시됩니다.

창을 닫으면 GladTerm은 시작할 때 연결한 데몬의 탭 레이아웃만 저장합니다. 다음에 창을 열면 SSH 호스트에 다시 연결하세요.

**저장된 호스트**: `$XDG_CONFIG_HOME/gladterm/hosts.json`(기본값 `~/.config/gladterm/hosts.json`)에는 SSH 접속 대상과 소켓 경로만 저장됩니다. 로컬 OpenSSH 설정에서 포트, 개인 키, 신뢰할 호스트를 관리합니다. **등록 해제**는 저장된 호스트를 제거하며 열린 탭은 연결된 채로 유지됩니다. 선택한 호스트를 바꾸려면 **편집**을 사용하세요. GladTerm은 SSH 접속 대상별로 항목을 저장합니다. 해당 소켓을 변경하기 전에 접속 대상의 기존 탭을 연결 해제하세요. 호스트 이름은 ASCII 영문자 또는 숫자로 시작해야 하며 ASCII 영문자, 숫자, 마침표, 밑줄, 하이픈을 포함할 수 있습니다. 경로에는 슬래시도 허용됩니다.

**로컬 및 원격 도구**: 셸은 호스트에서 실행됩니다. **파일**과 **Git**은 창 영역이든 도크든 B의 프로젝트를 표시합니다. 로컬 이벤트에 의존하는 채팅 런처는 로컬 탭에서만 사용할 수 있습니다.

## 실행 중인 Claude Code 또는 Codex 세션 이어받기

구조화된 채팅에는 **A에서** 기본 제공 런처를 사용합니다. 프로젝트 디렉터리에서 명령 하나를 선택하세요. 호스트 데몬이 원래 CLI를 찾을 수 있는지 확인하세요.

```bash
gladterm claude --cd "$PWD" --detach
gladterm codex --cd "$PWD" --detach
```

1. B에서 **Ctrl+Shift+H**로 A에 연결하고 A에서 출력된 세션 번호를 선택합니다. **SSH** 배지로 원격 대화를 식별할 수 있습니다. 제어하는 쪽에서 인식된 프롬프트를 확인하면 채팅이 열립니다. 직접 보기를 전환하거나 로그인을 완료하거나 원래 터미널의 권한 대화 상자를 검토할 때는 **F6**을 사용하세요. 채팅에서 세션을 제어하는 동안 권한 요청이 도착하면 입력을 일시 중지하고 해당 터미널을 표시합니다. 승인 후 채팅을 다시 열면 도구가 실행되는 동안 내용을 읽을 수 있습니다.
2. A에서 여전히 프로그램을 제어하는 경우 **관찰**을 선택하고 **F6**으로 메시지를 읽고 복사합니다. B에서 입력하려면 A에서 제어권을 해제하고 B에서 **제어 권한 가져오기**를 선택하세요. 현재 프롬프트를 확인합니다. 보내지 않은 초안은 입력한 창에 남습니다.
3. 연결에 실패하면 **F5**로 다시 연결한 후 원래 화면을 확인하세요. **전송 여부를 알 수 없습니다…** 가 표시되면 다시 보내기 전에 CLI가 마지막 메시지를 받아들였는지 확인하세요. 초안은 채팅에 남아 있습니다. GladTerm은 전송을 재시도하지 않습니다.

데스크톱은 기존 SSH 터널을 통해 호스트의 구조화된 기록을 읽습니다. 처음 읽을 때는 보존된 대화 턴을 복원합니다. 이후 활성 채팅은 350 ms에 네트워크 지연 시간을 더한 간격으로 완전한 새 레코드를 요청합니다. 데스크톱에서는 자체 기본 제공 어댑터와 [채팅 훅](agents.md)을 사용합니다. 이 기능들은 메시지 내용을 볼 수 있습니다. 신뢰할 수 있는 컴퓨터에만 연결하고 믿을 수 있는 훅만 활성화하세요. 데몬은 쓰기 작업 전에 세션 인스턴스, 제어자, 이벤트 리비전, 터미널 프레임, 포그라운드 프로세스를 확인합니다. 이런 확인은 경쟁 상태를 줄입니다. 다만 특정 프롬프트에 대한 CLI의 수락 여부까지 보장하지는 못합니다.

관리되는 Claude Code 및 Codex 런처는 이 데이터 피드를 제공합니다. 호스트는 [오래된 턴의 기록을 정리하여 공간을 확보합니다](agents.md#long-conversations-and-search). 연결을 복원하면 보존된 대화 부분을 복원합니다. 어댑터에 문제가 생겼다면 **F6**을 눌러 원래 화면으로 돌아갑니다. `command claude` 또는 `command codex`로 직접 시작한 CLI, 수동 포워딩한 `--socket`, 사용자 지정 어댑터, ACP는 이 원격 채팅 경로를 제공하지 않습니다. 그래도 원래 TUI를 제어할 수 있습니다. GladTerm은 관련 없는 다른 터미널의 프로세스에 PID로 연결할 수 없습니다.

[Android 및 iPhone](../mobile/README.md)에서도 별도의 제한된 SSH 명령을 사용합니다. 읽기 전용 모드에서 시작하세요. 사용 가능한 경우 세션 목록에 프로그램과 활동 정보가 포함됩니다. 제어권을 가진 상태에서는 한 줄의 텍스트를 보내고 명시적인 화살표, Tab, Enter, Esc, Ctrl+C 버튼을 사용합니다. 스마트폰은 터미널의 텍스트 스냅샷을 표시합니다. 구조화된 채팅은 데스크톱 기능입니다.

## 수동으로 소켓 포워딩

A에서 작업 디렉터리로 사용할 디렉터리에서 데몬을 시작합니다. SSH 세션을 종료할 때 시스템이 데몬을 중지하지 않도록 로그아웃 후에도 유지되는 사용자 서비스나 로컬 터미널을 사용하세요. 다음 명령은 비공개 임시 디렉터리를 만듭니다. 명령이 출력하는 절대 경로를 저장해 두세요.

```bash
host_dir=$(mktemp -d)
printf '%s\n' "$host_dir/control"
./gladterm --socket "$host_dir/control" serve
```

B에서 [OpenSSH의 로컬 Unix 소켓 포워딩](https://man.openbsd.org/ssh.1#L)을 시작합니다. `user@host`를 이미 신뢰하는 접속 대상으로, `/tmp/host-dir/control`을 A에서 출력된 경로로 바꿉니다. 이 명령을 계속 실행해 두세요. B의 두 번째 터미널에서 이 명령이 출력하는 경로가 필요합니다.

```bash
local_dir=$(mktemp -d)
printf '%s\n' "$local_dir/host"
ssh -NT -o ExitOnForwardFailure=yes -L "$local_dir/host:/tmp/host-dir/control" user@host
```

B에서 다른 터미널을 열고 `sock`을 B에 출력된 경로로 설정합니다. 먼저 `list`를 실행해 터널이 데몬에 연결되는지 확인하세요. 원격에 연결할 수 없더라도 로컬 소켓이 존재할 수 있습니다. 서버에서 [StreamLocal 포워딩](https://man.openbsd.org/sshd_config.5#AllowStreamLocalForwarding)을 허용해야 합니다. 서버가 이를 차단하면 호스트 관리자에게 문의하세요.

```bash
sock=/tmp/client-dir/host
./gladterm --socket "$sock" list
./gladterm --socket "$sock" open --ui gpui -- bash --noprofile --norc -i
# After closing the window, find the original session ID and use it in place of 1.
./gladterm --socket "$sock" list
./gladterm --socket "$sock" attach --ui gpui 1
```

**원래 탭 복원**: 먼저 A에서 데몬과 프로그램이 계속 실행 중인지 확인하세요. 이전 터널을 중지하고 B의 동일한 로컬 경로에 포워딩을 다시 설정합니다. SSH가 예기치 않게 종료되면서 소켓을 남겼다면 이전 터널이 중지되었고 그 경로가 B에서 직접 만든 임시 포워딩에 속하는지 확인한 후에만 해당 소켓을 제거하세요. **A의 데몬 소켓은 절대 삭제하지 마세요.**

연결이 끊긴 탭으로 돌아가 **F5**를 누르거나 **다시 연결**을 클릭합니다. 제어 중인 탭의 입력은 일시 중지된 상태로 유지됩니다. 화면을 확인한 다음 하단 안내에 따라 입력을 재개합니다. **F6**을 눌러 로컬 초안을 다시 엽니다. 이미 보낸 키 입력과 붙여넣기는 적용되었을 수 있습니다. 클라이언트는 이를 재전송하지 않습니다.

다른 사람이 제어권을 가져갔다면 해제할 때까지 기다렸다가 다시 시도하세요. 데몬이 다시 시작되었다면 세션 ID가 일치하더라도 GladTerm은 재연결을 거부합니다. B에서 새 비공개 디렉터리를 선택했다면 이전 창의 초안을 복사하고 새 경로로 `list`와 `attach`를 실행합니다. 터널이 중지된 후 직접 생성한 임시 디렉터리만 정리하세요.

## 느린 연결에서 입력

입력이 잠시 중단된 후 GladTerm은 첫 입력 이벤트를 단독으로 보냅니다. 서비스가 그 이벤트를 받아들이면 기다리고 있는 일반 키 입력들을 묶어 보낼 수 있습니다. 별도의 Enter는 앞서 보낸 텍스트가 수락된 후에만 전송됩니다. 느린 연결에서는 이 때문에 한 번의 네트워크 왕복이 추가될 수 있습니다. 붙여넣기나 입력기의 문자 조합 확정은 하나의 이벤트에 여러 문자를 포함할 수 있습니다.

탭의 연결을 해제하면 입력 대기열이 즉시 닫힙니다. 시간 초과와 늦은 응답이 동시에 도착하면 시간 초과가 우선합니다. 두 동작 모두 이미 보낸 바이트를 회수할 수 없습니다. 다시 연결한 후에는 프롬프트를 확인하고 불완전하게 남아 있는 명령을 지운 다음 계속하세요.

서비스가 응답하지 않아 입력 대기열이 넘치면 GladTerm은 입력을 일시 중지하고 사용자가 재개하기를 기다립니다. 명령의 첫 부분은 서비스에 이미 도달했을 수 있습니다. 화면을 확인하고 미완성 명령을 지우세요.

## 컴퓨터 간 제어권 넘기기

A에서 GPUI로 세션을 제어한 다음 B에서 이 명령을 실행합니다. B의 세션 목록에서 **관찰**을 클릭하거나 아직 열지 않은 세션을 선택하고 **W**를 눌러도 됩니다. **F5**로 목록을 갱신하세요. 수동으로 `attach ID`를 실행하려면 독점 제어권이 필요하며 이를 확보할 수 없으면 실패합니다.

```bash
./gladterm --socket "$sock" attach 1 --watch
```

1. B의 읽기 전용 창에는 **관찰 중**이 표시됩니다. 텍스트를 선택하고 복사할 수 있습니다. 격자는 제어하는 쪽의 스크롤 위치와 크기를 따릅니다. 화면에 다 들어오지 않는 경우 로컬 글꼴 크기를 줄이거나 창을 확대하세요. 읽으려면 **F6**을 누릅니다. 초안 편집과 붙여넣기는 비활성화됩니다. 이 창에서는 키 입력, 마우스 보고, 포커스 이벤트, 크기 조정 이벤트를 PTY에 보내지 않습니다.
2. A에서 **Ctrl+Shift+O**를 누르고 세션 1의 **해제**를 선택합니다. A는 계속 열람합니다. 이 탭의 제어권만 해제됩니다. 이미 보낸 입력은 여전히 적용될 수 있습니다.
3. B에서 화면을 검토한 후 **제어 권한 가져오기**를 클릭합니다. 다른 사람이 아직 제어권을 가지고 있으면 **Esc**를 눌러 계속 열람하세요. GladTerm은 요청을 대기열에 넣거나 강제로 제어권을 가져오지 않습니다. 새 제어자가 격자에 들어오면 PTY 크기가 조정되고 TUI가 다시 그려질 수 있습니다. A에 제어권을 돌려주려면 두 기기의 역할을 바꾸어 같은 단계를 반복합니다.

`--watch`는 이 탭에만 적용됩니다. 새 셸을 열면 쓸 수 있는 별도의 세션이 만들어집니다. 신뢰할 수 없는 사용자에게 자신의 계정에 대한 제한된 접근 권한을 부여하는 용도로는 적합하지 않습니다.

## 클라이언트가 공유하는 정보

- **제어권**: 한 번에 한 연결만 입력을 보내거나 세션의 크기를 조정하거나 스크롤 위치를 바꿀 수 있습니다. 두 GUI 모두 키 입력을 받기 전에 `claim`을 보냅니다. 동일한 연결에서 `claim`을 반복해도 추가 효과가 없습니다. 독립 스크립트도 처음으로 성공하는 `input`, `scroll` 또는 `resize`를 통해 제어권을 가져갈 수 있습니다. `list`에서 `controlled`는 세션이 사용 중이라는 뜻이고 `detached`는 사용할 수 있다는 뜻입니다. 연결이 끊긴 뒤에는 데몬이 EOF를 처리할 때까지 기다린 후 제어권을 가져오세요. 반쯤 열린 원격 연결에서 제어권을 무기한 유지할 수 있습니다. 강제로 가져오는 기능은 없습니다.
- **색상**: `spawn`과 `claim`은 16개 ANSI 색과 텍스트, 배경, 커서의 총 19개 숫자로 구성된 `colors`를 받습니다. `id`를 지정한 `colors`는 새 색을 보냅니다. 제어권이 없으면 서비스는 이를 무시합니다. 이 색은 [프로그램에 응답](theme.md#programs-follow-your-theme)하는 데만 사용합니다.
- **연결**: 각 네이티브 탭에는 전용 제어 연결과 별도의 표시 연결이 있습니다. `watch`는 전체 제어 연결을 읽기 전용으로 바꾸고 그 연결이 제어하는 모든 세션의 제어권을 해제합니다. 검색 시에는 해당 인스턴스의 화면과 기록을 읽기 위한 단기 연결을 열므로 관찰자가 검색해도 공유 표시 영역은 그대로 유지됩니다. `claim`에 실패하면 클라이언트는 읽기 전용 상태로 남습니다. 클라이언트는 독립적으로 프레임을 가져오지만 동일한 PTY의 기록에서 스크롤 위치를 공유합니다.
- **데몬 식별**: 시작할 때 데몬은 무작위 인스턴스 ID를 생성합니다. `list`, `spawn`, `claim`, `watch` 응답에는 `instance`가 포함됩니다. 세션을 만들거나 제어권을 가져올 때 네이티브 클라이언트는 해당 인스턴스가 이미 창에 연결된 인스턴스와 일치하는지 확인합니다. 표시 연결의 첫 프레임도 일치해야 합니다. 데몬은 오래된 `instance`로 온 `spawn`, `claim`, `poll` 요청을 거부합니다. ID로 데몬의 재시작을 감지하지만 인증 기능은 제공하지 않습니다.
- **권한**: 소켓에 접근할 수 있으면 누구나 임의의 명령을 시작하고 세션을 닫으며 화면을 읽을 수 있습니다. 다른 연결에서 입력을 제어하고 있어도 관리 명령 `close`가 작동합니다. 두 컴퓨터에서 모두 소켓 디렉터리를 자신의 사용자 계정만 접근할 수 있도록 유지하세요. SSH 포워딩은 사용자별 인가 기능을 제공하지 않습니다. 공개 수신기, 공유 경로, 에이전트 포워딩, 신뢰하지 않는 플러그인의 접근을 피하세요.
- **애플리케이션**: 프레임은 화면에 보이는 텍스트를 전달합니다. 애플리케이션은 A의 환경에서 실행됩니다. 기본적으로 `open`은 A의 데몬 작업 디렉터리를 사용합니다. A에서 다른 디렉터리를 선택하려면 `open --cd /absolute/path/on/host`를 사용하세요. B의 작업 디렉터리는 영향을 주지 않습니다. 데스크톱은 호스트 선택 화면을 통해 관리되는 Claude Code 및 Codex 기록을 읽을 수 있습니다. B의 플러그인 파일, 초안, 로컬 첨부 파일은 B에 남습니다.
- **복구**: 프로그램이 종료되면 최종 화면은 `close`를 실행할 때까지 유지됩니다. 데몬이 비정상 종료되거나 시스템이 로그아웃 시 데몬을 중지하거나 데몬이 재시작되거나 동일한 주소의 다른 서비스로 대체되는 경우 복구가 보장되지 않습니다. 정식 출시 전까지 프로토콜 버전, 네트워크 백프레셔, 다양한 지연 시간에서의 사용자 피드백을 테스트해야 합니다. `list`를 실행한 다음 원하는 세션의 제어권을 명시적으로 가져오세요. 기억한 ID를 이용한 자동 재연결은 피하세요.

## Test coverage

### Pairing

Use a private test home with disposable sessions and a trusted LAN. Build the Linux desktop and [mobile Python bindings](../mobile/README.md) first. The desktop test needs a private IPv4 interface and `zbarimg` from Ubuntu's `zbar-tools` package. Only the test uses this QR decoder.

```bash
native-ui/tests/run.sh native-ui/tests/pair.py
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" python3 mobile/tests/pair.py
# Simulate two devices on a private LAN (Linux, Python 3.12+, util-linux and iproute2).
PYTHONPATH="$PWD:$PWD/mobile/core/target/debug" unshare -Urn /usr/bin/python3 mobile/tests/pair.py --lan
cargo test --locked --manifest-path pair/Cargo.toml
```

The desktop test decodes the rendered QR in memory, compares it with **Copy invitation**, connects a second desktop and checks that opening another settings page on the host ends viewing. The mobile test uses loopback to check canceled and used invitations, read-only access, control, Unicode input, rejection of a stale Enter and disconnection. The transport tests include a local TLS proxy.

### Check pairing on two devices

Use matching builds and a test account with only disposable sessions. Keep the host terminal visible in a separate window while the sharing panel is open. Do not record the QR code or invitation.

1. **View over Wi-Fi.** Run `echo first` on the host. Create a **Read only** invitation and scan it in the phone app, or join privately on another Linux desktop. Open the session and look for `first`. Run `echo second` on the host. The viewer should show the new output without letting you take control.
2. **Revoke access.** Choose **Stop sharing** on the host. The viewer should disconnect. Run `echo third` on the host and check that the viewer does not update. The original code should no longer connect.
3. **Check control and recovery.** On a trusted device, use a fresh **Allow control** invitation after releasing the host terminal with **Ctrl+Shift+O → Release**. Choose **Take control** on the viewer. Send `echo 你好`, verify the typed line, then press **Enter**. Check that the output appears once on both devices. Disconnect the viewer. Reclaim the original terminal on the host and verify that the shell still accepts input.
4. **Check a public tunnel separately.** With a [test tunnel](#use-your-own-cloudflare-tunnel) running, turn off Wi-Fi on the phone and repeat the read-only and revocation checks over cellular data. Stop sharing and disable the test route afterward.

Local simulations cannot verify camera scanning, Wi-Fi reachability or the public Cloudflare route.

### SSH

The [end-to-end test](../native-ui/tests/remote.py) uses an [isolated OpenSSH fixture](../tests/ssh_tunnel.py) over loopback on a single Linux machine. It uses temporary keys, a pinned test host key, a single-connection `sshd`, and a separate display and `HOME`. Only the test daemon's socket is mounted into the server-side SSH process. The machine must support bubblewrap. The tests ran on Ubuntu 26.04 with OpenSSH 10.2 and the [native UI dependencies](../native-ui/README.md).

```bash
mkdir -p target/ssh-test
(cd target/ssh-test && apt download openssh-server && dpkg-deb -x openssh-server_*.deb .)
native-ui/tests/run.sh native-ui/tests/remote.py
native-ui/tests/run.sh native-ui/tests/remote_handoff.py
native-ui/tests/run.sh native-ui/tests/sharing.py
native-ui/tests/run.sh native-ui/tests/remote_agents.py "$(command -v claude)" "$(command -v codex)"
native-ui/tests/run.sh native-ui/tests/hosts.py
native-ui/tests/run.sh native-ui/tests/hosts.py --unknown-host
native-ui/tests/run.sh native-ui/tests/workspace.py
```

They cover hosts, reconnection to the same shell without replayed keystrokes, and handoff between two windows. The [agent handoff test](../native-ui/tests/remote_agents.py) stops before any choice is confirmed, so it covers no signed-in conversations. It does not cover mobile input either. The [structured Chat test](../native-ui/tests/remote_chat.py) runs the original CLI with a local model server. See the [desktop test commands](../native-ui/README.md) to run it with each CLI.
