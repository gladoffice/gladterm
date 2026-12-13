#!/bin/bash
set -eu
cd "$(dirname "$0")"
base=$(mktemp -d)
trap 'rm -rf "$base"' EXIT
runner=(/usr/bin/python3 run.py)
envs=(LP_NUM_THREADS=3 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json)
envs+=("PROBE_FOCUS_DELAY=${PROBE_FOCUS_DELAY:-6}")
if [[ -n "${PROBE_SCREEN:-}" ]]; then envs+=("PROBE_SCREEN=$PROBE_SCREEN"); fi
if [[ "${1:-}" = --ime ]]; then
    ../ime/isolated.sh env "${envs[@]}" "${runner[@]}" "$@"
else
    env -i HOME="$base" XDG_RUNTIME_DIR="$base" LANG=C.UTF-8 PATH="$PATH" \
        NO_AT_BRIDGE=1 GDK_BACKEND=x11 "${envs[@]}" \
        xvfb-run -a -n 118 dbus-run-session -- "${runner[@]}" "$@"
fi
