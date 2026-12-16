# Source in an interactive Bash or Zsh inside GladTerm.
[[ $- == *i* && -n ${GLADTERM_SESSION-} && ${GLADTERM_CHAT_SHORTCUTS-1} != 0 ]] || return 0
typeset -f _gladterm_chat >/dev/null && return 0

_gladterm_chat() {
    if [[ $# == 1 && -n ${GLADTERM_SESSION-} && -t 0 && -t 1 && -t 2 &&
          ( ${GLADTERM_PROFILE-} == gladterm || ${GLADTERM_PROFILE-} == gladterm-daily ) &&
          ${BASH_SUBSHELL:-${ZSH_SUBSHELL:-0}} == 0 ]]; then
        local cli=${GLADTERM_CHAT_CLI:-$GLADTERM_PROFILE}
        case $1 in
            claude|codex|opencode) command "$cli" inline "$1" ;;
            qwen) command "$cli" inline "$1" --acp -- --acp --experimental-skills ;;
            kimi|kiro-cli|kilo|cursor-agent) command "$cli" inline "$1" --acp -- acp ;;
            *) command "$cli" inline "$1" --acp -- --acp ;;
        esac
    else
        command "$@"
    fi
}

# The function keyword keeps an existing alias out of the function definition.
if ! alias claude >/dev/null 2>&1 && ! typeset -f claude >/dev/null; then
    function claude { _gladterm_chat claude "$@"; }
fi
if ! alias codex >/dev/null 2>&1 && ! typeset -f codex >/dev/null; then
    function codex { _gladterm_chat codex "$@"; }
fi
if ! alias opencode >/dev/null 2>&1 && ! typeset -f opencode >/dev/null; then
    function opencode { _gladterm_chat opencode "$@"; }
fi

# Only advertise additional ACP shortcuts for installed programs. Leave the
# user's own aliases and functions alone. No external processes at startup.
_gladterm_acp_shortcuts() {
    local program
    for program in kimi kiro-cli kilo cursor-agent qwen gemini qodercli codebuddy cline auggie autohand; do
        command -v "$program" >/dev/null 2>&1 || continue
        alias "$program" >/dev/null 2>&1 && continue
        typeset -f "$program" >/dev/null && continue
        alias "$program=_gladterm_chat $program"
    done
}
_gladterm_acp_shortcuts
unset -f _gladterm_acp_shortcuts
