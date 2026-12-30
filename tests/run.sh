#!/bin/bash
set -eu
cd "$(dirname "$0")/.."
if [[ $(uname -s) == Darwin ]]; then
    # Socket paths must stay short, and /tmp itself is a link. There is no
    # private display, so tests of the GTK client are skipped.
    tmp=$(mktemp -d /private/tmp/gladterm.XXXXXXXX)
    system=(TMPDIR=/private/tmp python3)
else
    tmp=$(mktemp -d)
    system=(GRID_X11_TEST=1 xvfb-run -a -s '-screen 0 1600x1100x24' /usr/bin/python3)
fi
trap 'rm -rf "$tmp"' EXIT
# Pass only the path, never a user's config, credentials or session bus.
env -i HOME="$tmp" XDG_RUNTIME_DIR="$tmp" PATH="$PATH" LANG=C.UTF-8 \
    NO_AT_BRIDGE=1 GDK_BACKEND=x11 GTK_IM_MODULE=gtk-im-context-simple \
    GLADTERM_ENGINE="${GLADTERM_ENGINE:-libghostty}" GLADTERM_CAPTURE="${GLADTERM_CAPTURE:-}" \
    GLADTERM_CLAUDE="${GLADTERM_CLAUDE:-}" CI="${CI:-}" \
    "${system[@]}" -W ignore::DeprecationWarning -m unittest "${@:-discover}" -v
