# Source in an interactive Bash or Zsh inside GladTerm.
[[ $- == *i* && -n ${GLADTERM_SESSION-} ]] || return 0

_gladterm_chat() {
    if [[ $# == 1 && -n ${GLADTERM_SESSION-} && -t 0 && -t 1 && -t 2 &&
          ( ${GLADTERM_PROFILE-} == gladterm || ${GLADTERM_PROFILE-} == gladterm-daily ) &&
          ${BASH_SUBSHELL:-${ZSH_SUBSHELL:-0}} == 0 ]]; then
        # A lost reply can still mean the tab opened. Never launch twice.
        command "$GLADTERM_PROFILE" cli chat "$1"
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
