#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
bin=${GLADTERM_TEST_BIN:-$PWD/target/release}
if [[ ! -x $bin/gladterm ]]; then
    echo 'Build GladTerm first with cargo build --release --locked.' >&2
    exit 1
fi
test_home=$(mktemp -d)
trap 'rmdir "$test_home"' EXIT

check() {
    local actual expected=${2-$1}
    # Press Tab, capture the edited line with Ctrl+G, then clear it with Ctrl+U.
    actual=$({
        cat <<'BASH'
source shell/gladterm.bash
bind -x '"\C-g":printf "%s\n" "${READLINE_LINE% }"'
BASH
        printf '%s\t\a\025\nexit\n' "$1"
    } | env -i HOME="$test_home" XDG_RUNTIME_DIR="$test_home" TERM=dumb HISTFILE=/dev/null INPUTRC=/dev/null \
        PATH="$bin:/usr/bin:/bin" bash --noprofile --norc -i 2>/dev/null)
    if [[ $actual != "$expected" ]]; then
        printf 'Tab after "%s" gave "%s", expected "%s"\n' "$1" "$actual" "$expected" >&2
        exit 1
    fi
}

check './gladterm att' './gladterm attach'
check 'gladterm cli --win' 'gladterm cli --window'
check 'gladterm cli --window 42 per' 'gladterm cli --window 42 perform'
check 'gladterm cli --window 42 perform pane.ba' 'gladterm cli --window 42 perform pane.balance'
check 'examples/gladterm cli perform tab.nex' 'examples/gladterm cli perform tab.next'
check 'gladterm cli --window 42 list-w'
check 'gladterm cli list --format t' 'gladterm cli list --format table'
check 'gladterm cli split-pane --ri' 'gladterm cli split-pane --right'
check 'gladterm cli split-pane --right --le'
check 'gladterm cli split-pane --right -- bash --js'
check 'gladterm cli get-pane-direction l' 'gladterm cli get-pane-direction left'
check 'gladterm lua --window 42 examples/win' 'gladterm lua --window 42 examples/window.lua'
check 'gladterm mcp --window 42 --la' 'gladterm mcp --window 42 --layout'
check 'gladterm --socket other ac'
check 'gladterm --socket other list --de' 'gladterm --socket other list --details'
check 'gladterm --socket other open --cd native-u'
check 'gladterm open --cd native-u' 'gladterm open --cd native-ui/'
check 'gladterm open --workspace Build --de' 'gladterm open --workspace Build --detach'
check 'gladterm open --ev'
check 'gladterm open bash --de'
check 'gladterm attach 5 --wa' 'gladterm attach 5 --watch'
check 'gladterm explain 5 --sc' 'gladterm explain 5 --screen'
check 'gladterm wait 5 --unt' 'gladterm wait 5 --until'
check 'gladterm wait 5 --until re' 'gladterm wait 5 --until ready'
check 'gladterm wait 5 --until ready --ti' 'gladterm wait 5 --until ready --timeout'
check 'gladterm cli chat cl' 'gladterm cli chat claude'
check 'gladterm cli chat co' 'gladterm cli chat codex'
check 'gladterm cli chat op' 'gladterm cli chat opencode'
check 'gladterm run opencode --ac' 'gladterm run opencode --acp'
check 'gladterm run opencode --acp --na'
check 'gladterm plugin ins' 'gladterm plugin install'
check 'gladterm comm' 'gladterm commands'
check 'gladterm commands --mar' 'gladterm commands --markdown'
check 'gladterm open --no-p' 'gladterm open --no-plugins'
check 'gladterm run opencode --acp --res' 'gladterm run opencode --acp --resume'
check 'gladterm inline cod' 'gladterm inline codex'
check 'gladterm termin' 'gladterm terminal'
check 'gladterm terminal li' 'gladterm terminal list'
check 'gladterm terminal list --js' 'gladterm terminal list --json'
check 'gladterm guide th' 'gladterm guide themes'
check 'gladterm skill --install co' 'gladterm skill --install codex'
check 'gladterm serve --engine lib' 'gladterm serve --engine libghostty'
