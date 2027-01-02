#!/bin/bash
# Exercise Bash and Zsh dispatch on a real PTY, without starting any agent.
set -euo pipefail
cd "$(dirname "$0")/.."
home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT

cat > "$home/gladterm" <<'SH'
#!/bin/sh
printf '<%s>' "${0##*/}" "$@" >> "$HOME/calls"
if [ "${0##*/}" = bound ]; then printf '<%s>' "${PWD##*/}" >> "$HOME/calls"; fi
if [ -n "${GLADTERM_CHAT_CLI-}" ]; then echo "leaked launcher" >> "$HOME/calls"; fi
if [ -n "${SHOW_PICTURES-}" ]; then
    printf ' %s %s' "${CLAUDE_CODE_IMAGE_THUMBNAILS-unset}" "${CLAUDE_CODE_FORCE_TERMINAL_IMAGES-unset}" >> "$HOME/calls"
fi
echo >> "$HOME/calls"
if [ "${0##*/}" = gladterm ]; then exit "${CHAT_STATUS-0}"; fi
SH
chmod +x "$home/gladterm"
ln -s gladterm "$home/gladterm-daily"
ln -s gladterm "$home/claude"
ln -s gladterm "$home/codex"
ln -s gladterm "$home/opencode"
for program in kimi qwen gemini qodercli cline; do
    ln -s gladterm "$home/$program"
done

# Start one shell command on a PTY. BSD and Linux order these arguments differently.
on_pty() {
    if [[ $(uname -s) == Darwin ]]; then
        pty=(script -q /dev/null /bin/sh -c "$1")
    else
        pty=(script -qec "$1" /dev/null)
    fi
}

run() {
    # Bash 3.2 does not expand aliases in a script, even with -i.
    if [[ $shell == bash* ]]; then echo 'shopt -s expand_aliases'; fi > "$home/check"
    cat >> "$home/check"
    on_pty "exec $shell ${1-} \"\$HOME/check\""
    env -i HOME="$home" TERM=dumb PATH="$home:$PATH" GLADTERM_SESSION=test:1 GLADTERM_PROFILE=gladterm \
        "${pty[@]}" </dev/null
}

for shell in 'bash --noprofile --norc' 'zsh -f'; do
    : > "$home/calls"
    run -i <<'SH'
alias cline='command cline --personal'
qodercli() { command qodercli --custom "$@"; }
source shell/gladterm-chat.sh
source shell/gladterm-chat.sh
alias k=kimi
k
qwen
gemini
gemini --version
command kimi
cline
qodercli
alias cc=claude
cc
codex
codex --yolo
codex -m 'my model' -s read-only
codex --remote unix://
codex --yolo exec hello
codex --model
codex resume
codex resume 01a2d71a-3085-7000-8749-d5574759f1f6
codex resume 01a2d71a-3085-7000-8749-d5574759f1f6 hello
codex resume 'my task'
codex resume --last
codex --yolo resume
opencode
opencode --session ses_1
opencode acp
command opencode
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
    run -i <<'SH'
source shell/gladterm-chat.sh
export SHOW_PICTURES=1
claude -c
codex exec
command claude
export CLAUDE_CODE_IMAGE_THUMBNAILS=0
claude -c
unset CLAUDE_CODE_IMAGE_THUMBNAILS
export TMUX=socket
claude -c
SH
    diff -u - "$home/calls" <<'EXPECTED'
<kimi>
<qwen>
<gemini>
<gemini><--version>
<kimi>
<cline><--personal>
<qodercli><--custom>
<gladterm><inline><claude>
<gladterm><inline><codex>
<gladterm><inline><codex><--><--yolo>
<gladterm><inline><codex><--><-m><my model><-s><read-only>
<codex><--remote><unix://>
<codex><--yolo><exec><hello>
<codex><--model>
<gladterm><inline><codex><--><resume>
<gladterm><inline><codex><--><resume><01a2d71a-3085-7000-8749-d5574759f1f6>
<codex><resume><01a2d71a-3085-7000-8749-d5574759f1f6><hello>
<codex><resume><my task>
<codex><resume><--last>
<codex><--yolo><resume>
<gladterm><inline><opencode>
<gladterm><inline><opencode><--><--session><ses_1>
<opencode><acp>
<opencode>
<claude><--model><two words><><*>
<codex><exec><a;b>
<claude>
<codex>
<claude>
<codex>
<claude>
<codex>
<codex>
<gladterm><inline><claude>
status 37
<gladterm-daily><inline><claude>
<gladterm-daily><inline><codex>
<codex><--version>
<claude>
<codex>
<claude><--custom>
<codex><--personal>
<claude>
<codex>
<claude><-c> 1 1
<codex><exec> unset unset
<claude> unset unset
<claude><-c> 0 1
<claude><-c> unset unset
EXPECTED
    echo "$shell Chat dispatch passed"
