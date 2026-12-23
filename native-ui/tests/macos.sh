#!/bin/bash
# Use the desktop on macOS with a private home and service. Real key presses
# go through the system, which needs the Accessibility permission. Keep the
# pictures in the directory given as the first argument. The second one can
# name a packaged application instead of this build.
set -euo pipefail
out=$(mkdir -p "$1" && cd "$1" && pwd)
app=${2:+$(cd "$2" && pwd)}
cd "$(dirname "$0")/../.."
launcher=${app:-$PWD}${app:+/Contents/MacOS}/gladterm
work=$(mktemp -d /private/tmp/gt.XXXXXX)
mkdir -p "$work/home" "$work/run" "$work/project/src"
printf 'fn main() {\n    println!("Grüße, 你好, 🎉 \xee\x82\xb0 \xef\x84\x93 ✓ │├─┤█");\n}\n' > "$work/project/src/main.rs"
printf '# Project\n\n- One\n- Two\n' > "$work/project/README.md"
printf 'PROMPT="%%1~ %%# "\n' > "$work/home/.zshrc"
gt=(env -i HOME="$work/home" XDG_RUNTIME_DIR="$work/run" PATH=/usr/bin:/bin:/usr/sbin:/sbin
    SHELL=/bin/zsh LANG=en_US.UTF-8 GLADTERM_GPU=1 "$launcher")

finish() {
    status=$?
    screencapture -x "$out/last.png" || true
    cp "$work/desktop.log" "$out/" || true
    for id in $("${gt[@]}" list 2>/dev/null | cut -d' ' -f1); do "${gt[@]}" close "$id"; done
    "${gt[@]}" stop 2>/dev/null || true
    rm -rf "$work"
    exit "$status"
}
trap finish EXIT

wait_for() {
    for _ in {1..600}; do
        if "$@"; then return; fi
        sleep 0.05
    done
    echo "::error::Timed out: $*"
    cat "$work/desktop.log"
    return 1
}
shows() { "${gt[@]}" cli get-text 2>/dev/null | grep -qF -- "$1"; }
panes() { [[ $("${gt[@]}" cli list 2>/dev/null | wc -l) -eq $1 ]]; }
keys() { osascript -e "tell application \"System Events\" to $1"; }
picture() { sleep 1; screencapture -x "$out/$1.png"; }

now() { perl -MTime::HiRes=time -e 'printf "%d", time * 1000'; }
start() {
    began=$(now)
    (cd "$work/project" && exec "${gt[@]}" open) > "$work/desktop.log" 2>&1 &
    desktop=$!
    wait_for grep -q '^GPU' "$work/desktop.log"
    echo "$1: $(($(now) - began)) ms to the first frame" | tee -a "$out/times.txt"
}
stop() {
    kill "$desktop"
    wait "$desktop" || true
}

# The service is already running, so the first start measures the shaders too.
"${gt[@]}" open --detach
start 'First start'
stop
start 'Second start'
wait_for shows 'project %'
rows=$("${gt[@]}" cli list | wc -l)

# Control reaches the program and Command belongs to the desktop.
keys 'keystroke "cat src/main.rs; echo a$((20+22))b; sleep 60"'
keys 'key code 36'
wait_for shows a42b
keys 'keystroke "c" using control down'
keys 'keystroke "echo after$?"'
keys 'key code 36'
wait_for shows after130
picture terminal
if grep -q 'Cannot load' "$work/desktop.log"; then
    echo '::error::The desktop could not load a resource'
    exit 1
fi
keys 'keystroke "t" using command down'
wait_for panes "$((rows + 1))"
"${gt[@]}" cli perform view.files
picture files
"${gt[@]}" cli perform view.git
"${gt[@]}" cli perform commands.open
picture palette
keys 'key code 53'
keys 'keystroke "," using command down'
picture settings
cat "$work/desktop.log"
stop

# Start as the Finder does, without a locale or a terminal.
if [[ $app ]]; then
    : > "$work/desktop.log"
    open -n --env HOME="$work/home" --env XDG_RUNTIME_DIR="$work/run" --env GLADTERM_GPU=1 \
        --stdout "$work/desktop.log" --stderr "$work/desktop.log" "$app"
    wait_for grep -q '^GPU' "$work/desktop.log"
    picture finder
    keys 'keystroke "q" using command down'
    picture quit
    # Only this window writes to the log.
    kill $(lsof -t "$work/desktop.log") 2>/dev/null || true
fi
