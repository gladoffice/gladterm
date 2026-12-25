#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
vt=${GHOSTTY_VT_DIR:-$PWD/target/vt/$(uname -m)-unknown-linux-gnu}
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
cc -std=c11 -O2 -Wall -Wextra -Werror -I"$vt/include" -c research/ghostty-export/rows.c -o "$out/rows.o"
ar crs "$out/librows.a" "$out/rows.o"
kind=dylib
if [[ -f $vt/lib/libghostty-vt.a ]]; then kind=static; fi
rustc --edition 2024 -O research/ghostty-export/main.rs -L "native=$out" -l static=rows \
    -L "native=$vt/lib" -l "$kind=ghostty-vt" -o "$out/rows"
LD_LIBRARY_PATH="$vt/lib" "$out/rows"
