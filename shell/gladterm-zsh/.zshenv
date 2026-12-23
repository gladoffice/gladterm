# Restore the user's startup environment before Zsh looks up the other rc files.
typeset +x GLADTERM_CHAT_CLI GLADTERM_FOLDER_WIDGET GLADTERM_SHELL_MARKS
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

# Mark prompts and commands with OSC 133 for `gladterm terminal run` and
# `gladterm events`.
if [[ ${GLADTERM_SHELL_MARKS-} == 1 ]]; then
    function _gladterm_preexec {
        # This also keeps ALL_EXPORT away from our variables.
        builtin emulate -L zsh
        # Programs can inherit the prompt, but not our mark in it.
        PS1=${PS1//$_gladterm_input}
        if (( ${_gladterm_shown-} )); then
            _gladterm_shown= _gladterm_ran=1
            builtin print -rn -- $'\e]133;C;gladterm='$_gladterm_key$'\a'
        else
            # Something has removed the other hook, so no end will follow.
            builtin print -rn -- $'\e]133;X;gladterm='$_gladterm_key$'\a'
        fi
    }

    function _gladterm_precmd {
        local code=$? percent=0
        [[ -o promptpercent ]] && percent=1
        builtin emulate -L zsh
        # Plugins also call the hooks while the user edits a line.
        builtin zle && return
        if (( ${_gladterm_ran-} )); then
            _gladterm_ran=
            builtin print -rn -- $'\e]133;D;'$code';gladterm='$_gladterm_key$'\a'
        fi
        _gladterm_shown=1
        builtin print -rn -- $'\e]133;A;gladterm='$_gladterm_key$'\a'
        # Themes set the prompt in their own hooks, so stay the last one.
        if [[ $precmd_functions[-1] != _gladterm_precmd ]]; then
            precmd_functions=( "${(@)precmd_functions:#_gladterm_precmd}" _gladterm_precmd )
        fi
        (( percent )) && PS1=${PS1//$_gladterm_input}$_gladterm_input
    }

    function _gladterm_marks {
        builtin emulate -L zsh
        local name
        if [[ $ZSH_VERSION == (5.9.999*|5.<10->*|<6->.*) ]]; then
            # Zsh 5.10 marks everything itself, but leaves out the exit code.
            # Replace its marks, unless the user chose.
            name=.term.extensions
            [[ "${(P)name-}" != *integration* ]] || return
            builtin eval '.term.extensions+=( -integration-output -integration-prompt )' || return
        elif [[ -n ${ITERM_SHELL_INTEGRATION_INSTALLED-} ||
                ${POWERLEVEL9K_TERM_SHELL_INTEGRATION-} == true ||
                "${PS1-}" == *']133;'* ]]; then
            return
        else
            for name in precmd preexec $precmd_functions $preexec_functions; do
                [[ $name == _gladterm_* || ${functions[$name]-} != *']133;'* ]] || return
            done
        fi
        typeset -g _gladterm_key _gladterm_ran= _gladterm_shown=
        typeset -g _gladterm_input=$'%{\e]133;B\a%}'
        # The key tells our marks from those of programs.
        { builtin read -r _gladterm_key </proc/sys/kernel/random/uuid } 2>/dev/null ||
            _gladterm_key=$(command od -An -N16 -tx1 /dev/urandom)
        _gladterm_key=${_gladterm_key//[^[:alnum:]]}
        [[ -n $_gladterm_key ]] || return
        preexec_functions+=(_gladterm_preexec)
        precmd_functions+=(_gladterm_precmd)
        _gladterm_precmd
    }
fi
unset GLADTERM_SHELL_MARKS

# Install once, after any aliases and functions in the user's .zshrc.
_gladterm_first_prompt() {
    precmd_functions=( "${(@)precmd_functions:#_gladterm_first_prompt}" )
    unfunction _gladterm_first_prompt
    builtin source "$_gladterm_chat_script"
    unset _gladterm_chat_script
    if (( ${+functions[_gladterm_marks]} )); then
        _gladterm_marks
        unfunction _gladterm_marks
    fi
}
precmd_functions+=(_gladterm_first_prompt)
