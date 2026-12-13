#!/usr/bin/env bash
# Optional Linux x86_64 shortcut. Extract the pinned Arch packages locally.
# Use GHOSTTY_VT_DIR="$PWD/target/vt/arch/usr" cargo build --features ghostty
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/vt/arch
cd target/vt/arch

fetch() {
    local package=$1 file=$1-x86_64.pkg.tar.zst checksum=$2
    if [[ ! -f $file ]]; then
        curl --fail --location --retry 2 -o "$file.part" \
            "https://archive.archlinux.org/packages/${package:0:1}/$file"
        mv "$file.part" "$file"
    fi
    echo "$checksum  $file" | sha256sum --check
    tar --zstd -xf "$file" usr/lib usr/include usr/share/licenses
}

fetch libghostty-vt-1.1.0-1 8e252c91b81b8f9987ae36c1b3970bfb99a9cf6b4402baff54839ec0f0fc8071
fetch highway-1.4.0-1 1695affe5d6174380504a42b0808b1ca638e95b265fa15bc80e6d6e9875ba993
fetch simdutf-9.3.3-1 467877939c1cb41d40b7c8b6621d7c79d5743a09ac766f0244c45f6c8fdc58b6
