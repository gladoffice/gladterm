#!/bin/bash
set -eu
cd "$(dirname "$0")"
mkdir -p target
prefix=${GHOSTTY_VT_DIR:-$PWD/../../target/vt/arch/usr}
gcc -std=c11 -O2 -Wall -Wextra -Werror -I"$prefix/include" history.c \
    -L"$prefix/lib" "-Wl,--disable-new-dtags,-rpath,$prefix/lib" -lghostty-vt -o target/history
