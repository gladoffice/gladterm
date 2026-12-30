# Source in Bash with the built or installed gladterm on PATH.
# Groups such as pane and terminal. Only read the offline catalog from PATH,
# never run the path being completed.
_gladterm_catalog() {
    local found=()
    mapfile -t found < <(command gladterm complete "$@" 2>/dev/null)
    if [[ ${found[0]-} == :files ]]; then compopt -o default; found=("${found[@]:1}"); fi
    options+=("${found[@]}")
}

_gladterm() {
    COMPREPLY=()
    local cur=${COMP_WORDS[COMP_CWORD]} cmd choice remote=0 options=()
    # Parse complete arguments to the left of the cursor.
    set -- "${COMP_WORDS[@]:1:COMP_CWORD-1}"

    if [[ ${1-} == --socket ]]; then
        if (( $# == 1 )); then compopt -o default; return; fi
        remote=1
        shift 2
        case ${1-} in cli|actions|lua|mcp) return 0 ;; esac
    fi
    cmd=${1-}
    if (( $# )); then shift; fi
    if [[ $cmd == cli || $cmd == lua ]]; then
        if [[ ${1-} == --window ]]; then
            (( $# >= 2 )) || return 0
            shift 2
        elif (( ! $# )); then
            options+=(--window)
            if [[ $cmd == cli ]]; then options+=(list-windows); fi
        fi
    fi
    if [[ $cmd == cli || $cmd == plugin ]] && (( $# )); then
        cmd+=" $1"
        shift
    fi

    case $cmd in
        '')
            options=(open attach list close explain wait codex claude run serve mobile commands --help)
            if (( ! remote )); then options+=(--socket --version --no-plugins stop inline cli actions lua mcp); fi
            _gladterm_catalog "$cur" ;;
        commands) options=(--markdown --help) ;;
        list) options=(--details --json --help) ;;
        mobile) options=(--control --help) ;;
        inline)
            case $# in
                0) options=(claude codex opencode --help) ;;
                1) options=(--acp --) ;;
                2) if [[ $2 == --acp ]]; then options=(--resume --); fi ;;
            esac
            set -- ;;
        explain)
            if (( $# )); then options=(--screen); shift; fi ;;
        wait)
            if (( $# )); then options=(--until --timeout); shift; fi
            while (( $# )); do
                case $1 in
                    --until) if (( $# == 1 )); then options=(approval ready working failed exited); fi ;;
                    --timeout) if (( $# == 1 )); then options=(); else options=(--until); fi ;;
                esac
                shift "$(( $# > 1 ? 2 : 1 ))"
            done ;;
        actions) options=(--json --markdown --help) ;;
        serve)
            if [[ ${1-} == --engine ]]; then options=(libghostty alacritty); shift
            else options=(--engine); fi ;;
        plugin)
            options=(list install remove replay)
            _gladterm_catalog plugin "$cur" ;;
        'plugin install')
            if (( ! $# )); then compopt -o default; fi ;;
        'plugin replay')
            if (( $# == 1 )); then compopt -o default; fi ;;
        lua)
            if (( ! $# )); then compopt -o default; options+=(--help); fi ;;
        mcp)
            case ${1-} in
                '') options=(--window --help) ;;
                --window) if (( $# == 2 )); then options=(--layout); shift 2; fi ;;
                --layout) options=(--window); shift ;;
            esac ;;
        cli)
            options+=(list chat spawn split-pane activate-pane activate-tab set-tab-title set-window-title
                      get-text send-text get-pane-direction activate-pane-direction zoom-pane
                      move-pane-to-new-tab adjust-pane-size perform --help) ;;
        'cli chat') options=(claude codex opencode) ;;
        'cli list'|'cli list-windows')
            if [[ ${1-} == --format ]]; then options=(json table); shift
            else options=(--json --format); fi ;;
        'cli get-text'|'cli send-text'|'cli activate-pane') options=(--pane-id) ;;
        'cli activate-tab') options=(--tab-index) ;;
        'cli activate-pane-direction'|'cli get-pane-direction') options=(left right up down) ;;
        'cli adjust-pane-size') options=(wider narrower taller shorter) ;;
        'cli perform')
            (( ! $# )) || return 0
            # Only read the offline catalog from PATH, never run the path being completed.
            while read -r choice _; do
                options+=("$choice")
            done < <(command gladterm actions 2>/dev/null) ;;
        'cli spawn'|'cli split-pane')
            local side=() cwd=(--cwd) json=(--json)
            if [[ $cmd == 'cli split-pane' ]]; then side=(--right --bottom --left --top --horizontal); fi
            while (( $# )); do
                case $1 in
                    --right|--bottom|--left|--top|--horizontal) side=() ;;
                    --json) json=() ;;
                    --cwd)
                        if (( $# == 1 )); then compopt -o dirnames; return; fi
                        cwd=()
                        shift ;;
                    *) return 0 ;;
                esac
                shift
            done
            options=("${side[@]}" "${cwd[@]}" "${json[@]}" --) ;;
        open|attach|codex|claude|run)
            local modes=()
            options=(--help)
            if [[ $cmd != attach ]]; then options+=(--cd --workspace --detach); fi
            if [[ $cmd == open || $cmd == attach ]]; then options+=(--ui --no-plugins); fi
            case $cmd in
                attach) options+=(--watch) ;;
                open) options+=(--) ;;
                run)
                    if (( ! $# )); then
                        [[ $cur == -* ]] || return 0
                        options=(--help)
                    else
                        shift
                        options+=(--)
                        modes=(--native)
                        if (( ! remote )); then modes+=(--acp); fi
                    fi ;;
            esac
            while (( $# )); do
                case $1 in
                    --) return 0 ;;
                    --native) modes=() ;;
                    --acp) modes=(--list-sessions --resume) ;;
                    --list-sessions) modes=() ;;
                    --resume)
                        (( $# > 1 )) || return 0
                        modes=()
                        shift ;;
                    --cd|--workspace|--ui)
                        if (( $# == 1 )); then
                            options=()
                            modes=()
                            case $1 in
                                --cd) if (( ! remote )); then compopt -o dirnames; fi ;;
                                --ui) options=(gpui gtk) ;;
                            esac
                        else shift; fi ;;
                    -*) ;;
                    *) [[ $cmd == attach ]] || return 0 ;;
                esac
                shift
            done
            options+=("${modes[@]}") ;;
        *)
            if [[ $cmd == 'plugin '* ]]; then
                _gladterm_catalog plugin "${cmd#plugin }" "$@" "$cur"
            else
                _gladterm_catalog "$cmd" "$@" "$cur"
            fi
            set -- ;;
    esac

    (( ! $# )) || return 0
    for choice in "${options[@]}"; do
        if [[ $choice == "$cur"* ]]; then COMPREPLY+=("$choice"); fi
    done
}
complete -F _gladterm gladterm
