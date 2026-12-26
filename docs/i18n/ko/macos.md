# macOS에서 GladTerm 사용하기

macOS용 GladTerm은 Apple 서명이 없는 초기 미리보기 버전입니다. 1.0.0-alpha.0.dev.8 이후의 [릴리스](https://github.com/gladoffice/gladterm/releases)에는 CPU 종류별 디스크 이미지가 포함되어 있습니다.

GladTerm을 사용하려면 Intel 또는 Apple silicon Mac에 macOS 11 이상이 필요합니다. 자동화 테스트는 macOS 15를 실행하는 GitHub의 Mac에서만 진행합니다. 패키지는 두 CPU에서 모두, 소스 코드는 Intel에서 테스트합니다. 실제 프로그램 대신 Codex, Claude Code 및 ACP 에이전트의 대역을 사용합니다. macOS 11이 설치된 Intel MacBook Pro에서 한 사람이 직접 GladTerm을 열어 정상 작동을 확인했습니다. macOS 12~14는 테스트하지 않았습니다. Apple silicon 버전도 아직 수동으로 테스트한 사람이 없습니다.

## 설치

[Homebrew](https://brew.sh)를 사용하면 명령 하나로 해당 CPU용 애플리케이션과 `gladterm` 명령을 설치할 수 있습니다. 그런 다음 [최초 실행을 허용하세요](#open-an-application-that-is-not-notarized).

```bash
brew install --cask gladoffice/tap/gladterm
```

이전에 디스크 이미지로 GladTerm을 설치했다면 먼저 앱을 휴지통으로 옮기고 `/usr/local/bin/gladterm`에 만든 링크를 제거하세요. 설정은 그대로 유지됩니다.

Homebrew 없이 설치하려면 디스크 이미지를 사용하세요.

1. `uname -m`을 실행하세요. Intel이라면 `x86_64` 이미지를, 명령의 출력이 `arm64`라면 `aarch64` 이미지를 선택하세요.
2. 체크섬을 비교하세요. 두 파일은 현재 디렉터리에 있어야 합니다.

   ```bash
   shasum -a 256 -c gladterm-*-macos-*.dmg.sha256
   ```

   [GitHub CLI](https://cli.github.com/)로 GladTerm의 릴리스 워크플로가 해당 이미지를 빌드했는지도 확인할 수 있습니다.

   ```bash
   gh attestation verify gladterm-*-macos-*.dmg --repo gladoffice/gladterm \
     --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml
   ```

3. 이미지를 열고 **GladTerm**을 **Applications**로 드래그하세요. 이미지를 연 상태에서 실행하거나 다운로드한 앱을 옮기지 않은 채로 실행하면 서비스가 시작되지 않습니다.
4. 명령줄에서 이용할 수 있도록 애플리케이션 내의 프로그램에 링크를 만드세요. Apple silicon에서는 `/usr/local/bin`이 아직 없을 수 있습니다.

   ```bash
   sudo mkdir -p /usr/local/bin
   sudo ln -s /Applications/GladTerm.app/Contents/MacOS/gladterm /usr/local/bin/gladterm
   gladterm --version
   ```

Finder의 **Open With**에는 일반 텍스트와 폴더의 경우 GladTerm이 표시됩니다. 그 외의 파일에는 메뉴의 **Other…** 항목을 선택하세요. [직접 기본 앱으로 지정하지 않는 한](guide/workspace.md#open-files-with-gladterm) 어느 것에도 기본 앱으로 설정되지 않습니다. 파일을 열어 GladTerm이 실행됐다면 Dock의 아이콘을 클릭하거나 **Command+N**을 눌러 저장된 레이아웃이 적용된 평소 창을 여세요.

### 공증되지 않은 애플리케이션 열기

GladTerm은 아직 Apple Developer 계정이 없습니다. 애플리케이션은 애드혹(ad hoc) 서명으로 손상 여부를 확인할 수 있지만 이 서명은 개발자를 식별하지 않습니다. 따라서 macOS는 다운로드한 앱의 최초 실행을 차단합니다.

1. GladTerm을 한 번 여세요. 경고에서 **Move to Trash**가 아닌 **Done**을 선택하세요.
2. **System Settings → Privacy & Security**를 열고 **Security**까지 스크롤한 다음 GladTerm 옆의 **Open Anyway**를 선택하세요.
3. 암호를 입력해 확인하세요.

GladTerm 자체 워크플로에서 제공한 체크섬과 비교한 파일에만 이 작업을 하세요. Homebrew는 체크섬을 대신 비교해 주며, Homebrew로 설치하더라도 위 세 단계가 필요합니다. 터미널에서 `xattr -d -r com.apple.quarantine /Applications/GladTerm.app`을 실행해도 같은 효과가 있습니다.

애드혹 서명은 빌드할 때마다 바뀝니다. 업데이트 후 macOS가 폴더, 마이크 또는 다른 애플리케이션에 대한 접근 권한을 다시 요청할 수 있습니다.

## 키보드

Command는 GladTerm에서 처리하고 Control은 터미널 내 프로그램에 전달합니다. Option은 문자를 입력하거나 프로그램의 Alt 키로 동작합니다. 이 표에 없는 단축키의 경우 [데스크톱 동작](actions.md)과 다른 가이드에 나온 Ctrl을 Command로 바꿔 사용하세요. 사용자 지정 단축키가 우선합니다.

창에서는 Mac 메뉴의 기호로 단축키를 표시합니다. ⌃ Control, ⌥ Option, ⇧ Shift, ⌘ Command입니다. 이 표의 Cmd+Shift+P는 ⇧⌘P로 표시됩니다.

| 용도 | 키 |
| --- | --- |
| 새 창 | Cmd+N |
| 새 탭, 창 영역 닫기 | Cmd+T, Cmd+W. Cmd+Shift+T, Cmd+Shift+W도 가능 |
| 다음 탭, 이전 탭 | Ctrl+Tab, Ctrl+Shift+Tab. Cmd+Shift+], Cmd+Shift+[도 가능 |
| 탭 1~9로 이동 | Cmd+1…9. Cmd+Option+1…9도 가능 |
| 오른쪽으로 분할, 아래로 분할 | Cmd+D, Cmd+Shift+D |
| 다음 창 영역, 이전 창 영역 | Cmd+Shift+Space 또는 Cmd+], Cmd+[ |
| 방향에 따라 창 영역에 포커스 | Cmd+Option+arrow |
| 창 영역 확대 | Cmd+Shift+Enter |
| 복사, 붙여넣기 | Cmd+C, Cmd+V. Cmd+Shift+C, Cmd+Shift+V도 가능 |
| 편집기에서 접기, 펼치기 | Cmd+Option+[, Cmd+Option+] |
| 터미널, 채팅 또는 편집기에서 찾기 | Cmd+F |
| 다음 일치 항목 | Cmd+G 또는 F3. 이전 항목은 Shift+F3 |
| 스크롤 기록 지우기 | 터미널에서 Cmd+K |
| 처음 또는 끝으로 스크롤 | Cmd+Home, Cmd+End |
| 이전 프롬프트, 다음 프롬프트 | Cmd+Shift+Up, Cmd+Shift+Down |
| 채팅 및 터미널 | Cmd+L 또는 F6 |
| 파일 검색, AI 대화 | Cmd+Shift+F, Cmd+Shift+Y |
| 새 Codex | Cmd+Shift+I |
| 명령 팔레트, 도움말 | Cmd+Shift+P, Cmd+? |
| 설정 | Cmd+, |
| 최소화, 전체 화면 | Cmd+M, Ctrl+Cmd+F |
| 숨기기, 종료 | Cmd+H, Cmd+Q |
| **편집기** | |
| 바꾸기, 모두 바꾸기 | Cmd+Option+F, Cmd+Option+Enter |
| 줄로 이동 | Ctrl+G |
| 다음 일치 항목 선택, 모든 일치 항목 선택 | Cmd+D, Cmd+Shift+L |
| 커서 추가 | Option+click |
| **파일** | |
| 새 파일, 새 폴더 | Cmd+Option+N, Cmd+Shift+N |
| 점으로 시작하는 이름 표시 또는 숨기기 | Cmd+Shift+. |
| 복제, 속성 | Cmd+D, Option+Enter |
| 휴지통으로 이동 | Cmd+Backspace 또는 Delete |
| 뒤로, 앞으로, 상위 폴더 | Cmd+[, Cmd+], Cmd+Up |
| 경로 복사, 상대 경로 복사, 이름 복사 | Cmd+Shift+C, Cmd+Option+Shift+C, Cmd+Option+C |
| **창 영역, 검색 및 설정** | |
| 보기의 옵션 | Cmd+Option과 문자 또는 숫자. 다른 가이드에서는 Alt로 표기 |
| 검색 시 숨겨진 파일, 관련 대화 | Cmd+Option+Y |
| 색인 삭제 | Cmd+Option+Backspace |
| 파일 또는 편집기 메뉴 | Cmd+Option+O |
| 설정 페이지 | Cmd+숫자 |

파일의 메뉴 항목 **이동할 위치…** 에는 이곳에서 단축키가 지정되지 않습니다. Cmd+M은 창을 최소화하기 때문입니다. 키보드 포커스가 있는 보기에 따라 동작이 달라지므로 편집기에서 Cmd+D는 다음 일치 항목 선택, 파일에서는 복제 기능입니다.

텍스트 필드와 편집기에서 사용하는 키입니다.

| 키 | 동작 |
| --- | --- |
| Option+Left, Option+Right | 단어 단위로 이동 |
| Cmd+Left, Cmd+Right | 줄의 처음 또는 끝으로 이동 |
| Cmd+Up, Cmd+Down | 텍스트의 처음 또는 끝으로 이동 |
| Option+Backspace, Option+Delete | 단어 삭제 |
| Cmd+Backspace | 줄의 처음까지 삭제 |

이동하는 동안 선택하려면 Shift를 함께 누르세요. 터미널에서 Option+Left와 Option+Right는 Esc b와 Esc f를, Cmd+Left와 Cmd+Right는 Ctrl+A와 Ctrl+E를, Cmd+Backspace는 Ctrl+U를 보냅니다. Kitty 키보드 프로토콜을 활성화한 프로그램에는 Option과 방향키가 그대로 전달되며 Command 조합키는 전달되지 않습니다.

마우스로 Cmd+click하면 링크를 열거나 기존 선택 범위에 추가하고, Shift+click하면 선택 범위가 늘어나며, Cmd를 누른 상태로 휠을 돌리면 이미지와 파일의 아이콘 배율을 조정합니다. Ctrl+click은 오른쪽 클릭입니다. 프로그램에서 마우스를 사용하는 동안에도 Shift+drag로 텍스트를 선택할 수 있습니다.

- 미국식 및 ABC 키보드 배열에서는 터미널에서 Option이 Alt처럼 동작합니다. 다른 배열에서는 `@`와 `[` 등의 문자를 입력합니다.
- 미국식 배열에서는 Option+E, I, N, U 및 백쿼트 키를 사용해 악센트 문자를 입력하기 시작합니다.
- Cmd+[와 Cmd+]를 사용하려면 Option을 누르지 않고 대괄호를 입력할 수 있는 배열이 필요합니다. 프랑스어 키보드에서는 숫자를 입력할 때 Shift를 누르세요.
- 문자 키를 계속 누르면 반복 입력됩니다.

## 파일의 위치

| 파일 | 위치 |
| --- | --- |
| 설정, 키, 플러그인, `startup.lua` | `~/.config/gladterm/` 또는 `$XDG_CONFIG_HOME/gladterm/` |
| 창 레이아웃, 저장된 에이전트 대화가 담긴 검색 색인, 업데이트 확인 정보 | `~/.local/state/gladterm/` 또는 `$XDG_STATE_HOME/gladterm/` |
| 제어 소켓 및 채팅 이벤트 | `getconf DARWIN_USER_DIR`가 출력하는 디렉터리의 `gladterm-<uid>/` |

절대 경로의 `XDG_RUNTIME_DIR`로 마지막 디렉터리를 대체할 수 있습니다. macOS는 소켓 경로를 103바이트로 제한하므로 짧게 유지하세요. 소켓 옆의 `.lock` 파일은 해당 소켓의 소유자가 아직 실행 중임을 나타냅니다.

새 셸은 Terminal 앱과 마찬가지로 로그인 셸입니다. Zsh는 `~/.zprofile`도 읽습니다. Bash는 `/etc/profile`과 `~/.bash_profile`, `~/.bash_login`, `~/.profile` 중 처음으로 존재하는 파일을 읽지만 `~/.bashrc`는 읽지 않습니다. Finder에서처럼 로캘이 설정되지 않은 경우 서비스는 `LC_CTYPE=UTF-8`을 사용합니다. GladTerm은 `PATH`, 홈 디렉터리, `/opt/homebrew/bin` 및 `/usr/local/bin`에서 에이전트를 찾습니다.

## 업데이트 또는 제거

먼저 세션을 종료하고 서비스를 중지하세요. 애플리케이션을 교체해도 실행 중인 서비스는 바뀌지 않습니다. 이미 교체했다면 [창과 서비스를 다시 시작하세요](guide/README.md#restart-after-an-update).

```bash
gladterm list
gladterm stop
```

업데이트하려면 GladTerm을 종료하고 **Applications** 안의 애플리케이션을 교체하세요. GladTerm이 열려 있으면 Finder가 거부합니다. Homebrew를 사용한다면 `brew update && brew upgrade --cask gladterm`을 실행하세요. macOS가 새 버전을 열 것인지 다시 묻습니다. 제거하려면 GladTerm을 휴지통으로 옮기고 `/usr/local/bin`의 링크를 제거하세요. 설정 및 저장된 상태는 직접 삭제할 때까지 유지됩니다.

```bash
sudo rm /usr/local/bin/gladterm
rm -r ~/.config/gladterm ~/.local/state/gladterm
```

Homebrew를 사용한다면 대신 `brew uninstall --cask gladterm`을 실행하세요. 설정과 저장된 상태도 삭제하려면 `--zap`을 추가하세요.

## 제한 사항

- GTK 클라이언트와 Daily 프로필에는 Linux가 필요합니다.
- 번들에 포함된 Bash 3.2는 파일 창 영역의 요청에 따라 폴더를 변경하지만 다음 Enter 입력 전까지 프롬프트에 이전 폴더 이름이 남아 있습니다. Bash 자동 완성에는 Bash 4 이상이 필요합니다. Zsh는 영향을 받지 않습니다.
- 줄 단위로 입력을 읽는 프로그램에서 한 줄에 전달할 수 있는 최대 크기는 1023바이트입니다. GladTerm은 macOS가 내용을 잘라 버리지 않도록 더 긴 붙여넣기를 거부합니다.
- 셸이 종료되면 macOS는 백그라운드 프로그램을 터미널에서 분리합니다. 프로그램은 계속 실행되지만 이후의 출력은 사라집니다.
- 새 세션은 libghostty 엔진을 사용합니다. 아직 macOS에서 직접 사용해 본 사람이 없으며 해당 개발자들은 macOS 14 이상에서만 테스트합니다. **설정 → 터미널 → 터미널 엔진**에서 Alacritty도 선택할 수 있습니다.
- 여기에는 스크롤 스크린샷 및 기본 선택 영역(primary selection)이 없습니다. 메뉴에도 표시하지 않습니다.
- `gladterm screenshot`으로 터미널을 캡처하거나 직접 선택한 화면 영역을 캡처할 수 있습니다. 창, 탭 또는 보기의 캡처와 `gladterm screenshot color`에는 Linux가 필요합니다.
- 파일 창 영역은 GNOME의 SFTP 폴더를 열지 못합니다. 대신 SSH 파일 시스템을 마운트하세요.
- macOS는 자체 프로그램의 환경 변수를 숨깁니다. `/bin/zsh`에서 폴더 변경은 대신 사용자가 검토할 `cd` 명령을 사용합니다.
- PDF 미리보기에는 Linux에서처럼 Poppler가 필요합니다. Homebrew 등으로 설치할 수 있습니다. Office 문서에는 **Applications**의 LibreOffice도 필요합니다.
- 종료할 때 저장하지 않은 문서와 초안이 있는지 묻습니다. 이 확인으로 로그아웃이나 재시작도 중단됩니다. 처리한 뒤 다시 선택하세요.
- 이미지에 추가하는 텍스트는 기본적으로 번들에 포함된 Source Han Sans를 중국어, 일본어, 한국어에 사용합니다. 최신 macOS의 PingFang처럼 CoreText로만 그릴 수 있는 글꼴은 글꼴 메뉴에서 제외합니다.

## Build an image

Install Rust, Python 3.12 or later with pip, the Xcode command line tools and, for the x86_64 image, nasm.

```bash
scripts/package-macos.sh x86_64
tests/macos-app.sh target/dist/gladterm-*-macos-x86_64.dmg
```

Either CPU can build for both after `rustup target add`. To test the service and command line alone, pass `--without-desktop` before the CPU. The tests run only an image for the current CPU.

The package script signs with [macos-image.sh](../scripts/macos-image.sh). It signs every program in the application, then the application, and turns on the hardened runtime. Without the variables below it signs ad hoc and says so.

| Variable | Meaning |
| --- | --- |
| `GLADTERM_SIGN_IDENTITY` | Developer ID Application certificate in a keychain, by name or SHA-1 |
| `GLADTERM_NOTARY_KEY` | Path of the `.p8` file of an App Store Connect API key |
| `GLADTERM_NOTARY_KEY_ID`, `GLADTERM_NOTARY_ISSUER` | IDs of that key |

With an API key the script sends the application and then the image to Apple, waits for the answers, staples both tickets and asks Gatekeeper. A refusal prints Apple's log and stops the build. Tests cover this path with a certificate made on the runner and a stand-in for Apple's service. It has never run with a real account.

Three programs have [entitlements](../packaging/macos/entitlements.plist): the launcher, the service and the desktop. They let a program in a terminal ask to control other applications and to use the microphone and camera. macOS puts these questions to GladTerm, and the hardened runtime would refuse without asking. The other programs have none. No program may load foreign libraries, create executable memory or be debugged.

To test signing without another build, run the workflow **GladTerm macOS** with the part `window` and the number of an earlier run.

### Sign and notarize releases

The release workflow signs and notarizes as soon as five repository secrets exist. With none of them it builds as before, and the summary of the run says that the images are not signed. With only some of them it stops and names the others.

1. Join the [Apple Developer Program](https://developer.apple.com/programs/enroll/) with an Apple Account that uses two-factor authentication. It costs 99 USD a year. The signature shows the name of the account. That is your legal name for an individual, or the name of an organization, which needs a D-U-N-S number.
2. On a Mac, open **Keychain Access → Certificate Assistant → Request a Certificate From a Certificate Authority**. Enter your email address, choose **Saved to disk** and save the request.
3. As the Account Holder, open [Certificates](https://developer.apple.com/account/resources/certificates/add), choose **Developer ID Application** with the **G2 Sub-CA** and upload the request. Do not choose Apple Development, Apple Distribution or Developer ID Installer. Download the certificate and open it, so that it joins its private key in the keychain **login**.
4. In Keychain Access under **My Certificates**, select the certificate with its private key and export both as `certificate.p12` with a new, long password. Keep a copy of the file and the password offline.
5. In [App Store Connect](https://appstoreconnect.apple.com/access/integrations/api), open **Users and Access → Integrations → App Store Connect API → Team Keys**. Request access if asked, then generate a key with the access **Developer**. Download the `.p8` file, which Apple offers only once. Note the **Key ID** in the list and the **Issuer ID** above it.
6. Add the secrets with [GitHub CLI](https://cli.github.com/), or under **Settings → Secrets and variables → Actions**. The last three commands ask for the value.

   ```bash
   base64 -i certificate.p12 | gh secret set MACOS_CERTIFICATE --repo gladoffice/gladterm
   gh secret set MACOS_NOTARY_KEY --repo gladoffice/gladterm < AuthKey_KEYID.p8
   gh secret set MACOS_CERTIFICATE_PASSWORD --repo gladoffice/gladterm
   gh secret set MACOS_NOTARY_KEY_ID --repo gladoffice/gladterm
   gh secret set MACOS_NOTARY_ISSUER --repo gladoffice/gladterm
   ```

   | Secret | Content |
   | --- | --- |
   | `MACOS_CERTIFICATE` | `certificate.p12` in Base64 |
   | `MACOS_CERTIFICATE_PASSWORD` | Its password |
   | `MACOS_NOTARY_KEY` | The whole text of the `.p8` file |
   | `MACOS_NOTARY_KEY_ID` | Key ID, 10 characters |
   | `MACOS_NOTARY_ISSUER` | Issuer ID, a UUID |

7. Try it without a release. Run **Linux preview packages** by hand on `main` and look for **signed and notarized** in the summary. Apple can take hours for the first submissions of a new account. Download an image from the run in a browser, open it and start GladTerm. macOS should ask only whether to open a file from the internet.
8. Then remove [the steps for an application that is not notarized](#open-an-application-that-is-not-notarized) from this guide, and the word unsigned from the READMEs, the website and the release checklist. The release notes change by themselves.

Everybody who can push a branch can use repository secrets. Give write access only to people you trust with the certificate. Only the release workflow reads these secrets, on version tags and on `main`. The workflow for branches never gets them. If the key or certificate leaks, revoke it on the pages of steps 3 and 5. After a certificate is revoked, macOS can also refuse the images published with it. Developer ID certificates are valid for five years.

### Homebrew

[gladterm.rb.in](../packaging/homebrew/gladterm.rb.in) is the template of the Homebrew Cask for macOS and Linux. It is offered in the organization's own tap, the repository `gladoffice/homebrew-tap`, where each program has one file in `Casks/`. This command prints the Cask of a published release with its checksums.

```bash
scripts/homebrew_cask.py 1.0.0-alpha.1
```

To set up the tap, create the repository with [this README](../packaging/homebrew/README.md) and let the release workflow write to it. The key is valid for that one repository and does not expire.

```bash
gh repo create gladoffice/homebrew-tap --public --description 'Homebrew tap of GladOffice'
ssh-keygen -q -t ed25519 -N '' -C gladterm-release -f tap-key
gh repo deploy-key add tap-key.pub --allow-write --title 'GladTerm releases' --repo gladoffice/homebrew-tap
gh secret set HOMEBREW_TAP_KEY --repo gladoffice/gladterm < tap-key
```

Delete both key files afterward. If the organization forbids deploy keys, allow them under **Settings → Repository → Deploy keys** of the organization. After each release the last job of the workflow writes `Casks/gladterm.rb` and nothing else. Without the secret it only warns, and with a wrong key it fails alone. The release stays published. In both cases, update the tap by hand.

```bash
scripts/update-tap.sh 1.0.0-alpha.1 git@github.com:gladoffice/homebrew-tap.git
```

The official repository has other rules.

| | Own tap | Official homebrew/cask |
| --- | --- | --- |
| Install | `brew install --cask gladoffice/tap/gladterm` | `brew install --cask gladterm` |
| Acceptance | Yours | Review by Homebrew. At least 75 stars, 30 forks or 30 watchers, three times as many if the author submits it, and usually a repository older than 30 days |
| Unsigned application | Installs, but macOS blocks the first launch, also after each update | Refused. Applications must pass Gatekeeper |
| New versions | Our workflow writes them | Homebrew's bot follows `livecheck`, or a pull request with `brew bump-cask-pr` |

Homebrew marks every download for Gatekeeper and has deprecated the option that avoided it, so a Cask does not make an unsigned application easier to open. Offer the Cask to the official repository only after notarization and a stable release. Homebrew asks users to trust an own tap, and the full name in the install command does that for GladTerm alone.

GladTerm recognizes an installation with Homebrew and shows `brew update && brew upgrade --cask gladterm` when a new release exists.
