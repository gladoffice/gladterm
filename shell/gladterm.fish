# Always use the installed command from PATH, even for ./gladterm.
function __gladterm_candidates
    set -l words (commandline -opc)
    set -e words[1]
    set -l current (commandline -ct)
    set -l remote 0
    if test "$words[1]" = --socket
        if test (count $words) -eq 1
            __fish_complete_path "$current"
            return
        end
        set -e words[1..2]
        set remote 1
    end

    # Catalog commands, their options and choices work offline.
    set -l found (command gladterm complete $words "$current" 2>/dev/null)
    for item in $found
        if test "$item" = :files
            __fish_complete_path "$current"
        else
            printf '%s\n' "$item"
        end
    end
    if not set -q words[1]
        printf '%s\n' open attach list close explain wait codex claude run serve mobile commands --help
        if test $remote = 0
            printf '%s\n' --version --socket --no-plugins stop inline cli actions lua mcp
        end
        return
    end
    if contains -- -- $words
        return
    end
    set -l cmd $words[1]
    set -e words[1]
    if test $remote = 1; and contains -- $cmd cli lua mcp actions inline
        return
    end
    switch $cmd
        case list
            printf '%s\n' --json --details
        case actions
            printf '%s\n' --json --markdown
        case commands
            printf '%s\n' --markdown
        case mobile
            printf '%s\n' --control
        case serve
            if test "$words[1]" = --engine
                printf '%s\n' libghostty alacritty
            else
                printf '%s\n' --engine
            end
        case explain
            printf '%s\n' --screen
        case wait
            switch "$words[-1]"
                case --until
                    printf '%s\n' approval ready working failed exited
                case --timeout
                case '*'
                    printf '%s\n' --until --timeout
            end
        case open attach run codex claude inline
            switch "$words[-1]"
                case --cd
                    if test $remote = 0
                        __fish_complete_directories "$current"
                    end
                    return
                case --ui
                    printf '%s\n' gpui gtk
                    return
                case --workspace --resume
                    return
            end
            if contains -- $cmd run inline
                if not set -q words[1]
                    printf '%s\n' claude codex opencode
                    return
                end
                if contains -- --acp $words
                    printf '%s\n' --resume
                    test "$cmd" = run; and printf '%s\n' --list-sessions
                else if not contains -- --native $words
                    test $remote = 0; and printf '%s\n' --acp
                    test "$cmd" = run; and printf '%s\n' --native
                end
            end
            if contains -- $cmd open attach
                printf '%s\n' --ui --no-plugins
            end
            if test "$cmd" = attach
                printf '%s\n' --watch
            else if test "$cmd" != inline
                printf '%s\n' --cd --workspace --detach
            end
        case plugin
            if not set -q words[1]
                printf '%s\n' install list remove replay
            else if test "$words[1]" = install; or test "$words[1]" = replay
                __fish_complete_path "$current"
            end
        case cli lua mcp
            if not set -q words[1]
                printf '%s\n' --window
                test "$cmd" = cli; and echo list-windows
            else if test "$words[1]" = --window
                set -q words[2]; or return
                set -e words[1..2]
            end
            if test "$cmd" = lua
                __fish_complete_path "$current"
            else if test "$cmd" = mcp
                printf '%s\n' --layout
            else if not set -q words[1]
                printf '%s\n' list chat spawn split-pane activate-pane activate-tab set-tab-title \
                    set-window-title get-text send-text get-pane-direction activate-pane-direction \
                    zoom-pane move-pane-to-new-tab adjust-pane-size perform
            else
                switch $words[1]
                    case perform
                        command gladterm actions 2>/dev/null | string replace -r ' .*' ''
                    case list list-windows
                        if test "$words[-1]" = --format
                            printf '%s\n' json table
                        else
                            printf '%s\n' --json --format
                        end
                    case chat
                        printf '%s\n' claude codex opencode
                    case spawn split-pane
                        if test "$words[-1]" = --cwd
                            __fish_complete_directories "$current"
                        else
                            printf '%s\n' --cwd --json
                            if test "$words[1]" = split-pane
                                printf '%s\n' --right --bottom --left --top --horizontal
                            end
                        end
                    case activate-pane get-text send-text
                        printf '%s\n' --pane-id
                    case activate-tab
                        printf '%s\n' --tab-index
                    case get-pane-direction activate-pane-direction
                        printf '%s\n' left right up down
                    case adjust-pane-size
                        printf '%s\n' wider narrower taller shorter
                end
            end
    end
end

complete -c gladterm -f -a '(__gladterm_candidates)'
