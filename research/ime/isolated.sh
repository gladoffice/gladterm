#!/bin/bash
# Keep the IME profile, session bus and keyboard events off the user's desktop.
set -eu
xvfb=$(command -v Xvfb) || { echo "Install xvfb and xauth first." >&2; exit 1; }
base=$(mktemp -d)
trap 'rm -r -- "$base"' EXIT
mkdir -p "$base/.config/fcitx5"
mkdir -p "$base/.local/share/fcitx5/rime"
if [[ ${1:-} == --on-the-spot ]]; then
    mkdir -p "$base/.config/fcitx5/conf"
    printf 'UseOnTheSpot=True\n' > "$base/.config/fcitx5/conf/xim.conf"
    shift
fi
cat > "$base/.local/share/fcitx5/rime/default.custom.yaml" <<'RIME'
patch:
  schema_list:
    - schema: luna_pinyin
RIME
cat > "$base/.config/fcitx5/profile" <<'PROFILE'
[Groups/0]
Name=Default
Default Layout=us
DefaultIM=rime

[Groups/0/Items/0]
Name=keyboard-us
Layout=

[Groups/0/Items/1]
Name=rime
Layout=

[GroupOrder]
0=Default
PROFILE
sed "/<standard_session_servicedirs/d" /usr/share/dbus-1/session.conf > "$base/bus.conf"
# Expand $HOME, $! and "$@" only in the child shell on the private bus.
# shellcheck disable=SC2016
env -i HOME="$base" XDG_RUNTIME_DIR="$base" TMPDIR="$base" \
    PATH="$(dirname "$xvfb"):/usr/bin:/bin" LANG=C.UTF-8 \
    GTK_IM_MODULE=fcitx XMODIFIERS=@im=fcitx GDK_BACKEND=x11 NO_AT_BRIDGE=1 GLADTERM_UPDATE_PORT=0 \
    PIPEWIRE_REMOTE=none PULSE_SERVER=unix:/dev/null ALSA_CONFIG_PATH=/dev/null \
    xvfb-run -a -n 120 dbus-run-session --config-file="$base/bus.conf" -- bash -eu -c '
        fcitx5 -D --disable wayland,waylandim,notificationitem >"$HOME/log" 2>&1 &
        ime=$!
        trap "kill $ime; wait $ime || true" EXIT
        for i in {1..100}; do
            if fcitx5-remote --check >/dev/null 2>&1; then break; fi
            sleep .1
        done
        if ! fcitx5-remote --check >/dev/null || ! "$@"; then
            cat "$HOME/log" >&2
            exit 1
        fi
    ' bash "$@"
