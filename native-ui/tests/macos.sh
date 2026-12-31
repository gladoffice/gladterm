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
printf 'PROMPT="%%1~ %%# "\nPATH="$HOME/bin:$PATH"\n' > "$work/home/.zshrc"
# Only for the ears of whoever sits at this Mac.
mkdir -p "$work/home/.config/gladterm"
echo '{"notification_sound":"off"}' > "$work/home/.config/gladterm/settings.json"
# Stands in for an agent, so that its tab has a Chat view.
mkdir "$work/home/bin"
printf '#!/bin/sh\necho sample agent\nwhile read -r line; do echo "read $line"; done\n' > "$work/home/bin/claude"
chmod +x "$work/home/bin/claude"
gt=(env -i HOME="$work/home" XDG_RUNTIME_DIR="$work/run" PATH=/usr/bin:/bin:/usr/sbin:/sbin
    SHELL=/bin/zsh LANG=en_US.UTF-8 GLADTERM_GPU=1 "$launcher")

# One run on a Mac takes long, so go on after a failure to find others too.
failures=0
# A command that hangs must not stop the test for longer.
limited() { perl -e 'alarm 20; exec @ARGV' "$@"; }
fail() {
    echo "::error::$*"
    limited "${gt[@]}" cli get-text || true
    limited screencapture -x "$out/failure-$((failures + 1)).png" || true
    if ((++failures == 5)); then exit 1; fi
}
# Pictures to look at: a full window in dark, light and Chinese. They compare
# nothing, so nothing here can fail the test. They come at the end, also after a
# failure, because one run on a Mac takes long.
sample=$work/aurora
samples() {
    mkdir -p "$sample/src" "$work/home/.config/gladterm" || return
    cat > "$sample/src/main.rs" <<'RS'
//! Print a small forecast for the northern lights.
use std::{collections::BTreeMap, env};

#[derive(Debug, Clone, Copy, PartialEq)]
enum Sky {
    Clear,
    Cloudy { cover: u8 },
}

/// The chance to see an aurora, from 0 to 100.
fn chance(activity: f32, sky: Sky) -> u8 {
    let visible = match sky {
        Sky::Clear => 1.0,
        Sky::Cloudy { cover } => 1.0 - f32::from(cover) / 100.0,
    };
    (activity / 9.0 * visible * 100.0).round() as u8
}

fn main() {
    let night = env::args().nth(1).unwrap_or_else(|| "tonight".into());
    let places = BTreeMap::from([
        ("Tromsø", Sky::Clear),
        ("Reykjavík", Sky::Cloudy { cover: 40 }),
        ("漠河", Sky::Cloudy { cover: 10 }),
    ]);
    for (place, sky) in places {
        println!("{place:<12} {night}: {}%", chance(5.3, sky));
    }
}
RS
    printf '[package]\nname = "aurora"\nversion = "0.1.0"\nedition = "2024"\n' > "$sample/Cargo.toml"
    printf '# Aurora\n\nA small forecast for the northern lights.\n' > "$sample/README.md"
    printf '/target\n' > "$sample/.gitignore"
    # shellcheck disable=SC2016 # The shell in the terminal expands these.
    printf '%s\n' 'git --no-pager log --oneline --graph --decorate --color; git -c color.status=always status --short' \
        'printf "\n\033[1;32m   Compiling\033[0m aurora v0.1.0\n\033[1;33mwarning\033[0m: unused variable\n"' \
        'printf "\033[1;34m  --> \033[0msrc/main.rs:19:9\n\ntest clear_sky ... \033[32mok\033[0m\ntest clouds ... \033[31mFAILED\033[0m\n\n"' \
        'for i in 0 1 2 3 4 5 6 7; do printf "\033[4${i}m    "; done; printf "\033[0m\n"' \
        'for i in 0 1 2 3 4 5 6 7; do printf "\033[10${i}m    "; done; printf "\033[0m\n"' \
        'exec /bin/zsh' > "$work/paint"
    (
        cd "$sample" || return
        commit() { git -c user.name=Sample -c user.email=sample@example.com commit -qm "$1"; }
        git init -q -b main . && git add .gitignore Cargo.toml && commit 'Start the project' &&
            git add src && commit 'Estimate the chance of an aurora' &&
            git add README.md && commit 'Describe the forecast' &&
            printf '\nRun `cargo run -- tomorrow` for the next night.\n' >> README.md
        printf 'Ideas\n' > NOTES.md
    )
}
view() {
    printf '%s\n' "$2" > "$work/home/.config/gladterm/settings.json"
    : > "$work/desktop.log"
    (cd "$sample" && exec "${gt[@]}" open) > "$work/desktop.log" 2>&1 &
    desktop=$!
    sleep 6
    "${gt[@]}" cli perform window.maximize
    sleep 2
    "${gt[@]}" cli split-pane --right --cwd "$sample" -- /bin/sh "$work/paint"
    "${gt[@]}" cli perform view.files
    "${gt[@]}" cli perform view.git
    sleep 2
    "${gt[@]}" cli perform file.search
    sleep 2
    keys 'keystroke "main.rs"'
    sleep 3
    press 36
    sleep 2
    press 53 # Close Search.
    sleep 1
    picture "$1"
    kill "$desktop"
    wait "$desktop"
}
looks() {
    samples
    view look-dark '{"notification_sound":"off"}'
    view look-light '{"notification_sound":"off","appearance":"light"}'
    view look-chinese '{"notification_sound":"off","language":"zh-CN"}'
}
finish() {
    status=$?
    if ((failures)); then status=1; fi
    screencapture -x "$out/last.png" || true
    cp "$work/desktop.log" "$out/" || true
    if [[ ${desktop:-} ]]; then kill "$desktop" 2>/dev/null || true; fi
    kill ${freezer:-} 2>/dev/null || true
    looks || true
    for id in $("${gt[@]}" list 2>/dev/null | cut -d' ' -f1); do "${gt[@]}" close "$id"; done
    "${gt[@]}" stop 2>/dev/null || true
    if [[ -e $work/state.dmg ]]; then hdiutil detach -quiet -force "$work/disk" || true; fi
    rm -rf "$work"
    exit "$status"
}
trap finish EXIT

