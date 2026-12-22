#!/bin/bash
# Use the public release archives in a private account directory.
set -euo pipefail
script=$(realpath "$1")
version=$(jq -r .version packaging/linux.json)
work=$(mktemp -d)
cleanup() {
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
export HOME="$work/test user" TMPDIR="$work/tmp" XDG_RUNTIME_DIR="$work/runtime"
unset XDG_CONFIG_HOME XDG_DATA_HOME XDG_STATE_HOME
mkdir -p "$HOME/.config/gladterm" "$TMPDIR"
mkdir -m 700 "$XDG_RUNTIME_DIR"
echo keep > "$HOME/.config/gladterm/user.txt"
cli=$HOME/.local/bin/gladterm

# An interrupted pipe and a mismatched archive must both stop before installation.
if sed '/^}$/d' "$script" | sh 2>"$work/partial"; then exit 1; fi
if sed "s/digest='[0-9a-f]*'/digest='wrong'/" "$script" | sh 2>"$work/wrong"; then exit 1; fi
grep -F 'failed SHA-256 verification' "$work/wrong"
test ! -e "$cli"

sh < "$script"
"$cli" --version | grep -F "GladTerm $version ("
test -x "$HOME/.local/lib/gladterm/gladterm-ui"
test -s "$HOME/.local/share/icons/hicolor/scalable/apps/gladterm.svg"
desktop-file-validate "$HOME/.local/share/applications/gladterm.desktop"
id=$("$cli" open --detach -- /bin/sh)
"$cli" list --json | jq -e --argjson id "$id" 'any(.sessions[]; .id == $id and .state == "running")'
"$cli" close "$id"
"$cli" stop
sh -s -- --uninstall < "$script"
test ! -L "$cli"
test ! -e "$HOME/.local/lib/gladterm"
test ! -L "$HOME/.local/share/applications/gladterm.desktop"
test ! -L "$HOME/.local/share/icons/hicolor/scalable/apps/gladterm.svg"
grep -Fx keep "$HOME/.config/gladterm/user.txt"
test -z "$(ls -A "$TMPDIR")"
echo 'The website installer verified the archive, ran a shell and preserved user files after removal.'
