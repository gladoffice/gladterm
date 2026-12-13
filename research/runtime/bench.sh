#!/bin/sh
set -eu
cd "$(dirname "$0")"
cargo build --release --locked -j2
bin="${CARGO_TARGET_DIR:-target}/release/term-runtime"
printf 'mode   batchRows p50_us p95_us first_us hostDeltaKiB childPssKiB\n'
for mode in native scalar lua wasmi meter rust-bin rust-json js-bin js-json jit; do
    timeout 30 "$bin" "$mode"
done
PYTHONPATH=../.. timeout 40 /usr/bin/python3 glib_rpc.py
timeout 30 "$bin" fanout
for run in 1 2 3; do
    PYTHONPATH=../.. timeout 40 /usr/bin/python3 lens_cost.py
done
