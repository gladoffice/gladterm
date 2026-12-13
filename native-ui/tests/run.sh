#!/bin/bash
set -eu
cd "$(dirname "$0")/../.."
home=$(mktemp -d)
trap 'rm -rf "$home"' EXIT
env -i LOOM_NATIVE_TEST=1 HOME="$home" XDG_RUNTIME_DIR="$home" PYTHONPATH="$PWD" XDG_SESSION_TYPE=x11 \
    LP_NUM_THREADS=3 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json \
    PATH="$PWD/target/x11/usr/bin:$PATH" LANG=C.UTF-8 LOOM_ENGINE="${LOOM_ENGINE:-alacritty}" \
    LOOM_CLAUDE="${LOOM_CLAUDE:-}" LOOM_CAPTURE="${LOOM_CAPTURE:-}" \
    xvfb-run -a -s '-screen 0 1600x1100x24' /usr/bin/python3 "$@"
