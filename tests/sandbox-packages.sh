#!/bin/bash
# Install the Flatpak or the snap, use the host through it, upgrade it with a
# running shell and remove it. It installs into the account that runs it, so it
# only accepts a hosted runner.
set -euo pipefail
kind=${1:?Pass flatpak or snap}
old=$(realpath "${2:?Pass the package to upgrade from}")
new=$(realpath "${3:?Pass the package to test}")
if [[ ${RUNNER_ENVIRONMENT:-} != github-hosted ]]; then
    echo 'Run this on a hosted runner. It changes the installed programs and settings of your account.' >&2
    exit 1
fi
work=$(mktemp -d "$HOME/gladterm-test.XXXXXX")
version_of() { basename "$1" | sed 's/^gladterm-//; s/-linux-.*//'; }

fail() { echo "FAILED: $*" >&2; exit 1; }
until_true() {
    local what=$1
    shift
    for _ in {1..150}; do
        if "$@" >/dev/null 2>&1; then return; fi
        sleep 0.2
    done
    "$@" || true
    fail "$what"
}

id=com.gladterm.GladTerm
case $kind in
    flatpak)
        app=(flatpak run "$id")
        install() { flatpak install --user --noninteractive -y "$1"; }
        remove() { flatpak uninstall --user --noninteractive -y "$id"; }
        copies=$HOME/.var/app/$id/data/programs
        entry=$HOME/.local/share/flatpak/exports/share/applications/$id.desktop
        icon=$HOME/.local/share/flatpak/exports/share/icons/hicolor/scalable/apps/$id.svg
        export XDG_DATA_DIRS=$HOME/.local/share/flatpak/exports/share:/usr/local/share:/usr/share
        ;;
    snap)
        app=(/snap/bin/gladterm)
        install() { sudo snap install --classic --dangerous "$1"; }
        remove() { sudo snap remove gladterm; }
        copies=$HOME/.cache/gladterm/snap
        entry=/var/lib/snapd/desktop/applications/gladterm_gladterm.desktop
        icon=/snap/gladterm/current/meta/gui/icon.svg
        ;;
    *) exit 1 ;;
esac

# The user manager gives host programs their display, as after a desktop login.
# It outlives its first client, or it would restart after every command.
Xvfb :87 -screen 0 1280x960x24 -noreset >/dev/null 2>&1 &
display=$!
copy=
finish() {
    local code=$?
    if [[ $code != 0 && -n $copy ]]; then
        # Show the last state and leave no service to the test of the other format.
        import -window root "$RUNNER_TEMP/$kind-failed.png" || true
        "$copy/gladterm" cli --window "$pid" get-text | tail -n 30 || true
        "$copy/gladterm" list | cut -d' ' -f1 | xargs -rn1 "$copy/gladterm" close || true
        "$copy/gladterm" stop || true
    fi
    kill "$display"
}
trap finish EXIT
export DISPLAY=:87
systemctl --user set-environment DISPLAY=:87 XDG_SESSION_TYPE=x11 LP_NUM_THREADS=2 \
    GLADTERM_UPDATE_PORT=0 LANG=C.UTF-8 SHELL=/bin/bash
export XDG_SESSION_TYPE=x11 LP_NUM_THREADS=2 GLADTERM_UPDATE_PORT=0 LANG=C.UTF-8 SHELL=/bin/bash

# Programs that exist on this host only. The name of one is a supported agent.
for tool in gladterm-host-tool opencode; do
    printf '#!/bin/sh\necho "%s from the host"\n' "$tool" | sudo tee "/usr/local/bin/$tool" >/dev/null
    sudo chmod +x "/usr/local/bin/$tool"
done
mkdir -p "$HOME/.config/gladterm"
echo keep > "$HOME/.config/gladterm/kept-by-test.lua"

