# Linux용 GladTerm · v1.0.0-alpha.0.dev.8 프리 알파

이 안내는 x64 및 ARM64 Linux의 **v1.0.0-alpha.0.dev.8**을 대상으로 합니다. 제공되는 빌드는 [GitHub Releases](https://github.com/gladoffice/gladterm/releases)에서 확인하세요. 패키지 하나를 선택한 뒤 릴리스 페이지에서 연결된 안내를 따르세요. GitHub 소스 코드 압축 파일에는 바이너리가 포함되지 않습니다. 베타 전에 독립적인 제3자 보안 감사를 계획하고 있습니다. 복구용으로 다른 터미널도 설치해 두세요.

## 시도해 볼 작업

- `gladterm`을 실행하고 빌드를 시작한 다음 창을 닫으세요. **계속 실행**을 선택한 후 `gladterm`을 다시 실행하면 같은 셸로 돌아갑니다.
- 프로그램은 **+**, 도구는 **새 창 영역**에 마우스를 올려 [탭 또는 분할 영역을 여세요](guide/workspace.md#launch-a-tab-or-split). 제목 표시줄에서 탭과 터미널 기록을 검색할 수 있습니다.
- **F6**을 눌러 원래 터미널과 채팅을 전환하세요. 채팅에서 많은 [질문과 권한 요청에 응답](agents.md#answer-questions-and-permission-requests-in-chat)할 수 있습니다. 로그인은 원래 CLI를 통해 하세요.
- [SSH](remote.md)로 두 번째 Linux 데스크톱에서 세션을 지켜보거나 제어하세요.

## 패키지 선택하기

릴리스 워크플로는 네이티브 Ubuntu 24.04 러너에서 아키텍처별 실행 파일을 한 번씩 빌드합니다. 다섯 가지 형식은 같은 CPU에 대해 동일한 바이너리를 사용합니다. 다운로드하기 전에 `uname -m`을 실행하세요.

| 출력 | 다운로드 레이블 | DEB 접미사 | 기타 형식 |
| --- | --- | --- | --- |
| `x86_64` | x64 | `amd64` | `x86_64` |
| `aarch64` | ARM64 | `arm64` | `aarch64` |

아래의 명령에는 x64 파일 이름이 나옵니다. ARM64에서는 두 번째 행의 접미사로 바꾸세요. 모든 형식에는 호환되는 시스템 라이브러리, 그래픽 드라이버, X11 또는 Wayland 데스크톱이 필요합니다. AppImage도 호환되는 glibc와 XCB 및 xkbcommon 런타임 라이브러리가 필요합니다.

- **tar.gz**는 관리자 권한 없이 홈 디렉터리에 설치합니다. [Daily](daily.md)도 지원합니다.
- **AppImage**는 sudo나 데스크톱 메뉴 항목 없이 실행합니다. 일반 프로필을 공유합니다.
- **deb**, **rpm**, **pkg.tar.zst**는 모든 사용자에 대해 `/usr/bin/gladterm`과 데스크톱 메뉴 항목을 설치합니다. 패키지 관리자는 라이브러리 버전을 확인합니다. 이미 있는 `~/.local/bin/gladterm`이 우선할 수 있습니다. 설치 방법을 변경하기 전에 `command -v gladterm`으로 확인하세요. 모든 일반 설치는 설정과 세션을 공유합니다.

모든 형식의 데스크톱 메뉴 항목은 파일 관리자에서 텍스트용 프로그램으로 GladTerm을 제공하지만 기본 프로그램으로 등록하지는 않습니다. [GladTerm으로 파일 열기](guide/workspace.md#open-files-with-gladterm)를 참조하세요. 다운로드만 한 AppImage에는 이 항목이 없습니다. 대신 `"$image" edit FILE...`처럼 파일을 인자로 넘기세요.

## 다운로드 검증하기

**v1.0.0-alpha.0.dev.2**부터 릴리스 워크플로는 게시하는 모든 바이너리 패키지에 대해 서명된 빌드 출처 증명을 요구합니다. 다운로드 디렉터리에서 다음 [GitHub CLI 명령](https://cli.github.com/manual/gh_attestation_verify)을 실행하세요. Debian 파일 이름 대신 다운로드한 파일의 정확한 이름을 넣으세요.

```bash
gh attestation verify gladterm-1.0.0-alpha.0.dev.8-linux-amd64.deb \
  --repo gladoffice/gladterm \
  --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
  --source-ref refs/tags/v1.0.0-alpha.0.dev.8
```

이 명령은 다운로드한 파일이 해당 릴리스 태그에 대한 GladTerm 패키징 워크플로에서 나온 것인지 확인합니다. 검증에 실패하면 중단하고 파일 이름과 태그를 확인한 후 다시 다운로드하세요. GitHub는 서명된 출처 증명을 별도로 저장합니다. `apt`, `dnf`, `pacman`으로 로컬 패키지를 설치해도 이 검증은 수행되지 않습니다.

`sha256sum`의 출력을 릴리스 페이지의 **Assets** 아래에 있는 SHA-256 해시와 비교할 수도 있습니다. 더 이전의 **v1.0.0-alpha.0.dev.1** 릴리스에서는 이 해시 검증만 지원합니다.

## 웹사이트 스크립트로 설치하기

설치 프로그램은 x64 또는 ARM64를 감지하고 게시된 Linux tarball을 다운로드한 뒤 SHA-256 해시를 확인하고 압축 파일 안의 설치 프로그램을 실행합니다. Bash, curl, tar, gzip, GNU core utilities가 필요합니다. 일반 사용자 계정으로 실행하세요.

```sh
curl -fsSL https://gladterm.com/install.sh | sh
```

파이프는 웹사이트의 코드를 실행합니다. 실제 스크립트를 실행하기 전에 읽으려면 `curl -fsSL https://gladterm.com/install.sh -o install.sh`로 저장하고 내용을 확인한 뒤 `sh install.sh`를 실행하세요. 서명된 빌드 출처 증명을 독립적으로 확인하려면 [직접 압축 파일을 검증](#verify-the-download)한 뒤 수동 설치 안내를 따르세요.

앱 메뉴에서 **GladTerm**을 열거나 `~/.local/bin/gladterm`을 실행하세요. 설치 프로그램은 셸 설정, 실행 중인 세션, Daily 설치를 그대로 둡니다. `gladterm`으로 다른 빌드가 시작된다면 `command -v gladterm`과 `PATH`를 확인하세요.

업데이트하려면 [데몬 전환](#switch-the-daemon) 후 웹사이트 명령을 다시 실행하세요. 제거하려면 데몬을 중지하고 저장해 둔 스크립트에서 `sh install.sh --uninstall`을 실행하거나 다음 명령을 사용하세요. 제거 작업은 검증된 압축 파일을 다운로드해 그 안의 제거 프로그램을 실행합니다. 설정과 레이아웃은 그대로 남습니다.

```sh
curl -fsSL https://gladterm.com/install.sh | sh -s -- --uninstall
```

## Nix로 실행 또는 설치하기

[Nix](https://nixos.org/download/)와 `nix-command`, `flakes` 기능이 활성화되어 있으면 프로필에 GladTerm을 추가하지 않고 실행할 수 있습니다.

```sh
nix run github:gladoffice/gladterm
```

실행기를 프로필에 유지하려면 [nix profile add](https://nix.dev/manual/nix/stable/command-ref/new-cli/nix3-profile-add.html)를 사용하세요. 그 후에는 `gladterm`을 바로 사용할 수 있습니다.

```sh
nix profile add github:gladoffice/gladterm
gladterm --version
```

flake는 웹사이트 설치 프로그램과 동일하게 게시된 x64 또는 ARM64 압축 파일을 사용합니다. Nix는 파일을 확인하고 실행 파일이 Nix 스토어의 라이브러리를 찾도록 조정합니다. 처음 사용 시 그래픽 라이브러리를 추가로 다운로드할 수 있습니다. 창을 열려면 그래픽 데스크톱이 필요합니다. 그래픽 환경이 없는 컴퓨터에서 `nix run github:gladoffice/gladterm -- --version`으로 CLI를 확인할 수 있습니다.

업그레이드하려면 새 창에서 새로운 `gladterm`을 실행하고 그곳에서 [서비스를 다시 시작](guide/README.md#restart-after-an-update)하세요. 프로필 항목을 제거하기 전에는 `gladterm stop`으로 [데몬을 중지](#switch-the-daemon)합니다. `nix profile list`로 항목 이름을 확인한 다음 `nix profile upgrade gladterm` 또는 `nix profile remove gladterm`을 사용하세요. 설정과 세션 데이터는 일반 GladTerm 프로필을 사용합니다.

특정 릴리스를 계속 사용하려면 "Point Linux installers at v…" 커밋의 ID를 주소에 추가하세요. 예를 들어 `github:gladoffice/gladterm/COMMIT`을 사용합니다. 압축 파일은 태그를 붙인 뒤 게시하므로 릴리스 태그를 지정하면 한 버전 전의 빌드를 받게 됩니다.

## 시스템 패키지 설치하기

**dev.3에서 업그레이드하나요?** 그 버전의 deb 및 rpm 패키지는 `/usr/lib/gladterm`을 권한 `0700`, 소유자 `root`로 설치해 일반 사용자의 접근을 막았습니다. dev.4부터 시스템 패키지는 권한 `0755`의 `/usr/libexec/gladterm`을 사용합니다. 실행기는 여전히 `/usr/bin/gladterm`에 있습니다. 아래의 일반 패키지 업그레이드 명령을 사용하세요. 데스크톱 앱을 sudo로 실행하지 마세요.

다운로드 파일을 검증하고 작업을 저장하세요. 기존 설치가 정상 작동 중이면 업그레이드하기 전에 [데몬을 중지](#switch-the-daemon)하세요. 다운로드 디렉터리에서 사용 중인 배포판에 맞는 명령을 실행합니다.

### Ubuntu 및 Debian

```bash
sudo apt install ./gladterm-1.0.0-alpha.0.dev.8-linux-amd64.deb
```

### Fedora

```bash
sudo dnf install ./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.rpm
```

### openSUSE

```bash
sudo zypper install --allow-unsigned-rpm ./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.rpm
```

GitHub는 RPM 서명 대신 빌드 증명을 제공합니다. 이 옵션을 사용하지 않으면 zypper는 멈추고 서명이 없다는 확인 요청을 표시합니다.

### Arch Linux 및 Arch Linux ARM

```bash
sudo pacman -U ./gladterm-1.0.0alpha.0.dev.8-1-x86_64.pkg.tar.zst
```

pacman은 하이픈을 패키지 릴리스 번호에 사용하므로 패키지 버전에서 `alpha` 앞의 하이픈을 뺍니다. CLI는 여전히 원래 버전을 표시합니다. GitHub는 pacman 서명 대신 빌드 증명을 제공합니다. 로컬 정책에서 서명된 패키지를 요구한다면 검증된 tar.gz 압축 파일이나 AppImage를 사용하세요.

일반 사용자 계정으로 `/usr/bin/gladterm`을 시작하세요. 고지 사항과 라이선스는 `/usr/share/doc/gladterm/`에 있습니다.

## AppImage 실행하기

[다운로드 검증](#verify-the-download) 후 그 디렉터리에서 일반 사용자로 다음 명령을 실행하세요.

```bash
image=./gladterm-1.0.0-alpha.0.dev.8-linux-x86_64.AppImage
chmod +x "$image"
"$image"
```

FUSE를 사용할 수 없으면 `"$image" --appimage-extract-and-run`을 실행하세요. 세션 목록은 `"$image" list`로 확인합니다. 각 빌드는 `${XDG_CACHE_HOME:-$HOME/.cache}/gladterm/appimage/` 아래에 프로그램을 캐시하므로 이미지가 마운트 해제된 뒤에도 데몬이 사용할 수 있습니다.

업그레이드하려면 새 파일을 다른 이름으로 다운로드하고 검증해 실행 권한을 준 뒤 실행하세요. 고정된 파일 이름을 사용한다면 같은 디렉터리에서 새 파일의 이름을 기존 이름으로 바꾸어 교체하세요. 마운트된 이미지에 직접 쓰면 `Text file busy` 오류가 날 수 있습니다. AppImage 세션이 하나라도 실행 중인 동안에는 캐시를 유지하세요.

각 빌드는 캐시에 자체 폴더를 추가하며 GladTerm은 이전 폴더를 삭제하지 않습니다. 공간을 확보하려면 [데몬을 중지](#switch-the-daemon)하고 모든 AppImage 창을 닫은 다음 `appimage` 캐시 디렉터리를 삭제하세요. 다음 실행 시 프로그램을 다시 복사합니다.

시스템에서 deb, rpm, Arch 패키지를 설치할 수 있으면 해당 패키지를 우선 사용하세요. 그렇지 않다면 Linux용 [Homebrew](https://brew.sh)에서 이 명령을 사용해 AppImage를 `~/Applications`에 설치하고 메뉴 항목과 `gladterm` 명령을 추가할 수 있습니다. FUSE와 위에서 설명한 라이브러리들이 있어야 합니다. 웹사이트 스크립트로 설치한 경우 동일한 메뉴 항목을 쓰므로 먼저 기존 설치를 제거하세요.

```bash
brew install --cask gladoffice/tap/gladterm
```

업그레이드하려면 [데몬을 중지](#switch-the-daemon)하고 `brew update && brew upgrade --cask gladterm`을 실행하세요. 제거하려면 `brew uninstall --cask gladterm`을 실행합니다.

직접 다운로드한 AppImage를 제거하려면 같은 AppImage로 [데몬을 중지](#switch-the-daemon)하고 다운로드 파일을 삭제한 후 어떤 빌드도 실행 중이지 않을 때 AppImage 캐시 디렉터리를 제거하세요.

## 프리뷰 압축 파일 설치하기

CPU에 맞는 압축 파일을 선택하세요. Bash, 그래픽 세션, 정상 작동하는 그래픽 드라이버, 시스템 글꼴, XCB 및 xkbcommon 런타임 라이브러리가 필요합니다. 데스크톱 앱은 X11 또는 Wayland에서 실행됩니다. 릴리스 패키지는 glibc 2.39가 있는 Ubuntu 24.04에서 빌드하므로 glibc 2.39 이상이 필요할 것으로 예상하세요. 로컬 빌드는 빌드 컴퓨터에 설치된 더 최신 버전을 요구할 수 있습니다. `getconf GNU_LIBC_VERSION`으로 컴퓨터를 확인하세요. 바이너리가 GLIBC 버전이 없다고 보고하면 그 컴퓨터에서 소스 코드로부터 빌드하거나 호환 빌드를 사용하세요. 프리뷰 때문에 시스템 라이브러리를 교체하지 마세요.

압축을 풀기 전에 [다운로드를 검증](#verify-the-download)하세요.

```bash
bundle=gladterm-1.0.0-alpha.0.dev.8-linux-x86_64
tar -xzf "$bundle.tar.gz" &&
    "./$bundle/scripts/install.sh" &&
    ~/.local/bin/gladterm
```

설치한 뒤 **Ctrl+Shift+T**로 셸을 열고 `pwd`를 입력하세요. 탭을 닫고 **계속 실행**을 선택합니다. **Ctrl+Shift+O**로 세션을 열고 해당 셸을 선택한 다음 **Enter**를 눌러 같은 프로세스로 돌아가세요.

자신의 사용자 계정으로 설치하세요. 제거하거나 이전 버전으로 되돌릴 때 쓰도록 압축을 푼 디렉터리를 보관하세요. 압축 파일에는 [프리뷰 릴리스 정보](alpha-notes.md), LICENSE, NOTICE.md, SECURITY.md, THIRD-PARTY-LICENSES.txt, [테마 크레디트](../licenses/theme-licenses.txt), `assets/fonts/`의 글꼴 라이선스가 들어 있습니다. 설치 프로그램은 라이선스와 제3자 고지 사항을 `~/.local/lib/gladterm/` 또는 [Daily의 폴더](daily.md#what-stays-separate)에도 배치합니다. 이 문서의 소스 및 개발 가이드 링크는 전체 저장소를 가리킵니다.

## Build a preview archive

From a clean source checkout with the desktop dependencies and Rust 1.100.1 active, run the following. The script stops if Git reports local changes, then records the commit that `gladterm --version` prints. For a source tree without Git, set `GLADTERM_BUILD_COMMIT` to the commit it came from. The packaging tests need Xvfb, xauth, xdotool and a software graphics driver such as Mesa Lavapipe. To build the other four formats, install the tools from the [release workflow](../.github/workflows/preview.yml), including makepkg, pacman, fakeroot, libarchive-tools, zstd and squashfs-tools. The AppImage step fetches a pinned Type 2 runtime and checks its SHA-256 digest.

```bash
scripts/package-linux.sh
archive=target/dist/gladterm-1.0.0-alpha.0.dev.8-linux-$(uname -m).tar.gz
tests/linux-preview.sh "$archive"
```

Pass a previous extracted build directory as the second test argument to verify a live upgrade and launch a shell after rollback. For example, run `tests/linux-preview.sh "$archive" /path/to/previous-build`. The test runs a temporary installation with a private home and X server. Only use archives you trust. To build and test the remaining four formats, run the following commands.

```bash
scripts/package-formats.sh "$archive"
tests/linux-packages.sh target/dist 1.0.0-alpha.0.dev.8
```

To test an upgrade, pass the directory containing the verified older packages for this architecture as the third argument to `tests/linux-packages.sh`. Keep just one previous version in that directory. The tests install each system package into a private root, start a terminal, check the Bash result on screen and remove the package. They check that the original shell survives an upgrade and that removal preserves user files. AppImage tests replace a private copy and reconnect to the running shell. The AppImage also includes the runtime source and instructions for rebuilding it.

Run the tests as an ordinary user. Local package transactions require unprivileged user namespaces. The [Linux preview packages workflow](../.github/workflows/preview.yml) tests all five formats on each native architecture. Its Ubuntu runners provide the runtime libraries and check Debian dependencies. The isolated RPM and pacman databases skip dependency resolution, so check dependency installation on Fedora and Arch separately.

A manual run keeps the files under Actions for seven days. Run it on `main` to test attestation and verification without publishing a release. For these builds, verify with `--source-ref refs/heads/main` and `--source-digest` followed by the full commit ID from the run.

Before publishing, confirm the minimum glibc version on the binaries from the workflow, not on a local build. Extract the archive for each architecture and run the following command inside it. Update the [glibc requirement](#install-a-preview-archive) if the highest version is not 2.39.

```bash
objdump -T target/release/* native-ui/target/release/gladterm-ui |
    grep -o 'GLIBC_[0-9.]*' | sort -Vu | tail -n1
```

To publish, wait for **GladTerm Linux** to pass on `main`, then push the matching `v` tag for an alpha, beta or release candidate. Publication requires a matching version, successful CI for the commit, valid package checksums and verified build provenance for the ten Linux packages, both macOS images and the four Windows packages. If a macOS or Windows build fails or its runner never starts, nothing is published, for Linux either. Choose **Re-run failed jobs**, which builds the tagged commit again. The release includes checksum files only for the macOS and Windows packages. The others stay in Actions. Regular branch pushes do not publish downloads. If the release exists but the final **installers** job fails, choose **Re-run failed jobs** within seven days, while the workflow files are available. It updates `packaging/linux.json` without publishing again.

## 소스 코드에서 설치하기

대상은 X11 또는 Wayland와 정상 작동하는 Vulkan 또는 OpenGL 드라이버를 갖춘 Linux입니다. 참조 빌드는 x86-64의 Ubuntu 26.04.1에서 이루어졌습니다. [빌드 의존성](guide/README.md#build-and-install)과 [데스크톱 앱용 Rust 1.100.1](../native-ui/README.md#build-and-run)을 설치하세요. 저장소 루트에서 자신의 사용자 계정으로 다음 명령을 실행합니다.

```bash
cargo build --release --locked
./native-ui/build.sh
./scripts/install.sh
~/.local/bin/gladterm --version
~/.local/bin/gladterm
```

기본 시작 설정에서는 처음 실행하면 셸 하나가 열립니다. `pwd`를 실행하고 창 전체를 닫은 뒤 **계속 실행**을 선택하세요. 원래 사용하던 터미널에서 `~/.local/bin/gladterm`을 실행하세요. 셸이 다시 열리고 `pwd`의 출력이 남아 있어야 합니다. 저장된 레이아웃은 그대로 두고 새 창을 열려면 `~/.local/bin/gladterm open`을 실행하세요.

일반 설치는 소스 코드 체크아웃과 세션 및 설정을 공유합니다. 사용 중인 터미널을 별도로 유지하려면 [Daily 안내](daily.md)를 따르세요. 일반 설치를 업데이트해도 Daily는 그대로 남습니다.

## 작업을 중단하지 않고 업그레이드하기

이전에 압축을 푼 디렉터리 또는 정상 작동하는 체크아웃과 빌드 파일을 보관하세요. 이전 빌드가 없다면 제거하는 것이 복구 방법입니다. 업데이트 전 `${XDG_CONFIG_HOME:-$HOME/.config}` 및 `${XDG_STATE_HOME:-$HOME/.local/state}` 아래의 `gladterm` 디렉터리가 있다면 비공개로 백업하세요. 민감한 데이터가 들어 있을 수 있습니다. 이 백업으로 실행 중인 프로세스를 복원할 수는 없습니다.

별도 디렉터리에 새 압축 파일을 풀거나 별도 체크아웃에서 두 구성 요소를 빌드하세요. 서로 다른 프리뷰 빌드 사이를 전환할 때는 먼저 이전 디렉터리에서 `./scripts/install.sh --uninstall`을 실행해 더 이상 사용하지 않는 도우미 프로그램을 제거하세요. 실행 중인 프로그램, 설정, 저장된 레이아웃은 그대로 둡니다. 추가 파일을 보고한다면 계속하기 전에 살펴보세요. 그 후 새 디렉터리에서 `./scripts/install.sh`를 실행합니다. 같은 빌드를 다시 설치하는 경우에는 바로 설치해도 됩니다. 기존 창과 데몬은 이미 불러온 코드를 계속 사용합니다. CLI 버전 표시는 설치된 실행기만 식별합니다. 활성 세션이 아직 필요하다면 기존 창을 열어 두고 데몬 전환을 미루세요.

### 데몬 전환하기

설치된 업데이트를 적용하려면 [서비스 다시 시작](guide/README.md#restart-after-an-update)을 사용하세요. 종료할 대상을 나열하고 레이아웃을 복원합니다. GladTerm을 제거하거나 이전 버전으로 돌아가려면 데몬을 직접 중지하세요.

아래의 `~/.local/bin/gladterm` 대신 시스템 패키지는 `/usr/bin/gladterm`, AppImage는 해당 AppImage의 경로를 사용하세요.

1. 다른 터미널에서 `~/.local/bin/gladterm list --details`를 실행하세요. 원격으로 이 세션을 사용하는 사람이 있다면 먼저 그 사람과 확인하세요.
2. 작업을 저장하고 정상적으로 프로그램을 종료한 다음 필요한 출력을 복사하세요. **세션**에서 종료된 세션을 모두 제거합니다. **세션을 종료하면 해당 기록을 버리고 실행 중인 프로그램이 종료될 수 있습니다.**
3. GladTerm 창을 닫으세요. 목록이 비어 있으면 `~/.local/bin/gladterm stop`을 실행하세요. 남은 세션이 있다고 표시되면 계속하기 전에 확인하세요.
4. 새 버전을 설치한 뒤 GladTerm을 다시 실행하세요. 제거하거나 이전 버전으로 되돌리는 경우에는 데몬을 중지한 상태로 두세요.

## 제거하거나 이전 버전으로 돌아가기

정상 작동하는 설치를 제거하기 전에 [데몬을 중지](#switch-the-daemon)하세요. 시스템 패키지는 `sudo apt remove gladterm`, `sudo dnf remove gladterm`, `sudo pacman -R gladterm`으로 제거합니다. 사용자 설정은 홈 디렉터리에 남습니다. 이전 버전으로 돌아가려면 그 버전의 [검증된](#verify-the-download) 패키지 파일을 설치하세요. AppImage는 이전 파일을 실행하세요.

사용자별 설치에서는 **현재** 빌드를 설치할 때 압축을 푼 디렉터리나 체크아웃에서 제거 프로그램을 실행하세요.

```bash
./scripts/install.sh --uninstall
```

이 작업은 설치된 애플리케이션, 메뉴 항목, 아이콘을 제거합니다. 설정, 플러그인, 저장된 레이아웃은 남습니다. 설치 프로그램이 설치 디렉터리에 추가 파일이 있다고 보고한다면 계속하기 전에 파일을 확인하고 보존할 파일을 옮겨 놓으세요.

되돌리려면 보관한 **이전** 디렉터리에서 `./scripts/install.sh`를 실행하세요. 최신 빌드에 이전 파일을 바로 덮어쓰면 이전 제거 프로그램이 인식하지 못하는 도우미 파일이 남을 수 있습니다. 최신 설정과 상태는 별도로 보존하세요. `~/.local/bin/gladterm open`을 실행해 새 셸을 확인합니다.

**dev.8 및 그 이전 버전은 더 최신 버전에서 저장한 설정으로 창을 열지 못합니다.** 설정에서 값을 바꾸거나 파일의 다른 보기를 열거나 **선택 기억하기**를 선택한 것만으로도 해당됩니다. 이전 버전을 열기 전에 보관한 설정 디렉터리를 복원하세요. 복사본이 없다면 파일을 다른 곳으로 옮기면 이전 버전이 기본값으로 시작합니다.

```bash
mv ~/.config/gladterm/settings.json ~/.config/gladterm/settings-newer.json
```

**dev.3으로 돌아가나요?** 해당 deb 및 rpm 패키지에는 [디렉터리 권한 문제](#install-a-system-package)가 있습니다. 대신 [dev.3 tar.gz 압축 파일](https://github.com/gladoffice/gladterm/releases/tag/v1.0.0-alpha.0.dev.3)을 사용하세요. 새 복사본이 필요하다면 최신 버전을 제거하기 전에 별도 디렉터리에서 검증하고 압축을 푸세요.

```bash
bundle=gladterm-1.0.0-alpha.0.dev.3-linux-x86_64
gh attestation verify "$bundle.tar.gz" \
  --repo gladoffice/gladterm \
  --signer-workflow gladoffice/gladterm/.github/workflows/preview.yml \
  --source-ref refs/tags/v1.0.0-alpha.0.dev.3 &&
    tar -xzf "$bundle.tar.gz"
```

최신 버전을 제거한 후 일반 사용자 계정으로 `"./$bundle/scripts/install.sh"`를 실행하세요.

## 알려진 한계

- 세션은 데몬이 실행되는 동안에만 창을 닫아도 유지됩니다. 컴퓨터를 재부팅하면 세션이 종료되며 로그아웃해도 종료될 수 있습니다. 지원되는 에이전트는 [대화를 이어갈 수 있습니다](agents.md#continuing-after-a-restart).
- 데스크톱 앱과 호스트의 빌드는 서로 일치해야 합니다. 네트워크 연결이 중단된 뒤에는 다시 보내기 전에 현재 터미널을 살펴보세요. 이전 전송 내용이 프로그램에 도착했을 수도 있습니다.
- 에이전트 기능은 프로그램과 실행 방법에 따라 달라집니다. 익숙하지 않은 질문이나 승인 요청은 터미널로 돌아가 확인하세요.
- [화면 읽기 프로그램](guide/terminal.md#use-a-screen-reader)은 터미널 텍스트와 채팅을 읽을 수 있지만 실제 데스크톱에서 Orca를 시험한 사람은 아직 없습니다. [릴리스 확인 목록](../TODO.md)과 [문제 해결 가이드](guide/troubleshooting.md)를 확인하세요.
