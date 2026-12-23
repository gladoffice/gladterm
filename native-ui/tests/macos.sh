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
shows() { grep -qF -- "$1" < <("${gt[@]}" cli get-text 2>/dev/null); }
panes() { [[ $("${gt[@]}" cli list 2>/dev/null | wc -l) -eq $1 ]]; }
keys() { osascript -e "tell application \"System Events\" to $1"; }
press() { keys "key code $1${2:+ using $2 down}"; }
gone() { ! kill -0 "$1" 2>/dev/null; }
# Ask as the Dock does. A reason makes it the request of a logout.
quit() {
    perl -e 'alarm 20; exec @ARGV' osascript -l JavaScript - "$@" <<'JS'
ObjC.import("AppKit");
function run([pid, reason]) {
    if (!reason)
        return $.NSRunningApplication.runningApplicationWithProcessIdentifier(+pid).terminate;
    const code = (text) => [...text].reduce((sum, c) => sum * 256 + c.charCodeAt(0), 0);
    const target = $.NSAppleEventDescriptor.descriptorWithProcessIdentifier(+pid);
    const event = $.NSAppleEventDescriptor
        .appleEventWithEventClassEventIDTargetDescriptorReturnIDTransactionID(
            code("aevt"), code("quit"), target, -1, 0);
    event.setAttributeDescriptorForKeyword(
        $.NSAppleEventDescriptor.descriptorWithEnumCode(code(reason)), code("why?"));
    const error = Ref();
    event.sendEventWithOptionsTimeoutError(1, 10, error);
    return error[0] ? error[0].localizedDescription : true;
}
JS
}
picture() { sleep 1; screencapture -x "$out/$1.png"; }

now() { perl -MTime::HiRes=time -e 'printf "%d", time * 1000'; }
start() {
    began=$(now)
    (cd "$work/${2:-project}" && exec "${gt[@]}" open) > "$work/desktop.log" 2>&1 &
    desktop=$!
    wait_for grep -q '^GPU' "$work/desktop.log"
    echo "$1: $(($(now) - began)) ms to the first frame" | tee -a "$out/times.txt"
}
used() { ps -o time= -p "$desktop" | awk -F: '{ print $1 * 60 + $2 }'; }
# Processor time of ten seconds while a program creates files in a folder.
measure() {
    before=$(used)
    perl -e '
        my $end = time + 10;
        for (my $i = 0; time < $end; $i++) {
            if ($ARGV[0]) { my $f = "$ARGV[0]/" . $i % 50; open F, ">", $f; print F $i; close F; unlink $f if $i % 2 }
            select undef, undef, undef, 0.002;
        }' "$2"
    echo "$1: $(echo "$(used) - $before" | bc) s of processor time in 10 s" | tee -a "$out/times.txt"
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
# Command never reaches the program, neither as a key nor as its plain form.
keys 'keystroke "echo x$((20+3))yz"'
press 123 command
keys 'keystroke "w"'
press 36 command
sleep 1
if shows x23yz; then echo '::error::Cmd+Enter ran the line'; exit 1; fi
press 36
wait_for shows x23yzw
printf 'echo pasted$((40+2))' | pbcopy
keys 'keystroke "v" using command down'
press 36
wait_for shows pasted42
keys 'keystroke "t" using command down'
wait_for panes "$((rows + 1))"
wait_for shows 'project %'
if shows pasted42; then echo '::error::The new tab is not active'; exit 1; fi
press 48 control
wait_for shows pasted42
press 48 control
"${gt[@]}" cli perform view.files
picture files
"${gt[@]}" cli perform view.git
# The search window opens on top and gives the keyboard back.
"${gt[@]}" cli perform commands.open
picture palette
press 48 control
picture help
press 53
sleep 1
keys 'keystroke "," using command down'
picture settings
press 53

# A quit from outside must ask about an unsaved document.
keys 'keystroke "k" using {command down, shift down}'
sleep 1
keys 'keystroke "unsaved words"'
quit "$desktop"
sleep 2
picture unsaved
if gone "$desktop"; then echo '::error::Quitting lost an unsaved document'; exit 1; fi
press 53
sleep 1
quit "$desktop" logo
sleep 2
picture logout
if gone "$desktop"; then echo '::error::A logout lost an unsaved document'; exit 1; fi
press 53
sleep 1
quit "$desktop"
sleep 1
press 123 # Discard
press 36
sleep 2
picture discarded
press 36 # Keep the sessions.
wait_for gone "$desktop"
cat "$work/desktop.log"

# A logout does not ask when nothing would be lost.
start 'Third start' home
"${gt[@]}" cli perform view.files
mkdir -p "$work/home/Library/noise" "$work/home/noise"
sleep 3
picture home
measure 'Files on the home folder, idle' ''
measure 'Files on the home folder, writes in Library' "$work/home/Library/noise"
measure 'Files on the home folder, writes in another folder' "$work/home/noise"
quit "$desktop" logo
wait_for gone "$desktop"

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
