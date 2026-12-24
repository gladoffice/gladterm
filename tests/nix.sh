#!/bin/bash
# Run under a private X display with Nix flakes enabled.
set -euo pipefail
flake=${1:-.}
work=$(mktemp -d)
window=
cleanup() {
    if [[ -n ${window:-} ]]; then kill "$window" 2>/dev/null || true; fi
    # Stop only the private service, never one that belongs to the user.
    if [[ ${XDG_RUNTIME_DIR:-} == "$work/runtime" && -x ${cli:-} ]]; then
        for id in $("$cli" list --json 2>/dev/null | jq -r '.sessions[].id'); do
            "$cli" close "$id" || true
        done
        "$cli" stop 2>/dev/null || true
    fi
    rm -rf -- "$work"
}
trap cleanup EXIT

profile=$work/profile
nix profile add --profile "$profile" "$flake"
cli=$profile/bin/gladterm
version=$(jq -r .version packaging/linux.json)
"$cli" --version | grep -F "GladTerm $version ("
desktop-file-validate "$profile/share/applications/gladterm.desktop"
grep -Exq 'Exec=/nix/store/[^" ]+/bin/gladterm %F' "$profile/share/applications/gladterm.desktop"
grep -Fxq 'MimeType=text/plain;' "$profile/share/applications/gladterm.desktop"
test -s "$profile/share/icons/hicolor/scalable/apps/gladterm.svg"

export HOME="$work/home" SHELL=/bin/bash XDG_RUNTIME_DIR="$work/runtime" GLADTERM_UPDATE_PORT=0
unset XDG_CONFIG_HOME XDG_DATA_HOME XDG_STATE_HOME
mkdir -m 700 "$HOME" "$XDG_RUNTIME_DIR"
printf 'echo gladterm-shell-ready\n' > "$HOME/.bashrc"

screen_has() {
    for _ in {1..150}; do
        if "$cli" cli get-text 2>/dev/null | grep -Fx "$1"; then return; fi
        sleep .1
    done
    echo "Expected the Nix window to display $1." >&2
    return 1
}

nix run "$flake" &
window=$!
wid=$(timeout 60 xdotool search --sync --onlyvisible --pid "$window" | head -n1)
screen_has gladterm-shell-ready
xdotool windowfocus "$wid"
# shellcheck disable=SC2016 # The shell in the new window must evaluate the expression.
xdotool type --delay 25 'echo $((17*23))'
xdotool key Return
screen_has 391
kill "$window"
wait "$window" || true
unset window
"$cli" close "$("$cli" list --json | jq -r '.sessions[0].id')"
"$cli" stop
nix profile remove --profile "$profile" --all
test ! -e "$cli"
test ! -e "$profile/share/applications/gladterm.desktop"
echo 'Nix opened a working shell and removed the profile entry.'
