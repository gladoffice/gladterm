#!/usr/bin/env bash
# Keep both Cargo.lock changes and compiled artifacts in a temporary project.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
scratch=$(mktemp -d)
trap 'python3 -c "import shutil, sys; shutil.rmtree(sys.argv[1])" "$scratch"' EXIT
cd "$scratch"
cp "$root/Cargo.toml" "$root/Cargo.lock" .
cp -R "$root/src" .
mkdir -p research/mux
cp "$root/research/mux/compare.py" research/mux/
export CARGO_TARGET_DIR="$scratch/target"
export CARGO_BUILD_JOBS=2
cargo build --locked --release --quiet
cp target/release/gladtermd original
cargo metadata --locked --format-version=1 --filter-platform "$(rustc -vV | sed -n 's/^host: //p')" |
    python3 -c '
import json, pathlib, shutil, sys
package, = (p for p in json.load(sys.stdin)["packages"] if p["name"] == "alacritty_terminal")
assert package["version"] == "0.26.0"
shutil.copytree(pathlib.Path(package["manifest_path"]).parent, "engine")
source = pathlib.Path("engine/src/grid/storage.rs")
text = source.read_text()
old = "const MAX_CACHE_SIZE: usize = 1_000;"
assert text.count(old) == 1
source.write_text(text.replace(old, "const MAX_CACHE_SIZE: usize = 32;"))
'
cargo build --release --offline --config "patch.crates-io.alacritty_terminal.path='$scratch/engine'"
cp target/release/gladtermd cache32

run_case() {
    echo "$1 rows=$2"
    cp "$1" target/release/gladtermd
    python3 research/mux/compare.py --mux gladtermd --rows "$2"
}

# Contrast first scroll, a full history and steady turnover. Alternate order.
run_case original 26
run_case cache32 26
run_case cache32 1025
run_case original 1025
run_case original 13107
run_case cache32 13107
python3 -B "$root/research/mux/churn.py" original cache32 cache32 original