wait_for() {
    local end=$((SECONDS + 60))
    while ((SECONDS < end)); do
        if "$@"; then return; fi
        sleep 0.05
    done
    cat "$work/desktop.log"
    fail "Timed out: $*"
}
shows() { grep -qF -- "$1" < <(limited "${gt[@]}" cli get-text 2>/dev/null); }
hides() { ! shows "$1"; }
copied() { [[ $(pbpaste) == "$1" ]]; }
panes() { [[ $("${gt[@]}" cli list 2>/dev/null | wc -l) -eq $1 ]]; }
keys() { limited osascript -e "tell application \"System Events\" to $1"; }
# The second argument is one key to hold, or a list in braces.
press() {
    local held=${2:-}
    [[ $held == *' '* ]] || held=${held:+$held down}
    keys "key code $1${held:+ using $held}"
}
# The default is to ask. Enter keeps the session.
close_tab() {
    keys 'keystroke "w" using command down'
    sleep 1
    press 36
}
windows() {
    local count
    count=$(osascript -e "tell application \"System Events\" to count windows of \
        (first process whose unix id is $desktop)") && [[ $count == "$1" ]]
}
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
# Click a button by its label, click a point, or drag between two points. Print
# where a button is instead with "find".
mouse() {
    perl -e 'alarm 60; exec @ARGV' osascript -l JavaScript - "$desktop" "$@" <<'JS'
ObjC.import("Cocoa");
function run([pid, kind, ...args]) {
    const send = (type, [x, y]) => {
        $.CGEventPost($.kCGHIDEventTap,
            $.CGEventCreateMouseEvent(null, type, $.CGPointMake(x, y), $.kCGMouseButtonLeft));
        delay(0.05);
    };
    const click = (at) => [$.kCGEventMouseMoved, $.kCGEventLeftMouseDown, $.kCGEventLeftMouseUp]
        .forEach((type) => send(type, at));
    const button = (label) => {
        const seen = [];
        for (let i = 0; i < 20; i++) {
            const program = Application("System Events").processes.whose({ unixId: +pid })[0];
            for (const item of program.windows[0].entireContents()) {
                try {
                    const names = [item.description(), item.title()];
                    if (names.includes(label)) {
                        const [x, y] = item.position(), [w, h] = item.size();
                        return [x + w / 2, y + h / 2];
                    }
                    seen.push(names.join("/"));
                } catch (error) {}
            }
            delay(0.5);
        }
        throw new Error(`No button "${label}" among ${[...new Set(seen)].join(", ")}`);
    };
    let [x, y, endX, endY] = args.map(Number);
    if (kind === "find") return button(args[0]).map(Math.round).join(" ");
    if (kind === "button") return click(button(args[0]));
    if (kind === "point") return click([x, y]);
    // The place of the window depends on the size of the screen.
    const [left, top] = kind === "drag" ? [0, 0] : Application("System Events")
        .processes.whose({ unixId: +pid })[0].windows[0].position();
    [x, y] = [left + x, top + y];
    if (kind === "inside") return click([x, y]);
    [endX, endY] = [left + endX, top + endY];
    send($.kCGEventMouseMoved, [x, y]);
    send($.kCGEventLeftMouseDown, [x, y]);
    for (let i = 1; i <= 8; i++)
        send($.kCGEventLeftMouseDragged, [x + (endX - x) * i / 8, y + (endY - y) * i / 8]);
    send($.kCGEventLeftMouseUp, [endX, endY]);
}
JS
}
# Count the red pixels around the middle of the picture that is being edited.
red() {
    screencapture -x -R "$((middle - 90)),$((center - 70)),180,140" "$work/area.png"
    sips -s format bmp "$work/area.png" --out "$work/area.bmp" > /dev/null
    perl -e '
        binmode STDIN; local $/; my $file = <STDIN>;
        my ($start, $width, $height, $bits) = unpack "x10 V x4 l< l< x2 v", $file;
        my ($step, $red) = ($bits / 8, 0);
        my $row = int(($width * $step + 3) / 4) * 4;
        for my $y (0 .. abs($height) - 1) {
            for my $x (0 .. $width - 1) {
                my ($b, $g, $r) = unpack "x" . ($start + $y * $row + $x * $step) . " C3", $file;
                $red++ if $r > 200 && $g < 120 && $b < 120;
            }
        }
        print $red;' < "$work/area.bmp"
}
drawn() { [[ $(red) -gt ${1:-100} ]]; }
empty() { [[ $(red) -eq 0 ]]; }
picture() { sleep 1; screencapture -x "$out/$1.png"; }

