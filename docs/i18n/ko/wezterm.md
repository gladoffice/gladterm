# WezTerm에서 GladTerm으로 옮기기

[로컬 Linux 창 하나](guide/README.md#first-launch)에서 시작하세요. 셸 설정은 그대로 유지합니다. GladTerm에서 키 바인딩을 다시 설정하고 스크립트는 하던 작업에 맞춰 이식하세요. GladTerm은 `wezterm.lua`를 불러오거나 WezTerm의 멀티플렉서 연결을 받아들이거나 다른 터미널과 실행 중인 PTY를 공유하지 않습니다.

- **명령을 찾으려면** Ctrl+Shift+P를 누르세요. 레이블, 동작 ID, 단축키로 검색할 수 있습니다. Ctrl+Shift+X로 플러그인을 엽니다.
- **키를 바꾸려면** Ctrl+Alt+K를 누르세요. Ctrl+Alt+H로 도움말을 엽니다. 설치한 빌드의 동작 ID는 `gladterm actions`로 확인하세요.
- **프로그램을 계속 실행하려면** Ctrl+Shift+W를 누르고 **계속 실행**을 선택하거나 명령 팔레트에서 **창 영역 분리**를 선택하세요. Ctrl+Shift+O로 활성 호스트의 세션을 나열한 뒤 다시 연결할 수 있습니다.
- 관리되는 TUI 세션에서 F6으로 **원래 화면에 돌아갑니다.** [실시간 ACP 세션](extensions/chat.md#live-acp)에서는 대신 진단 화면을 엽니다. 실행 중인 TUI에서 별도 ACP 대화를 시작했다면 원래 탭으로 돌아가세요.

[스크립트](#port-a-script), [키](#move-your-key-bindings), [CLI](#control-a-window-from-the-shell), [이벤트](#replace-window-event-handlers), [원격 세션](#move-between-machines) 또는 [터미널 동작](#check-terminal-behavior)으로 바로 이동하세요.

## 스크립트 이식하기

먼저 변경할 대상을 정하세요. **세션**은 호스트에 존재합니다. **창 영역**에는 터미널 세션이나 도구가 표시됩니다. **탭**은 [분할 영역과 겹친 보기의 배치](guide/workspace.md#arrange-existing-views)를 담습니다. 세션을 다시 열면 창 영역과 탭이 달라질 수 있습니다. 호스트의 세션 번호는 그 번호를 부여한 서비스 인스턴스 안에서만 의미가 있습니다. 창 영역 번호는 해당 창에 속합니다. 탭 인덱스는 바뀔 수 있는 위치를 가리킵니다.

| WezTerm 기능 | GladTerm에서 시작할 방법 |
|---|---|
| [Mux](https://wezterm.org/config/lua/wezterm.mux/index.html)로 작업을 계속 실행 | `gladterm open --detach -- top`은 창 없이 PTY를 시작합니다. `gladterm list --json`은 분리된 세션을 포함해 호스트의 세션을 나열합니다. `gladterm attach ID --watch`는 읽기 전용 보기를 엽니다. |
| [MuxWindow](https://wezterm.org/config/lua/mux-window/index.html)와 [MuxTab](https://wezterm.org/config/lua/MuxTab/index.html)으로 프로젝트 배치 | [`gladterm cli`](cli.md#control-a-running-desktop)를 사용하거나 열려 있는 창에서 Lua 파일을 실행하세요. GladTerm은 분할 영역의 크기와 위치를 데스크톱에 저장합니다. 분리된 세션 두 개를 만든 것만으로는 배치가 되지 않습니다. |
| [Window](https://wezterm.org/config/lua/window/index.html)로 동작 실행 | 창 스크립트에서 `gladterm.perform("pane.balance")`를 사용하세요. 배치, 키 테이블, IME 상태, 창별 임의 설정 재정의에 해당하는 Lua 객체는 없습니다. |
| [Pane](https://wezterm.org/config/lua/pane/index.html)으로 프로그램 살펴보기 | 창 영역을 나열하고 터미널 텍스트를 명시적으로 읽으세요. 호스트의 프로세스 정보는 `gladterm list --details`로 확인해 보세요. 완전한 의미 영역, 이스케이프 시퀀스를 보존하는 선택, 출력 삽입 API는 없습니다. |
| [GUI 시작](https://wezterm.org/config/lua/gui-events/gui-startup.html)으로 탭 배치 | `gladterm lua FILE`로 [창 스크립트](cli.md#trusted-lua-scripts)를 수동으로 실행하세요. 자동화 전에 [시작 규칙](cli.md#on-startup)을 확인하세요. 스크립트로 만든 각 새 PTY에는 자체 시작 훅이 있습니다. |
| 자식 프로세스 환경 구성 | [호스트 시작](extensions/startup.md#global-startup)은 분할 영역을 포함한 **새 PTY**마다 한 번씩 실행합니다. `argv`, `cwd`, `env`를 변경할 수 있습니다. 다시 연결할 때는 이 스크립트를 건너뜁니다. 여기에서 새로운 터미널을 시작하지 마세요. |
| 내용에 따라 수행하는 동작 | [채팅 어댑터](extensions/chat.md#write-an-adapter)는 에이전트 프로그램이 명시적으로 전달하는 이벤트를 사용합니다. |

### 탭 열기와 분할

로컬 GladTerm 창 하나를 여세요. GladTerm에서 포커스를 옮긴 뒤에 다음 명령을 입력할 수 있도록 별도 터미널에서 다음 명령을 실행하세요. 소스 코드 체크아웃에서 실행한다면 저장소 루트의 `./gladterm`을 사용합니다.

```sh
gladterm cli list-windows
gladterm cli spawn --cwd "$PWD"
gladterm cli set-tab-title "Build"
gladterm cli split-pane --right --cwd "$PWD" -- top
gladterm cli perform pane.balance
gladterm cli list --json
```

**Build**에 셸과 `top`이 나란히 표시되어야 합니다. `top`에서 `q`를 눌러 종료하세요. 창이 여러 개라면 `list-windows`에서 창 ID를 선택하고 나머지 명령에서는 `cli` 바로 뒤에 `--window ID`를 추가하세요. 각 명령은 실행하는 순간 포커스된 창 영역을 사용합니다. 스크립트를 실행하는 도중에 창 영역을 전환하지 마세요.

이 동작들을 묶으려면 아래 내용을 `layout.lua`로 저장하고 로컬 창을 연 상태에서 `gladterm lua layout.lua`를 한 번 실행하세요. [셸 세 개 예시](../examples/window.lua)에서는 `top`을 시작하지 않고 같은 API를 사용합니다.

```lua
local shell = gladterm.spawn({cwd = "/tmp"})
gladterm.set_tab_title("Monitor")
gladterm.split_pane({direction = "right", cwd = "/tmp", argv = {"top"}})
gladterm.perform("pane.balance")
gladterm.activate_pane(shell.pane)
```

프로그램을 시작할 때는 인자 배열로 넘기세요. 이렇게 하면 현재 PTY를 읽고 있는 프로그램에 셸 명령을 입력하는 일을 피할 수 있습니다. 신뢰하는 스크립트만 실행하세요.

Rust 통합에서는 같은 동작 ID를 [공유 Rust 카탈로그](../control/src/lib.rs)와 연결하세요. 예를 들어 `pane.balance`는 `Action::Balance`입니다. `Action::ALL`을 순회해 레이블, 기본 단축키, 설명으로 선택 목록을 만들 수 있습니다.

## 키 바인딩 옮기기

[WezTerm 키 할당 색인](https://wezterm.org/config/lua/keyassignment/index.html)에는 별칭과 버전별 항목을 포함해 84개 이름이 나열되어 있습니다. 왼쪽 열은 이름을 작업별로 분류하며 오른쪽 열은 가장 가까운 사용 방법과 차이점을 알려 줍니다. 키를 지정할 수 있는 명령은 [데스크톱 동작 카탈로그](cli.md#actions)를 확인하세요. 아래의 마우스 조작과 셸 명령도 대안으로 사용할 수 있습니다.

[WezTerm의 기본 설정](https://wezterm.org/config/default-keys.html) 중 몇 가지는 특히 주의할 필요가 있습니다.

- **+** 버튼에 포인터를 올리고 분할 방향을 고른 뒤 **터미널**을 선택해 셸을 시작합니다. **Ctrl+Alt+arrow**로 포커스를 이동하세요.
- **Ctrl+Shift+K**는 [편집기](guide/workspace.md#edit-a-local-file)를 열거나 포커스를 옮깁니다. 스크롤 기록은 그대로 유지됩니다. **Ctrl+Shift+R**은 이름 변경 창을 엽니다.
- **Ctrl+Shift+Space**로 창 영역을 순환하고 **Ctrl+Shift+P**로 명령 팔레트를 엽니다.
- **Ctrl+Alt+9**는 뒤에 더 많은 탭이 있어도 아홉 번째 탭을 선택합니다. 마지막 탭을 이름으로 찾으려면 Ctrl+Alt+P를 누르고 해당 탭을 고르세요. `tab.last`는 직전에 사용한 탭을 가리킵니다.

### 탭, 창 영역과 작업 공간

| WezTerm 할당 | GladTerm 사용 방법 |
|---|---|
| [`SpawnTab`](https://wezterm.org/config/lua/keyassignment/SpawnTab.html), [`SpawnCommandInNewTab`](https://wezterm.org/config/lua/keyassignment/SpawnCommandInNewTab.html) | `tab.new`(Ctrl+Shift+T)는 선택한 터미널의 현재 디렉터리에서 셸을 시작합니다. 특정 디렉터리와 프로그램을 지정하려면 `cli spawn`을 사용하세요. |
| [`SpawnWindow`](https://wezterm.org/config/lua/keyassignment/SpawnWindow.html), [`SpawnCommandInNewWindow`](https://wezterm.org/config/lua/keyassignment/SpawnCommandInNewWindow.html) | `window.new`(Ctrl+Shift+N)는 셸이 있는 창을 엽니다. 다른 프로그램을 실행하려면 `gladterm open -- top`을 사용하세요. |
| [`ShowTabNavigator`](https://wezterm.org/config/lua/keyassignment/ShowTabNavigator.html), [`ActivateTab`](https://wezterm.org/config/lua/keyassignment/ActivateTab.html) | `terminal.search_window`(Ctrl+Alt+P)는 탭, 창 영역, 터미널 출력을 검색합니다. Ctrl+Alt+1부터 9까지로 위치에 따라 바로 이동합니다. GladTerm은 1부터 셉니다. |
| [`ActivateTabRelative`](https://wezterm.org/config/lua/keyassignment/ActivateTabRelative.html), [`ActivateTabRelativeNoWrap`](https://wezterm.org/config/lua/keyassignment/ActivateTabRelativeNoWrap.html), [`ActivateLastTab`](https://wezterm.org/config/lua/keyassignment/ActivateLastTab.html) | `tab.next`와 `tab.previous`는 끝이나 처음에서 반대편으로 이어집니다. `tab.last`는 직전에 쓴 탭으로 돌아갑니다. 가장자리에서 멈추는 별도 키 바인딩은 없습니다. |
| [`MoveTab`](https://wezterm.org/config/lua/keyassignment/MoveTab.html), [`MoveTabRelative`](https://wezterm.org/config/lua/keyassignment/MoveTabRelative.html) | 탭을 원하는 삽입선에 끌어다 놓으세요. `tab.move_left`와 `tab.move_right`는 한 자리씩 이동합니다. 절대 인덱스 인자는 없습니다. |
| [`SplitHorizontal`](https://wezterm.org/config/lua/keyassignment/SplitHorizontal.html), [`SplitVertical`](https://wezterm.org/config/lua/keyassignment/SplitVertical.html), [`SplitPane`](https://wezterm.org/config/lua/keyassignment/SplitPane.html) | `pane.split_right`, `pane.split_down`, `pane.split_left`, `pane.split_up`을 사용하세요. 명령을 전달하려면 `cli split-pane`을 사용하세요. |
| [`ActivatePaneDirection`](https://wezterm.org/config/lua/keyassignment/ActivatePaneDirection.html), [`ActivatePaneByIndex`](https://wezterm.org/config/lua/keyassignment/ActivatePaneByIndex.html), [`PaneSelect`](https://wezterm.org/config/lua/keyassignment/PaneSelect.html) | Ctrl+Alt+arrow로 인접 영역에 포커스를 옮깁니다. `pane.next`와 `pane.previous`는 배치 순서로 영역을 순환합니다. **창 영역 ID**와 함께 `cli activate-pane`을 사용하세요. 번호를 표시해 선택하는 오버레이는 없습니다. |
| [`AdjustPaneSize`](https://wezterm.org/config/lua/keyassignment/AdjustPaneSize.html) | 구분선을 끌거나 `pane.widen`, `pane.narrow`, `pane.taller`, `pane.shorter`를 사용하세요. 크기 제한 범위에서 해당 방향과 맞는 가장 가까운 구분선을 5%포인트씩 이동합니다. `pane.balance`는 각 분할 영역을 균등하게 반으로 나눕니다. |
| [`RotatePanes`](https://wezterm.org/config/lua/keyassignment/RotatePanes.html) | `pane.rotate`는 각 터미널을 배치상의 다음 위치로 옮깁니다. 방향 인자는 없습니다. |
| [`TogglePaneZoomState`](https://wezterm.org/config/lua/keyassignment/TogglePaneZoomState.html), [`SetPaneZoomState`](https://wezterm.org/config/lua/keyassignment/SetPaneZoomState.html) | `pane.zoom`(Ctrl+Shift+Z)은 확대 상태를 전환합니다. 결과를 확인하지 않고 상태 전환 명령을 재시도하지 마세요. |
| [`CloseCurrentPane`](https://wezterm.org/config/lua/keyassignment/CloseCurrentPane.html), [`CloseCurrentTab`](https://wezterm.org/config/lua/keyassignment/CloseCurrentTab.html) | 창 영역 하나는 `pane.close`, 탭 전체는 `tab.close`를 사용합니다. [탭 메뉴](guide/workspace.md#close-panes-and-tabs)에는 `tab.close_others`와 `tab.close_right`도 있습니다. 이 동작은 [닫기 설정](guide/configuration.md#closing)을 따릅니다. 세션을 항상 계속 실행하려면 `pane.detach`를 사용하세요. |
| [`SwitchToWorkspace`](https://wezterm.org/config/lua/keyassignment/SwitchToWorkspace.html), [`SwitchWorkspaceRelative`](https://wezterm.org/config/lua/keyassignment/SwitchWorkspaceRelative.html) | `session.list`(Ctrl+Shift+O)를 열고 G를 눌러 프로젝트, 디렉터리 또는 작업 공간 이름(`--workspace NAME`)으로 그룹화합니다. 연결할 세션을 고르세요. 그룹에 따라 전체 창이 숨겨지거나 순환하는 것은 아닙니다. |
| [`AttachDomain`](https://wezterm.org/config/lua/keyassignment/AttachDomain.html), [`DetachDomain`](https://wezterm.org/config/lua/keyassignment/DetachDomain.html) | `host.connect`(Ctrl+Shift+H)는 호스트를 엽니다. 보기는 각각 분리하세요. [원격 세션](#move-between-machines)을 참조하세요. |

### 선택, 입력, 기록

| WezTerm 할당 | GladTerm 사용 방법 |
|---|---|
| [`SelectTextAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/SelectTextAtMouseCursor.html), [`ExtendSelectionToMouseCursor`](https://wezterm.org/config/lua/keyassignment/ExtendSelectionToMouseCursor.html), [`ClearSelection`](https://wezterm.org/config/lua/keyassignment/ClearSelection.html) | 끌어서 선택하거나 토큰을 두 번 클릭하고, 화면에 보이는 논리적 줄을 세 번 클릭하거나 한 번 클릭해 선택을 해제합니다. 애플리케이션이 마우스를 처리하는 경우 Shift를 누른 채 선택하세요. |
| [`CompleteSelection`](https://wezterm.org/config/lua/keyassignment/CompleteSelection.html), [`Copy`](https://wezterm.org/config/lua/keyassignment/Copy.html), [`CopyTo`](https://wezterm.org/config/lua/keyassignment/CopyTo.html) | 마우스 버튼을 놓으면 Linux의 기본 선택 영역이 설정됩니다. `terminal.copy`(Ctrl+Shift+C 또는 Ctrl+Insert)는 클립보드에 씁니다. 선택한 텍스트는 다른 데스크톱 애플리케이션이 읽을 수도 있습니다. |
| [`Paste`](https://wezterm.org/config/lua/keyassignment/Paste.html), [`PasteFrom`](https://wezterm.org/config/lua/keyassignment/PasteFrom.html), [`PastePrimarySelection`](https://wezterm.org/config/lua/keyassignment/PastePrimarySelection.html) | `terminal.paste`(Ctrl+Shift+V)는 클립보드, `terminal.primary`(Shift+Insert)는 기본 선택 영역을 사용합니다. 붙여넣기 확인 창이 나타나면 내용을 검토하세요. |
| [`OpenLinkAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/OpenLinkAtMouseCursor.html), [`CompleteSelectionOrOpenLinkAtMouseCursor`](https://wezterm.org/config/lua/keyassignment/CompleteSelectionOrOpenLinkAtMouseCursor.html) | 웹 페이지나 이 컴퓨터의 파일을 가리키는 OSC 8 링크, 또는 `src/main.rs:12`처럼 줄 번호가 있는 경로를 Ctrl-클릭(macOS에서는 Cmd-클릭)하면 열립니다. 전체 화면 프로그램에서는 웹 페이지만 열립니다. 포인터를 올려 목적지를 살펴보세요. |
| [`ActivateCopyMode`](https://wezterm.org/config/lua/keyassignment/ActivateCopyMode.html) | 마우스 선택이나 **터미널에서 검색**을 사용해 결과를 복사하세요. 모달 방식의 키보드 선택 커서는 없습니다. |
| [`QuickSelect`](https://wezterm.org/config/lua/keyassignment/QuickSelect.html), [`QuickSelectArgs`](https://wezterm.org/config/lua/keyassignment/QuickSelectArgs.html) | 해당 기능이 없습니다. `terminal.find`로 출력을 검색하고 줄을 복사하거나 그리드에서 텍스트를 선택하세요. |
| [`Search`](https://wezterm.org/config/lua/keyassignment/Search.html) | 터미널의 `terminal.find`(Ctrl+Shift+F)는 별도 창에서 현재 터미널의 문자 그대로의 텍스트를 검색합니다. 여러 창 영역에서 검색하려면 [다른 세션에도 체크 표시](guide/terminal.md#choose-sessions)하세요. Alt+C는 대소문자 구분, Alt+R은 정규식 사용을 전환합니다. Ctrl+Shift+C는 결과 줄을 복사합니다. 세션을 제어 중일 때 Enter를 누르면 해당 위치로 이동하며 검색 창은 열린 상태로 유지됩니다. |
| [`ScrollByPage`](https://wezterm.org/config/lua/keyassignment/ScrollByPage.html), [`ScrollToTop`](https://wezterm.org/config/lua/keyassignment/ScrollToTop.html), [`ScrollToBottom`](https://wezterm.org/config/lua/keyassignment/ScrollToBottom.html) | Shift+PageUp 또는 Shift+PageDown, Shift+Home 또는 Shift+End를 사용하세요. 일반 기록에 적용됩니다. 대체 화면을 쓰는 프로그램은 자체 스크롤을 제어합니다. |
| [`ScrollByCurrentEventWheelDelta`](https://wezterm.org/config/lua/keyassignment/ScrollByCurrentEventWheelDelta.html), [`ScrollByLine`](https://wezterm.org/config/lua/keyassignment/ScrollByLine.html) | 한 행씩 움직이려면 `scroll.line_up`과 `scroll.line_down`에 단축키를 지정하세요. 휠 스크롤 거리는 설정에서 지정합니다. |
| [`ScrollToPrompt`](https://wezterm.org/config/lua/keyassignment/ScrollToPrompt.html) | Ctrl+Shift+Up과 Ctrl+Shift+Down으로 프롬프트 사이를 이동합니다. 새 Bash 및 Zsh 탭은 [프롬프트에 표시를 추가](startup.md#marks-of-prompts-and-commands)합니다. |
| [`ClearScrollback`](https://wezterm.org/config/lua/keyassignment/ClearScrollback.html), [`ResetTerminal`](https://wezterm.org/config/lua/keyassignment/ResetTerminal.html) | 명령 팔레트에서 **스크롤 기록 지우기**를 선택하거나 `terminal.clear_scrollback`에 단축키를 지정하세요. 이렇게 하면 모든 사용자에 대해 호스트 세션의 이전 행을 제거하고 현재 그리드는 그대로 유지합니다. 초기화에는 데스크톱 동작이 없습니다. `gladterm terminal reset --session N`을 실행하면 화면과 스크롤 기록을 삭제하고 프로그램은 계속 실행합니다. |
| [`SendKey`](https://wezterm.org/config/lua/keyassignment/SendKey.html), [`SendString`](https://wezterm.org/config/lua/keyassignment/SendString.html) | 애플리케이션 키는 키보드로 입력하세요. `cli send-text`는 별도의 입력 확인을 거쳐 창 영역에 텍스트를 보냅니다. 일반적인 합성 키 바인딩은 없습니다. |
| [`CharSelect`](https://wezterm.org/config/lua/keyassignment/CharSelect.html) | 데스크톱 입력기를 사용하거나 시스템 문자 선택기에서 붙여 넣으세요. |

### 명령 팔레트, 키 맵, 확인 창

| WezTerm 할당 | GladTerm 사용 방법 |
|---|---|
| [`ActivateCommandPalette`](https://wezterm.org/config/lua/keyassignment/ActivateCommandPalette.html) | `commands.open`(Ctrl+Shift+P). 일부 동작에는 터미널이나 활성 연결, 분할 영역이 필요합니다. |
| [`ShowLauncher`](https://wezterm.org/config/lua/keyassignment/ShowLauncher.html), [`ShowLauncherArgs`](https://wezterm.org/config/lua/keyassignment/ShowLauncherArgs.html) | 등록된 명령에 팔레트를 사용하거나 `session.list`로 세션에 연결하고 `chat.claude`와 `chat.codex`로 로컬 실행기를 사용합니다. 실행기의 플래그를 설정할 수는 없습니다. |
| [`DisableDefaultAssignment`](https://wezterm.org/config/lua/keyassignment/DisableDefaultAssignment.html), [`Nop`](https://wezterm.org/config/lua/keyassignment/Nop.html) | `keys.open`에서 단축키를 제거해 해당 키를 사용할 수 있게 하세요. 애플리케이션이 그 키를 전달받을 수 있습니다. 키 입력을 가로채 소모하는 동작을 만드는 것은 아닙니다. |
| [`ActivateKeyTable`](https://wezterm.org/config/lua/keyassignment/ActivateKeyTable.html), [`PopKeyTable`](https://wezterm.org/config/lua/keyassignment/PopKeyTable.html), [`ClearKeyTableStack`](https://wezterm.org/config/lua/keyassignment/ClearKeyTableStack.html) | 각 동작에 키를 지정하세요. 사용자 정의 모달 스택, 리더 키 시퀀스, 제한 시간은 없습니다. |
| [`Multiple`](https://wezterm.org/config/lua/keyassignment/Multiple.html), [`EmitEvent`](https://wezterm.org/config/lua/keyassignment/EmitEvent.html) | 명시적인 Lua 스크립트에서 동작을 여러 개 호출하세요. 호출은 서로 별도 작업입니다. 일반적인 사용자 이벤트 버스나 다중 동작 단축키는 없습니다. |
| [`PromptInputLine`](https://wezterm.org/config/lua/keyassignment/PromptInputLine.html), [`InputSelector`](https://wezterm.org/config/lua/keyassignment/InputSelector.html), [`Confirmation`](https://wezterm.org/config/lua/keyassignment/Confirmation.html) | 기본 제공되는 이름 변경, 검색 및 검토 확인 창이 특정 작업을 처리합니다. 키에 연결할 수 있는 범용 대화상자 콜백은 없습니다. |
| [`ReloadConfiguration`](https://wezterm.org/config/lua/keyassignment/ReloadConfiguration.html) | 열려 있는 창에서는 설정, 키, 테마 변경이 즉시 적용됩니다. F5는 채팅 훅을 다시 불러옵니다. 호스트의 시작 파일 수정은 이후의 PTY에 적용됩니다. Lua 전체를 한 번에 다시 불러오는 기능은 없습니다. |
| [`ShowDebugOverlay`](https://wezterm.org/config/lua/keyassignment/ShowDebugOverlay.html) | 진단 내용을 보려면 셸에서 GladTerm을 시작하세요. 창 안의 대화형 Lua 콘솔은 없습니다. |

### 데스크톱 창과 글꼴

| WezTerm 할당 | GladTerm 사용 방법 |
|---|---|
| [`ActivateWindow`](https://wezterm.org/config/lua/keyassignment/ActivateWindow.html), [`ActivateWindowRelative`](https://wezterm.org/config/lua/keyassignment/ActivateWindowRelative.html), [`ActivateWindowRelativeNoWrap`](https://wezterm.org/config/lua/keyassignment/ActivateWindowRelativeNoWrap.html) | 데스크톱 기능으로 창을 전환하세요. `cli --window ID`는 동작을 수행할 창을 선택하지만 데스크톱에서 포커스를 바꾸는 단축키 역할을 하지는 않습니다. |
| [`ToggleFullScreen`](https://wezterm.org/config/lua/keyassignment/ToggleFullScreen.html), [`StartWindowDrag`](https://wezterm.org/config/lua/keyassignment/StartWindowDrag.html) | 전체 화면은 `window.fullscreen`을 사용하세요. 제목 표시줄의 빈 곳을 끌어 창을 이동할 수 있습니다. |
| [`SetWindowLevel`](https://wezterm.org/config/lua/keyassignment/SetWindowLevel.html), [`ToggleAlwaysOnBottom`](https://wezterm.org/config/lua/keyassignment/ToggleAlwaysOnBottom.html), [`ToggleAlwaysOnTop`](https://wezterm.org/config/lua/keyassignment/ToggleAlwaysOnTop.html) | 지원되는 경우 창 관리자의 창 쌓기 기능을 사용하세요. |
| [`Hide`](https://wezterm.org/config/lua/keyassignment/Hide.html), [`HideApplication`](https://wezterm.org/config/lua/keyassignment/HideApplication.html), [`Show`](https://wezterm.org/config/lua/keyassignment/Show.html), [`QuitApplication`](https://wezterm.org/config/lua/keyassignment/QuitApplication.html) | 현재 데스크톱 창에는 `window.minimize` 또는 `window.maximize`를 사용하세요. 창을 닫을 때는 [세션을 어떻게 처리할지 묻습니다](guide/configuration.md#closing). 애플리케이션 전체를 숨기거나 종료하는 바인딩은 없습니다. |
| [`IncreaseFontSize`](https://wezterm.org/config/lua/keyassignment/IncreaseFontSize.html), [`DecreaseFontSize`](https://wezterm.org/config/lua/keyassignment/DecreaseFontSize.html), [`ResetFontSize`](https://wezterm.org/config/lua/keyassignment/ResetFontSize.html) | Ctrl+=, Ctrl+-, Ctrl+0은 활성 그리드의 글자 크기를 변경하거나 복원합니다. `settings.open`(Ctrl+,)에서 기본값을 정하세요. |
| [`ResetFontAndWindowSize`](https://wezterm.org/config/lua/keyassignment/ResetFontAndWindowSize.html) | `font.reset`은 설정된 크기를 복원합니다. 창 크기는 따로 조절하세요. |

## 셸에서 창 제어하기

[WezTerm CLI 색인](https://wezterm.org/cli/cli/index.html)은 `wezterm cli`의 하위 명령 17개를 나열합니다. 표에서 하위 명령으로 시작하는 코드는 `gladterm cli --window ID` 뒤에 붙이세요. `gladterm`으로 시작하는 명령은 독립적으로 실행하세요. 다른 창에서 스크립트를 사용하기 전에 `gladterm cli list-windows --json`으로 대상을 조회하세요.

| WezTerm 하위 명령 | GladTerm 대응 기능 또는 대안 |
|---|---|
| [`list`](https://wezterm.org/cli/cli/list.html) | `list --json`은 창 하나와 그 안의 창 영역을 반환합니다. 별도의 호스트 세션 목록에는 `gladterm list --json`을 사용하세요. |
| [`list-clients`](https://wezterm.org/cli/cli/list-clients.html) | `gladterm cli list-windows --json`은 로컬 창을 보여 줍니다. 다른 컴퓨터의 클라이언트는 제외합니다. |
| [`spawn`](https://wezterm.org/cli/cli/spawn.html) | `spawn --cwd /tmp -- top`으로 탭을 엽니다. 별도의 창은 `gladterm open --cd /tmp -- top`으로 여세요. |
| [`split-pane`](https://wezterm.org/cli/cli/split-pane.html) | `split-pane --right --cwd /tmp -- top`은 활성 창 영역을 분할합니다. 다른 방향은 `--left`, `--top`, `--bottom`(기본값)입니다. 생성 및 분할 명령은 창 영역 번호를 반환합니다. |
| [`activate-tab`](https://wezterm.org/cli/cli/activate-tab.html) | `activate-tab --tab-index 1`은 첫 번째 탭을 선택합니다. WezTerm에서는 위치가 0부터 시작하므로 변환해야 합니다. 상대 이동은 `perform tab.next` 또는 `perform tab.previous`를 사용하세요. |
| [`activate-pane`](https://wezterm.org/cli/cli/activate-pane.html) | `activate-pane --pane-id N`은 창의 창 영역 번호를 받습니다. 분리하거나 복원한 뒤에는 다시 확인하세요. |
| [`get-pane-direction`](https://wezterm.org/cli/cli/get-pane-direction.html) | `get-pane-direction left`는 활성 창 영역의 인접 영역을 조회합니다. |
| [`activate-pane-direction`](https://wezterm.org/cli/cli/activate-pane-direction.html) | `activate-pane-direction right`는 그 인접 영역으로 포커스를 옮깁니다. |
| [`adjust-pane-size`](https://wezterm.org/cli/cli/adjust-pane-size.html) | `adjust-pane-size wider`를 사용합니다. 그 밖에 `narrower`, `taller`, `shorter`를 선택할 수 있습니다. 비율 단위로 크기를 변경합니다. |
| [`zoom-pane`](https://wezterm.org/cli/cli/zoom-pane.html) | `zoom-pane`은 포커스된 창 영역의 확대 상태를 전환합니다. |
| [`move-pane-to-new-tab`](https://wezterm.org/cli/cli/move-pane-to-new-tab.html) | `move-pane-to-new-tab`은 분할 영역에서 창 영역을 빼내어 프로그램을 재시작하지 않고 독립된 탭으로 만듭니다. |
| [`set-tab-title`](https://wezterm.org/cli/cli/set-tab-title.html) | `set-tab-title "Tests"`는 활성 탭에 이름표를 지정합니다. |
| [`set-window-title`](https://wezterm.org/cli/cli/set-window-title.html) | 현재 창에는 `gladterm cli set-window-title "Build"`를 사용하세요. `""`를 전달하면 자동 제목으로 돌아갑니다. |
| [`rename-workspace`](https://wezterm.org/cli/cli/rename-workspace.html) | `gladterm open --workspace Web`으로 세션을 만들 때 그룹 이름을 지정합니다. 일괄 이름 변경은 없습니다. |
| [`get-text`](https://wezterm.org/cli/cli/get-text.html) | `get-text --pane-id N`은 화면에 표시된 그리드의 최신 스냅샷을 읽습니다. 비활성 창 영역은 최신 상태가 아닐 수 있습니다. 기록, 범위 또는 `--ansi`는 `gladterm terminal read`를 사용하세요. |
| [`send-text`](https://wezterm.org/cli/cli/send-text.html) | `send-text --pane-id N "hello"`는 활성 창 영역을 대상으로 합니다. 줄바꿈은 허용하지 않으며 Enter를 덧붙이지 않습니다. 다른 창 영역, 여러 줄, 키 입력에는 [`gladterm terminal send`](cli.md#terminals)를 사용하세요. 글자 하나도 TUI에서 명령을 실행할 수 있습니다. 전송하기 전에 대상을 확인하세요. |
| [`kill-pane`](https://wezterm.org/cli/cli/kill-pane.html) | `gladterm pane close --pane N --keep`은 프로그램을 계속 실행합니다. `--end`는 연결된 모든 클라이언트의 세션을 종료합니다. |

로컬 AI 클라이언트에는 [`gladterm mcp`](mcp.md)가 stdio로 더 제한된 인터페이스를 제공합니다. 기본 도구는 제목이나 터미널 텍스트 없이 창과 창 영역의 메타데이터를 나열합니다. `gladterm mcp --window ID --layout`은 일부 레이아웃 변경 및 포커스 변경도 허용합니다. 이 도구들은 입력하거나, 프로그램을 시작하거나, 세션을 종료할 수 없습니다.

## 창 이벤트 핸들러 대체하기

[WezTerm 창 이벤트 12개](https://wezterm.org/config/lua/window-events/index.html)는 [GUI 이벤트](https://wezterm.org/config/lua/gui-events/index.html)와 별개입니다. [GladTerm 창 콜백](automation.md#format-a-running-window-with-lua)은 표시 상태가 바뀔 때 스냅샷을 받습니다. 형식 지정 함수를 `function window(e)`로 이식하세요. GladTerm은 `wezterm.on` 핸들러를 불러오지 않습니다.

| WezTerm 이벤트 | 사용할 기능 또는 생략할 기능 |
|---|---|
| [`augment-command-palette`](https://wezterm.org/config/lua/window-events/augment-command-palette.html) | 명령 팔레트는 공유 데스크톱 동작 카탈로그를 읽습니다. 사용자 스크립트는 여기에 명령을 추가할 수 없습니다. |
| [`format-tab-title`](https://wezterm.org/config/lua/window-events/format-tab-title.html) | 활성 로컬 탭의 콜백에서 `tab_title`을 반환하세요. Ctrl+Shift+R 또는 `gladterm.set_tab_title`로 저장된 이름을 바꿀 수 있습니다. |
| [`format-window-title`](https://wezterm.org/config/lua/window-events/format-window-title.html) | `title`을 반환하세요. `gladterm.set_window_title`로 지정한 고정 이름을 포함하려면 `e.title`을 사용하세요. 관찰 및 SSH 표시기는 데스크톱 앱이 제어합니다. |
| [`new-tab-button-click`](https://wezterm.org/config/lua/window-events/new-tab-button-click.html) | `tab.new`에 키를 지정하거나 시작 스크립트를 사용하세요. 클릭을 가로채는 기능은 없습니다. |
| [`update-status`](https://wezterm.org/config/lua/window-events/update-status.html), [`update-right-status`](https://wezterm.org/config/lua/window-events/update-right-status.html) | 넓은 창에 짧은 레이블을 표시하려면 `status`를 반환하세요. 주기적 타이머 없이 이벤트에 따라 갱신합니다. |
| [`open-uri`](https://wezterm.org/config/lua/window-events/open-uri.html) | [링크](guide/terminal.md)를 Ctrl-클릭(macOS에서는 Cmd-클릭)하세요. 전역 URI 열기 동작을 재정의할 수는 없습니다. |
| [`bell`](https://wezterm.org/config/lua/window-events/bell.html) | 터미널 벨용 사용자 콜백은 없습니다. [알림](guide/workspace.md#read-notifications)은 별개입니다. |
| [`user-var-changed`](https://wezterm.org/config/lua/window-events/user-var-changed.html) | 협력하는 프로그램은 채팅의 [의미 이벤트](extensions/chat.md#semantic-events)를 사용하세요. 창 영역 변수 변경을 구독하는 기능은 없습니다. |
| [`window-config-reloaded`](https://wezterm.org/config/lua/window-events/window-config-reloaded.html) | 설정을 저장하거나 `gladterm plugin reload window-events`를 실행하면 Lua 파일을 다시 불러옵니다. 새 상태는 `window-config-reloaded`를 받습니다. |
| [`window-focus-changed`](https://wezterm.org/config/lua/window-events/window-focus-changed.html) | `window-focus-changed` 또는 그 밖의 갱신 이벤트에서 `e.focused`를 확인하세요. |
| [`window-resized`](https://wezterm.org/config/lua/window-events/window-resized.html) | 논리적 픽셀은 `e.width`와 `e.height`를 사용하세요. `cli list --json`으로 PTY의 셀 크기를 읽으세요. |

## 컴퓨터 사이를 오가기

WezTerm은 [멀티플렉서 도메인](https://wezterm.org/multiplexing.html)과 [SSH 클라이언트](https://wezterm.org/ssh.html)를 제공합니다. 일반 원격 셸은 터미널에서 계속 `ssh host`를 사용하세요. 연결과 관계없이 세션을 계속 실행하려면 GladTerm의 [원격 호스트 설정](guide/remote.md)을 이용하세요.

1. 신뢰하는 두 컴퓨터에서 같은 GladTerm 버전을 실행하세요. [어떤 시스템이 호스트와 데스크톱이 될 수 있는지](guide/remote.md) 확인하세요. 호스트에서 필요한 경우 `gladterm open --detach`로 서비스와 세션을 시작합니다. 호스트가 PTY, 스크롤 기록, 셸, 애플리케이션을 보유합니다.
2. 호스트 키를 확인하고 데스크톱에서 OpenSSH 별칭을 설정하세요. Ctrl+Shift+H로 호스트를 열고 별칭과 호스트의 제어 소켓 경로를 지정합니다. 연결에는 Unix 소켓 전달을 사용합니다.
3. 세션 목록에서 연결하거나 읽기 전용으로 관찰합니다. 여러 관찰자가 화면을 공유할 수 있지만 입력과 터미널 크기를 제어하는 클라이언트는 하나입니다. 제어권을 넘기려면 해당 클라이언트에서 **해제**를, 다른 클라이언트에서 **제어 권한 가져오기**를 선택하세요. 새 탭은 활성 호스트를 따라갑니다. 파일과 Git 보기는 여전히 데스크톱 프로젝트를 가리킵니다.
4. 연결이 끊겼다면 연결이 끊긴 창 영역에서 F5를 눌러 다시 연결하세요. 입력을 재개하기 전에 화면을 확인하세요. 응답을 받지 못했다는 이유만으로 이전 명령을 다시 실행하면 안 됩니다.

호스트 서비스가 실행 중이면 클라이언트는 나갔다가 다시 연결할 수 있습니다. [레이아웃을 저장](guide/workspace.md#restore-a-window)하려면 탭이 열린 상태로 창 전체를 닫으세요. `gladterm`을 실행하면 자동으로 복원합니다. 추가 SSH 대상은 따로 다시 연결하세요. 다시 시작한 데몬은 기존 프로세스를 되살리지 못합니다. 데스크톱 창 제어 인터페이스는 로컬로만 유지하세요. 호스트 소켓을 전달하면 세션 접근 권한이 부여되므로 신뢰하는 계정으로 제한해야 합니다.

## 터미널 동작 확인하기

**렌더링.** GladTerm은 GPUI로 그리며 터미널과 채팅의 레이아웃이 서로 분리되어 있습니다. 활성 애플리케이션에는 터미널의 행 수와 열 수가 전달됩니다. 채팅 카드는 애플리케이션 커서를 움직이지 않고 줄을 바꿀 수 있습니다. [설정](guide/configuration.md)에서 설치된 고정폭 글꼴 패밀리, 글자 크기, 휠 동작, 색상을 고르세요. WezTerm이나 여러 다른 터미널에서 [색상을 가져오세요](theme.md#save-and-exchange-colors). WezTerm의 [글꼴 설정](https://wezterm.org/config/lua/config/font.html)과 [렌더러 옵션](https://wezterm.org/config/lua/config/front_end.html)은 해당 엔진 전용입니다.

**프로토콜.** [그리드](../src/screen.rs)는 [세션 실행기](../src/session.rs)를 통해 `TERM=xterm-256color`를 보고합니다. 실제 사용하는 프로그램에서 애플리케이션 커서 키, SGR 마우스 보고, 포커스 및 브래킷 붙여넣기를 시험해 보세요. 포커스가 있는 창 영역의 프로그램은 OSC 52로 복사할 수 있지만 클립보드를 읽지는 못합니다. GladTerm은 SIXEL, 터미널로 전송된 Kitty 그래픽(애니메이션 포함), iTerm2 인라인 PNG, Kitty 키보드 협상, xterm modifyOtherKeys를 지원합니다. `TERM` 값이 같다는 것만으로 호환성을 보장할 수는 없습니다.

**기록 및 셸 통합.** 그리드는 기록 4,000행을 보관하고 터미널별 검색 스냅샷은 4 MiB까지로 제한합니다. 검색 시 화면상 줄 바꿈된 부분을 이어 붙입니다. 더 긴 [스크롤 기록](https://wezterm.org/config/lua/config/scrollback_lines.html)에 의존하는 작업이라면 중요한 출력을 별도로 수집하세요. [WezTerm 셸 통합](https://wezterm.org/shell-integration.html)은 작업 디렉터리에 OSC 7, 프롬프트 경계에 OSC 133, 창 영역 변수에 OSC 1337을 사용합니다. GladTerm은 프롬프트 간 이동과 [`gladterm events`](cli.md#events)에 OSC 133을 사용합니다. 폴더 선택에 OSC 7을 사용하는 일은 없으며 창 영역 변수도 없습니다. 세션은 [프로젝트, 현재 폴더 또는 작업 공간별로 그룹화](guide/workspace.md#how-groups-work)할 수 있습니다. `cd`를 하면 다음 새로 고침 때 세션이 새 프로젝트나 폴더로 옮겨집니다. 로컬 셸에서 현재 디렉터리를 명시적으로 전달하려면 `gladterm cli spawn --cwd "$PWD"`를 사용하세요.
