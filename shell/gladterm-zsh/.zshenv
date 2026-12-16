# Restore the user's startup environment before Zsh looks up the other rc files.
typeset +x GLADTERM_CHAT_CLI
_gladterm_chat_script=$ZDOTDIR/../gladterm-chat.sh
if (( ${+GLADTERM_ORIGINAL_ZDOTDIR} )); then
    ZDOTDIR=$GLADTERM_ORIGINAL_ZDOTDIR
    unset GLADTERM_ORIGINAL_ZDOTDIR
else
    unset ZDOTDIR
fi
if [[ -r ${ZDOTDIR-$HOME}/.zshenv ]]; then
    builtin source "${ZDOTDIR-$HOME}/.zshenv"
fi

# Install once, after any aliases and functions in the user's .zshrc.
_gladterm_first_prompt() {
    precmd_functions=( "${(@)precmd_functions:#_gladterm_first_prompt}" )
    unfunction _gladterm_first_prompt
    builtin source "$_gladterm_chat_script"
    unset _gladterm_chat_script
}
precmd_functions+=(_gladterm_first_prompt)