now() { perl -MTime::HiRes=time -e 'printf "%d", time * 1000'; }
# A window of the command `open` never saves its layout. An empty third argument
# starts GladTerm as its icon does, which restores the layout and saves it.
start() {
    began=$(now)
    # shellcheck disable=SC2086 # An empty command leaves no argument.
    (cd "$work/${2:-project}" && exec "${gt[@]}" ${3-open}) > "$work/desktop.log" 2>&1 &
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
    fail 'The desktop could not load a resource'
fi
# Command never reaches the program, neither as a key nor as its plain form.
keys 'keystroke "echo x$((20+3))yz"'
press 126 command
keys 'keystroke "w"'
press 36 command
sleep 1
if shows x23yz; then fail 'Cmd+Enter ran the line'; fi
press 36
wait_for shows x23yzw
printf 'echo pasted$((40+2))' | pbcopy
keys 'keystroke "v" using command down'
press 36
wait_for shows pasted42
keys 'keystroke "t" using command down'
wait_for panes "$((rows + 1))"
wait_for shows 'project %'
if shows pasted42; then fail 'The new tab is not active'; fi
press 48 control
wait_for shows pasted42
press 48 control
wait_for hides pasted42
# The same by number and with brackets.
keys 'keystroke "1" using command down'
wait_for shows pasted42
keys 'keystroke "[" using {command down, shift down}'
wait_for hides pasted42
keys 'keystroke "]" using {command down, shift down}'
wait_for shows pasted42
keys 'keystroke "2" using command down'
wait_for hides pasted42
# Option and Command move in the line of the shell.
keys 'keystroke "one two"'
press 123 option
keys 'keystroke "$((50+1))"'
press 123 command
keys 'keystroke "echo "'
press 124 command
keys 'keystroke "end"'
press 36
wait_for shows 'one 51twoend'
keys 'keystroke "echo never"'
press 51 command
keys 'keystroke "echo clear$((60+1))"'
press 36
wait_for shows clear61
if shows never; then fail 'Cmd+Backspace kept the line'; fi
# Command and L switches an agent between its terminal and Chat.
keys 'keystroke "claude"'
press 36
wait_for shows 'sample agent'
sleep 2
keys 'keystroke "l" using command down'
sleep 1
keys 'keystroke "words for Chat"'
sleep 1
picture chat
if shows 'words for Chat'; then fail 'Cmd+L did not open Chat'; fi
press 51 command
keys 'keystroke "l" using command down'
sleep 1
keys 'keystroke "for the agent"'
press 36
wait_for shows 'read for the agent'
keys 'keystroke "c" using control down'
sleep 1
count=$("${gt[@]}" cli list | wc -l)
keys 'keystroke "d" using command down'
wait_for panes "$((count + 1))"
picture split
keys 'keystroke "[" using command down'
sleep 1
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
count=$("${gt[@]}" cli list | wc -l)
keys 'keystroke "one two one"'
press 123 option
press 123 option
keys 'keystroke "x "'
press 124 command
press 51 option
copy_all() {
    keys 'keystroke "a" using command down'
    keys 'keystroke "c" using command down'
}
copy_all
wait_for copied 'one x two '
press 126 command
keys 'keystroke "f" using {command down, option down}'
sleep 1
keys 'keystroke "one"'
press 48
keys 'keystroke "three"'
sleep 1
picture replace
press 36 '{command down, option down}'
sleep 1
press 53
sleep 1
copy_all
wait_for copied 'three x two '
keys 'keystroke "d" using command down'
sleep 1
if ! panes "$count"; then fail 'Cmd+D in Editor split a terminal'; fi
keys 'keystroke "unsaved words"'
quit "$desktop"
sleep 2
picture unsaved
if gone "$desktop"; then fail 'Quitting lost an unsaved document'; fi
press 53
sleep 1
quit "$desktop" logo
sleep 2
picture logout
if gone "$desktop"; then fail 'A logout lost an unsaved document'; fi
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
wait_for shows '~ %'
wait_for windows 1
keys 'keystroke "n" using command down'
wait_for windows 2
sleep 2
close_tab
wait_for windows 1
# The command line finds the window and the process at the other end.
"${gt[@]}" window list
"${gt[@]}" terminal list
# Only the last window stays open without a tab. Drag a tab to the target for a
# new window, behind the tabs and the New tab button.
keys 'keystroke "t" using command down'
sleep 2
mouse move 324 30 536 30
sleep 2
picture windows
if windows 2; then
    close_tab
    wait_for windows 1
else
    echo '::warning::Dragging a tab did not open a second window'
    close_tab
fi
sleep 1
close_tab
sleep 2
picture start
if ! windows 1; then fail 'The last window closed with its tab'; fi
keys 'keystroke "t" using command down'
wait_for shows ' %' # Without a terminal to follow, it starts in the folder of the service.
"${gt[@]}" cli perform view.files
mkdir -p "$work/home/Library/noise"
sleep 3
picture home
measure 'Files on the home folder, idle' ''
measure 'Files on the home folder, writes in Library' "$work/home/Library/noise"
quit "$desktop" logo
wait_for gone "$desktop"

# Edit a picture with the keys of a Mac.
mkdir "$work/pictures"
perl -e '
    my ($w, $h) = (400, 300);
    print "BM", pack("V v2 V", 54 + $w * $h * 3, 0, 0, 54),
        pack("V l< l< v2 V6", 40, $w, $h, 1, 24, 0, 0, 0, 0, 0, 0), pack("C3", 60, 110, 20) x ($w * $h);
' > "$work/pictures/a.bmp"
cp "$work/pictures/a.bmp" "$work/original.bmp"
start 'Fourth start' pictures
"${gt[@]}" cli perform view.files
sleep 2
mouse inside 68 178 # The only file
sleep 2
# Duplicate has the key that splits a terminal elsewhere.
keys 'keystroke "d" using command down'
copy_made() { [[ -e "$work/pictures/a copy.bmp" ]]; }
wait_for copy_made
rm -f "$work/pictures/a copy.bmp"
sleep 2
mouse inside 68 178
sleep 2
read -r right bottom < <(mouse find 'Fit to pane')
picture image
mouse button 'Edit picture'
read -r left top < <(mouse find Select)
middle=$(((left + right) / 2)) center=$(((top + bottom) / 2))
mouse button Rectangle
mouse drag "$((middle - 60))" "$((center - 40))" "$((middle + 60))" "$((center + 40))"
wait_for drawn
keys 'keystroke "z" using command down'
wait_for empty
keys 'keystroke "z" using {command down, shift down}'
wait_for drawn
mouse button Select
for key in 51 117; do # Backspace and Delete
    mouse point "$((middle - 60))" "$((center - 15))"
    press "$key"
    wait_for empty
    keys 'keystroke "z" using command down'
    wait_for drawn
done
outline=$(red)
mouse button Text
mouse point "$((middle - 40))" "$((center - 15))"
printf '中文注释' | LC_ALL=en_US.UTF-8 pbcopy
keys 'keystroke "v" using command down'
sleep 1
press 53 # Finish the text.
wait_for drawn "$((outline + 15))"
picture drawing
cmp "$work/pictures/a.bmp" "$work/original.bmp"
keys 'keystroke "s" using command down'
changed() { ! cmp -s "$work/pictures/a.bmp" "$work/original.bmp"; }
wait_for changed
picture saved
quit "$desktop"
sleep 1
press 36 # Keep the sessions.
wait_for gone "$desktop"

# The next windows keep their layout on a small disk.
usual=("${gt[@]}")
gt=(env -i XDG_STATE_HOME="$work/disk" "${usual[@]:2}")
mkdir "$work/disk"
hdiutil create -quiet -size 40m -fs HFS+J -volname state "$work/state.dmg"
hdiutil attach -quiet -nobrowse -mountpoint "$work/disk" "$work/state.dmg"
layout=$work/disk/gladterm/last-window.json

# A program that uses the pixel mouse and sends notifications. It writes what
# the test puts into a pipe and keeps everything that it receives.
mkfifo "$work/home/commands"
cat > "$work/home/bin/program" <<'PL'
#!/usr/bin/perl
use strict; use warnings;
system "stty raw -echo";
$| = 1;
open my $commands, "+<", "$ENV{HOME}/commands" or die $!;
open my $received, ">", "$ENV{HOME}/received" or die $!;
while (1) {
    my $ready = "";
    vec($ready, fileno $_, 1) = 1 for *STDIN, $commands;
    select $ready, undef, undef, undef;
    if (vec $ready, fileno STDIN, 1) {
        sysread STDIN, my $data, 65536 or last;
        syswrite $received, $data;
    }
    if (vec $ready, fileno $commands, 1) {
        sysread $commands, my $data, 65536;
        last if $data eq "end";
        syswrite STDOUT, $data;
    }
}
system "stty sane";
PL
chmod +x "$work/home/bin/program"
received=$work/home/received
# Opened for both ways, so that a missing reader cannot block the test.
send() { printf "$1" 1<> "$work/home/commands"; }
got() { grep -qF -- "$1" "$received"; }
clicks() { [[ $(LC_ALL=C grep -o '<0;[0-9]*;[0-9]*m' "$received" | wc -l) -eq $1 ]]; }
start 'Fifth start' project ''
wait_for shows 'project %'
keys 'keystroke "program"'
press 36
wait_for test -e "$received"
send '\033]99;i=q:p=?;\033\\'
wait_for got 'i=q:p=?;a='
# The same places as cells and as pixels. Their distances are checked below.
places=('400 300' '402 300' '404 303' '250 450')
clicked=0
for mode in 1006 1016; do
    send "\\033[?1000h\\033[?${mode}h"
    sleep 1
    for place in "${places[@]}"; do
        mouse inside $place
        wait_for clicks "$((++clicked))"
    done
done
perl -0777 -ne '
    my @at;
    while (/\e\[<0;(\d+);(\d+)M\e\[<0;(\d+);(\d+)m/g) {
        die "Released elsewhere\n" if $1 != $3 || $2 != $4;
        push @at, [$1, $2];
    }
    print "Mouse: ", join(" ", map "$_->[0],$_->[1]", @at), "\n";
    die "Expected 8 clicks\n" if @at != 8;
    for (0 .. 3) {
        my ($cell, $pixel) = @at[$_, $_ + 4];
        die "Pixel and cell differ\n" if int(($pixel->[0] - 1) / 9) + 1 != $cell->[0]
            || int(($pixel->[1] - 1) / 19) + 1 != $cell->[1];
    }
    # The window draws cells of 8 by 18 points. Pixels are whole numbers.
    for ([1, 2, 0], [2, 4, 3], [3, -150, 150]) {
        my ($i, $x, $y) = @$_;
        die "Wrong distance to click $i\n" if abs($at[4 + $i][0] - $at[4][0] - $x * 9 / 8) >= 1
            || abs($at[4 + $i][1] - $at[4][1] - $y * 19 / 18) >= 1;
    }
' "$received" | tee -a "$out/times.txt" || fail 'The pixel mouse reports other places than the cells'
send '\033[?1000l\033[?1016l'
# A critical notification stays in the list while its terminal is in front.
listed() { list=$("${gt[@]}" notification list) && [[ $list == *"$1"* ]]; }
unlisted() { list=$("${gt[@]}" notification list) && [[ $list != *"$1"* ]]; }
send '\033]99;i=1:d=0:c=1:u=2;Mac test\033\\\033]99;i=1:p=body;two of 40\033\\'
wait_for listed 'Mac test'
wait_for listed 'two of 40'
picture notification
send '\033]99;i=1:c=1:u=2;Newer\033\\'
wait_for listed Newer
unlisted 'Mac test' || fail 'The newer notification did not replace the older one'
if got 'i=1:p=close;'; then fail 'The program learned of an end too early'; fi
"${gt[@]}" notification clear
wait_for got 'i=1:p=close;'
send '\033]99;i=2:u=2;Taken back\033\\'
wait_for listed 'Taken back'
send '\033]99;i=2:p=close;\033\\'
wait_for unlisted 'Taken back'
send end

# A logout ends while the disk with the layout is full or never answers. The
# runner cannot log out, so the window gets the request of a logout.
# The window waits two seconds for the disk. The rest is for a slow runner. The
# system keeps a process that exits until its last call to the disk returns.
exiting() { [[ $(ps -o stat= -p "$desktop") =~ ^$|[EZ] ]]; }
log_out() {
    began=$(now)
    quit "$desktop" logo
    wait_for exiting
    took=$(($(now) - began))
    echo "Logout, $1: $took ms" | tee -a "$out/times.txt"
    if ((took > 10000)); then fail "The logout took too long: $1"; fi
}
ended() {
    wait_for gone "$desktop"
    if gone "$desktop"; then wait "$desktop" || fail "The desktop ended with $?"; fi
}
keys 'keystroke "echo kept$((40+2))"'
press 36
wait_for shows kept42
log_out 'disk with space'
ended
wait_for test -s "$layout"
[[ -s $layout ]] || find "$work/disk" "$work/home/.local/state" -ls
cp "$layout" "$work/layout.json"
start 'Sixth start' project ''
wait_for shows kept42
keys 'keystroke "t" using command down'
wait_for hides kept42
wait_for shows 'project %'
filled=0
for size in 1048576 4096; do
    while dd if=/dev/zero of="$work/disk/fill$((++filled))" bs="$size" count=1 2> /dev/null; do :; done
done
df -k "$work/disk"
keys 'keystroke "echo full$((40+2))"'
press 36
wait_for shows full42
log_out 'full disk'
ended
cat "$work/desktop.log"
grep -q 'Cannot save the window layout' "$work/desktop.log" || fail 'The disk was not full'
cmp "$layout" "$work/layout.json" || fail 'A full disk damaged the layout'

rm "$work/disk"/fill*
start 'Seventh start' project ''
wait_for shows kept42
# Only the window needs the disk from here on.
gt=("${usual[@]}")
# Say how long a step takes while the disk hangs. After a slow one, show what the
# window does and which processes wait in the system.
in_time() {
    local from took
    from=$(now)
    "$@" || true
    took=$(($(now) - from))
    echo "While the disk hangs, $*: $took ms" | tee -a "$out/times.txt"
    if ((took > 10000)); then
        ps -axo pid,stat,wchan,command | awk '$2 ~ /U/' || true
        limited sample "$desktop" 2 -file "$out/waits-$((failures + 1)).txt" || true
        fail "Waited too long: $*"
    fi
}
# Every change on the disk waits until this program ends. The test ends it.
perl -e '
    $| = 1;
    open my $file, "<", shift or die $!;
    fcntl $file, 53, 0 or die "F_FREEZE_FS: $!"; # Not in the Fcntl module.
    print "frozen\n";
    sleep 900;' "$layout" > "$work/frozen" &
freezer=$!
wait_for grep -q frozen "$work/frozen"
touch "$work/disk/probe" &
probe=$!
sleep 1
if gone "$probe"; then fail 'The disk still answers'; fi
in_time keys 'keystroke "echo waits$((40+2))"'
in_time press 36
in_time wait_for shows waits42
log_out 'disk that hangs'
grep -q 'Cannot save the window layout' "$work/desktop.log" || fail 'The disk did not hang'
if gone "$probe"; then fail 'The disk answered before the logout ended'; fi
picture hanging
kill "$freezer"
ended
wait "$probe" || true
cat "$work/desktop.log"
perl -MJSON::PP -e '
    open my $file, "<", shift or die $!;
    die "No tabs\n" if !@{decode_json(join "", <$file>)->{tabs}};' "$layout" || fail 'A disk that hangs damaged the layout'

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
