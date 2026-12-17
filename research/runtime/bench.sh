#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo build --release --locked -j2
bin="${CARGO_TARGET_DIR:-target}/release/term-runtime"
printf 'mode   batchRows p50_us p95_us first_us hostDeltaKiB childPssKiB\n'
for mode in native scalar lua wasmi meter rust-bin rust-json js-bin js-json jit; do
    timeout 30 "$bin" "$mode"
done
timeout 30 "$bin" fanout
