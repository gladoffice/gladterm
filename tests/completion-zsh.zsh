#!/usr/bin/env zsh
# Run from a built checkout with zsh -f tests/completion-zsh.zsh.
set -eu
zmodload zsh/zpty
export GLADTERM_ROOT=${0:A:h:h}
export PATH="$GLADTERM_ROOT/target/release:$PATH"
[[ -x $GLADTERM_ROOT/target/release/gladterm ]] || { print -u2 'Build GladTerm first.'; exit 1 }
tmp=$(mktemp -d)
trap 'zpty -d gladterm_test; rm -r -- "$tmp"' EXIT
export HOME="$tmp" XDG_RUNTIME_DIR="$tmp" TERM=xterm
cd "$tmp"
mkdir 'source files'
touch 'start here.lua'
print -rl -- '#!/bin/sh' 'touch was-run' > gladterm
chmod +x gladterm

# Read the actual line editor buffer after Tab, without submitting any command.
zpty gladterm_test zsh -f -i
zpty -w gladterm_test '
  TMOUT=10
  fpath=("$GLADTERM_ROOT/shell" $fpath)
  autoload -Uz compinit
  compinit -D -i
  bindkey -e
  show_buffer() {
    print -n -- "\x1e"
    print -nr -- "$BUFFER"
    print -n -- "\x1f"
    BUFFER=""
  }
  zle -N show_buffer
  bindkey "^X" show_buffer
  print -n -- "\x1f"
'
zpty -r gladterm_test reply "*"$'\x1f'

integer count=0
check() {
  local reply expected=${2-$1}
  zpty -w -n gladterm_test "$1"$'\t\x18'
  zpty -r gladterm_test reply "*"$'\x1f'
  reply=${reply##*$'\x1e'}
  reply=${reply%$'\x1f'}
  if [[ ${reply% } != "$expected" ]]; then
    print -u2 -r -- "Tab on '$1' gave '$reply', expected '$expected'"
    exit 1
  fi
  (( ++count ))
}

check 'gladterm ope' 'gladterm open'
check 'gladterm cli --win' 'gladterm cli --window'
check 'gladterm cli per' 'gladterm cli perform'
check 'gladterm cli perform pane.rot' 'gladterm cli perform pane.rotate'
check './gladterm cli perform pane.bal' './gladterm cli perform pane.balance'
[[ ! -e was-run ]] || { print -u2 'Completion ran a script from the command line.'; exit 1 }
check 'gladterm cli --window 123 perform tab.nex' 'gladterm cli --window 123 perform tab.next'
check 'gladterm cli --window 123 spl' 'gladterm cli --window 123 split-pane'
check 'gladterm cli --window 123 list-w'
check 'gladterm cli split-pane --ri' 'gladterm cli split-pane --right'
check 'gladterm cli split-pane --right --le'
check 'gladterm cli split-pane --right -- app --js'
check 'gladterm cli get-pane-direction l' 'gladterm cli get-pane-direction left'
check 'gladterm cli list --format js' 'gladterm cli list --format json'
check 'gladterm lua --window 123 sta' 'gladterm lua --window 123 start\ here.lua'
check 'gladterm mcp --window 123 --la' 'gladterm mcp --window 123 --layout'
check 'gladterm open --cd sou' 'gladterm open --cd source\ files/'
check 'gladterm open --ui gp' 'gladterm open --ui gpui'
check 'gladterm open -- app --det'
check 'gladterm open app --det'
check 'gladterm attach 5 --wa' 'gladterm attach 5 --watch'
check 'gladterm explain 5 --sc' 'gladterm explain 5 --screen'
check 'gladterm wait 5 --unt' 'gladterm wait 5 --until'
# Zsh removes the comma again at the next space or Enter.
check 'gladterm wait 5 --until re' 'gladterm wait 5 --until ready,'
check 'gladterm cli chat cl' 'gladterm cli chat claude'
check 'gladterm cli chat co' 'gladterm cli chat codex'
check 'gladterm cli chat op' 'gladterm cli chat opencode'
check 'gladterm comm' 'gladterm commands'
check 'gladterm commands --mar' 'gladterm commands --markdown'
check 'gladterm open --no-p' 'gladterm open --no-plugins'
check 'gladterm run opencode --acp --res' 'gladterm run opencode --acp --resume'
check 'gladterm inline cod' 'gladterm inline codex'
check 'gladterm termin' 'gladterm terminal'
check 'gladterm terminal list --js' 'gladterm terminal list --json'
check 'gladterm run opencode --ac' 'gladterm run opencode --acp'
check 'gladterm run opencode --acp --na'
check 'gladterm plugin ins' 'gladterm plugin install'
check 'gladterm serve --engine lib' 'gladterm serve --engine libghostty'
check 'gladterm --socket host lis' 'gladterm --socket host list'
check 'gladterm --socket host ac'
check 'gladterm --socket host cli per'
check 'gladterm --socket host run opencode --ac'
print "$count Zsh completions passed"
