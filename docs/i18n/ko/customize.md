# Linux에서 GladTerm 사용자 지정하기

GladTerm을 열고 로컬 셸을 사용하세요. 각 예제는
`examples/`와 `plugins/`가 있는 GladTerm 소스 디렉터리에서 실행하세요.
셸에서 `gladterm`을 찾지 못하면 `~/.local/bin/gladterm`을 사용하거나 빌드한
체크아웃 디렉터리에서 `./gladterm`을 사용하세요. [GladTerm Daily](daily.md#what-stays-separate)는 자체
명령과 폴더를 사용합니다. 신뢰할 수 있는 스크립트만 실행하세요.

## 하나의 스크립트로 셸 세 개 열기

```sh
gladterm lua examples/window.lua "$PWD"
```

새 **Development** 탭에서는 셸 하나가 왼쪽을 채우고 두 개가 오른쪽을
나누어 사용합니다. 세 셸은 모두 현재 디렉터리에서 시작합니다. **Ctrl+Shift+Space**를 눌러
셸 사이를 이동하세요. 기존 탭은 열린 상태로 유지됩니다.

[window.lua](../examples/window.lua)를 열어 작동 방식을 확인하세요. 첫 번째
인수는 각 셸에 전달되는 디렉터리인 `arg[1]`이 됩니다. 직접 창 영역 두 개로 이루어진
레이아웃을 만들려면 `my-layout.lua`로 복사본을 저장하고 `"Development"`를
프로젝트 이름으로 바꾸고 `direction = "down"`이 포함된 줄을 삭제하세요.
`gladterm lua my-layout.lua "$PWD"`를 실행하여 시험해 보세요. 실행할 때마다
새 탭이 만들어집니다. 다른 동작은 [창 스크립팅](cli.md#trusted-lua-scripts)을 참조하세요.

### 스크립트 자동 실행하기

GladTerm은 일반적으로 `~/.config/gladterm/`에서 파일을 찾습니다. 절대 경로로
`XDG_CONFIG_HOME`을 지정했다면 그 안의 `gladterm` 하위 디렉터리를 사용하세요.
변경하려는 내용에 맞는 훅을 선택하세요.

- `window.lua`에 `gladterm.set_tab_title("Work")`를 추가하여 새로운 로컬 창의
  첫 탭에 이름을 지정하세요. `gladterm open`을 시험해 보세요. 저장된 레이아웃을 복원할 때는
  이 [창 훅](cli.md#on-startup)을 건너뜁니다.
- `startup.lua`에 `env.MY_PROJECT = "demo"`를 추가하면
  모든 새 세션의 환경을 변경할 수 있습니다. 새 셸 탭을 열고 `echo "$MY_PROJECT"`를 실행하세요.
  실행 중인 셸에 다시 연결할 때는 이 [세션 훅](startup.md)을 건너뜁니다.

기존 파일을 그 자리에서 편집하면 다른 설정을 그대로 유지할 수 있습니다. 이후 새 창 또는
세션에서 적용되는 변경을 되돌리려면 예제 줄을 삭제하세요.

## 사이드 패널에 나만의 명령 보관하기

도크에 연결된 뷰는 탭 사이를 전환해도 계속 표시됩니다.
[코드 조각 뷰](../plugins/views/snippets.lua)부터 시작해 보세요. 이 뷰는 명령을 실행하지 않고
복사만 합니다.

```sh
case "$XDG_CONFIG_HOME" in
  /*) views="$XDG_CONFIG_HOME/gladterm/views" ;;
  *)  views="$HOME/.config/gladterm/views" ;;
esac
mkdir -p "$views"
cp -i plugins/views/snippets.lua "$views/"
```

기존 파일을 대체할 것인지 묻는 경우 **n**을 입력하여 변경 내용을 유지하세요.
**Ctrl+Shift+P**를 눌러 **snippets**를 검색한 후 **Enter**를 누르세요.
**Show Rust checks**를 클릭하고 첫 번째 행의 **복사**를 클릭하세요. 텍스트
편집기에 붙여 넣으면 `cargo check --workspace`를 확인할 수 있습니다.

**snippets** 제목 표시줄을 터미널의 오른쪽 가장자리로 드래그하여 분할하세요.
**복사**를 다시 클릭하세요. 동일한 Rust 목록이 계속 열려 있습니다. 다시 탭에서 다른 탭으로
전환할 때도 표시하려면 **snippets**를 선택하고 최상위 탭을 마우스 오른쪽 버튼으로 클릭한 후
**보기를 오른쪽 도크로 이동**을 선택하세요. [그 밖의 창 영역 제어 기능](guide/workspace.md#launch-a-tab-or-split)

사용자 지정하려면 `echo "$views/snippets.lua"`를 실행하여 파일 경로를 확인하세요.
해당 파일을 편집기에서 열고
`"git status --short --branch"`를 `"pwd"`로 바꾸세요. 파일을 저장한 후 패널에서 **다시 불러오기**를
클릭하세요. Git 목록이 다시 열리고 `pwd`가 맨 처음에 표시됩니다. 뷰를 제거하려면
닫은 후 해당 복사본을 삭제하세요. [그 밖의 뷰 예제](worker.md#add-a-custom-docked-view)

## 채팅 어댑터 실행하기

설치하기 전에 [예제](../plugins/length.chat.lua)를 검토하세요.

```sh
gladterm plugin install plugins/length.chat.lua
gladterm run length
```

메시지를 보내고 반환되는 길이를 확인하세요. `gladterm plugin remove length.chat.lua`로 설치된 복사본을 제거하세요. 인터페이스에 대한 내용은 [채팅 어댑터](chat-adapters.md)를 참조하세요.
