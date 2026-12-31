#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
home=$(mktemp -d)
# An agent that was just ended can still write its state for a moment.
trap 'rm -rf "$home" 2>/dev/null || { sleep 1; rm -rf "$home"; }' EXIT
# Mesa packages ship either a generic or an architecture-specific Lavapipe manifest.
icd=/usr/share/vulkan/icd.d/lvp_icd
if [[ ! -f $icd.json ]]; then
    icd="$icd.$(uname -m)"
fi
# Notifications play a sound. Its programs find no sound system here.
# Port 0 refuses update checks. A test can serve its own release instead.
env -i GLADTERM_NATIVE_TEST=1 HOME="$home" XDG_RUNTIME_DIR="$home" PYTHONPATH="$PWD" XDG_SESSION_TYPE=x11 \
    LP_NUM_THREADS=3 VK_DRIVER_FILES="${VK_DRIVER_FILES:-$icd.json}" \
    PATH="$PWD/target/x11/usr/bin:$PATH" LANG=C.UTF-8 GLADTERM_ENGINE="${GLADTERM_ENGINE:-libghostty}" \
    GLADTERM_CLAUDE="${GLADTERM_CLAUDE:-}" GLADTERM_CAPTURE="${GLADTERM_CAPTURE:-}" \
    GLADTERM_ORCA="${GLADTERM_ORCA:-}" \
    GLADTERM_UPDATE_PORT=0 PIPEWIRE_REMOTE=none PULSE_SERVER=unix:/dev/null ALSA_CONFIG_PATH=/dev/null \
    xvfb-run -a -s '-screen 0 1600x1100x24' /usr/bin/python3 "$@"