done

# These are the default interactive shell invocations. Drive the first prompt
# over a PTY so Zsh runs the normal startup sequence and precmd hooks.
bundle="$home/GladTerm's copy ; \$HOME"
mkdir "$bundle" "$home/project dir" "$home/zsh config"
cp -R shell/gladterm-{chat.sh,bashrc,zsh} "$bundle/"
ln -s "$home/gladterm" "$bundle/bound"

# BSD script sends its whole input at once and then the end of input, before
# the shell has set up its line editor. Type one line at a time instead.
typed() {
    if [[ $(uname -s) != Darwin ]]; then
        cat
        return
    fi
    sleep 2
    while IFS= read -r line; do
        printf '%s\n' "$line"
        sleep 0.4
    done
    sleep 1
}

default_shell() {
    local launch args=()
    if [[ $shell == bash ]]; then
        # shellcheck disable=SC2016 # The child shell expands BUNDLE inside the PTY.
        launch='exec bash --rcfile "$BUNDLE/gladterm-bashrc" -i'
    else
        launch='exec zsh -i'
        # Ubuntu's global completion setup can prompt before the first command.
        args+=("ZDOTDIR=$bundle/gladterm-zsh" skip_global_compinit=1)
    fi
    on_pty "$launch"
    typed | env -i HOME="$home" TERM=dumb PATH="$home:$PATH" GLADTERM_SESSION=test:2 \
        GLADTERM_PROFILE=gladterm-daily GLADTERM_CHAT_CLI="$bundle/bound" BUNDLE="$bundle" \
        ${args[@]+"${args[@]}"} "$@" "${pty[@]}" > "$home/terminal"
}

# Bash on macOS starts like a login shell and leaves .bashrc to this file.
# shellcheck disable=SC2016 # The login shell expands HOME.
echo '. "$HOME/.bashrc"' > "$home/.bash_profile"

cat > "$home/.zshenv" <<'SH'
[[ -z ${ZDOTDIR+x} && -z ${zshenv_seen-} ]] || exit 1
zshenv_seen=1
SH

for shell in bash zsh; do
    : > "$home/calls"
    rc="$home/.${shell}rc"
    cat > "$rc" <<'SH'
[[ -z ${ZSH_VERSION-} || ${zshenv_seen-} == 1 ]] || exit 1
echo rc >> "$HOME/calls"
alias cc=claude
cd "$HOME/project dir"
SH
    default_shell <<'SH'
cc
codex
cd "$HOME/zsh config"
claude
codex exec 'a;b'
cc | cat
command codex
exit
SH
    default_shell GLADTERM_CHAT_SHORTCUTS=0 <<'SH'
cc
codex
exit
SH
    cat > "$rc" <<'SH'
alias claude='command claude --custom'
codex() { command codex --personal "$@"; }
SH
    default_shell <<'SH'
claude
codex
exit
SH
    diff -u - "$home/calls" <<'EXPECTED'
rc
<bound><inline><claude><project dir>
<bound><inline><codex><project dir>
<bound><inline><claude><zsh config>
<codex><exec><a;b>
<claude>
<codex>
rc
<claude>
<codex>
<claude><--custom>
<codex><--personal>
EXPECTED
    echo "$shell automatic Chat dispatch passed"
done

shell=zsh
: > "$home/calls"
cat > "$home/zsh config/.zshenv" <<'SH'
[[ $ZDOTDIR == "$HOME/zsh config" && -z ${GLADTERM_ORIGINAL_ZDOTDIR+x} ]] || exit 1
export ZDOTDIR="$HOME/project dir"
SH
cat > "$home/project dir/.zshrc" <<'SH'
alias cx=codex
cd "$ZDOTDIR"
SH
default_shell GLADTERM_ORIGINAL_ZDOTDIR="$home/zsh config" <<'SH'
cx
exit
SH
diff -u - "$home/calls" <<'EXPECTED'
<bound><inline><codex><project dir>
EXPECTED
echo 'Custom ZDOTDIR and user .zshenv redirection passed'
