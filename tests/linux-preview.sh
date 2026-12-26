#!/bin/bash
# Run only against our build output. Start a separate X server and user profile.
set -euo pipefail
archive=$(realpath "${1:?Pass the preview tar.gz and optionally an earlier extracted release}")
(cd "$(dirname "$archive")" && sha256sum -c "$(basename "$archive").sha256")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
tar -xzf "$archive" -C "$work"
mkdir -m700 "$work/home"
preview=$work/$(basename "$archive" .tar.gz)
env -i PATH="$PATH" HOME="$work/home" LANG=C.UTF-8 SHELL=/bin/bash \
    XDG_RUNTIME_DIR="$work/home" XDG_SESSION_TYPE=x11 LP_NUM_THREADS=2 GLADTERM_UPDATE_PORT=0 \
    PIPEWIRE_REMOTE=none PULSE_SERVER=unix:/dev/null ALSA_CONFIG_PATH=/dev/null \
    __EGL_VENDOR_LIBRARY_FILENAMES=/usr/share/glvnd/egl_vendor.d/50_mesa.json \
    xvfb-run -a -s '-screen 0 1280x960x24' bash -s -- "$preview" "$(realpath "${2:-$preview}")" <<'SCRIPT'
set -euo pipefail
cd "$HOME"
preview=$1
old=$2
cli=$HOME/.local/bin/gladterm
lib=$HOME/.local/lib/gladterm
mkdir -p .config/gladterm .local/state/gladterm
echo keep > .config/gladterm/example.lua
echo saved > .local/state/gladterm/example.txt
grep -Fq 'https://crates.io/crates/zed-xim/0.3.0  (MIT)  LICENSE-zed-xim' "$preview/THIRD-PARTY-LICENSES.txt"
grep -Fq 'Syntax definitions curated by bat' "$preview/THIRD-PARTY-LICENSES.txt"
"$old/scripts/install.sh"
check_shell() {
    for _ in {1..150}; do
        if "$cli" cli --window "$window" get-text 2>/dev/null |grep -Fx "$1"; then return; fi
        sleep 0.1
    done
    echo "Expected the original shell to display $1." >&2
    exit 1
}
start() {
    "$cli" serve "$@" &
    daemon=$!
    trap 'kill "$daemon" 2>/dev/null || true' EXIT
    for _ in {1..100}; do
        if "$cli" list >/dev/null 2>&1; then break; fi
        sleep 0.1
    done
    "$cli" open >session &
    window=$!
    wid=$(timeout 45 xdotool search --sync --onlyvisible --pid "$window" |head -n1)
    xdotool windowfocus "$wid"
}
stop() {
    kill "$window"
    wait "$window" || true
    "$cli" close "$(head -n1 session)"
    "$cli" stop
    wait "$daemon"
    trap - EXIT
}
start
xdotool type --delay 25 'n=113; echo $((n*3))'
xdotool key Return
check_shell 339
if [[ $old != "$preview" ]]; then
    # The old installer owns any helpers removed from the new payload.
    "$old/scripts/install.sh" --uninstall
    test ! -e "$lib"
fi
"$preview/scripts/install.sh"
"$cli" --version | grep -E '^GladTerm [^ ]+ \(.+\)$'
test -x "$lib/gladterm-ui"
"$lib/7zz" i > /dev/null
"$lib/ffmpeg" -version > /dev/null
test -s "$lib/gladterm-zsh/.zshenv"
for notice in LICENSE NOTICE.md THIRD-PARTY-LICENSES.txt; do
    test -s "$lib/$notice"
    cmp "$preview/$notice" "$lib/$notice"
done
cmp "$preview/assets/lucide/LICENSE" "$lib/lucide-license"
for license in theme-licenses.txt 7-Zip.txt FFmpeg.txt; do
    cmp "$preview/licenses/$license" "$lib/$license"
done
for license in "$preview"/assets/fonts/*-OFL.txt; do
    cmp "$license" "$lib/${license##*/}"
done
test -L .local/share/applications/gladterm.desktop
if "$cli" stop; then echo 'Stopped a busy service.' >&2; exit 1; fi
xdotool type --delay 25 'echo $((n*7))'
xdotool key Return
check_shell 791
stop
# The next window loads the new binaries and a fresh daemon.
start
xdotool type --delay 25 'echo $((17*23))'
xdotool key Return
check_shell 391
stop
# The package contains both terminal engines.
start --engine alacritty
xdotool type --delay 25 'echo $((19*29))'
xdotool key Return
check_shell 551
stop
"$preview/scripts/install.sh" --uninstall
test ! -e "$lib"
test ! -L "$cli"
test ! -L .local/share/applications/gladterm.desktop
grep -qx keep .config/gladterm/example.lua
grep -qx saved .local/state/gladterm/example.txt
if [[ $old != "$preview" ]]; then
    "$old/scripts/install.sh"
    cmp "$lib/gladterm-ui" "$old/native-ui/target/release/gladterm-ui"
    start
    xdotool type --delay 25 'echo $((19*29))'
    xdotool key Return
    check_shell 551
    stop
    "$old/scripts/install.sh" --uninstall
    echo 'Prior build restored, launched and uninstalled.'
fi
echo 'Live upgrade, original shell, safe stop, new shell, removal and retained data passed.'
SCRIPT
