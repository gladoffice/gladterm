# Run from the checkout with fish --no-config tests/completion-fish.fish.
set -gx PATH "$PWD/target/release" /usr/bin /bin
test -x "$PWD/target/release/gladterm"; or exit 1
source shell/gladterm.fish

function check
    set -l found (complete -C "$argv[1]" | string replace -r '\t.*' '')
    if not contains -- "$argv[2]" $found
        printf 'Tab after "%s" expected "%s", got "%s"\n' $argv[1] $argv[2] "$found" >&2
        exit 1
    end
end

check 'gladterm term' terminal
check 'gladterm terminal li' list
check 'gladterm terminal list --js' --json
check 'gladterm skill --install co' codex
check 'gladterm commands --mar' --markdown
check 'gladterm --socket other list --de' --details
check 'gladterm open --no-p' --no-plugins
check 'gladterm run opencode --acp --res' --resume
check 'gladterm cli --window 42 split-pane --ri' --right
check 'gladterm cli perform pane.ba' pane.balance
check 'gladterm wait 5 --until re' ready
check 'gladterm file open examples/win' examples/window.lua
if complete -C 'gladterm tab new -- app --js' | string match -q -- '--json*'
    exit 1
end