window() { # Start a window and set wid, pid and the CLI of the copy it runs from.
    local before
    before=$(xdotool search --onlyvisible --class gladterm 2>/dev/null || true)
    "${app[@]}" "$@" &
    until_true 'No window opened' sh -c \
        "xdotool search --onlyvisible --class gladterm | grep -vxF '${before:-none}'"
    wid=$(xdotool search --onlyvisible --class gladterm | grep -vxF "${before:-none}" | head -n1)
    pid=$(xdotool getwindowpid "$wid")
    copy=$(dirname "$(readlink "/proc/$pid/exe")")
    [[ $copy == "$copies"/* ]] || fail "The window runs from $copy"
    xdotool windowfocus "$wid"
}
text() { "$copy/gladterm" cli --window "$pid" get-text; }
shows() { text | grep -Fxq "$1"; }
type_line() { xdotool type --delay 25 "$1"; xdotool key Return; }
prompt() { text | grep -q '[^[:space:]]'; }
gone() { [[ ! -e /proc/$1 ]]; }

echo "== Install $(version_of "$old")"
install "$old"
desktop-file-validate "$entry"
test -s "$icon"
[[ $("${app[@]}" --version) == "GladTerm $(version_of "$old") ("*")" ]]
# A failure keeps its exit code through the launcher.
code=0
"${app[@]}" close 987654 2>/dev/null || code=$?
[[ $code != 0 ]] || fail 'The launcher hid a failure'
first_copy=$(ls "$copies")

echo '== Host shell, programs and files'
cat > "$work/probe" <<SH
{
    readlink /proc/self/ns/mnt /proc/self/ns/pid /proc/self/ns/user /proc/self/ns/net
    gladterm-host-tool
    sudo -n id -u
    tty
} > "$work/seen" 2>&1
env > "$work/env"
echo \$\$ > "$work/shell"
echo 'from the shell' >> "$work/note.txt"
cat /proc/self/attr/current > "$work/label" 2>/dev/null
touch "$work/done"
SH
echo 'first line' > "$work/note.txt"
cd "$work"
window open --cd "$work"
until_true 'No prompt appeared' prompt
type_line "n=157; . '$work/probe'"
until_true 'The shell did not run the probe' test -e "$work/done"
cat "$work/seen"
echo "Security label: $(tr -d '\0' < "$work/label")"
{
    readlink /proc/self/ns/mnt /proc/self/ns/pid /proc/self/ns/user /proc/self/ns/net
    echo 'gladterm-host-tool from the host'
    echo 0
} | cmp - <(head -n6 "$work/seen") || fail 'The shell does not run on the host'
grep -q '^/dev/pts/' "$work/seen" || fail 'The shell has no terminal of the host'
if grep -E '^(SNAP|FLATPAK|container=)' "$work/env"; then fail 'The shell thinks it is in a sandbox'; fi
if grep -E '^XDG_(RUNTIME_DIR|DATA_HOME|CONFIG_HOME|CACHE_HOME)=.*(snap|\.var/app)' "$work/env"; then
    fail 'The shell uses folders of the sandbox'
fi
grep -Fxq 'from the shell' "$work/note.txt"
shell=$(cat "$work/shell")
test "$(readlink "/proc/$shell/exe")" = "$(realpath /bin/bash)"
socket=$XDG_RUNTIME_DIR/gladterm-$EUID/control
test -S "$socket" || fail "No service at $socket"
session=$("$copy/gladterm" list | sed -n "s/ pid $shell .*//p")
test -n "$session"
echo "Groups: $(cat "/proc/$shell/cgroup")"
if grep -E 'flatpak|snap\.' "/proc/$shell/cgroup"; then fail 'The store owns the shell'; fi

echo '== Detach'
kill "$pid"
until_true 'The window stayed open' gone "$pid"
"$copy/gladterm" list | grep -Fx "$session pid $shell running detached"

echo "== Upgrade to $(version_of "$new") with the shell running"
install "$new"
[[ $("${app[@]}" --version) == "GladTerm $(version_of "$new") ("*")" ]]
"${app[@]}" list | grep -Fx "$session pid $shell running detached"
if [[ $kind == flatpak ]]; then flatpak ps; fi

echo '== Reattach'
window attach "$session"
[[ $copy != "$copies/$first_copy" ]] || fail 'The window still runs the old programs'
until_true 'The old output did not return' prompt
# shellcheck disable=SC2016 # The shell in the window expands this.
type_line 'echo $((n*7))'
until_true 'The shell variable was lost' shows 1099

close_all() {
    kill "$pid"
    until_true 'The window stayed open' gone "$pid"
    "$copy/gladterm" close "$session"
    "$copy/gladterm" stop
    until_true 'The shell did not end' gone "$shell"
}
close_all

echo '== Start the new service, edit a host file and find an agent on the host'
unlink "$work/done"
window open --cd "$work"
until_true 'No prompt appeared' prompt
type_line ". '$work/probe'"
until_true 'The shell did not run the probe' test -e "$work/done"
shell=$(cat "$work/shell")
session=$("$copy/gladterm" list | sed -n "s/ pid $shell .*//p")
test -n "$session"
"$copy/gladterm" agent installed --json | tee "$work/agents"
grep -q '"opencode"' "$work/agents" || fail 'The agent on the host PATH is missing'
"$copy/gladterm" file open "$work/note.txt" --keep
until_true 'The editor did not change the file' \
    "$copy/gladterm" editor replace 'first line' 'edited line' --file "$work/note.txt"
"$copy/gladterm" editor save "$work/note.txt"
printf 'edited line\nfrom the shell\nfrom the shell\n' | cmp - "$work/note.txt"
import -window root "$RUNNER_TEMP/$kind.png"

echo '== Remove with the shell running'
remove
test ! -e "$entry"
test ! -e "$icon"
kill -0 "$shell" || fail 'Removal ended a running shell'
kill -0 "$pid" || fail 'Removal ended a running window'
close_all
grep -qx keep "$HOME/.config/gladterm/kept-by-test.lua"
unlink "$HOME/.config/gladterm/kept-by-test.lua"
echo "$kind: installation, host access, upgrade with a running shell and removal passed."
