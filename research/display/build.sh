#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
d=target/display
mkdir -p "$d"
for protocol in wlr-virtual-pointer-unstable-v1 wlr-screencopy-unstable-v1; do
    curl -fsSL "https://raw.githubusercontent.com/swaywm/wlr-protocols/b010a03648b88d143236de193bddbfea0c08bc84/unstable/$protocol.xml" > "$d/$protocol.xml"
    wayland-scanner client-header "$d/$protocol.xml" "$d/$protocol.h"
    wayland-scanner private-code "$d/$protocol.xml" "$d/$protocol.c"
done
cc -O2 -Wall -Wextra -Wno-unused-parameter -I"$d" research/display/capture.c \
    "$d"/wlr-*.c -o "$d/capture" $(pkg-config --cflags --libs wayland-client)
