# Restore the user's startup environment before Zsh looks up the other rc files.
typeset +x GLADTERM_CHAT_CLI GLADTERM_FOLDER_WIDGET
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

# Bind Files before .zshrc can replace the Chat prompt hook. Either
# editing mode may become the main keymap during startup.
if [[ ${GLADTERM_FOLDER_WIDGET-} == 1 ]]; then
    unset GLADTERM_FOLDER_WIDGET
    function _gladterm_cd {
        local encoded folder
        IFS= builtin read -r -t 2 -d '~' encoded </dev/tty || return
        builtin printf -v folder '%b' "$encoded"
        [[ $folder == /* ]] && builtin cd -- "$folder" && zle reset-prompt
    }
    zle -N _gladterm_cd
    bindkey -M emacs '\e[998~' _gladterm_cd
    bindkey -M viins '\e[998~' _gladterm_cd
fi

# Install once, after any aliases and functions in the user's .zshrc.
_gladterm_first_prompt() {
    precmd_functions=( "${(@)precmd_functions:#_gladterm_first_prompt}" )
    unfunction _gladterm_first_prompt
    builtin source "$_gladterm_chat_script"
    unset _gladterm_chat_script
}
precmd_functions+=(_gladterm_first_prompt)
