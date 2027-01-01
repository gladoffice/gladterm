#!/bin/bash
# Build the source bundle for relinking the statically linked AppImage runtime.
set -euo pipefail
mkdir -p "$1"
cd "$1"

fetch() {
    curl -fsSL --retry 3 --retry-all-errors "$1" -o "$2"
    echo "$3  $2" | sha256sum -c -
}

# Keep these versions in sync with the runtime's scripts/common/install-dependencies.sh.
fetch https://codeload.github.com/AppImage/type2-runtime/tar.gz/refs/tags/20251108 \
    type2-runtime-20251108.tar.gz 4c4f6df4647c9f01f871d7edd3716d8aeeffda9d22ffbebe3fccd95a6ab52c95
fetch https://codeload.github.com/vasi/squashfuse/tar.gz/refs/tags/0.5.2 \
    squashfuse-0.5.2.tar.gz db0238c5981dabbd80ee09ae15387f390091668ca060a7bc38047912491443d3
fetch https://github.com/libfuse/libfuse/releases/download/fuse-3.15.0/fuse-3.15.0.tar.xz \
    upstream.tar.xz 70589cfd5e1cff7ccd6ac91c86c01be340b227285c5e200baa284e401eea2ca0

# Preserve the full build tree without 109 MiB of generated HTML or the conference paper.
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
tar -xJf upstream.tar.xz -C "$work" --exclude=fuse-3.15.0/doc/html --exclude='fuse-3.15.0/doc/*.pdf'
rm upstream.tar.xz
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 \
    -C "$work" -cJf fuse-3.15.0.tar.xz fuse-3.15.0
