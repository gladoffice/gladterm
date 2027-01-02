# Source in an interactive Bash or Zsh inside GladTerm.
[[ $- == *i* && -n ${GLADTERM_SESSION-} && ${GLADTERM_CHAT_SHORTCUTS-1} != 0 ]] || return 0
typeset -f _gladterm_chat >/dev/null && return 0

# Only forward interactive TUI options. Subcommands, prompts, other servers
# and unknown options belong to the stock CLI, without a GladTerm observer.
_gladterm_interactive() {
    [[ $# == 1 ]] && return 0
    # The launcher itself knows which options OpenCode needs alone.
    [[ $1 == opencode && $2 == -* ]] && return 0
    [[ $1 == codex ]] || return 1
    shift
    # Only the list of saved conversations or one of them by its ID.
    if [[ $1 == resume ]]; then
        local id='^[0-9a-fA-F]{8}(-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}$'
        [[ $# == 1 || ( $# == 2 && $2 =~ $id ) ]]
        return
    fi
    while (( $# )); do
        case $1 in
            --yolo|--dangerously-bypass-approvals-and-sandbox|--search) ;;
            -m|--model|-a|--ask-for-approval|-s|--sandbox)
                [[ $# -ge 2 && $2 != -* ]] || return 1
                shift ;;
            --model=*|--ask-for-approval=*|--sandbox=*) ;;
            *) return 1 ;;
        esac
        shift
    done
}

_gladterm_chat() {
    if [[ -n ${GLADTERM_SESSION-} && -t 0 && -t 1 && -t 2 &&
          ( ${GLADTERM_PROFILE-} == gladterm || ${GLADTERM_PROFILE-} == gladterm-daily ) &&
          ${BASH_SUBSHELL:-${ZSH_SUBSHELL:-0}} == 0 ]] && _gladterm_interactive "$@"; then
        local cli=${GLADTERM_CHAT_CLI:-$GLADTERM_PROFILE}
        if [[ $# == 1 ]]; then
            command "$cli" inline "$1"
        else
            local program=$1
            shift
            command "$cli" inline "$program" -- "$@"
        fi
    elif [[ $1 == claude && -n ${GLADTERM_SESSION-} && -z ${TMUX-}${STY-} ]]; then
        # Let it show pictures, as gladterm-claude does.
        CLAUDE_CODE_IMAGE_THUMBNAILS=${CLAUDE_CODE_IMAGE_THUMBNAILS-1} \
            CLAUDE_CODE_FORCE_TERMINAL_IMAGES=${CLAUDE_CODE_FORCE_TERMINAL_IMAGES-1} \
            command "$@"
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
