#!/usr/bin/env bash
# Linux x86_64. All downloads and intermediate products stay under target/vt.
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/vt
cd target/vt
base=$PWD
version=1.1.0
src=libghostty-vt-$version

fetch() {
    local name=$1 checksum=$2
    if [[ ! -f $name.tar.gz ]]; then
        curl --fail --location --retry 2 -o "$name.tar.gz.part" \
            "https://release.files.ghostty.org/libghostty-vt/$version/$name.tar.gz"
        mv "$name.tar.gz.part" "$name.tar.gz"
    fi
    echo "$checksum  $name.tar.gz" | sha256sum --check
    tar -xzf "$name.tar.gz"
}

fetch "$src" e6bc7f1299b57c74c61fbf8d8a05cc102974d0a848731dae568bb7a362eee570
fetch "$src-deps" a4165a3ad16193a0740eb77d1b1379d43cfd90f42d42a89bf74ce21794eb5ac8

zig=${ZIG:-$base/ziglang/zig}
if [[ -z ${ZIG:-} && ! -x $zig ]]; then
    python3 -m pip install --no-cache-dir --target "$base" ziglang==0.17.1
fi

export ZIG_GLOBAL_CACHE_DIR="$base/zig-global"
cd "$src"
"$zig" build -j3 -Demit-lib-vt -Doptimize=ReleaseFast -Dsimd=true \
    -Dtarget=x86_64-linux-gnu -Dcpu=baseline \
    -Dversion-string="$version" -Dlib-version-string="$version" \
    -Demit-xcframework=false -Demit-themes=false \
    --system "$base/$src-deps" --prefix "$base/out"
