#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
vt=${GHOSTTY_VT_DIR:-$PWD/target/vt/$(uname -m)-unknown-linux-gnu}
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
lib="$vt/lib/libghostty-vt.a"
if [[ ! -f $lib ]]; then lib="$vt/lib/libghostty-vt.so"; fi
cc -std=c11 -O2 -Wall -Wextra -Werror -I"$vt/include" research/ghostty-export/retention.c \
    "$lib" -lm -o "$out/retention"
if [[ $# == 0 ]]; then set -- hidden visible sync; fi
for mode in "$@"; do LD_LIBRARY_PATH="$vt/lib" "$out/retention" "$mode"; done
