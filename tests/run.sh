#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# Pass only the path, never a user's config, credentials or session bus.
env -i HOME="$tmp" XDG_RUNTIME_DIR="$tmp" PATH="$PATH" LANG=C.UTF-8 \
    NO_AT_BRIDGE=1 GDK_BACKEND=x11 GTK_IM_MODULE=gtk-im-context-simple \
    GRID_X11_TEST=1 GLADTERM_ENGINE="${GLADTERM_ENGINE:-alacritty}" GLADTERM_CAPTURE="${GLADTERM_CAPTURE:-}" \
    GLADTERM_CLAUDE="${GLADTERM_CLAUDE:-}" \
    xvfb-run -a -s '-screen 0 1600x1100x24' \
    /usr/bin/python3 -W ignore::DeprecationWarning -m unittest "${@:-discover}" -v
