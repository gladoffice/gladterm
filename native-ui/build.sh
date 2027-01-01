#!/bin/bash
set -eu
cd "$(dirname "$0")"
python3 ../scripts/localize.py --platform desktop --changed
python3 ../scripts/fetch_7zip.py --optional
python3 ../scripts/build_ffmpeg.py --optional
if [[ -z "${RUSTUP_HOME:-}" && -d ../target/toolchain/toolchains ]]; then
    RUSTUP_HOME="$(cd ../target/toolchain && pwd)"
    export RUSTUP_HOME
fi
if [[ -L target/lib/libxkbcommon-x11.so ]]; then
    export LIBRARY_PATH="$PWD/target/lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
fi
exec rustup run 1.100.1 cargo build --release --locked --target-dir target -j "${CARGO_BUILD_JOBS:-4}" "$@"
