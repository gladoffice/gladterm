#!/bin/bash
# Build on an isolated Linux checkout with the Rust toolchain used by CI.
set -euo pipefail
cd "$(dirname "$0")/.."
arch=$(uname -m)
[[ $(uname -s) == Linux && ( $arch == x86_64 || $arch == aarch64 ) ]] || {
    echo 'Build on native x86-64 or ARM64 Linux.' >&2
    exit 1
}

# Name the commit in --version. Sources without Git must supply it themselves.
if [[ -e .git ]]; then
    if [[ -n $(git status --porcelain) ]]; then
        echo 'Commit or remove local changes before packaging.' >&2
        exit 1
    fi
    GLADTERM_BUILD_COMMIT=$(git rev-parse --short=12 HEAD)
fi
export GLADTERM_BUILD_COMMIT="${GLADTERM_BUILD_COMMIT:?Set it to the source commit}"

export RUSTFLAGS="${RUSTFLAGS:---remap-path-prefix=$HOME=/builder --remap-path-prefix=$PWD=/source}"
# Tree-sitter also embeds C source locations in assertions.
export CFLAGS="${CFLAGS:-} -ffile-prefix-map=$HOME=/builder -ffile-prefix-map=$PWD=/source"
cargo build --release --locked
cargo build --manifest-path native-ui/Cargo.toml --release --locked --features distribution

read -r _ version _ < <(target/release/gladterm --version)
name=gladterm-$version-linux-$arch
out=$PWD/target/dist
mkdir -p "$out"
work=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
stage=$work/$name
mkdir "$stage"
scripts/install.sh --payload > "$work/files"
printf '%s\n' scripts/install.sh SECURITY.md docs/linux-release.md \
    docs/rust-dependencies.md docs/alpha-notes.md docs/remote.md docs/daily.md >> "$work/files"
while IFS= read -r file; do
    cp --parents -- "$file" "$stage/"
done < "$work/files"
# Check the embedded artwork in the executable that will ship.
python3 - "$stage/native-ui/target/release/gladterm-ui" <<'PY'
from pathlib import Path
import sys

desktop = Path(sys.argv[1]).read_bytes()
for asset in [*Path("assets/files").glob("*.tsv"), *Path("assets/harness").rglob("*.svg")]:
    if asset.read_bytes() in desktop:
        raise SystemExit(f"Remove development artwork from the preview build: {asset}")
PY
python3 scripts/license_texts.py "$stage/THIRD-PARTY-LICENSES.txt"
cargo run --manifest-path native-ui/Cargo.toml --release --locked --features distribution \
    --example syntax_notices >> "$stage/THIRD-PARTY-LICENSES.txt"

# Check the actual files for builder paths, including Rust panic locations.
if LC_ALL=C grep -raFl -e "$HOME/" -e "$PWD/" "$stage"; then
    echo 'Found a local build path. Check path remapping before sharing.' >&2
    exit 1
fi
tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@0 -C "$work" -cf - "$name" \
    | gzip -n > "$work/$name.tar.gz"
cd "$work"
sha256sum "$name.tar.gz" > "$name.tar.gz.sha256"
mv -- "$name.tar.gz" "$name.tar.gz.sha256" "$out/"
echo "Local preview at $out/$name.tar.gz"
