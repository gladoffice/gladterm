#!/bin/bash
# Exercise Bash and Zsh dispatch on a real PTY, without starting either agent.
set -euo pipefail
cd "$(dirname "$0")/.."
home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT

cat > "$home/gladterm" <<'SH'
#!/bin/sh
printf '<%s>' "${0##*/}" "$@" >> "$HOME/calls"
echo >> "$HOME/calls"
if [ "${0##*/}" = gladterm ]; then exit "${CHAT_STATUS-0}"; fi
SH
chmod +x "$home/gladterm"
ln -s gladterm "$home/gladterm-daily"
ln -s gladterm "$home/claude"
ln -s gladterm "$home/codex"

run() {
    cat > "$home/check"
    env -i HOME="$home" TERM=dumb PATH="$home:$PATH" GLADTERM_SESSION=test:1 GLADTERM_PROFILE=gladterm \
        script -qec "exec $shell ${1-} \"\$HOME/check\"" /dev/null </dev/null
}

for shell in 'bash --noprofile --norc' 'zsh -f'; do
    : > "$home/calls"
    run -i <<'SH'
source shell/gladterm-chat.sh
source shell/gladterm-chat.sh
alias cc=claude
cc
codex
claude --model 'two words' '' '*'
codex exec 'a;b'
claude </dev/null
codex >/dev/null
claude 2>/dev/null
codex | cat
(claude)
codex &
wait $!
command codex
export CHAT_STATUS=37
claude
echo "status $?" >> "$HOME/calls"
export GLADTERM_PROFILE=gladterm-daily
claude
codex
codex --version
export GLADTERM_PROFILE=unknown
claude
unset GLADTERM_SESSION
codex
SH
    run -i <<'SH'
alias claude='command claude --custom'
codex() { command codex --personal "$@"; }
source shell/gladterm-chat.sh
claude
codex
SH
    run -i <<'SH'
unset GLADTERM_SESSION
source shell/gladterm-chat.sh
claude
SH
    run <<'SH'
source shell/gladterm-chat.sh
codex
SH
    diff -u - "$home/calls" <<'EXPECTED'
<gladterm><cli><chat><claude>
<gladterm><cli><chat><codex>
<claude><--model><two words><><*>
<codex><exec><a;b>
<claude>
<codex>
<claude>
<codex>
<claude>
<codex>
<codex>
<gladterm><cli><chat><claude>
status 37
<gladterm-daily><cli><chat><claude>
<gladterm-daily><cli><chat><codex>
<codex><--version>
<claude>
<codex>
<claude><--custom>
<codex><--personal>
<claude>
<codex>
EXPECTED
    echo "$shell Chat dispatch passed"
done
